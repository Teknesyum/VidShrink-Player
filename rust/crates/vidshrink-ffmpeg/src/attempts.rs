use std::fmt;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use thiserror::Error;
use vidshrink_core::MediaInfo;
use vidshrink_core::engine::arguments::{PlanError, needs_two_passes};
use vidshrink_core::engine::calculator::{
    BUDGET_FILL_AIM, correct, measured_encoder_efficiency, raw_encoder_yield, retry_aim_mb,
};
use vidshrink_core::engine::conversion::ConversionError;
use vidshrink_core::engine::options::{FillBand, FillPolicy};
use vidshrink_core::engine::plan::{EncodeMode, EncodePlan};
use vidshrink_core::engine::retry::{
    FLOOR_EXTRA_ATTEMPTS, SizeSample, TrimPlan, TrimSide, budget_fill, budget_fill_aim,
    budget_fill_bracket, budget_fill_keeps, budget_fill_wants, ceiling_bytes, ceiling_guard,
    fill_is_saturated, floor_reference, megabytes, step_dead_yield, step_layout_down, trim_offered,
    yield_is_dead,
};
use vidshrink_core::sayi::{bicim, yuvarla};

use crate::tools::ToolError;

pub const MAX_ATTEMPTS: u32 = 3;

#[derive(Debug, Error)]
pub enum EncodeError {
    #[error("the encode was canceled")]
    Canceled,
    #[error("ffmpeg failed ({code}):\n{tail}")]
    Ffmpeg { code: i32, tail: String },
    #[error(transparent)]
    Plan(#[from] PlanError),
    #[error(transparent)]
    Conversion(#[from] ConversionError),
    #[error(transparent)]
    Io(#[from] std::io::Error),
    #[error("{0}")]
    Tool(ToolError),
}

impl From<ToolError> for EncodeError {
    fn from(error: ToolError) -> Self {
        match error {
            ToolError::Canceled => Self::Canceled,
            other => Self::Tool(other),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EncodeStage {
    pub pass: u32,
    pub pass_count: u32,
    pub attempt: u32,
}

impl EncodeStage {
    pub fn span(&self) -> (f64, f64) {
        let count = f64::from(self.pass_count);
        (
            f64::from(self.pass - 1) / count,
            f64::from(self.pass) / count,
        )
    }
}

impl fmt::Display for EncodeStage {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.pass_count > 1 {
            write!(
                f,
                "pass {}/{} (attempt {})",
                self.pass, self.pass_count, self.attempt
            )
        } else {
            write!(f, "encoding (attempt {})", self.attempt)
        }
    }
}

pub trait EncodeBackend {
    fn encode(
        &mut self,
        plan: &EncodePlan,
        output: &Path,
        stage: EncodeStage,
        attempt_started: Instant,
    ) -> Result<Vec<String>, EncodeError>;

    fn active_since(&self, started: Instant) -> Duration {
        started.elapsed()
    }

    fn trim_options(
        &mut self,
        _encoded: &Path,
        _target_bytes: u64,
    ) -> Result<Vec<TrimPlan>, EncodeError> {
        Ok(Vec::new())
    }

    fn trim(
        &mut self,
        _encoded: &Path,
        _output: &Path,
        _target_bytes: u64,
        _side: TrimSide,
    ) -> Result<Option<(TrimPlan, u64)>, EncodeError> {
        Ok(None)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct EncodeAttempt {
    pub number: u32,
    pub branch: String,
    pub aim_mb: f64,
    pub actual_mb: f64,
    pub video_bitrate_k: i32,
    pub mode: EncodeMode,
    pub measured_efficiency: Option<f64>,
    pub seconds: f64,
}

#[derive(Debug, Clone)]
pub struct EncodeResult {
    pub success: bool,
    pub output_path: PathBuf,
    pub output_mb: f64,
    pub plan_used: EncodePlan,
    pub attempts: u32,
    pub delivered_attempt: u32,
    pub error: Option<String>,
    pub under_band: bool,
    pub ceiling_exceeded: bool,
    pub over_target: bool,
    pub saturated: bool,
    pub trim: Option<TrimPlan>,
    pub dropped_options: Vec<String>,
    pub trace: Vec<EncodeAttempt>,
}

#[derive(Debug, Clone)]
pub struct RetryPrompt {
    pub attempt: u32,
    pub max_attempts: u32,
    pub target_mb: f64,
    pub actual_mb: f64,
    pub attempt_seconds: f64,
    pub fallback_mb: Option<f64>,
    pub trims: Vec<TrimPlan>,
}

impl RetryPrompt {
    pub fn can_retry(&self) -> bool {
        self.attempt < self.max_attempts
    }

    pub fn over_mb(&self) -> f64 {
        self.actual_mb - self.target_mb
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OvershootChoice {
    Leave,
    Retry,
    AcceptLarger,
    Trim(TrimSide),
}

pub type AskBeforeRetry<'a> = &'a mut dyn FnMut(&RetryPrompt) -> OvershootChoice;

#[derive(Debug)]
pub struct TempFile(PathBuf);

impl TempFile {
    pub(crate) fn at(path: PathBuf) -> Self {
        Self(path)
    }

    pub fn beside(output: &Path) -> Self {
        let mut name = format!("vidshrink_partial_{}", unique_id());
        if let Some(extension) = output.extension() {
            name.push('.');
            name.push_str(&extension.to_string_lossy());
        }
        Self(output.with_file_name(name))
    }

    pub fn path(&self) -> &Path {
        &self.0
    }

    pub fn persist(self, output: &Path) -> std::io::Result<()> {
        fs::rename(&self.0, output)
    }
}

impl Drop for TempFile {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

pub fn unique_id() -> String {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    let next = NEXT.fetch_add(1, Ordering::Relaxed);
    format!("{:x}_{nanos:x}_{next:x}", std::process::id())
}

struct Encoded {
    file: TempFile,
    mb: f64,
    attempt: u32,
    plan: EncodePlan,
    dropped: Vec<String>,
}

pub struct EncodeJob<'a> {
    pub scene_seconds: Option<&'a [f64]>,
    pub info: &'a MediaInfo,
    pub output: &'a Path,
    pub target_mb: f64,
    pub fill_policy: FillPolicy,
}

pub fn effective_target_mb(target_mb: f64, plan: &EncodePlan) -> f64 {
    target_mb.min(plan.effective_target_mb.unwrap_or(target_mb))
}

pub fn run_attempts(
    job: &EncodeJob,
    plan: EncodePlan,
    backend: &mut dyn EncodeBackend,
    ask: Option<AskBeforeRetry>,
) -> Result<EncodeResult, EncodeError> {
    let target_mb = effective_target_mb(job.target_mb, &plan);
    let mut run = Run {
        job,
        backend,
        target_mb,
        band: FillBand::of(target_mb),
        attempt: 0,
        limit: MAX_ATTEMPTS,
        seconds: 0.0,
        trace: Vec::new(),
        samples: Vec::new(),
        fallback: None,
        smallest_over: None,
        used_dead_yield_step: false,
        used_budget_fill: false,
    };
    let mut result = run.run(plan, ask)?;
    result.trace = run.trace;
    Ok(result)
}

struct Run<'a> {
    job: &'a EncodeJob<'a>,
    backend: &'a mut dyn EncodeBackend,
    target_mb: f64,
    band: FillBand,
    attempt: u32,
    limit: u32,
    seconds: f64,
    trace: Vec<EncodeAttempt>,
    samples: Vec<SizeSample>,
    fallback: Option<Encoded>,
    smallest_over: Option<Encoded>,
    used_dead_yield_step: bool,
    used_budget_fill: bool,
}

impl Run<'_> {
    fn run(
        &mut self,
        mut current: EncodePlan,
        mut ask: Option<AskBeforeRetry>,
    ) -> Result<EncodeResult, EncodeError> {
        let mut floor_run: Vec<SizeSample> = Vec::new();
        let mut last_sample_attempt = 0;
        let mut used_floor_step = false;
        let mut used_under_band_retry = false;
        let mut used_measured_retry = false;
        loop {
            let encoded = self.encode(&current)?;
            let mb = encoded.mb;
            let duration = self.duration(&current);
            let efficiency = measured_encoder_efficiency(&current, mb, duration);
            let aim_mb = retry_aim_mb(self.target_mb, efficiency);
            let over = mb > self.target_mb;
            let below_band =
                !over && self.job.fill_policy == FillPolicy::FillTarget && mb < self.band.lower_mb;
            let stopped_on_purpose = below_band
                && mb >= self.band.hard_floor_mb
                && current.stops_short_of_band_on_purpose();
            let under_band = below_band && !stopped_on_purpose;

            let sample = SizeSample {
                video_bitrate_k: current.video_bitrate_k,
                actual_mb: mb,
                over_ceiling: over,
            };
            let mut at_floor = false;
            if current.mode == EncodeMode::TwoPass {
                if last_sample_attempt + 1 != self.attempt {
                    floor_run.clear();
                }
                at_floor = floor_reference(&floor_run, &sample).is_some();
                self.samples.push(sample);
                floor_run.push(sample);
                last_sample_attempt = self.attempt;
            }

            if !over && !under_band {
                let branch = if stopped_on_purpose {
                    "below band, the plan stopped there on purpose"
                } else {
                    "in band"
                };
                self.note(branch, aim_mb, mb, &current, efficiency);
                let delivered = self.deliver(encoded)?;
                return self.fill_up(delivered);
            }

            if under_band {
                let dead = yield_is_dead(raw_encoder_yield(&current, mb, duration));
                if dead || self.used_dead_yield_step {
                    let step = (!self.used_dead_yield_step && self.attempt < self.limit)
                        .then(|| {
                            step_dead_yield(&current, mb, self.target_mb, duration, &self.samples)
                        })
                        .flatten();
                    if let Some(step) = step {
                        self.note(
                            "under band, the encoder did not answer the bitrate",
                            aim_mb,
                            mb,
                            &current,
                            efficiency,
                        );
                        self.used_dead_yield_step = true;
                        used_under_band_retry = true;
                        self.keep_fallback(encoded);
                        current = step;
                        continue;
                    }
                    let (branch, chosen) = match self.fallback.take() {
                        Some(fuller) if fuller.mb > mb => {
                            ("saturated, the fuller under-band result delivered", fuller)
                        }
                        _ => ("saturated, under band delivered", encoded),
                    };
                    self.note(branch, aim_mb, chosen.mb, &chosen.plan, efficiency);
                    return Ok(EncodeResult {
                        under_band: true,
                        saturated: true,
                        ..self.deliver(chosen)?
                    });
                }
                let may_retry =
                    !used_under_band_retry || efficiency.is_some() && !used_measured_retry;
                if self.attempt < self.limit && may_retry {
                    self.note("under band", aim_mb, mb, &current, efficiency);
                    used_under_band_retry = true;
                    used_measured_retry |= efficiency.is_some();
                    self.keep_fallback(encoded);
                    current = correct(&current, mb, self.target_mb, duration);
                    continue;
                }
                self.note("under band accepted", aim_mb, mb, &current, efficiency);
                let delivered = EncodeResult {
                    under_band: true,
                    saturated: fill_is_saturated(mb, self.target_mb),
                    ..self.deliver(encoded)?
                };
                return self.fill_up(delivered);
            }

            self.note("over ceiling", aim_mb, mb, &current, efficiency);
            let floor_step = (!used_floor_step && at_floor)
                .then(|| step_layout_down(&current, &sample, self.target_mb))
                .flatten();
            if floor_step.is_some() {
                used_floor_step = true;
                self.limit = MAX_ATTEMPTS + FLOOR_EXTRA_ATTEMPTS;
            }
            let guard_step = (floor_step.is_none()
                && !self.used_dead_yield_step
                && self.fallback.is_none()
                && self.attempt + 1 == self.limit)
                .then(|| ceiling_guard(&current, &self.samples, self.target_mb, duration))
                .flatten();

            if let Some(ask) = ask.as_mut() {
                let target_bytes = ceiling_bytes(self.target_mb);
                let trims = if trim_offered(&current, mb, self.target_mb) {
                    self.backend
                        .trim_options(encoded.file.path(), target_bytes)?
                } else {
                    Vec::new()
                };
                let has_trims = !trims.is_empty();
                let choice = ask(&RetryPrompt {
                    attempt: self.attempt,
                    max_attempts: self.limit,
                    target_mb: self.target_mb,
                    actual_mb: mb,
                    attempt_seconds: self.seconds,
                    fallback_mb: self.fallback.as_ref().map(|f| f.mb),
                    trims,
                });
                match choice {
                    OvershootChoice::AcceptLarger => {
                        let branch = "larger result accepted by the user";
                        self.note(branch, aim_mb, mb, &current, None);
                        return Ok(EncodeResult {
                            over_target: true,
                            ..self.deliver(encoded)?
                        });
                    }
                    OvershootChoice::Trim(side) if has_trims => {
                        let landed = self.backend.trim(
                            encoded.file.path(),
                            self.job.output,
                            target_bytes,
                            side,
                        )?;
                        let Some((trim, bytes)) = landed else {
                            let branch = "trim did not land under the target";
                            self.note(branch, aim_mb, mb, &current, None);
                            return self.end_run(encoded, aim_mb, false);
                        };
                        let removed = bicim(trim.removed_seconds(), "0.###");
                        let branch = format!("trimmed {removed} s ({side:?})");
                        let trimmed_mb = megabytes(bytes);
                        self.note(&branch, aim_mb, trimmed_mb, &current, None);
                        return Ok(EncodeResult {
                            trim: Some(trim),
                            ..self.result(&encoded, trimmed_mb)
                        });
                    }
                    OvershootChoice::Retry if self.attempt < self.limit => {}
                    _ => {
                        let branch = "stopped at the user's request";
                        self.note(branch, aim_mb, mb, &current, None);
                        return self.end_run(encoded, aim_mb, false);
                    }
                }
            } else {
                if self.attempt >= self.limit || self.used_dead_yield_step {
                    let delivered = self.end_run(encoded, aim_mb, true)?;
                    return self.fill_up(delivered);
                }
                self.keep_smallest_over(encoded);
            }
            if let Some(step) = &floor_step {
                let branch = "encoder floor, the layout steps down";
                self.note(branch, aim_mb, mb, step, efficiency);
            }
            if let Some(step) = &guard_step {
                let branch = "ceiling guard, the last attempt aims under the target";
                self.note(branch, aim_mb, mb, step, efficiency);
            }
            current = floor_step
                .or(guard_step)
                .unwrap_or_else(|| correct(&current, mb, self.target_mb, duration));
        }
    }

    fn duration(&self, plan: &EncodePlan) -> f64 {
        plan.effective_duration_seconds(self.job.info.duration_seconds)
    }

    fn encode(&mut self, plan: &EncodePlan) -> Result<Encoded, EncodeError> {
        self.attempt += 1;
        let started = Instant::now();
        let encoded = self.encode_passes(plan, started);
        self.seconds = yuvarla(self.backend.active_since(started).as_secs_f64(), 3);
        encoded
    }

    fn encode_passes(
        &mut self,
        plan: &EncodePlan,
        started: Instant,
    ) -> Result<Encoded, EncodeError> {
        let file = TempFile::beside(self.job.output);
        let two_pass = plan.mode == EncodeMode::TwoPass && needs_two_passes(&plan.codec);
        let pass_count = if two_pass { 2 } else { 1 };
        let mut dropped = Vec::new();
        for pass in 1..=pass_count {
            let stage = EncodeStage {
                pass,
                pass_count,
                attempt: self.attempt,
            };
            dropped.extend(self.backend.encode(plan, file.path(), stage, started)?);
        }
        let mb = megabytes(fs::metadata(file.path())?.len());
        Ok(Encoded {
            file,
            mb,
            attempt: self.attempt,
            plan: plan.clone(),
            dropped,
        })
    }

    fn note(
        &mut self,
        branch: &str,
        aim_mb: f64,
        actual_mb: f64,
        plan: &EncodePlan,
        measured_efficiency: Option<f64>,
    ) {
        self.trace.push(EncodeAttempt {
            number: self.attempt,
            branch: branch.to_owned(),
            aim_mb,
            actual_mb,
            video_bitrate_k: plan.video_bitrate_k,
            mode: plan.mode,
            measured_efficiency,
            seconds: self.seconds,
        });
    }

    fn keep_fallback(&mut self, encoded: Encoded) {
        if self.fallback.as_ref().is_none_or(|f| f.mb < encoded.mb) {
            self.fallback = Some(encoded);
        }
    }

    fn keep_smallest_over(&mut self, encoded: Encoded) {
        if self
            .smallest_over
            .as_ref()
            .is_none_or(|o| o.mb > encoded.mb)
        {
            self.smallest_over = Some(encoded);
        }
    }

    fn result(&self, encoded: &Encoded, output_mb: f64) -> EncodeResult {
        EncodeResult {
            success: true,
            output_path: self.job.output.to_owned(),
            output_mb,
            plan_used: encoded.plan.clone(),
            attempts: self.attempt,
            delivered_attempt: encoded.attempt,
            error: None,
            under_band: false,
            ceiling_exceeded: false,
            over_target: false,
            saturated: false,
            trim: None,
            dropped_options: encoded.dropped.clone(),
            trace: Vec::new(),
        }
    }

    fn deliver(&self, encoded: Encoded) -> Result<EncodeResult, EncodeError> {
        let result = self.result(&encoded, encoded.mb);
        encoded.file.persist(self.job.output)?;
        Ok(result)
    }

    fn end_run(
        &mut self,
        last: Encoded,
        aim_mb: f64,
        deliver_smallest_over: bool,
    ) -> Result<EncodeResult, EncodeError> {
        if let Some(fallback) = self.fallback.take() {
            let branch = "fallback to the last under-band result";
            self.note(branch, aim_mb, fallback.mb, &fallback.plan, None);
            let saturated =
                self.used_dead_yield_step || fill_is_saturated(fallback.mb, self.target_mb);
            return Ok(EncodeResult {
                under_band: true,
                saturated,
                ..self.deliver(fallback)?
            });
        }
        if !deliver_smallest_over {
            let error = format!(
                "Stayed over the {} MB target after {} attempts (last result: {} MB); no file was written.",
                bicim(self.target_mb, "0.##"),
                self.attempt,
                bicim(last.mb, "0.0")
            );
            return Ok(EncodeResult {
                success: false,
                ceiling_exceeded: true,
                error: Some(error),
                ..self.result(&last, last.mb)
            });
        }
        let smallest = match self.smallest_over.take() {
            Some(earlier) if earlier.mb <= last.mb => earlier,
            _ => last,
        };
        let branch = "no attempt fit under the target, the smallest result delivered";
        self.note(branch, aim_mb, smallest.mb, &smallest.plan, None);
        Ok(EncodeResult {
            ceiling_exceeded: true,
            over_target: true,
            ..self.deliver(smallest)?
        })
    }

    fn fill_up(&mut self, delivered: EncodeResult) -> Result<EncodeResult, EncodeError> {
        if self.job.fill_policy != FillPolicy::FillTarget
            || delivered.over_target
            || delivered.saturated
            || self.used_dead_yield_step
            || delivered.plan_used.stops_short_of_band_on_purpose()
            || !budget_fill_wants(
                delivered.output_mb,
                self.target_mb,
                self.attempt,
                self.limit,
                self.used_budget_fill,
            )
        {
            return Ok(delivered);
        }
        let plan = &delivered.plan_used;
        let previous_mb = delivered.output_mb;
        let duration = self.duration(plan);
        let Some(mut step) =
            budget_fill(plan, previous_mb, &self.samples, self.target_mb, duration)
        else {
            return Ok(delivered);
        };
        self.used_budget_fill = true;
        let aim_mb = budget_fill_aim(&step.codec).unwrap_or(BUDGET_FILL_AIM) * self.target_mb;
        let mut bracketing = false;
        loop {
            let name = if bracketing {
                "budget fill bracket"
            } else {
                "budget fill"
            };
            let encoded = match self.encode(&step) {
                Ok(encoded) => encoded,
                Err(EncodeError::Canceled) => {
                    let _ = fs::remove_file(self.job.output);
                    return Err(EncodeError::Canceled);
                }
                Err(_) => {
                    let branch = format!("{name} failed, the previous result delivered");
                    self.note(&branch, aim_mb, previous_mb, &step, None);
                    break;
                }
            };
            let mb = encoded.mb;
            let efficiency = measured_encoder_efficiency(&step, mb, self.duration(&step));
            if budget_fill_keeps(previous_mb, mb, self.target_mb) {
                let branch = "budget fill, the fuller result delivered";
                self.note(branch, aim_mb, mb, &step, efficiency);
                return Ok(EncodeResult {
                    under_band: mb < self.band.lower_mb,
                    ..self.deliver(encoded)?
                });
            }
            let over = mb > self.target_mb;
            let bracket = (over && !bracketing)
                .then(|| {
                    budget_fill_bracket(plan, previous_mb, &step, mb, self.target_mb, duration)
                })
                .flatten();
            let branch = match (&bracket, over) {
                (Some(_), _) => {
                    "budget fill over the target, one more attempt between the two results"
                        .to_owned()
                }
                (None, true) => format!("{name} over the target, the previous result delivered"),
                (None, false) => format!("{name} came out smaller, the previous result delivered"),
            };
            self.note(&branch, aim_mb, mb, &step, efficiency);
            let Some(next) = bracket else { break };
            step = next;
            bracketing = true;
        }
        Ok(EncodeResult {
            attempts: self.attempt,
            ..delivered
        })
    }
}
