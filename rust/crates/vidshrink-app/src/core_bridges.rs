use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::thread;

use vidshrink_core::MediaInfo;
use vidshrink_core::edit::remux::{
    RemuxRequest, RemuxTrack, carries_cover, extract_extension, tracks_of,
};
use vidshrink_core::engine::ai_plan::{self, AiPlan};
use vidshrink_core::engine::arguments::BuildContext;
use vidshrink_core::engine::calculator;
use vidshrink_core::engine::hardware_verdict::{
    HardwareVerdict, Reason as HardwareReason, reprobe_requested,
};
use vidshrink_core::engine::options::PlanOptions;
use vidshrink_core::engine::performance::{
    Finding, FindingCode, PerformanceResult, RecordingImpact,
};
use vidshrink_core::engine::plan::EncodePlan;
use vidshrink_core::engine::preview::{PreviewRequest, WINDOW_SECONDS, segment};
use vidshrink_core::engine::strategy::SpeedMode;
use vidshrink_core::media::StreamKind;
use vidshrink_ffmpeg::capabilities::{Capabilities, NULL_SINK};
use vidshrink_ffmpeg::performance_probe;
use vidshrink_ffmpeg::preview::{ClipRequest, PreviewClip, PreviewFailure, SegmentEncoder};
use vidshrink_ffmpeg::quality::{self, Band, Metric, OutputQuality};
use vidshrink_ffmpeg::remux::{self, RemuxRunError};
use vidshrink_ffmpeg::tools::{Cancel, Tools};

use crate::shrink::{MeasuredPlanEntry, ProbeCache, ShrinkUiOptions};

#[derive(Clone)]
pub struct ShortPreviewReady {
    pub clip: Arc<PreviewClip>,
    pub notes: Vec<String>,
}

#[derive(Clone, Default)]
pub enum ShortPreviewStatus {
    #[default]
    Idle,
    Running,
    Ready(ShortPreviewReady),
    Canceled,
    Failed(String),
}

pub struct ShortPreviewHandle {
    encoder: Arc<SegmentEncoder>,
    state: Arc<Mutex<ShortPreviewStatus>>,
}

impl ShortPreviewHandle {
    pub fn start(
        cache: Arc<ProbeCache>,
        measured: Arc<MeasuredPlanEntry>,
        override_plan: Option<EncodePlan>,
        start_seconds: f64,
    ) -> Self {
        let encoder = Arc::new(SegmentEncoder::new(cache.tools.clone()));
        let state = Arc::new(Mutex::new(ShortPreviewStatus::Running));
        let bg_encoder = Arc::clone(&encoder);
        let bg_state = Arc::clone(&state);
        let plan = override_plan.unwrap_or_else(|| measured.decided.plan.clone());
        let scene_seconds = measured.scene_seconds.clone();
        thread::Builder::new()
            .name("vidshrink-short-preview".to_string())
            .spawn(move || {
                let clamped_start = clamp_preview_start(&cache.info, start_seconds);
                let planned_seg = segment(
                    &cache.info,
                    &plan,
                    PreviewRequest {
                        start_seconds: clamped_start,
                        duration_seconds: Some(WINDOW_SECONDS),
                        complexity: None,
                    },
                    "preview.mp4",
                    BuildContext {
                        availability: Some(&cache.capabilities),
                        scene_seconds: scene_seconds.as_deref(),
                        null_sink: NULL_SINK,
                    },
                )
                .ok();
                let req = ClipRequest {
                    info: &cache.info,
                    plan: &plan,
                    start_seconds: clamped_start,
                    complexity: None,
                    availability: Some(&cache.capabilities),
                    scene_seconds: scene_seconds.as_deref(),
                };
                let next = match bg_encoder.encode(req) {
                    Ok(Some(clip)) => {
                        let was_clamped = planned_seg
                            .as_ref()
                            .map(|s| s.was_clamped())
                            .unwrap_or(clip.duration_seconds < WINDOW_SECONDS - 1e-6);
                        let is_approximate = planned_seg
                            .as_ref()
                            .map(|s| s.is_approximate())
                            .unwrap_or(clip.is_approximate);
                        let notes =
                            preview_notices(was_clamped, is_approximate, clip.duration_seconds);
                        ShortPreviewStatus::Ready(ShortPreviewReady { clip, notes })
                    }
                    Ok(None) => ShortPreviewStatus::Canceled,
                    Err(err) => ShortPreviewStatus::Failed(localize_preview_failure(&err)),
                };
                *bg_state.lock().unwrap_or_else(|e| e.into_inner()) = next;
            })
            .ok();
        Self { encoder, state }
    }

    pub fn cancel(&self) {
        self.encoder.cancel();
    }

    pub fn snapshot(&self) -> ShortPreviewStatus {
        self.state.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }
}

impl Drop for ShortPreviewHandle {
    fn drop(&mut self) {
        self.encoder.cancel();
    }
}

pub fn clamp_preview_start(info: &MediaInfo, start: f64) -> f64 {
    let start = if start.is_finite() {
        start.max(0.0)
    } else {
        0.0
    };
    if info.duration_seconds > 0.0 {
        start.min((info.duration_seconds - WINDOW_SECONDS).max(0.0))
    } else {
        start
    }
}

pub fn preview_notices(
    was_clamped: bool,
    is_approximate: bool,
    duration_seconds: f64,
) -> Vec<String> {
    let mut notes = Vec::new();
    if was_clamped {
        notes.push(crate::i18n::tr_fmt(
            "rust.ui.preview.short_clamped",
            &[&format!("{duration_seconds:.1}")],
        ));
    }
    if is_approximate {
        notes.push(crate::i18n::tr("rust.ui.preview.short_approx"));
    }
    notes
}

fn localize_preview_failure(err: &PreviewFailure) -> String {
    match err {
        PreviewFailure::ExitCode(code) => crate::i18n::tr_fmt(err.key(), &[&code.to_string()]),
        PreviewFailure::Engine(msg) => crate::i18n::tr_fmt(err.key(), &[msg]),
        PreviewFailure::Tool(tool_err) => crate::i18n::tr_fmt(err.key(), &[&tool_err.to_string()]),
        PreviewFailure::NoFile | PreviewFailure::Window(_) => crate::i18n::tr(err.key()),
    }
}

#[cfg(test)]
pub fn should_run_measured_search(
    enabled: bool,
    quality_drives_target: bool,
    meter_available: bool,
    plan_overridden: bool,
) -> bool {
    vidshrink_core::engine::quality_search::should_run(
        enabled,
        quality_drives_target,
        meter_available,
        plan_overridden,
    )
}

#[derive(Debug, Clone)]
pub enum QualityMeasureStatus {
    Running(f64),
    Done(Option<OutputQuality>),
    Canceled,
    Failed(String),
}

pub struct QualityMeasureHandle {
    cancel: Cancel,
    state: Arc<Mutex<QualityMeasureStatus>>,
}

impl QualityMeasureHandle {
    pub fn start(reference: PathBuf, encoded: PathBuf) -> Self {
        let cancel = Cancel::default();
        let state = Arc::new(Mutex::new(QualityMeasureStatus::Running(0.0)));
        let bg_cancel = cancel.clone();
        let bg_state = Arc::clone(&state);
        thread::Builder::new()
            .name("vidshrink-quality-measure".to_string())
            .spawn(move || {
                let res = (|| -> Result<Option<OutputQuality>, String> {
                    let tools = Tools::locate(None).map_err(|e| e.to_string())?;
                    let caps = Capabilities::load(&tools, &bg_cancel).map_err(|e| e.to_string())?;
                    let metric = quality::pick(|filter| caps.has_filter(filter));
                    if metric.is_none() {
                        return Ok(None);
                    }
                    let progress_state = Arc::clone(&bg_state);
                    quality::measure_output(
                        &tools,
                        &reference,
                        &encoded,
                        metric,
                        &bg_cancel,
                        move |frac| {
                            *progress_state.lock().unwrap_or_else(|e| e.into_inner()) =
                                QualityMeasureStatus::Running(frac.clamp(0.0, 1.0));
                        },
                    )
                    .map_err(|e| e.to_string())
                })();
                let next = if bg_cancel.is_canceled() {
                    QualityMeasureStatus::Canceled
                } else {
                    match res {
                        Ok(q) => QualityMeasureStatus::Done(q),
                        Err(e) => QualityMeasureStatus::Failed(e),
                    }
                };
                *bg_state.lock().unwrap_or_else(|e| e.into_inner()) = next;
            })
            .ok();
        Self { cancel, state }
    }

    pub fn cancel(&self) {
        self.cancel.cancel();
    }

    pub fn snapshot(&self) -> QualityMeasureStatus {
        self.state.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }
}

impl Drop for QualityMeasureHandle {
    fn drop(&mut self) {
        self.cancel.cancel();
    }
}

pub fn format_output_quality(quality: OutputQuality) -> String {
    let metric = match quality.metric {
        Metric::Vmaf => "VMAF",
        Metric::Ssim => "SSIM",
        Metric::Psnr => "PSNR",
    };
    let score = match quality.metric {
        Metric::Ssim => format!("{:.4}", quality.score),
        Metric::Vmaf | Metric::Psnr => format!("{:.1}", quality.score),
    };
    let band_key = match quality.band() {
        Band::Transparent => "rust.ui.quality.band_transparent",
        Band::Good => "rust.ui.quality.band_good",
        Band::Visible => "rust.ui.quality.band_visible",
        Band::Poor => "rust.ui.quality.band_poor",
    };
    crate::i18n::tr_fmt(
        "rust.ui.quality.score_line",
        &[metric, &score, &crate::i18n::tr(band_key)],
    )
}

const HARDWARE_PROBE_TARGET_MB: f64 = 16.0;

pub fn measure_hardware_verdict(caps: &Capabilities) -> HardwareVerdict {
    let source = MediaInfo {
        file_path: "hardware-probe.mp4".into(),
        file_size_bytes: 200_000_000,
        duration_seconds: 120.0,
        width: 1920,
        height: 1080,
        fps: 30.0,
        video_codec: "h264".into(),
        total_bitrate_bps: 14_000_000,
        ..MediaInfo::default()
    };
    let options = PlanOptions {
        target_mb: HARDWARE_PROBE_TARGET_MB,
        speed_mode: SpeedMode::Fast,
        ..PlanOptions::default()
    };
    let Ok(decided) = calculator::build(&source, &options, None, Some(caps)) else {
        return HardwareVerdict::not_probed();
    };
    let plan = decided.plan;
    let probe = caps.probe(&plan.codec);
    HardwareVerdict::decide(
        &probe,
        plan.video_bitrate_k,
        plan.width,
        plan.height,
        plan.fps,
    )
}

pub fn apply_hardware_verdict(
    verdict: &HardwareVerdict,
    fast_gpu_setting: &mut Option<bool>,
    reprobe_env: Option<&str>,
) -> bool {
    if reprobe_requested(reprobe_env) {
        *fast_gpu_setting = None;
    }
    verdict.apply_to(fast_gpu_setting)
}

pub fn hardware_available(verdict: &HardwareVerdict) -> bool {
    !matches!(
        verdict.reason,
        HardwareReason::NotProbed | HardwareReason::NoHardwareEncoder | HardwareReason::ProbeFailed
    )
}

pub fn hardware_verdict_summary(verdict: &HardwareVerdict, fast_gpu_enabled: bool) -> String {
    match verdict.reason {
        HardwareReason::Usable if fast_gpu_enabled => crate::i18n::tr_fmt(
            "main.fast-gpu.on-usable",
            &[
                &verdict.codec,
                &verdict.elapsed_ms.to_string(),
                &format!("{}k", verdict.requested_bitrate_k),
                &format!("{}k", verdict.usable_bitrate_k),
            ],
        ),
        HardwareReason::Usable => {
            crate::i18n::tr_fmt("main.fast-gpu.off-usable", &[&verdict.codec])
        }
        HardwareReason::NoHardwareEncoder => crate::i18n::tr("main.fast-gpu.tip-missing"),
        HardwareReason::NotProbed
        | HardwareReason::ProbeFailed
        | HardwareReason::ProbeSlow
        | HardwareReason::BitrateFloorTooHigh => crate::i18n::tr("main.fast-gpu.tip"),
    }
}

#[derive(Debug, Clone)]
pub enum PerformanceProbeStatus {
    Running,
    Done(PerformanceResult),
    Canceled,
    Failed(String),
}

pub struct PerformanceProbeHandle {
    cancel: Cancel,
    state: Arc<Mutex<PerformanceProbeStatus>>,
}

impl PerformanceProbeHandle {
    pub fn start(scratch_dir: PathBuf) -> Self {
        let cancel = Cancel::default();
        let state = Arc::new(Mutex::new(PerformanceProbeStatus::Running));
        let bg_cancel = cancel.clone();
        let bg_state = Arc::clone(&state);
        thread::Builder::new()
            .name("vidshrink-perf-probe".to_string())
            .spawn(move || {
                let res = (|| -> Result<PerformanceResult, String> {
                    std::fs::create_dir_all(&scratch_dir).map_err(|e| e.to_string())?;
                    let tools = Tools::locate(None).map_err(|e| e.to_string())?;
                    let caps = Capabilities::load(&tools, &bg_cancel).map_err(|e| e.to_string())?;
                    let cores = thread::available_parallelism()
                        .map(|n| n.get() as i32)
                        .unwrap_or(1);
                    Ok(performance_probe::run(
                        &tools,
                        &caps,
                        &scratch_dir,
                        cores,
                        performance_probe::BUDGET_MS,
                        &bg_cancel,
                    ))
                })();
                let next = if bg_cancel.is_canceled() {
                    PerformanceProbeStatus::Canceled
                } else {
                    match res {
                        Ok(r) => PerformanceProbeStatus::Done(r),
                        Err(e) => PerformanceProbeStatus::Failed(e),
                    }
                };
                *bg_state.lock().unwrap_or_else(|e| e.into_inner()) = next;
            })
            .ok();
        Self { cancel, state }
    }

    pub fn cancel(&self) {
        self.cancel.cancel();
    }

    pub fn snapshot(&self) -> PerformanceProbeStatus {
        self.state.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }
}

impl Drop for PerformanceProbeHandle {
    fn drop(&mut self) {
        self.cancel.cancel();
    }
}

pub fn localize_performance_headline(result: &PerformanceResult) -> String {
    let key = match result.impact {
        RecordingImpact::HardwareOffload => {
            if result
                .findings
                .iter()
                .any(|f| f.code == FindingCode::HardwareNotCpuBound)
            {
                "performance.headline.hardware-offloaded"
            } else {
                "performance.headline.hardware"
            }
        }
        RecordingImpact::SoftwareHeavyLoad => "performance.headline.software-heavy",
        RecordingImpact::SoftwareLightLoad => "performance.headline.software-light",
        RecordingImpact::Unknown => "performance.headline.not-enough",
    };
    crate::i18n::tr(key)
}

pub fn localize_performance_finding(finding: &Finding) -> String {
    match finding.code {
        FindingCode::NotMeasured => crate::i18n::tr("performance.line.not-measured"),
        FindingCode::NoHardwareEncoder => crate::i18n::tr("performance.line.no-hardware"),
        FindingCode::HardwareEncoderFailed => crate::i18n::tr("performance.line.hardware-failed"),
        FindingCode::HardwarePathWorks => crate::i18n::tr("performance.line.hardware-works"),
        FindingCode::HardwareNotCpuBound => crate::i18n::tr_fmt(
            "performance.line.hardware-not-cpu-bound",
            &[&format!("{:.2}", finding.factor)],
        ),
        FindingCode::HardwareCpuCostNotMeasured => {
            crate::i18n::tr("performance.line.hardware-cost-unknown")
        }
        FindingCode::HardwarePipelineHeadroom => crate::i18n::tr_fmt(
            "performance.line.hardware-headroom",
            &[&format!("{:.1}", finding.realtime_factor)],
        ),
        FindingCode::SoftwareRealtimeCost => crate::i18n::tr_fmt(
            "performance.line.software-realtime",
            &[
                &format!("{:.2}", finding.realtime_cores),
                &finding.logical_cores.to_string(),
            ],
        ),
        FindingCode::SoftwareCostsCores => crate::i18n::tr_fmt(
            "performance.line.software-costs-cores",
            &[&format!("{:.2}", finding.realtime_cores)],
        ),
        FindingCode::SoftwareCostIsSmall => crate::i18n::tr_fmt(
            "performance.line.software-small",
            &[&format!("{:.2}", finding.realtime_cores)],
        ),
        FindingCode::CpuAccountingUnreliable => crate::i18n::tr_fmt(
            "performance.line.cpu-unreliable",
            &[&format!("{:.2}", finding.factor)],
        ),
        FindingCode::BudgetExhausted => crate::i18n::tr_fmt(
            "performance.line.budget-exhausted",
            &[&finding.wall_ms.to_string(), &finding.budget_ms.to_string()],
        ),
    }
}

#[derive(Debug, Clone, Default)]
pub struct AiPlanSession {
    pub parsed: Option<AiPlan>,
    pub diffs: Vec<String>,
    pub accepted_plan: Option<EncodePlan>,
    pub fingerprint: Option<String>,
    pub status_message: Option<String>,
}

pub fn ai_plan_fingerprint(input: Option<&Path>, options: &ShrinkUiOptions) -> String {
    let input = input.map(|p| std::path::absolute(p).unwrap_or_else(|_| p.to_path_buf()));
    let planning = ShrinkUiOptions {
        output_dir: None,
        priority: ShrinkUiOptions::default().priority,
        ..options.clone()
    };
    format!("{input:?}|{planning:?}")
}

impl AiPlanSession {
    pub fn build_prompt(info: &MediaInfo, local: &EncodePlan, options: &PlanOptions) -> String {
        ai_plan::prompt(info, options, local)
    }

    pub fn evaluate_paste(
        &mut self,
        raw: &str,
        info: &MediaInfo,
        local: &EncodePlan,
        options: &PlanOptions,
        fingerprint: String,
    ) {
        let parsed = ai_plan::parse(raw, info, options);
        self.accepted_plan = None;
        self.fingerprint = Some(fingerprint);
        if let Some(ref plan) = parsed.plan {
            let diffs = ai_plan::differences(local, plan);
            let mut msg = if diffs.is_empty() {
                crate::i18n::tr("main.ai.same-decision")
            } else {
                format!(
                    "{}{}",
                    crate::i18n::tr("main.ai.changes"),
                    diffs.join("\n• ")
                )
            };
            if !parsed.warnings.is_empty() {
                msg.push_str(&format!(
                    "{}{}",
                    crate::i18n::tr("main.ai.warnings"),
                    parsed.warnings.join("\n• ")
                ));
            }
            self.diffs = diffs;
            self.status_message = Some(msg);
        } else {
            self.diffs.clear();
            self.status_message = Some(format!(
                "{}{}",
                crate::i18n::tr("main.ai.rejected"),
                parsed.errors.join("\n• ")
            ));
        }
        self.parsed = Some(parsed);
    }

    pub fn accept(&mut self) -> bool {
        if let Some(plan) = self.parsed.as_ref().and_then(|p| p.plan.clone()) {
            self.accepted_plan = Some(plan);
            self.status_message = Some(crate::i18n::tr("rust.ui.ai.applied"));
            true
        } else {
            false
        }
    }

    pub fn revert(&mut self) {
        self.parsed = None;
        self.diffs.clear();
        self.accepted_plan = None;
        self.fingerprint = None;
        self.status_message = Some(crate::i18n::tr("main.ai.reverted"));
    }

    pub fn invalidate_if_stale(&mut self, current_fingerprint: &str) -> bool {
        if let Some(ref fp) = self.fingerprint
            && fp != current_fingerprint
        {
            self.parsed = None;
            self.diffs.clear();
            self.accepted_plan = None;
            self.fingerprint = None;
            self.status_message = Some(crate::i18n::tr("main.ai.stale"));
            return true;
        }
        false
    }
}

#[derive(Debug, Clone)]
pub struct RemuxTrackRow {
    pub track: RemuxTrack,
    pub codec: String,
    pub include: bool,
}

#[derive(Debug, Clone)]
pub enum RemuxStatus {
    Running(f64),
    Done(PathBuf),
    Canceled,
    Failed(String),
}

pub struct RemuxHandle {
    cancel: Cancel,
    state: Arc<Mutex<RemuxStatus>>,
}

impl RemuxHandle {
    pub fn start_remux(request: RemuxRequest, duration_seconds: f64) -> Self {
        let cancel = Cancel::default();
        let state = Arc::new(Mutex::new(RemuxStatus::Running(0.0)));
        let bg_cancel = cancel.clone();
        let bg_state = Arc::clone(&state);
        let out_path = PathBuf::from(&request.output);
        thread::Builder::new()
            .name("vidshrink-remux".to_string())
            .spawn(move || {
                let res = (|| -> Result<(), RemuxRunError> {
                    let tools = Tools::locate(None).map_err(|e| {
                        RemuxRunError::Encode(vidshrink_ffmpeg::attempts::EncodeError::from(e))
                    })?;
                    let progress_state = Arc::clone(&bg_state);
                    let mut on_progress = move |p: &vidshrink_ffmpeg::command::EncodeProgress| {
                        *progress_state.lock().unwrap_or_else(|e| e.into_inner()) =
                            RemuxStatus::Running(p.fraction.clamp(0.0, 1.0));
                    };
                    remux::run(
                        &tools,
                        &request,
                        duration_seconds,
                        &bg_cancel,
                        Some(&mut on_progress),
                    )
                })();
                let next = if bg_cancel.is_canceled() {
                    RemuxStatus::Canceled
                } else {
                    match res {
                        Ok(()) => RemuxStatus::Done(out_path),
                        Err(RemuxRunError::SameAsSource) => {
                            RemuxStatus::Failed(crate::i18n::tr("editor.remux.same-file"))
                        }
                        Err(err) => RemuxStatus::Failed(err.to_string()),
                    }
                };
                *bg_state.lock().unwrap_or_else(|e| e.into_inner()) = next;
            })
            .ok();
        Self { cancel, state }
    }

    pub fn start_extract(
        source: String,
        track: RemuxTrack,
        output: PathBuf,
        duration_seconds: f64,
    ) -> Self {
        let cancel = Cancel::default();
        let state = Arc::new(Mutex::new(RemuxStatus::Running(0.0)));
        let bg_cancel = cancel.clone();
        let bg_state = Arc::clone(&state);
        let out_str = output.to_string_lossy().into_owned();
        thread::Builder::new()
            .name("vidshrink-remux-extract".to_string())
            .spawn(move || {
                let res = (|| -> Result<(), RemuxRunError> {
                    let tools = Tools::locate(None).map_err(|e| {
                        RemuxRunError::Encode(vidshrink_ffmpeg::attempts::EncodeError::from(e))
                    })?;
                    let progress_state = Arc::clone(&bg_state);
                    let mut on_progress = move |p: &vidshrink_ffmpeg::command::EncodeProgress| {
                        *progress_state.lock().unwrap_or_else(|e| e.into_inner()) =
                            RemuxStatus::Running(p.fraction.clamp(0.0, 1.0));
                    };
                    remux::extract(
                        &tools,
                        &source,
                        &track,
                        &out_str,
                        duration_seconds,
                        &bg_cancel,
                        Some(&mut on_progress),
                    )
                })();
                let next = if bg_cancel.is_canceled() {
                    RemuxStatus::Canceled
                } else {
                    match res {
                        Ok(()) => RemuxStatus::Done(output),
                        Err(RemuxRunError::SameAsSource) => {
                            RemuxStatus::Failed(crate::i18n::tr("editor.remux.same-file"))
                        }
                        Err(err) => RemuxStatus::Failed(err.to_string()),
                    }
                };
                *bg_state.lock().unwrap_or_else(|e| e.into_inner()) = next;
            })
            .ok();
        Self { cancel, state }
    }

    pub fn cancel(&self) {
        self.cancel.cancel();
    }

    pub fn snapshot(&self) -> RemuxStatus {
        self.state.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }
}

impl Drop for RemuxHandle {
    fn drop(&mut self) {
        self.cancel.cancel();
    }
}

pub fn remux_rows_from_info(
    info: &MediaInfo,
    external_source: Option<String>,
) -> Vec<RemuxTrackRow> {
    let base_tracks = tracks_of(info);
    base_tracks
        .into_iter()
        .map(|mut track| {
            let codec = info
                .streams
                .iter()
                .find(|s| s.index == track.index)
                .map(|s| s.codec.clone())
                .unwrap_or_default();
            if external_source.is_some() {
                track.source = external_source.clone();
            }
            RemuxTrackRow {
                track,
                codec,
                include: true,
            }
        })
        .collect()
}

pub fn build_remux_request(
    source: &str,
    output: &str,
    rows: &[RemuxTrackRow],
    cover: Option<&str>,
) -> Result<RemuxRequest, String> {
    let tracks: Vec<RemuxTrack> = rows
        .iter()
        .filter(|r| r.include)
        .map(|r| r.track.clone())
        .collect();
    if tracks.is_empty() {
        return Err(crate::i18n::tr("editor.remux.invalid"));
    }
    if cover.is_some() && !carries_cover(output) {
        return Err(crate::i18n::tr("editor.remux.cover.unsupported"));
    }
    Ok(RemuxRequest {
        source: source.to_string(),
        output: output.to_string(),
        tracks,
        file_title: None,
        cover: cover.map(str::to_string),
    })
}

pub fn default_extract_path(source: &Path, row: &RemuxTrackRow) -> PathBuf {
    let stem = source
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("track");
    let ext = extract_extension(&row.codec);
    let mut candidate = source.with_file_name(format!("{stem}_iz{}{ext}", row.track.index));
    let mut n = 2;
    while candidate == source || candidate.exists() {
        candidate = source.with_file_name(format!("{stem}_iz{}_{n}{ext}", row.track.index));
        n += 1;
    }
    candidate
}

pub fn default_remux_output_path(source: &Path) -> PathBuf {
    let stem = source
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("video");
    let ext = source.extension().and_then(|e| e.to_str()).unwrap_or("mkv");
    let mut candidate = source.with_file_name(format!("{stem}_kap.{ext}"));
    let mut n = 2;
    while candidate == source || candidate.exists() {
        candidate = source.with_file_name(format!("{stem}_kap_{n}.{ext}"));
        n += 1;
    }
    candidate
}

pub fn remux_kind_label(kind: StreamKind) -> String {
    let key = match kind {
        StreamKind::Video => "editor.remux.kind.video",
        StreamKind::Audio => "editor.remux.kind.audio",
        StreamKind::Subtitle => "editor.remux.kind.subtitle",
        StreamKind::Attachment | StreamKind::Data => "editor.remux.kind.attachment",
    };
    crate::i18n::tr(key)
}

pub fn current_moment() -> vidshrink_core::update::Moment {
    const UNIX_EPOCH_TICKS: i64 = 621_355_968_000_000_000;
    const TICKS_PER_SECOND: i64 = 10_000_000;
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    vidshrink_core::update::Moment::new(UNIX_EPOCH_TICKS + secs * TICKS_PER_SECOND, 0)
}

pub fn read_diagnostic_log(settings_file: &Path) -> String {
    let folder = vidshrink_ffmpeg::diagnostic_log::folder(settings_file);
    vidshrink_ffmpeg::diagnostic_log::read(&folder)
}

pub fn current_system_summary(version: &str, settings_file: &Path) -> String {
    vidshrink_update::support::current_system_info(version, settings_file)
}

pub fn build_support_urls(version: &str, settings_file: &Path) -> (String, String) {
    let notes = vidshrink_core::support::release_notes(version);
    let home =
        std::env::var(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).unwrap_or_default();
    let log_path = vidshrink_ffmpeg::diagnostic_log::folder(settings_file)
        .join(vidshrink_core::diagnostics::LOG_FILE);
    let hidden =
        vidshrink_core::support::hide_home(&log_path.to_string_lossy(), &home, cfg!(windows));
    let os = format!("{} ({})", std::env::consts::OS, std::env::consts::ARCH);
    let issue = vidshrink_core::support::issue_url(version, &os, &hidden);
    (notes, issue)
}

pub fn save_support_package(
    dest_dir: &Path,
    settings_file: &Path,
    version: &str,
) -> Result<PathBuf, String> {
    std::fs::create_dir_all(dest_dir).map_err(|e| e.to_string())?;
    let name = vidshrink_core::support::package_name(vidshrink_core::update::Moment::new(
        crate::recorder::local_wall_clock_ticks(),
        0,
    ));
    let output = dest_dir.join(name);
    let log_folder = vidshrink_ffmpeg::diagnostic_log::folder(settings_file);
    let summary = current_system_summary(version, settings_file);
    vidshrink_update::support::write_package(&output, &log_folder, &summary)
        .map_err(|e| e.to_string())?;
    Ok(output)
}

pub fn open_url_in_browser(url: &str) -> bool {
    if !(url.starts_with("https://") || url.starts_with("http://")) {
        return false;
    }
    #[cfg(target_os = "windows")]
    {
        #[link(name = "shell32")]
        unsafe extern "system" {
            fn ShellExecuteW(
                owner: *mut std::ffi::c_void,
                verb: *const u16,
                file: *const u16,
                arguments: *const u16,
                folder: *const u16,
                show: i32,
            ) -> isize;
        }
        const SW_SHOWNORMAL: i32 = 1;
        let wide = |text: &str| text.encode_utf16().chain([0]).collect::<Vec<u16>>();
        let (verb, file) = (wide("open"), wide(url));
        // SAFETY: iki metin de sıfırla biter ve çağrı boyunca yaşar; kalan işaretçiler boş olabilir.
        let code = unsafe {
            ShellExecuteW(
                std::ptr::null_mut(),
                verb.as_ptr(),
                file.as_ptr(),
                std::ptr::null(),
                std::ptr::null(),
                SW_SHOWNORMAL,
            )
        };
        code > 32
    }
    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("open").arg(url).spawn().is_ok()
    }
    #[cfg(all(not(target_os = "windows"), not(target_os = "macos")))]
    {
        std::process::Command::new("xdg-open")
            .arg(url)
            .spawn()
            .is_ok()
    }
}

#[derive(Debug, Clone)]
pub enum QualitySearchStatus {
    Running { round: usize, target_mb: f64 },
    Done { target_mb: f64, measured: f64 },
    Skipped,
    Canceled,
    Failed(String),
}

fn search_outcome(target_mb: f64, measured: Option<f64>) -> QualitySearchStatus {
    match measured {
        Some(measured) => QualitySearchStatus::Done {
            target_mb,
            measured,
        },
        None => QualitySearchStatus::Skipped,
    }
}

pub struct QualitySearchHandle {
    cancel: Cancel,
    state: Arc<Mutex<QualitySearchStatus>>,
}

impl QualitySearchHandle {
    pub fn start(
        cache: Arc<ProbeCache>,
        measured: Arc<MeasuredPlanEntry>,
        options: PlanOptions,
        requested_quality: f64,
        plan_overridden: bool,
        scratch: PathBuf,
    ) -> Self {
        let start_mb = options.target_mb;
        let cancel = Cancel::default();
        let state = Arc::new(Mutex::new(QualitySearchStatus::Running {
            round: 1,
            target_mb: start_mb,
        }));
        let bg_cancel = cancel.clone();
        let bg_state = Arc::clone(&state);
        let spawned = thread::Builder::new()
            .name("vidshrink-quality-search".to_string())
            .spawn(move || {
                let _ = std::fs::create_dir_all(&scratch);
                let has_filter = |name: &str| cache.capabilities.has_filter(name);
                let meter = vidshrink_ffmpeg::quality::Meter {
                    tools: &cache.tools,
                    scratch: &scratch,
                    has_filter: &has_filter,
                    cancel: &bg_cancel,
                };
                if !vidshrink_core::engine::quality_search::should_run(
                    true,
                    true,
                    meter.is_available(),
                    plan_overridden,
                ) {
                    *bg_state.lock().unwrap_or_else(|e| e.into_inner()) =
                        QualitySearchStatus::Skipped;
                    return;
                }
                let sampler = vidshrink_ffmpeg::quality_search::Sampler {
                    info: &cache.info,
                    options: &options,
                    profile: Some(&measured.decided.profile),
                    availability: Some(&cache.capabilities),
                    meter: &meter,
                    threads: Some(2),
                };
                let progress_state = Arc::clone(&bg_state);
                let res = sampler.run(
                    requested_quality,
                    start_mb,
                    measured.scenes.as_deref(),
                    move |r| {
                        *progress_state.lock().unwrap_or_else(|e| e.into_inner()) =
                            QualitySearchStatus::Running {
                                round: r.round,
                                target_mb: r.target_mb,
                            };
                    },
                );
                let next = match res {
                    Ok(found) => search_outcome(found.target_mb, found.measured_quality),
                    Err(vidshrink_core::engine::quality_search::SearchError::Canceled) => {
                        QualitySearchStatus::Canceled
                    }
                    Err(vidshrink_core::engine::quality_search::SearchError::InvalidOptions) => {
                        QualitySearchStatus::Skipped
                    }
                    Err(vidshrink_core::engine::quality_search::SearchError::Sample(err)) => {
                        QualitySearchStatus::Failed(err.to_string())
                    }
                };
                let _ = std::fs::remove_dir(&scratch);
                *bg_state.lock().unwrap_or_else(|e| e.into_inner()) = next;
            });
        if let Err(err) = spawned {
            *state.lock().unwrap_or_else(|e| e.into_inner()) =
                QualitySearchStatus::Failed(err.to_string());
        }
        Self { cancel, state }
    }

    pub fn cancel(&self) {
        self.cancel.cancel();
    }

    pub fn snapshot(&self) -> QualitySearchStatus {
        self.state.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }
}

impl Drop for QualitySearchHandle {
    fn drop(&mut self) {
        self.cancel.cancel();
    }
}

#[derive(Debug, Clone)]
pub enum ColorMatchResult {
    Reference {
        clip_index: usize,
        stats: vidshrink_core::edit::color_match::ColorStats,
    },
    Matched {
        clip_index: usize,
        clip: Box<vidshrink_core::edit::EditClip>,
        reference: vidshrink_core::edit::color_match::ColorStats,
        stats: vidshrink_core::edit::color_match::ColorStats,
    },
}

#[derive(Debug, Clone)]
pub enum ColorMatchStatus {
    Running,
    Done(Box<ColorMatchResult>),
    Failed,
    Canceled,
}

pub struct ColorMatchHandle {
    cancel: Cancel,
    state: Arc<Mutex<ColorMatchStatus>>,
}

impl ColorMatchHandle {
    pub fn start_reference(
        sources: Vec<String>,
        clip: vidshrink_core::edit::EditClip,
        clip_index: usize,
    ) -> Self {
        let cancel = Cancel::default();
        let state = Arc::new(Mutex::new(ColorMatchStatus::Running));
        let bg_cancel = cancel.clone();
        let bg_state = Arc::clone(&state);
        let spawned = thread::Builder::new()
            .name("vidshrink-color-ref".to_string())
            .spawn(move || {
                let chain = vidshrink_core::edit::filters::color_parts(&clip.effects, &|_, _| None)
                    .join(",");
                let next = match Tools::locate(None)
                    .ok()
                    .and_then(|t| {
                        vidshrink_ffmpeg::color_probe::run_clip(
                            &t, &sources, &clip, &chain, &bg_cancel,
                        )
                        .ok()
                    })
                    .flatten()
                {
                    _ if bg_cancel.is_canceled() => ColorMatchStatus::Canceled,
                    Some(stats) => ColorMatchStatus::Done(Box::new(ColorMatchResult::Reference {
                        clip_index,
                        stats,
                    })),
                    None => ColorMatchStatus::Failed,
                };
                *bg_state.lock().unwrap_or_else(|e| e.into_inner()) = next;
            });
        if spawned.is_err() {
            *state.lock().unwrap_or_else(|e| e.into_inner()) = ColorMatchStatus::Failed;
        }
        Self { cancel, state }
    }

    pub fn start_match(
        sources: Vec<String>,
        clip: vidshrink_core::edit::EditClip,
        clip_index: usize,
        reference: vidshrink_core::edit::color_match::ColorStats,
    ) -> Self {
        let cancel = Cancel::default();
        let state = Arc::new(Mutex::new(ColorMatchStatus::Running));
        let bg_cancel = cancel.clone();
        let bg_state = Arc::clone(&state);
        let spawned = thread::Builder::new()
            .name("vidshrink-color-match".to_string())
            .spawn(move || {
                let next = match Tools::locate(None)
                    .ok()
                    .and_then(|t| {
                        vidshrink_ffmpeg::color_probe::run_clip(&t, &sources, &clip, "", &bg_cancel)
                            .ok()
                    })
                    .flatten()
                {
                    _ if bg_cancel.is_canceled() => ColorMatchStatus::Canceled,
                    Some(stats) => ColorMatchStatus::Done(Box::new(ColorMatchResult::Matched {
                        clip_index,
                        clip: Box::new(clip),
                        reference,
                        stats,
                    })),
                    None => ColorMatchStatus::Failed,
                };
                *bg_state.lock().unwrap_or_else(|e| e.into_inner()) = next;
            });
        if spawned.is_err() {
            *state.lock().unwrap_or_else(|e| e.into_inner()) = ColorMatchStatus::Failed;
        }
        Self { cancel, state }
    }

    pub fn cancel(&self) {
        self.cancel.cancel();
    }

    pub fn snapshot(&self) -> ColorMatchStatus {
        self.state.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }
}

impl Drop for ColorMatchHandle {
    fn drop(&mut self) {
        self.cancel.cancel();
    }
}

pub fn find_measured_clip(
    clips: &[vidshrink_core::edit::EditClip],
    clip_index: usize,
    clip: &vidshrink_core::edit::EditClip,
) -> Option<usize> {
    if clips.get(clip_index) == Some(clip) {
        return Some(clip_index);
    }
    clips.iter().position(|c| c == clip)
}

fn share_target_candidates(settings_file: &Path, exe_dir: Option<&Path>) -> Vec<PathBuf> {
    let name = vidshrink_core::share_targets::FILE_NAME;
    let mut found = vec![settings_file.with_file_name(name)];
    if let Some(dir) = exe_dir {
        found.extend(dir.ancestors().take(8).map(|d| d.join(name)));
    }
    found
}

pub fn load_share_targets(settings_file: &Path) -> vidshrink_core::share_targets::ShareTargetTable {
    let exe_dir = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(Path::to_path_buf));
    let text = share_target_candidates(settings_file, exe_dir.as_deref())
        .into_iter()
        .find(|p| p.is_file())
        .and_then(|p| std::fs::read_to_string(p).ok());
    vidshrink_core::share_targets::ShareTargetTable::parse_or_fallback(text.as_deref())
}

pub fn format_share_target_summary(target: &vidshrink_core::share_targets::ShareTarget) -> String {
    let ceiling = if target.max_bytes <= 0 {
        crate::i18n::tr("share.size.unlimited")
    } else if target.max_bytes >= 1_073_741_824 {
        format!("{:.0} GiB", target.max_bytes as f64 / 1_073_741_824.0)
    } else {
        format!("{:.0} MiB", target.max_bytes as f64 / 1_048_576.0)
    };
    let retention = if let Some(hours) = target.fixed_retention_hours {
        if hours == 1 {
            crate::i18n::tr("settings.share.hour-one-fixed")
        } else {
            crate::i18n::tr_fmt("settings.share.hours-fixed", &[&hours.to_string()])
        }
    } else if let Some(days) = target
        .default_retention_days
        .or_else(|| target.retention_days.first().copied())
    {
        if days == 1 {
            crate::i18n::tr("settings.share.day-one")
        } else {
            crate::i18n::tr_fmt("settings.share.days", &[&days.to_string()])
        }
    } else {
        crate::i18n::tr("settings.share.not-stated")
    };
    crate::i18n::tr_fmt(
        "rust.ui.share.selected",
        &[&target.display_name, &ceiling, &retention],
    )
}

pub fn share_no_delete_note(target: &vidshrink_core::share_targets::ShareTarget) -> Option<String> {
    if target.can_delete {
        return None;
    }
    Some(match target.fixed_retention_hours {
        Some(hours) => crate::i18n::tr_fmt(
            "settings.share.no-delete-window",
            &[&target.display_name, &hours.to_string()],
        ),
        None => crate::i18n::tr_fmt("settings.share.no-delete", &[&target.display_name]),
    })
}

pub fn userdata_folder_for(
    settings_file: &Path,
) -> Result<vidshrink_userdata::archive::DataFolder, vidshrink_userdata::Error> {
    let dir = settings_file.parent().unwrap_or_else(|| Path::new("."));
    let name = settings_file
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or(crate::storage::SETTINGS_FILE);
    vidshrink_userdata::archive::DataFolder::new(dir).with_settings_name(name)
}

pub fn recover_userdata_on_startup(settings_file: &Path) -> Option<String> {
    let folder = match userdata_folder_for(settings_file) {
        Ok(f) => f,
        Err(err) => {
            return Some(crate::i18n::tr_fmt(
                "rust.ui.userdata.recover_settings_err",
                &[&err.to_string()],
            ));
        }
    };
    if let Err(err) = folder.recover_import() {
        return Some(crate::i18n::tr_fmt(
            "rust.ui.userdata.recover_import_err",
            &[&err.to_string()],
        ));
    }
    match folder.recover_settings() {
        Ok(vidshrink_userdata::archive::SettingsRecovery::None) => None,
        Ok(vidshrink_userdata::archive::SettingsRecovery::Restored) => {
            Some(crate::i18n::tr("rust.ui.userdata.settings_restored"))
        }
        Ok(vidshrink_userdata::archive::SettingsRecovery::Defaulted) => {
            Some(crate::i18n::tr("rust.ui.userdata.settings_defaulted"))
        }
        Err(err) => Some(crate::i18n::tr_fmt(
            "rust.ui.userdata.recover_settings_err",
            &[&err.to_string()],
        )),
    }
}

pub fn current_name_date() -> vidshrink_core::naming::NameDate {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let days = (secs / 86_400) as i64;
    let rem = secs % 86_400;
    let hour = (rem / 3600) as u8;
    let minute = ((rem % 3600) / 60) as u8;
    let second = (rem % 60) as u8;
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let y = (yoe as i64) + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = (doy - (153 * mp + 2) / 5 + 1) as u8;
    let month = (if mp < 10 { mp + 3 } else { mp - 9 }) as u8;
    let year = (y + if month <= 2 { 1 } else { 0 }) as i32;
    vidshrink_core::naming::NameDate {
        year,
        month,
        day,
        hour,
        minute,
        second,
    }
}

pub fn preview_output_name_pattern(pattern: &str) -> Result<String, String> {
    vidshrink_core::naming::SHRINK
        .check(pattern)
        .map_err(|err| crate::i18n::tr(err.locale_key()))?;
    let info = vidshrink_core::naming::NameInfo {
        stem: "klip",
        target_mb: Some(25.0),
        crf: Some(23.0),
        video_bitrate_k: Some(2400),
        height: Some(1080),
        codec: Some("libx264"),
        date: current_name_date(),
        fps: Some(30.0),
        source_folder: Some("Videolar"),
        counter: Some(1),
        ..Default::default()
    };
    let stem = vidshrink_core::naming::SHRINK.apply(pattern, &info);
    Ok(format!("{stem}.mp4"))
}

pub fn export_userdata_backup(settings_file: &Path, dest: &Path) -> Result<usize, String> {
    let folder = userdata_folder_for(settings_file).map_err(|e| e.to_string())?;
    folder
        .export(dest)
        .map(|names| names.len())
        .map_err(|e| e.to_string())
}

pub fn import_userdata_backup(settings_file: &Path, src: &Path) -> Result<usize, String> {
    let folder = userdata_folder_for(settings_file).map_err(|e| e.to_string())?;
    folder
        .import(src)
        .map(|names| names.len())
        .map_err(|e| e.to_string())
}

pub fn reset_userdata_folder(settings_file: &Path) -> Result<usize, String> {
    let folder = userdata_folder_for(settings_file).map_err(|e| e.to_string())?;
    folder
        .reset()
        .map(|paths| paths.len())
        .map_err(|e| e.to_string())
}

pub fn list_recent_recordings(folder: &Path) -> Vec<vidshrink_userdata::history::Recording> {
    vidshrink_userdata::history::list(folder, vidshrink_userdata::history::LIMIT)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;
    use vidshrink_core::engine::hardware_verdict::EncoderProbeResult;
    use vidshrink_core::engine::plan::{EncodeMode, EncoderAvailability, EncoderProbeState};
    use vidshrink_core::media::SourceStream;
    use vidshrink_ffmpeg::performance_probe::{ProbeBackend, Run};
    use vidshrink_ffmpeg::tools::ToolError;

    fn sample_media() -> MediaInfo {
        MediaInfo {
            file_path: "sample.mp4".into(),
            file_size_bytes: 50_000_000,
            duration_seconds: 60.0,
            width: 1920,
            height: 1080,
            fps: 30.0,
            video_codec: "h264".into(),
            total_bitrate_bps: 6_000_000,
            streams: vec![
                SourceStream {
                    is_default: true,
                    ..SourceStream::new(0, StreamKind::Video, "h264")
                },
                SourceStream {
                    language: Some("tur".into()),
                    title: Some("Main".into()),
                    is_default: true,
                    ..SourceStream::new(1, StreamKind::Audio, "aac")
                },
            ],
            ..MediaInfo::default()
        }
    }

    fn sample_plan() -> EncodePlan {
        EncodePlan {
            codec: "libx264".into(),
            mode: EncodeMode::TwoPass,
            video_bitrate_k: 2000,
            audio_codec: Some("aac".into()),
            audio_bitrate_k: 128,
            width: 1920,
            height: 1080,
            fps: 30.0,
            preset: "medium".into(),
            pixel_format: "yuv420p".into(),
            ..EncodePlan::default()
        }
    }

    #[test]
    fn short_preview_notices_report_clamped_and_approximate() {
        let short_info = MediaInfo {
            duration_seconds: 2.5,
            ..sample_media()
        };
        assert_eq!(clamp_preview_start(&short_info, 10.0), 0.0);
        let seg = segment(
            &short_info,
            &sample_plan(),
            PreviewRequest {
                start_seconds: 0.0,
                duration_seconds: Some(WINDOW_SECONDS),
                complexity: None,
            },
            "out.mp4",
            BuildContext {
                availability: None,
                scene_seconds: None,
                null_sink: NULL_SINK,
            },
        )
        .expect("segment");
        assert!(seg.was_clamped());
        assert!(seg.is_approximate());
        let notes = preview_notices(
            seg.was_clamped(),
            seg.is_approximate(),
            seg.duration_seconds,
        );
        assert_eq!(notes.len(), 2);
    }

    #[test]
    fn ai_fingerprint_follows_every_planning_option_but_not_the_destination() {
        let base = ShrinkUiOptions::default();
        let input = Some(Path::new("a.mp4"));
        let print = ai_plan_fingerprint(input, &base);
        assert_ne!(print, ai_plan_fingerprint(Some(Path::new("b.mp4")), &base));
        for changed in [
            ShrinkUiOptions {
                trim_start_sec: Some(3.0),
                ..base.clone()
            },
            ShrinkUiOptions {
                grayscale: true,
                ..base.clone()
            },
            ShrinkUiOptions {
                audio_denoise: true,
                ..base.clone()
            },
        ] {
            assert_ne!(print, ai_plan_fingerprint(input, &changed));
        }
        let elsewhere = ShrinkUiOptions {
            output_dir: Some("out".into()),
            ..base
        };
        assert_eq!(print, ai_plan_fingerprint(input, &elsewhere));
    }

    #[test]
    fn quality_format_and_hardware_verdict_flow() {
        assert!(should_run_measured_search(true, true, true, false));
        assert!(!should_run_measured_search(true, true, true, true));

        let q = OutputQuality {
            metric: Metric::Vmaf,
            score: 96.4,
            subsample: 2,
        };
        let formatted = format_output_quality(q);
        assert!(formatted.contains("VMAF"));
        assert!(formatted.contains("96.4"));

        let mut fast_gpu: Option<bool> = None;
        let probe = EncoderProbeResult {
            codec: "h264_nvenc".into(),
            succeeded: true,
            elapsed_ms: 250,
            measured: true,
        };
        let verdict = HardwareVerdict::decide(&probe, 8000, 1920, 1080, 30.0);
        assert!(apply_hardware_verdict(&verdict, &mut fast_gpu, None));
        assert!(hardware_available(&verdict));
        assert!(!hardware_available(&HardwareVerdict::not_probed()));
        assert!(verdict.enable_fast_mode);
        assert_eq!(fast_gpu, Some(true));

        assert!(!apply_hardware_verdict(&verdict, &mut fast_gpu, None));
        assert!(apply_hardware_verdict(&verdict, &mut fast_gpu, Some("1")));
        assert!(!hardware_verdict_summary(&verdict, true).is_empty());
    }

    #[test]
    fn fake_performance_probe_localizes_findings_without_running_ffmpeg() {
        struct FakeAvailability;
        impl EncoderAvailability for FakeAvailability {
            fn has_encoder(&self, name: &str) -> bool {
                name == "h264_nvenc" || name == "libx264"
            }
            fn works_as_encoder(&self, name: &str) -> bool {
                self.has_encoder(name)
            }
            fn encoder_state(&self, _: &str) -> EncoderProbeState {
                EncoderProbeState::Working
            }
        }
        struct FakeBackend {
            elapsed: i64,
        }
        impl ProbeBackend for FakeBackend {
            fn elapsed_ms(&self) -> i64 {
                self.elapsed
            }
            fn calibrate(&mut self, _: Duration) -> f64 {
                2.2
            }
            fn execute(&mut self, args: &[String], _: Duration) -> Result<Run, ToolError> {
                self.elapsed += 150;
                let is_hw = args.iter().any(|a| a == "h264_nvenc");
                let is_sw = args.iter().any(|a| a == "libx264");
                Ok(Run {
                    succeeded: true,
                    cpu_ms: if is_hw {
                        80.0
                    } else if is_sw {
                        2800.0
                    } else {
                        50.0
                    },
                    wall_ms: if is_hw {
                        400
                    } else if is_sw {
                        2900
                    } else {
                        100
                    },
                })
            }
            fn sample_exists(&self, _: &Path) -> bool {
                true
            }
        }
        let mut backend = FakeBackend { elapsed: 0 };
        let res = performance_probe::run_with(
            &mut backend,
            &FakeAvailability,
            Path::new("fake_sample.mp4"),
            8,
            performance_probe::BUDGET_MS,
        );
        assert!(!localize_performance_headline(&res).is_empty());
        assert!(
            res.findings
                .iter()
                .any(|f| f.code == FindingCode::CpuAccountingUnreliable)
        );
        for f in &res.findings {
            assert!(!localize_performance_finding(f).is_empty());
        }
    }

    #[test]
    fn ai_plan_session_parses_diffs_accepts_reverts_and_invalidates_stale() {
        let info = sample_media();
        let local = sample_plan();
        let opts = PlanOptions {
            target_mb: 16.0,
            ..PlanOptions::default()
        };
        let prompt = AiPlanSession::build_prompt(&info, &local, &opts);
        assert!(prompt.contains("16 MB"));

        let mut session = AiPlanSession::default();
        let valid_json = r#"{
            "codec": "libx265",
            "mode": "2pass",
            "videoBitrateK": 1800,
            "crf": null,
            "audioCodec": "aac",
            "audioBitrateK": 96,
            "width": 1920,
            "height": 1080,
            "fps": 30,
            "preset": "slow",
            "extraArgs": [],
            "reason": "Better efficiency."
        }"#;
        session.evaluate_paste(valid_json, &info, &local, &opts, "fp-1".into());
        assert!(session.parsed.as_ref().unwrap().plan.is_some());
        assert!(!session.diffs.is_empty());
        assert!(session.accept());
        assert_eq!(session.accepted_plan.as_ref().unwrap().codec, "libx265");

        assert!(!session.invalidate_if_stale("fp-1"));
        assert!(session.invalidate_if_stale("fp-2"));
        assert!(session.accepted_plan.is_none());

        session.evaluate_paste("not json", &info, &local, &opts, "fp-2".into());
        assert!(!session.accept());
        session.revert();
        assert!(session.parsed.is_none());
    }

    #[test]
    fn remux_rows_request_and_extract_paths_work() {
        let info = sample_media();
        let mut rows = remux_rows_from_info(&info, None);
        assert_eq!(rows.len(), 2);
        rows[0].track.rotation = Some(90);
        let req = build_remux_request("in.mp4", "out.mp4", &rows, Some("cover.png")).expect("req");
        assert_eq!(req.tracks.len(), 2);
        assert_eq!(req.cover.as_deref(), Some("cover.png"));

        let bad_cover = build_remux_request("in.mp4", "out.webm", &rows, Some("cover.png"));
        assert!(bad_cover.is_err());

        let ext_path = default_extract_path(Path::new("clip.mp4"), &rows[1]);
        assert!(ext_path.to_string_lossy().ends_with(".m4a"));
    }

    #[test]
    fn support_urls_and_package_roundtrip_use_core_and_update() {
        let dir = std::env::temp_dir().join(format!(
            "vidshrink-support-test-{}-{}",
            std::process::id(),
            crate::storage::now_unix_ms()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("mkdir");
        let settings_file = dir.join("settings-v2.json");
        let log_dir = vidshrink_ffmpeg::diagnostic_log::folder(&settings_file);
        std::fs::create_dir_all(&log_dir).expect("log dir");
        std::fs::write(log_dir.join("vidshrink.log"), "line1\nline2\n").expect("write log");

        let read_text = read_diagnostic_log(&settings_file);
        assert!(read_text.contains("line1"));

        let (notes_url, bug_url) = build_support_urls("0.0.4", &settings_file);
        assert!(notes_url.ends_with("/releases/tag/v0.0.4"));
        assert!(bug_url.contains("template=bug_report.yml"));
        assert!(bug_url.contains("version=0.0.4"));

        let zip_path = save_support_package(&dir, &settings_file, "0.0.4").expect("save zip");
        assert!(zip_path.is_file());
        assert!(
            zip_path
                .file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.starts_with("vidshrink-tani-") && n.ends_with(".zip"))
        );

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn search_without_a_measurement_keeps_the_original_target() {
        assert!(matches!(
            search_outcome(12.0, None),
            QualitySearchStatus::Skipped
        ));
        assert!(matches!(
            search_outcome(12.0, Some(91.0)),
            QualitySearchStatus::Done { measured, .. } if measured == 91.0
        ));
    }

    #[test]
    fn measured_clip_is_found_after_the_timeline_changes() {
        use vidshrink_core::edit::{ClipSpeed, EditClip};
        let clip = |from, to| EditClip::new(from, to, ClipSpeed::default(), false).expect("clip");
        let clips = [clip(0, 40_000_000), clip(40_000_000, 100_000_000)];
        assert_eq!(find_measured_clip(&clips, 1, &clips[1]), Some(1));
        assert_eq!(find_measured_clip(&clips[1..], 1, &clips[1]), Some(0));
        assert_eq!(find_measured_clip(&clips[..1], 1, &clips[1]), None);
    }

    #[test]
    fn share_table_prefers_the_users_copy_then_the_exe_folder() {
        let name = vidshrink_core::share_targets::FILE_NAME;
        let settings = Path::new("ayar").join("settings-v2.json");
        let exe = Path::new("kok").join("a").join("b");
        let found = share_target_candidates(&settings, Some(&exe));
        assert_eq!(found[0], Path::new("ayar").join(name));
        assert_eq!(found[1], exe.join(name));
        assert!(found.contains(&Path::new("kok").join(name)));
    }

    #[test]
    fn only_targets_without_deletion_carry_a_note() {
        let table = vidshrink_core::share_targets::ShareTargetTable::fallback();
        let storage = table.find("storage.to").expect("storage.to");
        let uguu = table.find("uguu.se").expect("uguu.se");
        assert!(share_no_delete_note(storage).is_none());
        assert!(share_no_delete_note(uguu).is_some_and(|t| t.contains("uguu.se")));
    }

    #[test]
    fn share_targets_and_color_match_helpers_work_offline() {
        let dir = std::env::temp_dir().join(format!(
            "vidshrink-share-test-{}-{}",
            std::process::id(),
            crate::storage::now_unix_ms()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("mkdir");
        let table = load_share_targets(&dir.join("settings-v2.json"));
        assert!(!table.targets.is_empty());
        let def = table.default_target().expect("default target");
        assert!(def.accepts(10 * 1_048_576));
        assert!(!format_share_target_summary(def).is_empty());
        assert!(table.smallest_accepting(10 * 1_048_576, None).is_some());

        let ref_stats = vidshrink_core::edit::color_match::ColorStats {
            mean: [120.0, 110.0, 100.0],
            std: [30.0, 28.0, 25.0],
            frames: 8,
        };
        let src_stats = vidshrink_core::edit::color_match::ColorStats {
            mean: [100.0, 100.0, 100.0],
            std: [20.0, 20.0, 20.0],
            frames: 8,
        };
        let matched = vidshrink_core::edit::color_match::matched(
            &vidshrink_core::edit::ClipEffects::default(),
            &ref_stats,
            &src_stats,
        );
        assert!(matched.has_match());
        assert!(!vidshrink_core::edit::filters::color_parts(&matched, &|_, _| None).is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn userdata_recovery_backup_restore_and_reset_roundtrip() {
        let dir = std::env::temp_dir().join(format!(
            "vidshrink-userdata-test-{}-{}",
            std::process::id(),
            crate::storage::now_unix_ms()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("mkdir");
        let settings_file = dir.join(crate::storage::SETTINGS_FILE);

        let initial = crate::storage::AppSettings {
            volume: 66.0,
            ..Default::default()
        };
        initial.save_to_file(&settings_file).expect("save initial");

        assert!(recover_userdata_on_startup(&settings_file).is_none());

        let backup_zip = dir.join("backup.zip");
        let exported = export_userdata_backup(&settings_file, &backup_zip).expect("export");
        assert!(exported >= 1);
        assert!(backup_zip.is_file());

        std::fs::write(&settings_file, "{ bozuk json").expect("corrupt");
        let recovered = recover_userdata_on_startup(&settings_file);
        assert!(recovered.is_some());
        let reloaded = crate::storage::AppSettings::load_from_file(&settings_file);
        assert_eq!(reloaded.volume, 66.0);

        let mut changed = reloaded;
        changed.volume = 12.0;
        changed.save_to_file(&settings_file).expect("save changed");
        let imported = import_userdata_backup(&settings_file, &backup_zip).expect("import");
        assert!(imported >= 1);
        let restored = crate::storage::AppSettings::load_from_file(&settings_file);
        assert_eq!(restored.volume, 66.0);

        let removed = reset_userdata_folder(&settings_file).expect("reset");
        assert!(removed >= 1);
        assert!(!settings_file.exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn output_name_pattern_preview_validates_and_rejects_invalid() {
        let ok = preview_output_name_pattern("{ad}_{hedef}_{kodek}").expect("valid");
        assert!(ok.contains("klip") && ok.ends_with(".mp4"), "{ok}");
        assert!(preview_output_name_pattern("").is_err());
        assert!(preview_output_name_pattern("a/b").is_err());
        assert!(preview_output_name_pattern("{bilinmeyen}").is_err());
    }

    #[test]
    fn recent_recordings_lists_only_prefixed_video_files() {
        let dir = std::env::temp_dir().join(format!(
            "vidshrink-rec-hist-{}-{}",
            std::process::id(),
            crate::storage::now_unix_ms()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("mkdir");
        let rec = dir.join("kayit_2027-01-01.mp4");
        let other = dir.join("other.mp4");
        std::fs::write(&rec, b"1234").expect("write rec");
        std::fs::write(&other, b"1234").expect("write other");

        let list = list_recent_recordings(&dir);
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].path.file_name(), rec.file_name());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
