use std::path::{Path, PathBuf, absolute};
use std::sync::{Arc, Condvar, Mutex};
use std::thread;
use std::time::Duration;

use vidshrink_core::MediaInfo;
use vidshrink_core::engine::calculator::{self, PlanResult};
use vidshrink_core::engine::crop;
use vidshrink_core::engine::filters::{
    CropRect, DeinterlaceMode, DenoiseFilter, SharpenMode, TransposeMode, VideoFilterOptions,
};
use vidshrink_core::engine::options::{AdviceCode, FillPolicy, PlanOptions};
use vidshrink_core::engine::plan::{
    AudioChannelOverride, CodecPreference, EncodeMode, EncodePriority, EncoderPathOverride,
    HdrPolicy, Intent,
};
use vidshrink_core::engine::retry::{TrimPlan, TrimSide, megabytes};
use vidshrink_core::engine::scenes::Scene;
use vidshrink_core::engine::strategy::{CompressionRegime, SpeedMode};
use vidshrink_core::engine::streams::{OutputContainer, extension_of};
use vidshrink_core::engine::trim::TrimWindow;
use vidshrink_core::sayi::bicim;
use vidshrink_ffmpeg::attempts::{EncodeError, EncodeJob, OvershootChoice, RetryPrompt};
use vidshrink_ffmpeg::capabilities::Capabilities;
use vidshrink_ffmpeg::command::EncodeProgress;
use vidshrink_ffmpeg::disk;
use vidshrink_ffmpeg::measure::{MeasureStage, Meter, scene_seconds};
use vidshrink_ffmpeg::probe_media;
use vidshrink_ffmpeg::probes::resolve_filters;
use vidshrink_ffmpeg::runner::{RunOptions, Runner};
use vidshrink_ffmpeg::tools::{Cancel, Tools};
use vidshrink_ffmpeg::trimmer;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ShrinkCodec {
    #[default]
    Auto,
    H264,
    Hevc,
    Av1,
    Vp9,
}

impl ShrinkCodec {
    pub const ALL: [Self; 5] = [Self::Auto, Self::H264, Self::Hevc, Self::Av1, Self::Vp9];

    pub fn label(self) -> String {
        match self {
            Self::Auto => crate::i18n::tr("rust.ui.common.auto"),
            Self::H264 => "H.264".to_string(),
            Self::Hevc => "HEVC".to_string(),
            Self::Av1 => "AV1".to_string(),
            Self::Vp9 => "VP9".to_string(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShrinkCropMode {
    Auto,
    Conservative,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ShrinkUiOptions {
    pub target_mb: f64,
    pub codec: ShrinkCodec,
    pub intent: Intent,
    pub fill_policy: FillPolicy,
    pub speed_mode: SpeedMode,
    pub encoder_path: EncoderPathOverride,
    pub container: Option<OutputContainer>,
    pub hdr_policy: HdrPolicy,
    pub allow_resolution_drop: bool,
    pub allow_fps_drop: bool,
    pub audio_channels: AudioChannelOverride,
    pub audio_loudnorm: bool,
    pub audio_denoise: bool,
    pub keep_all_tracks: bool,
    pub drop_metadata: bool,
    pub trim_start_sec: Option<f64>,
    pub trim_end_sec: Option<f64>,
    pub transpose: TransposeMode,
    pub denoise: DenoiseFilter,
    pub sharpen: SharpenMode,
    pub deinterlace: DeinterlaceMode,
    pub grayscale: bool,
    pub measure: bool,
    pub auto_resolve_filters: bool,
    pub auto_crop: Option<ShrinkCropMode>,
    pub priority: EncodePriority,
    pub output_dir: Option<PathBuf>,
    pub keep_source_dates: bool,
}

impl Default for ShrinkUiOptions {
    fn default() -> Self {
        Self {
            target_mb: 25.0,
            codec: ShrinkCodec::Auto,
            intent: Intent::Sharing,
            fill_policy: FillPolicy::FillTarget,
            speed_mode: SpeedMode::Quality,
            encoder_path: EncoderPathOverride::Auto,
            container: None,
            hdr_policy: HdrPolicy::Preserve,
            allow_resolution_drop: true,
            allow_fps_drop: true,
            audio_channels: AudioChannelOverride::Auto,
            audio_loudnorm: false,
            audio_denoise: false,
            keep_all_tracks: false,
            drop_metadata: false,
            trim_start_sec: None,
            trim_end_sec: None,
            transpose: TransposeMode::None,
            denoise: DenoiseFilter::Off,
            sharpen: SharpenMode::Off,
            deinterlace: DeinterlaceMode::Auto,
            grayscale: false,
            measure: true,
            auto_resolve_filters: true,
            auto_crop: None,
            priority: EncodePriority::Normal,
            output_dir: None,
            keep_source_dates: false,
        }
    }
}

impl ShrinkUiOptions {
    pub fn to_plan_options(&self, source_duration_sec: f64) -> PlanOptions {
        let trim = TrimWindow::of(self.trim_start_sec, self.trim_end_sec, source_duration_sec)
            .ok()
            .flatten();
        PlanOptions {
            target_mb: self.target_mb,
            intent: self.intent,
            codec: match self.codec {
                ShrinkCodec::H264 => CodecPreference::Compatible,
                ShrinkCodec::Av1 => CodecPreference::MaxCompression,
                _ => CodecPreference::Auto,
            },
            locked_codec: match self.codec {
                ShrinkCodec::Hevc => Some("libx265".into()),
                ShrinkCodec::Vp9 => Some("libvpx-vp9".into()),
                _ => None,
            },
            fill_policy: self.fill_policy,
            speed_mode: self.speed_mode,
            encoder_path: self.encoder_path,
            delivered_container: self.container,
            hdr_policy: self.hdr_policy,
            allow_resolution_drop: self.allow_resolution_drop,
            allow_fps_drop: self.allow_fps_drop,
            audio_channels: self.audio_channels,
            audio_loudnorm: self.audio_loudnorm,
            audio_denoise: self.audio_denoise,
            keep_all_tracks: self.keep_all_tracks,
            drop_metadata: self.drop_metadata,
            trim,
            priority: self.priority,
            filters: VideoFilterOptions {
                transpose: self.transpose,
                denoise: self.denoise,
                sharpen: self.sharpen,
                deinterlace: self.deinterlace,
                grayscale: self.grayscale,
                ..VideoFilterOptions::default()
            },
            ..PlanOptions::default()
        }
    }
}

#[derive(Debug, Clone)]
pub struct ShrinkPreview {
    pub source_width: i32,
    pub source_height: i32,
    pub source_fps: f64,
    pub source_duration: f64,
    pub source_mb: f64,
    pub source_codec: String,
    pub plan_codec: String,
    pub plan_mode: String,
    pub plan_width: i32,
    pub plan_height: i32,
    pub plan_fps: f64,
    pub video_bitrate_k: i32,
    pub audio_bitrate_k: i32,
    pub regime_label: String,
    pub predicted_quality: f64,
    pub advice_notes: Vec<String>,
    pub measured: bool,
    pub calibrated: bool,
    pub scene_count: usize,
    pub detected_crop: Option<CropRect>,
}

fn advice_text(code: AdviceCode) -> String {
    match code {
        AdviceCode::BudgetIsGenerous => crate::i18n::tr("rust.ui.shrink.t335"),
        AdviceCode::QualityCeilingReached => crate::i18n::tr("rust.ui.shrink.t336"),
        AdviceCode::CodecUpgradeRecommended => crate::i18n::tr("rust.ui.shrink.t337"),
        AdviceCode::HardwareCodecCostsQuality => crate::i18n::tr("rust.ui.shrink.t338"),
        AdviceCode::ResolutionReduced => crate::i18n::tr("rust.ui.shrink.t339"),
        AdviceCode::FrameRateReduced => crate::i18n::tr("rust.ui.shrink.t340"),
        AdviceCode::AudioReduced => crate::i18n::tr("rust.ui.shrink.t341"),
        AdviceCode::AudioMono => crate::i18n::tr("rust.ui.shrink.t342"),
        AdviceCode::TargetEnforcedTwoPass => crate::i18n::tr("rust.ui.shrink.t343"),
        AdviceCode::ExtremeRatioWarning => crate::i18n::tr("rust.ui.shrink.t344"),
        AdviceCode::ContentIsSimple => crate::i18n::tr("rust.ui.shrink.t345"),
        AdviceCode::ContentIsComplex => crate::i18n::tr("rust.ui.shrink.t346"),
        AdviceCode::ScaleSavesLittle => crate::i18n::tr("rust.ui.shrink.t347"),
        AdviceCode::ScaleSavesMuch => crate::i18n::tr("rust.ui.shrink.t348"),
        AdviceCode::TargetBelowCodecFloor => crate::i18n::tr("rust.ui.shrink.t349"),
        AdviceCode::FrameRateCutForFloor => crate::i18n::tr("rust.ui.shrink.t350"),
        AdviceCode::MotionCutIsCheap => crate::i18n::tr("rust.ui.shrink.t351"),
        AdviceCode::MotionCutIsExpensive => crate::i18n::tr("rust.ui.shrink.t352"),
        AdviceCode::EncoderFallback => crate::i18n::tr("rust.ui.shrink.t353"),
        AdviceCode::HdrTonemapped => crate::i18n::tr("rust.ui.shrink.t354"),
    }
}

pub struct ProbeCache {
    pub tools: Tools,
    pub capabilities: Capabilities,
    pub info: MediaInfo,
    pub input_path: PathBuf,
}

pub struct MeasuredPlanEntry {
    pub input_path: PathBuf,
    pub ui_options: ShrinkUiOptions,
    pub decided: PlanResult,
    pub scene_seconds: Option<Vec<f64>>,
    pub scenes: Option<Vec<Scene>>,
    pub preview: ShrinkPreview,
}

#[derive(Default)]
pub struct PreviewMeasureState {
    pub running: bool,
    pub stage: String,
    pub result: Option<Result<Arc<MeasuredPlanEntry>, String>>,
}

pub struct PreviewMeasureHandle {
    pub cancel: Cancel,
    pub state: Arc<Mutex<PreviewMeasureState>>,
}

impl PreviewMeasureHandle {
    pub fn start(cache: Arc<ProbeCache>, options: ShrinkUiOptions) -> Self {
        let cancel = Cancel::default();
        let state = Arc::new(Mutex::new(PreviewMeasureState {
            running: true,
            stage: crate::i18n::tr("rust.ui.shrink_tab.t136"),
            result: None,
        }));
        let bg_cancel = cancel.clone();
        let bg_state = Arc::clone(&state);
        thread::Builder::new()
            .name("vidshrink-preview-measure".to_string())
            .spawn(move || {
                let res = measure_and_plan(
                    &cache.tools,
                    &cache.capabilities,
                    &cache.input_path,
                    &cache.info,
                    &options,
                    &bg_cancel,
                    |stage| {
                        let mut guard = bg_state.lock().unwrap_or_else(|e| e.into_inner());
                        guard.stage = stage.to_string();
                    },
                )
                .map(Arc::new);
                let mut guard = bg_state.lock().unwrap_or_else(|e| e.into_inner());
                guard.running = false;
                guard.result = Some(res);
            })
            .ok();
        Self { cancel, state }
    }

    pub fn cancel(&self) {
        self.cancel.cancel();
    }

    pub fn snapshot(&self) -> (bool, String, Option<Result<Arc<MeasuredPlanEntry>, String>>) {
        let guard = self.state.lock().unwrap_or_else(|e| e.into_inner());
        (guard.running, guard.stage.clone(), guard.result.clone())
    }
}

pub fn measure_and_plan(
    tools: &Tools,
    capabilities: &Capabilities,
    input_path: &Path,
    info: &MediaInfo,
    ui_opts: &ShrinkUiOptions,
    cancel: &Cancel,
    mut on_stage: impl FnMut(&str),
) -> Result<MeasuredPlanEntry, String> {
    let mut plan_opts = ui_opts.to_plan_options(info.duration_seconds);
    if ui_opts.auto_resolve_filters {
        on_stage(&crate::i18n::tr("rust.ui.shrink.t355"));
        plan_opts.filters =
            resolve_filters(tools, info, &plan_opts.filters, cancel).map_err(|e| e.to_string())?;
    }
    let meter = Meter {
        tools,
        capabilities,
        cancel,
    };
    if let Some(mode) = ui_opts.auto_crop {
        on_stage(&crate::i18n::tr("rust.ui.shrink.t356"));
        let samples = meter.crop_samples(info).map_err(|e| e.to_string())?;
        plan_opts.filters.crop = match mode {
            ShrinkCropMode::Auto => crop::decide(&samples, info.width, info.height),
            ShrinkCropMode::Conservative => {
                crop::decide_conservative(&samples, info.width, info.height)
            }
        };
    }
    let (profile, scenes) = if ui_opts.measure {
        on_stage(&crate::i18n::tr("rust.ui.shrink.t357"));
        let scenes = meter.scenes(info).map_err(|e| e.to_string())?;
        let prof = meter
            .profile(info, &plan_opts, scenes.as_deref(), |st| {
                let msg = match st {
                    MeasureStage::Probing => crate::i18n::tr("rust.ui.shrink.t358"),
                    MeasureStage::Calibrating => crate::i18n::tr("rust.ui.shrink.t359"),
                };
                on_stage(&msg);
            })
            .map_err(|e| e.to_string())?;
        (Some(prof), scenes)
    } else {
        (None, None)
    };
    let scene_count = scenes.as_ref().map_or(0, Vec::len);
    let scene_secs = scenes.as_deref().map(scene_seconds);
    let decided = calculator::build(info, &plan_opts, profile.as_ref(), Some(capabilities))
        .map_err(|e| e.to_string())?;
    let p = &decided.plan;
    let source_mb = std::fs::metadata(input_path)
        .map(|m| megabytes(m.len()))
        .unwrap_or(0.0);
    let regime = CompressionRegime::of(source_mb, ui_opts.target_mb);
    let regime_label = match regime {
        CompressionRegime::Light => crate::i18n::tr("rust.ui.shrink.regime_light"),
        CompressionRegime::Balanced => crate::i18n::tr("rust.ui.shrink.regime_balanced"),
        CompressionRegime::Aggressive => crate::i18n::tr("rust.ui.shrink.regime_aggressive"),
        CompressionRegime::Extreme => crate::i18n::tr("rust.ui.shrink.t360"),
    };
    let plan_mode = match p.mode {
        EncodeMode::Crf => "CRF".to_string(),
        EncodeMode::TwoPass => crate::i18n::tr("rust.ui.shrink.t361"),
        EncodeMode::PassThrough => crate::i18n::tr("rust.ui.shrink.t362"),
    };
    let preview = ShrinkPreview {
        source_width: info.width,
        source_height: info.height,
        source_fps: info.fps,
        source_duration: info.duration_seconds,
        source_mb,
        source_codec: info.video_codec.clone(),
        plan_codec: p.codec.clone(),
        plan_mode,
        plan_width: p.width,
        plan_height: p.height,
        plan_fps: p.fps,
        video_bitrate_k: p.video_bitrate_k,
        audio_bitrate_k: p.audio_bitrate_k,
        regime_label,
        predicted_quality: decided.predicted_quality,
        advice_notes: decided
            .advice
            .notes
            .iter()
            .map(|c| advice_text(*c).to_string())
            .collect(),
        measured: profile.is_some(),
        calibrated: profile
            .as_ref()
            .is_some_and(vidshrink_core::engine::complexity::ComplexityProfile::calibrated),
        scene_count,
        detected_crop: plan_opts.filters.crop,
    };
    Ok(MeasuredPlanEntry {
        input_path: input_path.to_path_buf(),
        ui_options: ui_opts.clone(),
        decided,
        scene_seconds: scene_secs,
        scenes,
        preview,
    })
}

impl ProbeCache {
    pub fn load(input_path: &Path) -> Result<Self, String> {
        let tools = Tools::locate(None).map_err(|e| e.to_string())?;
        let input = absolute(input_path).map_err(|e| e.to_string())?;
        let cancel = Cancel::default();
        let info = probe_media(&tools, &input, false, &cancel).map_err(|e| e.to_string())?;
        let capabilities = Capabilities::load(&tools, &cancel).map_err(|e| e.to_string())?;
        Ok(Self {
            tools,
            capabilities,
            info,
            input_path: input,
        })
    }

    #[cfg(test)]
    pub fn preview(&self, opts: &ShrinkUiOptions) -> Result<ShrinkPreview, String> {
        let cancel = Cancel::default();
        let fast = ShrinkUiOptions {
            measure: false,
            auto_resolve_filters: false,
            ..opts.clone()
        };
        measure_and_plan(
            &self.tools,
            &self.capabilities,
            &self.input_path,
            &self.info,
            &fast,
            &cancel,
            |_| {},
        )
        .map(|entry| entry.preview)
    }
}

#[derive(Debug, Clone)]
pub struct ShrinkProgressSnapshot {
    pub stage: String,
    pub fraction: f64,
    pub remaining: Option<Duration>,
    pub output_mb: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShrinkStatus {
    Pending,
    Running,
    InBand,
    UnderBand,
    CeilingExceeded,
    Canceled,
    Failed,
}

impl ShrinkStatus {
    pub fn label(self) -> String {
        match self {
            Self::Pending => crate::i18n::tr("rust.ui.shrink.status_pending"),
            Self::Running => crate::i18n::tr("rust.ui.shrink.status_running"),
            Self::InBand => crate::i18n::tr("rust.ui.shrink.status_in_band"),
            Self::UnderBand => crate::i18n::tr("rust.ui.shrink.status_under_band"),
            Self::CeilingExceeded => crate::i18n::tr("rust.ui.shrink.status_ceiling_exceeded"),
            Self::Canceled => crate::i18n::tr("rust.ui.shrink.status_canceled"),
            Self::Failed => crate::i18n::tr("rust.ui.shrink.status_failed"),
        }
    }
}

#[derive(Debug, Clone)]
pub struct ShrinkOutcome {
    pub status: ShrinkStatus,
    pub input_path: PathBuf,
    pub input_mb: f64,
    pub output_mb: f64,
    pub output_path: Option<PathBuf>,
    pub target_mb: f64,
    pub message: Option<String>,
}

#[derive(Debug, Clone)]
pub struct ShrinkQueueItem {
    pub input_path: PathBuf,
    pub input_mb: f64,
    pub status: ShrinkStatus,
    pub output_mb: f64,
    pub output_path: Option<PathBuf>,
    pub message: Option<String>,
}

impl ShrinkQueueItem {
    pub fn new(input_path: PathBuf) -> Self {
        let input_mb = std::fs::metadata(&input_path)
            .map(|m| megabytes(m.len()))
            .unwrap_or(0.0);
        Self {
            input_path,
            input_mb,
            status: ShrinkStatus::Pending,
            output_mb: 0.0,
            output_path: None,
            message: None,
        }
    }
}

#[derive(Debug, Clone)]
pub struct PendingOvershoot {
    pub file_name: String,
    pub attempt: u32,
    pub max_attempts: u32,
    pub target_mb: f64,
    pub actual_mb: f64,
    pub can_retry: bool,
    pub trims: Vec<TrimPlan>,
}

#[derive(Default)]
pub struct ShrinkJobState {
    pub running: bool,
    pub active_index: Option<usize>,
    pub items: Vec<ShrinkQueueItem>,
    pub progress: Option<ShrinkProgressSnapshot>,
    pub outcome: Option<ShrinkOutcome>,
    pub overshoot: Option<PendingOvershoot>,
    pub overshoot_decision: Option<OvershootChoice>,
}

pub struct ShrinkBatchHandle {
    pub cancel: Cancel,
    pub state: Arc<Mutex<ShrinkJobState>>,
    pub decision_cv: Arc<Condvar>,
}

pub type BatchSnapshot = (
    bool,
    Option<usize>,
    Vec<ShrinkQueueItem>,
    Option<ShrinkProgressSnapshot>,
    Option<ShrinkOutcome>,
    Option<PendingOvershoot>,
);

impl ShrinkBatchHandle {
    pub fn start_with_override(
        paths: Vec<PathBuf>,
        options: ShrinkUiOptions,
        cached: Option<Arc<MeasuredPlanEntry>>,
        ai_override: Option<vidshrink_core::engine::plan::EncodePlan>,
        log_folder: Option<PathBuf>,
    ) -> Self {
        let cancel = Cancel::default();
        let items: Vec<ShrinkQueueItem> = paths.into_iter().map(ShrinkQueueItem::new).collect();
        let state = Arc::new(Mutex::new(ShrinkJobState {
            running: !items.is_empty(),
            active_index: None,
            items,
            progress: Some(ShrinkProgressSnapshot {
                stage: crate::i18n::tr("rust.ui.shrink.preparing"),
                fraction: 0.0,
                remaining: None,
                output_mb: 0.0,
            }),
            outcome: None,
            overshoot: None,
            overshoot_decision: None,
        }));
        let decision_cv = Arc::new(Condvar::new());

        let bg_cancel = cancel.clone();
        let bg_state = Arc::clone(&state);
        let bg_cv = Arc::clone(&decision_cv);
        thread::Builder::new()
            .name("vidshrink-shrink-batch".to_string())
            .spawn(move || {
                let count = {
                    let guard = bg_state.lock().unwrap_or_else(|e| e.into_inner());
                    guard.items.len()
                };
                for idx in 0..count {
                    if bg_cancel.is_canceled() {
                        let mut guard = bg_state.lock().unwrap_or_else(|e| e.into_inner());
                        guard.items[idx].status = ShrinkStatus::Canceled;
                        guard.items[idx].message =
                            Some(crate::i18n::tr("rust.ui.shrink.canceled_dot"));
                        continue;
                    }
                    let input_path = {
                        let mut guard = bg_state.lock().unwrap_or_else(|e| e.into_inner());
                        guard.active_index = Some(idx);
                        guard.items[idx].status = ShrinkStatus::Running;
                        guard.progress = Some(ShrinkProgressSnapshot {
                            stage: crate::i18n::tr("rust.ui.shrink.preparing"),
                            fraction: 0.0,
                            remaining: None,
                            output_mb: 0.0,
                        });
                        guard.items[idx].input_path.clone()
                    };
                    let outcome = run_shrink_with_cache(
                        &input_path,
                        &options,
                        cached.as_deref(),
                        if idx == 0 { ai_override.as_ref() } else { None },
                        log_folder.as_deref(),
                        &bg_cancel,
                        &bg_state,
                        Some(&bg_cv),
                    );
                    let mut guard = bg_state.lock().unwrap_or_else(|e| e.into_inner());
                    guard.overshoot = None;
                    guard.overshoot_decision = None;
                    guard.items[idx].status = outcome.status;
                    guard.items[idx].output_mb = outcome.output_mb;
                    guard.items[idx].output_path = outcome.output_path.clone();
                    guard.items[idx].message = outcome.message.clone();
                    guard.outcome = Some(outcome);
                }
                let mut guard = bg_state.lock().unwrap_or_else(|e| e.into_inner());
                guard.running = false;
                guard.active_index = None;
            })
            .ok();

        Self {
            cancel,
            state,
            decision_cv,
        }
    }

    pub fn respond_overshoot(&self, choice: OvershootChoice) {
        let mut guard = self.state.lock().unwrap_or_else(|e| e.into_inner());
        guard.overshoot_decision = Some(choice);
        guard.overshoot = None;
        self.decision_cv.notify_all();
    }

    pub fn cancel(&self) {
        self.cancel.cancel();
        self.decision_cv.notify_all();
    }

    pub fn pause(&self) {
        self.cancel.pause();
    }

    pub fn resume(&self) {
        self.cancel.resume();
    }

    pub fn is_paused(&self) -> bool {
        self.cancel.is_paused()
    }

    pub fn snapshot(&self) -> BatchSnapshot {
        let guard = self.state.lock().unwrap_or_else(|e| e.into_inner());
        (
            guard.running,
            guard.active_index,
            guard.items.clone(),
            guard.progress.clone(),
            guard.outcome.clone(),
            guard.overshoot.clone(),
        )
    }
}

pub fn parse_size_mb(text: &str) -> Option<f64> {
    let lower = text.trim().to_ascii_lowercase();
    let (number, factor) = if let Some(n) = lower.strip_suffix("gb") {
        (n, 1024.0)
    } else if let Some(n) = lower.strip_suffix('g') {
        (n, 1024.0)
    } else {
        let n = lower.strip_suffix("mb").or_else(|| lower.strip_suffix('m'));
        (n.unwrap_or(&lower), 1.0)
    };
    let mb = number.trim().replace(',', ".").parse::<f64>().ok()? * factor;
    (mb.is_finite() && (0.1..=65536.0).contains(&mb)).then_some(mb)
}

#[cfg(test)]
pub fn unique_output_path(input: &Path, extension: &str) -> PathBuf {
    unique_output_path_in(input, None, extension)
}

pub fn unique_output_path_in(input: &Path, output_dir: Option<&Path>, extension: &str) -> PathBuf {
    let name = input
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    let cut = name.len().saturating_sub("_kucult".len());
    let stem = match name.get(cut..) {
        Some(tail) if tail.eq_ignore_ascii_case("_kucult") => &name[..cut],
        _ => &name,
    };
    let make = |file_name: String| match output_dir {
        Some(dir) => dir.join(file_name),
        None => input.with_file_name(file_name),
    };
    let mut candidate = make(format!("{stem}_kucult.{extension}"));
    let mut index = 2;
    while candidate == input || candidate.exists() {
        candidate = make(format!("{stem}_kucult_{index}.{extension}"));
        index += 1;
    }
    candidate
}

pub fn trim_output_manual(
    input: &Path,
    target_mb: f64,
    side: TrimSide,
    cancel: &Cancel,
) -> Result<(PathBuf, f64), String> {
    if cancel.is_canceled() {
        return Err(crate::i18n::tr("rust.ui.shrink.trim_canceled"));
    }
    let tools = Tools::locate(None).map_err(|e| e.to_string())?;
    let ext = input.extension().and_then(|e| e.to_str()).unwrap_or("mp4");
    let output = unique_output_path_in(input, input.parent(), ext);
    let target_bytes = (target_mb * 1024.0 * 1024.0).max(1.0) as u64;
    match trimmer::trim(&tools, input, &output, target_bytes, side, cancel) {
        Ok(Some((_plan, bytes))) => Ok((output, megabytes(bytes))),
        Ok(None) => Err(crate::i18n::tr("rust.ui.shrink.trim_cannot_fit")),
        Err(EncodeError::Canceled) => Err(crate::i18n::tr("rust.ui.shrink.trim_canceled")),
        Err(err) => Err(err.to_string()),
    }
}

#[cfg(test)]
pub fn run_shrink(
    input_path: &Path,
    options: &ShrinkUiOptions,
    cancel: &Cancel,
    state: &Arc<Mutex<ShrinkJobState>>,
) -> ShrinkOutcome {
    run_shrink_with_cache(input_path, options, None, None, None, cancel, state, None)
}

#[allow(clippy::too_many_arguments)]
pub fn run_shrink_with_cache(
    input_path: &Path,
    options: &ShrinkUiOptions,
    cached: Option<&MeasuredPlanEntry>,
    ai_override: Option<&vidshrink_core::engine::plan::EncodePlan>,
    log_folder: Option<&Path>,
    cancel: &Cancel,
    state: &Arc<Mutex<ShrinkJobState>>,
    decision_cv: Option<&Arc<Condvar>>,
) -> ShrinkOutcome {
    let target_mb = options.target_mb;
    let input_mb = std::fs::metadata(input_path)
        .map(|m| megabytes(m.len()))
        .unwrap_or(0.0);

    let fail = |msg: String| ShrinkOutcome {
        status: if cancel.is_canceled() {
            ShrinkStatus::Canceled
        } else {
            ShrinkStatus::Failed
        },
        input_path: input_path.to_path_buf(),
        input_mb,
        output_mb: 0.0,
        output_path: None,
        target_mb,
        message: Some(msg),
    };

    if !input_path.is_file() {
        return fail(crate::i18n::tr("rust.ui.shrink.file_not_found"));
    }

    let tools = match Tools::locate(None) {
        Ok(t) => t,
        Err(err) => return fail(err.to_string()),
    };
    let input = match absolute(input_path) {
        Ok(p) => p,
        Err(err) => return fail(err.to_string()),
    };
    let info = match probe_media(&tools, &input, false, cancel) {
        Ok(i) => i,
        Err(err) => return fail(err.to_string()),
    };
    let capabilities = match Capabilities::load(&tools, cancel) {
        Ok(c) => c,
        Err(err) => return fail(err.to_string()),
    };
    let (mut decided, scene_secs) =
        match cached.filter(|c| c.input_path == input && &c.ui_options == options) {
            Some(hit) => (hit.decided.clone(), hit.scene_seconds.clone()),
            None => {
                match measure_and_plan(
                    &tools,
                    &capabilities,
                    &input,
                    &info,
                    options,
                    cancel,
                    |stage| {
                        let mut guard = state.lock().unwrap_or_else(|e| e.into_inner());
                        guard.progress = Some(ShrinkProgressSnapshot {
                            stage: stage.to_string(),
                            fraction: 0.0,
                            remaining: None,
                            output_mb: 0.0,
                        });
                    },
                ) {
                    Ok(entry) => (entry.decided, entry.scene_seconds),
                    Err(err) => return fail(err),
                }
            }
        };
    if let Some(plan) = ai_override {
        decided.plan = plan.clone();
    }
    let plan_options = options.to_plan_options(info.duration_seconds);
    let container = decided
        .plan
        .streams
        .as_ref()
        .map_or(OutputContainer::Mp4, |s| s.container);
    if let Some(dir) = options.output_dir.as_deref()
        && let Err(err) = std::fs::create_dir_all(dir)
    {
        return fail(crate::i18n::tr_fmt(
            "rust.ui.shrink.output_dir_failed",
            &[&err.to_string()],
        ));
    }
    let output = unique_output_path_in(
        &input,
        options.output_dir.as_deref(),
        extension_of(container),
    );
    let same = matches!(
        (input.canonicalize(), output.canonicalize()),
        (Ok(a), Ok(b)) if a == b
    );
    if same || input == output {
        return fail(crate::i18n::tr("rust.ui.shrink.output_same_as_input"));
    }

    if let Ok(free) = disk::free_bytes(&output)
        && !disk::has_enough_space(free, target_mb)
    {
        let needed_mb = megabytes(disk::required_bytes(target_mb));
        let free_mb = megabytes(free);
        return fail(crate::i18n::tr_fmt(
            "rust.ui.shrink.disk_space_low",
            &[&bicim(needed_mb, "0"), &bicim(free_mb, "0")],
        ));
    }

    let mut report = |progress: &EncodeProgress| {
        let mut guard = state.lock().unwrap_or_else(|e| e.into_inner());
        guard.progress = Some(ShrinkProgressSnapshot {
            stage: progress.stage.clone(),
            fraction: progress.fraction.clamp(0.0, 1.0),
            remaining: progress.remaining,
            output_mb: progress.output_mb,
        });
    };

    let runner = Runner {
        tools: &tools,
        capabilities: &capabilities,
        cancel,
    };
    let job = EncodeJob {
        scene_seconds: scene_secs.as_deref(),
        info: &info,
        output: &output,
        target_mb,
        fill_policy: plan_options.fill_policy,
    };
    let file_name = input
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("video")
        .to_string();
    let mut ask_user = |prompt: &RetryPrompt| -> OvershootChoice {
        let Some(cv) = decision_cv else {
            return OvershootChoice::Leave;
        };
        let mut guard = state.lock().unwrap_or_else(|e| e.into_inner());
        guard.overshoot_decision = None;
        guard.overshoot = Some(PendingOvershoot {
            file_name: file_name.clone(),
            attempt: prompt.attempt,
            max_attempts: prompt.max_attempts,
            target_mb: prompt.target_mb,
            actual_mb: prompt.actual_mb,
            can_retry: prompt.can_retry(),
            trims: prompt.trims.clone(),
        });
        loop {
            if cancel.is_canceled() {
                guard.overshoot = None;
                return OvershootChoice::Leave;
            }
            if let Some(choice) = guard.overshoot_decision.take() {
                guard.overshoot = None;
                return choice;
            }
            let (next_guard, _) = cv
                .wait_timeout(guard, Duration::from_millis(50))
                .unwrap_or_else(|e| e.into_inner());
            guard = next_guard;
        }
    };
    let ask_opt = decision_cv.map(|_| &mut ask_user as _);
    let outcome = runner.encode_with_options(
        &job,
        decided.plan,
        Some(&mut report),
        ask_opt,
        RunOptions {
            keep_source_dates: options.keep_source_dates,
            log_folder,
        },
    );
    let result = match outcome {
        Ok(delivery) => delivery.result,
        Err(EncodeError::Canceled) => {
            return ShrinkOutcome {
                status: ShrinkStatus::Canceled,
                input_path: input_path.to_path_buf(),
                input_mb,
                output_mb: 0.0,
                output_path: None,
                target_mb,
                message: Some(crate::i18n::tr("rust.ui.shrink.canceled_clean")),
            };
        }
        Err(err) => return fail(err.to_string()),
    };

    let status = if result.ceiling_exceeded {
        ShrinkStatus::CeilingExceeded
    } else if !result.success {
        ShrinkStatus::Failed
    } else if result.under_band {
        ShrinkStatus::UnderBand
    } else {
        ShrinkStatus::InBand
    };

    ShrinkOutcome {
        status,
        input_path: input_path.to_path_buf(),
        input_mb,
        output_mb: result.output_mb,
        output_path: result.success.then_some(result.output_path),
        target_mb,
        message: result.error,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::Command as ProcessCommand;

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "vidshrink-shrink-test-{name}-{}",
            std::process::id()
        ));
        let _ = std::fs::create_dir_all(&dir);
        dir
    }

    fn has_partial_files(dir: &Path) -> bool {
        std::fs::read_dir(dir)
            .into_iter()
            .flatten()
            .flatten()
            .any(|e| {
                e.file_name()
                    .to_string_lossy()
                    .starts_with("vidshrink_partial_")
            })
    }

    #[test]
    fn ui_options_map_to_plan_options_with_trim() {
        let opts = ShrinkUiOptions {
            target_mb: 12.0,
            codec: ShrinkCodec::Hevc,
            intent: Intent::Archive,
            speed_mode: SpeedMode::Fast,
            encoder_path: EncoderPathOverride::Software,
            audio_channels: AudioChannelOverride::Stereo,
            audio_loudnorm: true,
            trim_start_sec: Some(2.0),
            trim_end_sec: Some(8.0),
            ..ShrinkUiOptions::default()
        };
        let plan_opts = opts.to_plan_options(20.0);
        assert_eq!(plan_opts.target_mb, 12.0);
        assert_eq!(plan_opts.locked_codec.as_deref(), Some("libx265"));
        assert_eq!(plan_opts.intent, Intent::Archive);
        assert_eq!(plan_opts.speed_mode, SpeedMode::Fast);
        assert_eq!(plan_opts.encoder_path, EncoderPathOverride::Software);
        assert_eq!(plan_opts.audio_channels, AudioChannelOverride::Stereo);
        assert!(plan_opts.audio_loudnorm);
        assert!(plan_opts.trim.is_some());
        assert_eq!(plan_opts.trim.unwrap().duration_seconds(), 6.0);
    }

    #[test]
    fn shrink_cancel_leaves_no_partial_files() {
        let Ok(tools) = Tools::locate(None) else {
            eprintln!("SKIPPED: ffmpeg/ffprobe bulunamadı");
            return;
        };
        let dir = temp_dir("cancel");
        let input = dir.join("sample.mp4");
        let created = ProcessCommand::new(&tools.ffmpeg)
            .args([
                "-y",
                "-v",
                "error",
                "-f",
                "lavfi",
                "-i",
                "testsrc2=size=640x360:rate=30:duration=4",
                "-f",
                "lavfi",
                "-i",
                "sine=frequency=440:duration=4",
                "-c:v",
                "libx264",
                "-preset",
                "ultrafast",
                "-pix_fmt",
                "yuv420p",
                "-c:a",
                "aac",
                "-shortest",
            ])
            .arg(&input)
            .status()
            .is_ok_and(|s| s.success());
        if !created {
            eprintln!("SKIPPED: test videosu üretilemedi");
            let _ = std::fs::remove_dir_all(&dir);
            return;
        }
        let cancel = Cancel::default();
        cancel.cancel();
        let state = Arc::new(Mutex::new(ShrinkJobState::default()));
        let opts = ShrinkUiOptions {
            target_mb: 1.0,
            codec: ShrinkCodec::H264,
            ..ShrinkUiOptions::default()
        };
        let outcome = run_shrink(&input, &opts, &cancel, &state);
        assert!(matches!(outcome.status, ShrinkStatus::Canceled));
        assert!(!has_partial_files(&dir));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn unique_output_path_never_matches_input() {
        let dir = temp_dir("unique");
        let input = dir.join("video.mp4");
        let out = unique_output_path(&input, "mp4");
        assert_ne!(out, input);
        assert!(
            out.file_name()
                .unwrap()
                .to_string_lossy()
                .contains("_kucult")
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn parse_size_mb_matches_cli_formats() {
        assert_eq!(parse_size_mb("25"), Some(25.0));
        assert_eq!(parse_size_mb("25MB"), Some(25.0));
        assert_eq!(parse_size_mb("1.5GB"), Some(1536.0));
        assert_eq!(parse_size_mb("12,5m"), Some(12.5));
        assert_eq!(parse_size_mb("0"), None);
        assert_eq!(parse_size_mb("abc"), None);
    }

    #[test]
    fn shrink_real_clip_lands_under_target() {
        let Ok(tools) = Tools::locate(None) else {
            eprintln!("SKIPPED: ffmpeg/ffprobe bulunamadı");
            return;
        };
        let dir = temp_dir("real-encode");
        let input = dir.join("source.mp4");
        let created = ProcessCommand::new(&tools.ffmpeg)
            .args([
                "-y",
                "-v",
                "error",
                "-f",
                "lavfi",
                "-i",
                "testsrc2=size=640x360:rate=30:duration=4",
                "-f",
                "lavfi",
                "-i",
                "sine=frequency=440:duration=4",
                "-c:v",
                "libx264",
                "-preset",
                "ultrafast",
                "-b:v",
                "4000k",
                "-pix_fmt",
                "yuv420p",
                "-c:a",
                "aac",
                "-shortest",
            ])
            .arg(&input)
            .status()
            .is_ok_and(|s| s.success());
        if !created {
            eprintln!("SKIPPED: test videosu üretilemedi");
            let _ = std::fs::remove_dir_all(&dir);
            return;
        }
        let source_len = std::fs::metadata(&input).expect("source meta").len();
        let cancel = Cancel::default();
        let state = Arc::new(Mutex::new(ShrinkJobState::default()));
        let opts = ShrinkUiOptions {
            target_mb: 1.0,
            codec: ShrinkCodec::H264,
            ..ShrinkUiOptions::default()
        };
        let outcome = run_shrink(&input, &opts, &cancel, &state);
        assert!(
            matches!(
                outcome.status,
                ShrinkStatus::InBand | ShrinkStatus::UnderBand
            ),
            "unexpected shrink status: {:?} ({:?})",
            outcome.status,
            outcome.message
        );
        assert!(outcome.output_mb > 0.0 && outcome.output_mb <= 1.05);
        let out_path = outcome.output_path.expect("output path should exist");
        assert!(out_path.is_file());
        assert_eq!(
            std::fs::metadata(&input).expect("source meta after").len(),
            source_len
        );
        assert!(!has_partial_files(&dir));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn preview_computes_live_plan_for_real_clip() {
        let Ok(tools) = Tools::locate(None) else {
            eprintln!("SKIPPED: ffmpeg/ffprobe bulunamadı");
            return;
        };
        let dir = temp_dir("preview");
        let input = dir.join("source.mp4");
        let created = ProcessCommand::new(&tools.ffmpeg)
            .args([
                "-y",
                "-v",
                "error",
                "-f",
                "lavfi",
                "-i",
                "testsrc2=size=640x360:rate=30:duration=2",
                "-c:v",
                "libx264",
                "-preset",
                "ultrafast",
                "-pix_fmt",
                "yuv420p",
            ])
            .arg(&input)
            .status()
            .is_ok_and(|s| s.success());
        if !created {
            eprintln!("SKIPPED: test videosu üretilemedi");
            let _ = std::fs::remove_dir_all(&dir);
            return;
        }
        let cache = ProbeCache::load(&input).expect("ProbeCache should load");
        let preview = cache
            .preview(&ShrinkUiOptions {
                target_mb: 1.0,
                ..ShrinkUiOptions::default()
            })
            .expect("preview should succeed");
        assert_eq!(preview.source_width, 640);
        assert_eq!(preview.source_height, 360);
        assert!(preview.plan_width > 0 && preview.plan_height > 0);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn measured_plan_matches_cli_exactly() {
        let Ok(tools) = Tools::locate(None) else {
            eprintln!("SKIPPED: ffmpeg/ffprobe bulunamadı");
            return;
        };
        let dir = temp_dir("cli-parity");
        let input = dir.join("source.mp4");
        let created = ProcessCommand::new(&tools.ffmpeg)
            .args([
                "-y",
                "-v",
                "error",
                "-f",
                "lavfi",
                "-i",
                "testsrc2=size=640x360:rate=30:duration=6",
                "-c:v",
                "libx264",
                "-preset",
                "ultrafast",
                "-b:v",
                "3000k",
                "-pix_fmt",
                "yuv420p",
            ])
            .arg(&input)
            .status()
            .is_ok_and(|s| s.success());
        if !created {
            eprintln!("SKIPPED: test videosu üretilemedi");
            let _ = std::fs::remove_dir_all(&dir);
            return;
        }
        let cancel = Cancel::default();
        let info = probe_media(&tools, &input, false, &cancel).expect("probe");
        let capabilities = Capabilities::load(&tools, &cancel).expect("caps");
        let target_mb = 0.6;

        let cli_opts = PlanOptions {
            target_mb,
            speed_mode: SpeedMode::Quality,
            codec: CodecPreference::Auto,
            ..PlanOptions::default()
        };
        let meter = Meter {
            tools: &tools,
            capabilities: &capabilities,
            cancel: &cancel,
        };
        let cli_scenes = meter.scenes(&info).expect("cli scenes");
        let cli_profile = meter
            .profile(&info, &cli_opts, cli_scenes.as_deref(), |_| {})
            .expect("cli profile");
        let cli_decided =
            calculator::build(&info, &cli_opts, Some(&cli_profile), Some(&capabilities))
                .expect("cli plan");
        let cli_scene_secs = cli_scenes.as_deref().map(scene_seconds);

        let ui_opts = ShrinkUiOptions {
            target_mb,
            auto_resolve_filters: false,
            measure: true,
            ..ShrinkUiOptions::default()
        };
        let ui_entry = measure_and_plan(
            &tools,
            &capabilities,
            &input,
            &info,
            &ui_opts,
            &cancel,
            |_| {},
        )
        .expect("ui measure_and_plan");

        assert!(ui_entry.preview.measured);
        assert_eq!(ui_entry.decided.plan, cli_decided.plan);
        assert_eq!(ui_entry.scene_seconds, cli_scene_secs);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn trim_output_manual_respects_cancel() {
        let cancel = Cancel::default();
        cancel.cancel();
        let err = trim_output_manual(Path::new("nonexistent.mp4"), 1.0, TrimSide::End, &cancel)
            .expect_err("canceled trim must fail cleanly");
        let expected = ["tr", "en"].map(|language| {
            crate::i18n::UiStrings::load_for(Some(language)).t("rust.ui.shrink.trim_canceled")
        });
        assert!(expected.contains(&err), "{err}");
    }
}
