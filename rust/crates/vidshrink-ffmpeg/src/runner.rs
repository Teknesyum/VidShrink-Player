use std::env;
use std::ffi::OsStr;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use vidshrink_core::engine::arguments::{self, BuildContext, Pass};
use vidshrink_core::engine::plan::{EncodeMode, EncodePlan, EncodePriority};
use vidshrink_core::engine::retry::{OutputFault, TrimPlan, TrimSide, check_output, megabytes};
use vidshrink_core::engine::streams::{self, CoverAttachment};
use vidshrink_core::sayi::bicim;

use crate::attempts::{
    AskBeforeRetry, EncodeAttempt, EncodeBackend, EncodeError, EncodeJob, EncodeResult,
    EncodeStage, TempFile, run_attempts, unique_id,
};
use crate::capabilities::{Capabilities, NULL_SINK};
use crate::command::{Command, EncodeProgress, OnProgress, run_command, run_command_observed};
use crate::leftovers::claim;
use crate::probe_media;
use crate::probes::{read_hdr10_plus, resolve_filters};
use crate::tools::{Cancel, Tools};
use crate::trimmer;

pub const HDR10_PLUS_STAGE: &str = "HDR10+ metadata";
pub const PASS_THROUGH_STAGE: &str = "pass-through trim";
pub const COVER_LOST_WARNING: &str =
    "cover art could not be extracted from the source, so the output has no cover";

pub struct Runner<'a> {
    pub tools: &'a Tools,
    pub capabilities: &'a Capabilities,
    pub cancel: &'a Cancel,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Hdr10PlusCount {
    pub source_frames: usize,
    pub output_frames: usize,
}

#[derive(Debug, Clone)]
pub struct Delivery {
    pub result: EncodeResult,
    pub fault: Option<OutputFault>,
    pub hdr10_plus: Option<Hdr10PlusCount>,
}

impl From<EncodeResult> for Delivery {
    fn from(result: EncodeResult) -> Self {
        Self {
            result,
            fault: None,
            hdr10_plus: None,
        }
    }
}

pub(crate) struct Scratch(PathBuf);

impl Scratch {
    pub(crate) fn new() -> Self {
        claim();
        Self(env::temp_dir().join(format!("vidshrink_{}", unique_id())))
    }

    pub(crate) fn file(&self, suffix: &str) -> PathBuf {
        let mut name = self.0.clone().into_os_string();
        name.push(suffix);
        name.into()
    }

    pub(crate) fn prefix(&self) -> String {
        self.0.to_string_lossy().into_owned()
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let name = self.0.file_name().map(OsStr::to_string_lossy);
        let (Some(folder), Some(name)) = (self.0.parent(), name) else {
            return;
        };
        for entry in fs::read_dir(folder).into_iter().flatten().flatten() {
            if entry.file_name().to_string_lossy().starts_with(&*name) {
                let _ = fs::remove_file(entry.path());
            }
        }
    }
}

struct Ffmpeg<'a, 'p> {
    runner: &'a Runner<'a>,
    job: &'a EncodeJob<'a>,
    prefix: String,
    progress: Option<OnProgress<'p>>,
    log_folder: Option<&'a Path>,
}

impl EncodeBackend for Ffmpeg<'_, '_> {
    fn active_since(&self, started: Instant) -> Duration {
        self.runner.cancel.active_since(started)
    }

    fn encode(
        &mut self,
        plan: &EncodePlan,
        output: &Path,
        stage: EncodeStage,
        attempt_started: Instant,
    ) -> Result<Vec<String>, EncodeError> {
        let pass = match (stage.pass_count, stage.pass) {
            (1, _) => Pass::Single,
            (_, 1) => Pass::First(Some(&self.prefix)),
            _ => Pass::Second(Some(&self.prefix)),
        };
        self.runner.capabilities.warm_psychovisual(&plan.codec);
        let args = arguments::build(
            self.job.info,
            plan,
            &output.to_string_lossy(),
            pass,
            BuildContext {
                availability: Some(self.runner.capabilities),
                scene_seconds: self.job.scene_seconds,
                null_sink: NULL_SINK,
            },
        )?;
        run_command_observed(
            &Command {
                ffmpeg: &self.runner.tools.ffmpeg,
                args: &args,
                duration_seconds: plan.effective_duration_seconds(self.job.info.duration_seconds),
                stage: &stage.to_string(),
                span: stage.span(),
                started: attempt_started,
                priority: plan.priority,
            },
            self.runner.cancel,
            self.progress.as_deref_mut().map(|p| p as OnProgress),
            |code, seconds, stderr| {
                if let Some(folder) = self.log_folder {
                    crate::diagnostic_log::encode_pass(
                        folder,
                        &args,
                        self.runner.capabilities.version(),
                        code,
                        seconds,
                        stderr,
                    );
                }
            },
        )
    }

    fn trim_options(
        &mut self,
        encoded: &Path,
        target_bytes: u64,
    ) -> Result<Vec<TrimPlan>, EncodeError> {
        let map = trimmer::read_packets(self.runner.tools, encoded, self.runner.cancel)?;
        Ok(map.map_or_else(Vec::new, |m| m.plan_all(target_bytes)))
    }

    fn trim(
        &mut self,
        encoded: &Path,
        output: &Path,
        target_bytes: u64,
        side: TrimSide,
    ) -> Result<Option<(TrimPlan, u64)>, EncodeError> {
        trimmer::trim(
            self.runner.tools,
            encoded,
            output,
            target_bytes,
            side,
            self.runner.cancel,
        )
    }
}

pub fn cover_arguments(source: &str, cover: &CoverAttachment, output: &str) -> Vec<String> {
    [
        "-hide_banner",
        "-y",
        "-i",
        source,
        "-map",
        &cover.map,
        "-c",
        "copy",
        "-frames:v",
        "1",
        "-update",
        "1",
        "-f",
        "image2",
        output,
    ]
    .map(str::to_owned)
    .into()
}

pub fn pass_through_path(source: &Path, output: &Path) -> PathBuf {
    match (source.extension(), output.extension()) {
        (Some(a), Some(b)) if a.eq_ignore_ascii_case(b) => output.to_path_buf(),
        (Some(a), _) => output.with_extension(a),
        _ => output.to_path_buf(),
    }
}

pub fn fault_message(fault: &OutputFault) -> String {
    let reason = match fault.read_seconds {
        None => "the encoded file could not be read back".to_owned(),
        Some(read) => format!(
            "the encoded file lasts {} s, {} s was expected",
            bicim(read, "0.###"),
            bicim(fault.expected_seconds, "0.###")
        ),
    };
    format!("Output check failed: {reason}; the target file was left untouched.")
}

fn same_file(a: &Path, b: &Path) -> bool {
    matches!((a.canonicalize(), b.canonicalize()), (Ok(a), Ok(b)) if a == b)
}

#[derive(Debug, Default, Clone, Copy)]
pub struct RunOptions<'a> {
    pub keep_source_dates: bool,
    pub log_folder: Option<&'a Path>,
}

impl Runner<'_> {
    pub fn encode(
        &self,
        job: &EncodeJob,
        plan: EncodePlan,
        progress: Option<OnProgress>,
        ask: Option<AskBeforeRetry>,
    ) -> Result<Delivery, EncodeError> {
        self.encode_with_options(job, plan, progress, ask, RunOptions::default())
    }

    pub fn encode_with_options(
        &self,
        job: &EncodeJob,
        plan: EncodePlan,
        mut progress: Option<OnProgress>,
        ask: Option<AskBeforeRetry>,
        options: RunOptions<'_>,
    ) -> Result<Delivery, EncodeError> {
        if plan.mode == EncodeMode::PassThrough {
            let result = self.pass_through(job, plan, progress, options.log_folder)?;
            if options.keep_source_dates && result.success {
                let _ = crate::source_dates::copy_source_dates(
                    Path::new(&job.info.file_path),
                    &result.output_path,
                );
            }
            return Ok(result.into());
        }
        let partial = TempFile::beside(job.output);
        let scratch = Scratch::new();
        let mut plan = plan;
        plan.filters = resolve_filters(self.tools, job.info, &plan.filters, self.cancel)?;
        let mut source_frames = None;
        if plan.hdr10_plus_bridge {
            source_frames = Some(self.extract_hdr10_plus(
                job,
                &mut plan,
                &scratch,
                progress.as_deref_mut().map(|p| p as OnProgress),
            )?);
        }
        let mut cover_lost = false;
        let partial_name = partial.path().to_string_lossy().into_owned();
        if let Some(cover) = streams::for_output(job.info, &plan, &partial_name).cover_attachment {
            cover_lost = !self.extract_cover(job, &mut plan, &cover, &scratch)?;
        }
        let inner = EncodeJob {
            output: partial.path(),
            ..*job
        };
        let mut backend = Ffmpeg {
            runner: self,
            job: &inner,
            prefix: scratch.prefix(),
            progress,
            log_folder: options.log_folder,
        };
        let result = run_attempts(&inner, plan, &mut backend, ask)?;
        let mut delivery = self.deliver(job, result, partial)?;
        if delivery.result.success {
            if options.keep_source_dates {
                let _ = crate::source_dates::copy_source_dates(
                    Path::new(&job.info.file_path),
                    &delivery.result.output_path,
                );
            }
            if cover_lost {
                delivery
                    .result
                    .dropped_options
                    .push(COVER_LOST_WARNING.to_owned());
            }
            if let Some(source_frames) = source_frames {
                let path = job.output.to_string_lossy();
                let read = read_hdr10_plus(self.tools, &path, self.cancel, &mut |_| {})?;
                delivery.hdr10_plus = Some(Hdr10PlusCount {
                    source_frames,
                    output_frames: read.map_or(0, |e| e.hdr10_plus_frames),
                });
            }
        }
        Ok(delivery)
    }

    fn deliver(
        &self,
        job: &EncodeJob,
        mut result: EncodeResult,
        partial: TempFile,
    ) -> Result<Delivery, EncodeError> {
        result.output_path = job.output.to_path_buf();
        if !result.success || !partial.path().exists() {
            return Ok(result.into());
        }
        let expected = result.trim.map_or_else(
            || {
                result
                    .plan_used
                    .effective_duration_seconds(job.info.duration_seconds)
            },
            |t| t.kept_seconds(),
        );
        let read = probe_media(self.tools, partial.path(), false, self.cancel)
            .ok()
            .map(|i| i.duration_seconds);
        if self.cancel.is_canceled() {
            return Err(EncodeError::Canceled);
        }
        if let Some(fault) = check_output(expected, read) {
            result.success = false;
            result.error = Some(fault_message(&fault));
            return Ok(Delivery {
                fault: Some(fault),
                ..result.into()
            });
        }
        partial.persist(job.output)?;
        Ok(result.into())
    }

    fn extract_cover(
        &self,
        job: &EncodeJob,
        plan: &mut EncodePlan,
        cover: &CoverAttachment,
        scratch: &Scratch,
    ) -> Result<bool, EncodeError> {
        let file = scratch.file(&format!("_cover.{}", cover.extension));
        let path = file.to_string_lossy().into_owned();
        let outcome = run_command(
            &Command {
                ffmpeg: &self.tools.ffmpeg,
                args: &cover_arguments(&job.info.file_path, cover, &path),
                duration_seconds: 1.0,
                stage: "cover",
                span: (0.0, 0.0),
                started: Instant::now(),
                priority: EncodePriority::Normal,
            },
            self.cancel,
            None,
        );
        if matches!(outcome, Err(EncodeError::Canceled)) {
            return Err(EncodeError::Canceled);
        }
        let extracted = outcome.is_ok() && fs::metadata(&file).is_ok_and(|m| m.len() > 0);
        if extracted {
            plan.cover_attachment_path = Some(path);
        }
        Ok(extracted)
    }

    fn extract_hdr10_plus(
        &self,
        job: &EncodeJob,
        plan: &mut EncodePlan,
        scratch: &Scratch,
        mut progress: Option<OnProgress>,
    ) -> Result<usize, EncodeError> {
        let started = Instant::now();
        let expected = (job.info.duration_seconds * job.info.fps).max(1.0);
        let mut report = |frames: usize| {
            if let Some(progress) = progress.as_mut() {
                progress(&EncodeProgress {
                    fraction: (frames as f64 / expected).min(1.0),
                    elapsed: self.cancel.active_since(started),
                    remaining: None,
                    output_mb: 0.0,
                    stage: HDR10_PLUS_STAGE.to_owned(),
                });
            }
        };
        report(0);
        let read = read_hdr10_plus(self.tools, &job.info.file_path, self.cancel, &mut report)?;
        let Some(extraction) = read else {
            return Ok(0);
        };
        if let Some(json) = extraction.json {
            let file = scratch.file("_hdr10plus.json");
            fs::write(&file, json)?;
            plan.hdr10_plus_metadata_path = Some(file.to_string_lossy().into_owned());
        }
        Ok(extraction.hdr10_plus_frames)
    }

    fn pass_through(
        &self,
        job: &EncodeJob,
        plan: EncodePlan,
        progress: Option<OnProgress>,
        log_folder: Option<&Path>,
    ) -> Result<EncodeResult, EncodeError> {
        let source = Path::new(&job.info.file_path);
        let delivered = pass_through_path(source, job.output);
        if let Some(window) = plan.trim {
            let args = arguments::build_trim_copy(job.info, window, &delivered.to_string_lossy());
            run_command_observed(
                &Command {
                    ffmpeg: &self.tools.ffmpeg,
                    args: &args,
                    duration_seconds: window.duration_seconds(),
                    stage: PASS_THROUGH_STAGE,
                    span: (0.0, 1.0),
                    started: Instant::now(),
                    priority: EncodePriority::Normal,
                },
                self.cancel,
                progress,
                |code, seconds, stderr| {
                    if let Some(folder) = log_folder {
                        crate::diagnostic_log::encode_pass(
                            folder,
                            &args,
                            self.capabilities.version(),
                            code,
                            seconds,
                            stderr,
                        );
                    }
                },
            )?;
        } else if !same_file(source, &delivered) {
            fs::copy(source, &delivered)?;
        }
        let mb = megabytes(fs::metadata(&delivered)?.len());
        Ok(EncodeResult {
            success: true,
            output_path: delivered,
            output_mb: mb,
            attempts: 1,
            delivered_attempt: 1,
            error: None,
            under_band: false,
            ceiling_exceeded: false,
            over_target: false,
            saturated: false,
            trim: None,
            dropped_options: Vec::new(),
            trace: vec![EncodeAttempt {
                number: 1,
                branch: "pass-through".to_owned(),
                aim_mb: mb,
                actual_mb: mb,
                video_bitrate_k: plan.video_bitrate_k,
                mode: plan.mode,
                measured_efficiency: None,
                seconds: 0.0,
            }],
            plan_used: plan,
        })
    }
}
