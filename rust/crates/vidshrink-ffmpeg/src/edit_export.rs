use std::collections::BTreeMap;
use std::io;
use std::path::{Path, PathBuf, absolute};
use std::time::{Duration, Instant};
use std::{fs, thread};

use thiserror::Error;
use vidshrink_core::edit::export::{
    AudioSelection, EditExportSettings, ExportMode, ExportPlan, ExportRequest, ExportSource,
    ExportTarget, build, build_segments, chapters, codec, keyframe_probe_args, parse_keyframes,
    used_sources,
};
use vidshrink_core::edit::project::EditProjectJob;
use vidshrink_core::edit::{EditError, EditTimeline, ass};
use vidshrink_core::engine::plan::{EncodePriority, EncoderAvailability};
use vidshrink_core::naming::{self, NameDate, SegmentName};

use crate::attempts::{EncodeError, TempFile, unique_id};
use crate::command::{Command, EncodeProgress, OnProgress, run_command};
use crate::edit_assets::{lut_folder, lut_for_mix, memory_budget_bytes, prepare_fonts};
use crate::ffprobe::{ProbeError, probe_media};
use crate::runner::Runner;
use crate::tools::{ToolError, run};

pub const STAGE: &str = "export";

const LEAST_SECONDS: f64 = 0.001;
const CLEANUP_ATTEMPTS: u32 = 50;
const CLEANUP_RETRY: Duration = Duration::from_millis(100);

#[derive(Debug, Error)]
pub enum EditExportError {
    #[error(transparent)]
    Edit(#[from] EditError),
    #[error(transparent)]
    Probe(#[from] ProbeError),
    #[error(transparent)]
    Encode(#[from] EncodeError),
    #[error("a clip's source is not in the source list")]
    MissingSource,
    #[error("the path is not valid Unicode: {0}")]
    Path(PathBuf),
    #[error("{source}")]
    Segment {
        index: usize,
        count: usize,
        source: Box<EditExportError>,
    },
}

impl From<io::Error> for EditExportError {
    fn from(error: io::Error) -> Self {
        Self::Encode(error.into())
    }
}

impl EditExportError {
    pub fn is_canceled(&self) -> bool {
        matches!(
            self,
            Self::Encode(EncodeError::Canceled)
                | Self::Probe(ProbeError::Tool(ToolError::Canceled))
        )
    }
}

#[derive(Clone, Copy)]
pub struct EditExport<'a> {
    pub sources: &'a [String],
    pub timeline: &'a EditTimeline,
    pub mode: ExportMode,
    pub memory_budget_bytes: i64,
    pub settings: &'a EditExportSettings,
    pub audio: AudioSelection,
    pub drop_metadata: bool,
    pub clip_chapters: bool,
    pub chapter_title: &'a str,
}

impl<'a> EditExport<'a> {
    pub fn of(job: &'a EditProjectJob, settings: &'a EditExportSettings) -> Self {
        Self {
            sources: &job.sources,
            timeline: &job.timeline,
            mode: job.mode,
            memory_budget_bytes: memory_budget_bytes(),
            settings,
            audio: job.audio_track,
            drop_metadata: false,
            clip_chapters: false,
            chapter_title: chapters::DEFAULT_TITLE,
        }
    }
}

#[derive(Debug, Clone, Copy, Default)]
pub struct SegmentNaming<'a> {
    pub pattern: &'a str,
    pub date: NameDate,
}

struct Target {
    output: String,
    work: String,
}

fn text(path: &Path) -> Result<String, EditExportError> {
    path.to_str()
        .map(str::to_owned)
        .ok_or_else(|| EditExportError::Path(path.to_owned()))
}

impl Target {
    fn beside(output: &Path) -> Result<Self, EditExportError> {
        let output = absolute(output)?;
        let work = output.with_file_name(format!("vidshrink_partial_{}", unique_id()));
        Ok(Self {
            output: text(TempFile::beside(&output).path())?,
            work: text(&work)?,
        })
    }

    fn view(&self) -> ExportTarget<'_> {
        ExportTarget {
            output: &self.output,
            work: &self.work,
        }
    }
}

struct Leftovers<'a> {
    partial: &'a Path,
    work: &'a Path,
}

fn gone(result: io::Result<()>) -> bool {
    match result {
        Ok(()) => true,
        Err(error) => error.kind() == io::ErrorKind::NotFound,
    }
}

impl Drop for Leftovers<'_> {
    fn drop(&mut self) {
        for attempt in 0..CLEANUP_ATTEMPTS {
            if attempt > 0 {
                thread::sleep(CLEANUP_RETRY);
            }
            if gone(fs::remove_file(self.partial)) && gone(fs::remove_dir_all(self.work)) {
                return;
            }
        }
    }
}

pub fn part_names(timeline: &EditTimeline) -> Vec<SegmentName> {
    timeline
        .clips()
        .iter()
        .enumerate()
        .map(|(i, clip)| SegmentName {
            label: clip.label().map(str::to_owned),
            start: timeline.clip_start(i).unwrap_or_default(),
        })
        .collect()
}

pub fn write_text(plan: &ExportPlan) -> io::Result<()> {
    let Some(subtitle) = &plan.subtitle else {
        return Ok(());
    };
    let path = absolute(&subtitle.path)?;
    if let Some(folder) = path.parent() {
        fs::create_dir_all(folder)?;
    }
    fs::write(&path, ass::bytes(&subtitle.content))?;
    let fonts = absolute(&subtitle.fonts_directory)?;
    fs::create_dir_all(&fonts)?;
    if let Some(root) = fonts.parent() {
        prepare_fonts(root, &plan.font_families)?;
    }
    Ok(())
}

fn work_seconds(plan: &ExportPlan) -> f64 {
    plan.total_work_seconds().max(LEAST_SECONDS)
}

impl Runner<'_> {
    pub fn prepare_edit(
        &self,
        job: &EditExport,
        output: &Path,
    ) -> Result<ExportPlan, EditExportError> {
        let probed = self.probe_sources(job, false)?;
        let target = Target::beside(output)?;
        let mut plan = self.with_request(job, |request| {
            build(job.timeline, &probed, request, target.view())
        })?;
        plan.output_path = text(output)?;
        Ok(plan)
    }

    pub fn prepare_edit_segments(
        &self,
        job: &EditExport,
        output: &Path,
        naming: &SegmentNaming,
        exists: impl Fn(&str) -> bool,
    ) -> Result<Vec<ExportPlan>, EditExportError> {
        let probed = self.probe_sources(job, true)?;
        let outputs = naming::segments(
            &text(output)?,
            &part_names(job.timeline),
            naming.pattern,
            naming.date,
            exists,
        );
        let targets = outputs
            .iter()
            .map(|o| Target::beside(Path::new(o)))
            .collect::<Result<Vec<_>, _>>()?;
        let views: Vec<_> = targets.iter().map(Target::view).collect();
        let mut plans = self.with_request(job, |request| {
            build_segments(job.timeline, &probed, request, &views)
        })?;
        for (plan, output) in plans.iter_mut().zip(outputs) {
            plan.output_path = output;
        }
        Ok(plans)
    }

    fn with_request<T>(
        &self,
        job: &EditExport,
        build: impl FnOnce(&ExportRequest) -> Result<T, EditError>,
    ) -> Result<T, EditExportError> {
        let folder = lut_folder();
        Ok(build(&ExportRequest {
            mode: job.mode,
            memory_budget_bytes: job.memory_budget_bytes,
            settings: job.settings,
            audio: job.audio,
            drop_metadata: job.drop_metadata,
            clip_chapters: job.clip_chapters,
            chapter_title: job.chapter_title,
            has_encoder: Some(&|name| self.capabilities.has_encoder(name)),
            lut_for_mix: &|path, mix| lut_for_mix(&folder, path, mix),
        })?)
    }

    fn probe_sources(
        &self,
        job: &EditExport,
        segments: bool,
    ) -> Result<BTreeMap<usize, ExportSource>, EditExportError> {
        let used = used_sources(job.timeline);
        let deep = if segments || used.len() == 1 || job.mode == ExportMode::Full {
            job.mode
        } else {
            ExportMode::Fast
        };
        let mut wanted: BTreeMap<_, _> = used.iter().map(|i| (*i, deep)).collect();
        if used.len() > 1 {
            wanted.entry(0).or_insert(ExportMode::Full);
        }
        wanted
            .into_iter()
            .map(|(index, mode)| {
                let source = job
                    .sources
                    .get(index)
                    .ok_or(EditExportError::MissingSource)?;
                Ok((index, self.probe_source(source, mode)?))
            })
            .collect()
    }

    fn probe_source(
        &self,
        source: &str,
        mode: ExportMode,
    ) -> Result<ExportSource, EditExportError> {
        let mut probed = ExportSource {
            info: probe_media(self.tools, Path::new(source), false, self.cancel)?,
            keyframes: Vec::new(),
            start_time: 0.0,
            cuts: Vec::new(),
        };
        if mode != ExportMode::Full {
            let csv = self.probe_keyframes(source)?;
            (probed.keyframes, probed.start_time) = parse_keyframes(&csv);
            if mode == ExportMode::Smart {
                probed.cuts = codec::clean_cuts(&codec::parse_packets(&csv), probed.start_time);
            }
        }
        Ok(probed)
    }

    pub fn probe_keyframes(&self, source: &str) -> Result<String, EditExportError> {
        let args = keyframe_probe_args(source).map(str::to_owned);
        let captured =
            run(&self.tools.ffprobe, &args, None, self.cancel).map_err(ProbeError::from)?;
        if captured.code != 0 {
            return Err(ProbeError::Failed {
                code: captured.code,
                stderr: captured.err().trim().to_owned(),
            }
            .into());
        }
        Ok(captured.out())
    }

    pub fn export_edit(
        &self,
        plan: &ExportPlan,
        mut progress: Option<OnProgress>,
    ) -> Result<(), EditExportError> {
        let Some(partial) = plan.steps.last().and_then(|s| s.args.last()) else {
            return Err(EditError::EmptyTimeline.into());
        };
        let total = work_seconds(plan);
        let started = Instant::now();
        let leftovers = Leftovers {
            partial: Path::new(partial),
            work: Path::new(&plan.work_directory),
        };
        fs::create_dir_all(leftovers.work)?;
        write_text(plan)?;
        let mut done = 0.0;
        for step in &plan.steps {
            for list in step
                .list
                .iter()
                .chain(&step.audio_list)
                .chain(&step.extra_lists)
            {
                fs::write(&list.path, &list.content)?;
            }
            let from = done / total;
            done += step.duration_seconds;
            let command = Command {
                ffmpeg: &self.tools.ffmpeg,
                args: &step.args,
                duration_seconds: step.duration_seconds.max(LEAST_SECONDS),
                stage: STAGE,
                span: (from, done / total),
                started,
                priority: EncodePriority::Normal,
            };
            run_command(
                &command,
                self.cancel,
                progress.as_mut().map(|p| &mut **p as OnProgress),
            )?;
        }
        if self.cancel.is_canceled() {
            return Err(EncodeError::Canceled.into());
        }
        fs::rename(leftovers.partial, &plan.output_path)?;
        Ok(())
    }

    pub fn export_edit_segments(
        &self,
        plans: &[ExportPlan],
        mut progress: Option<OnProgress>,
    ) -> Result<(), EditExportError> {
        let total: f64 = plans.iter().map(work_seconds).sum();
        let started = Instant::now();
        let mut done = 0.0;
        for (index, plan) in plans.iter().enumerate() {
            if self.cancel.is_canceled() {
                return Err(EncodeError::Canceled.into());
            }
            let share = work_seconds(plan) / total;
            let mut scaled = |inner: &EncodeProgress| {
                if let Some(progress) = progress.as_mut() {
                    progress(&segment_progress(
                        inner,
                        done,
                        share,
                        self.cancel.active_since(started),
                    ));
                }
            };
            self.export_edit(plan, Some(&mut scaled)).map_err(|error| {
                if error.is_canceled() {
                    error
                } else {
                    EditExportError::Segment {
                        index,
                        count: plans.len(),
                        source: Box::new(error),
                    }
                }
            })?;
            done += share;
        }
        Ok(())
    }
}

pub fn segment_progress(
    inner: &EncodeProgress,
    from: f64,
    share: f64,
    elapsed: Duration,
) -> EncodeProgress {
    let fraction = (from + inner.fraction.clamp(0.0, 1.0) * share).clamp(0.0, 1.0);
    let remaining = if fraction >= 1.0 {
        Some(Duration::ZERO)
    } else if fraction > 0.0 {
        Duration::try_from_secs_f64(elapsed.as_secs_f64() * (1.0 - fraction) / fraction).ok()
    } else {
        None
    };
    EncodeProgress {
        fraction,
        elapsed,
        remaining,
        ..inner.clone()
    }
}
