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
use vidshrink_core::engine::presets::{
    self, NoteOutcome, NoteReason, PresetError, PresetFileError, PresetKind, PresetProfile,
    Translation, USER_FILE,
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
use vidshrink_ffmpeg::preset_files::{self, PresetStoreError};
use vidshrink_ffmpeg::probe_media;
use vidshrink_ffmpeg::probes::resolve_filters;
use vidshrink_ffmpeg::runner::{RunOptions, Runner};
use vidshrink_ffmpeg::tools::{Cancel, Tools};
use vidshrink_ffmpeg::trimmer;
use vidshrink_ffmpeg::watch::{QueueWatch, SHORT_PATH_LENGTH, mark_own, shorten};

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

pub const AUDIO_KBPS_STEPS: [i32; 7] = [64, 96, 128, 160, 192, 256, 320];
pub const FIXED_RES_STEPS: [i32; 5] = [480, 720, 1080, 1440, 2160];

pub fn nearest_audio_kbps(kbps: i32) -> i32 {
    AUDIO_KBPS_STEPS
        .into_iter()
        .min_by(|a, b| {
            (a - kbps)
                .abs()
                .cmp(&(b - kbps).abs())
                .then_with(|| b.cmp(a))
        })
        .unwrap_or(128)
}

#[derive(Debug, Clone, PartialEq)]
pub struct ShrinkUiOptions {
    pub target_mb: f64,
    pub size_capped: bool,
    pub codec: ShrinkCodec,
    pub intent: Intent,
    pub fill_policy: FillPolicy,
    pub speed_mode: SpeedMode,
    pub encoder_path: EncoderPathOverride,
    pub container: Option<OutputContainer>,
    pub hdr_policy: HdrPolicy,
    pub allow_resolution_drop: bool,
    pub allow_fps_drop: bool,
    pub fixed_resolution: Option<i32>,
    pub locked_audio_kbps: Option<i32>,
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
    pub output_name_pattern: String,
    pub keep_source_dates: bool,
}

impl Default for ShrinkUiOptions {
    fn default() -> Self {
        Self {
            target_mb: 25.0,
            size_capped: true,
            codec: ShrinkCodec::Auto,
            intent: Intent::Sharing,
            fill_policy: FillPolicy::FillTarget,
            speed_mode: SpeedMode::Quality,
            encoder_path: EncoderPathOverride::Auto,
            container: None,
            hdr_policy: HdrPolicy::Preserve,
            allow_resolution_drop: true,
            allow_fps_drop: true,
            fixed_resolution: None,
            locked_audio_kbps: None,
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
            output_name_pattern: vidshrink_core::naming::SHRINK.default.to_string(),
            keep_source_dates: false,
        }
    }
}

impl ShrinkUiOptions {
    pub fn plan_target_mb(&self, info: &MediaInfo) -> f64 {
        if self.size_capped {
            self.target_mb
        } else {
            calculator::quality_ceiling_target_mb(info)
        }
    }

    pub fn set_target(&mut self, mb: f64) {
        self.target_mb = mb.clamp(1.0, 4096.0);
        self.size_capped = true;
    }

    pub fn to_plan_options(&self, info: &MediaInfo) -> PlanOptions {
        let trim = TrimWindow::of(
            self.trim_start_sec,
            self.trim_end_sec,
            info.duration_seconds,
        )
        .ok()
        .flatten();
        PlanOptions {
            target_mb: self.plan_target_mb(info),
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
            fixed_resolution: self.fixed_resolution,
            locked_audio_kbps: self.locked_audio_kbps,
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
    let mut plan_opts = ui_opts.to_plan_options(info);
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
    let regime = CompressionRegime::of(source_mb, plan_opts.target_mb);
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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EnqueueResult {
    Duplicate,
    Appended,
    NotRunning,
}

pub fn same_media_path(a: &Path, b: &Path) -> bool {
    if cfg!(target_os = "windows") {
        a.to_string_lossy()
            .eq_ignore_ascii_case(&b.to_string_lossy())
    } else {
        a == b
    }
}

pub fn filter_watched_candidates(found: Vec<PathBuf>, completed: &[PathBuf]) -> Vec<PathBuf> {
    let mut accepted: Vec<PathBuf> = Vec::new();
    for path in found {
        if completed.iter().any(|p| same_media_path(p, &path))
            || accepted.iter().any(|p| same_media_path(p, &path))
        {
            continue;
        }
        accepted.push(path);
    }
    accepted
}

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
                let mut idx = 0usize;
                loop {
                    let input_path = {
                        let mut guard = bg_state.lock().unwrap_or_else(|e| e.into_inner());
                        if idx >= guard.items.len() {
                            guard.running = false;
                            guard.active_index = None;
                            break;
                        }
                        if bg_cancel.is_canceled() {
                            guard.items[idx].status = ShrinkStatus::Canceled;
                            guard.items[idx].message =
                                Some(crate::i18n::tr("rust.ui.shrink.canceled_dot"));
                            idx += 1;
                            continue;
                        }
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
                    idx += 1;
                }
            })
            .ok();

        Self {
            cancel,
            state,
            decision_cv,
        }
    }

    pub fn try_enqueue(&self, path: PathBuf) -> EnqueueResult {
        let mut guard = self.state.lock().unwrap_or_else(|e| e.into_inner());
        if !guard.running || self.cancel.is_canceled() {
            return EnqueueResult::NotRunning;
        }
        if guard
            .items
            .iter()
            .any(|item| same_media_path(&item.input_path, &path))
        {
            return EnqueueResult::Duplicate;
        }
        guard.items.push(ShrinkQueueItem::new(path));
        EnqueueResult::Appended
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

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WatchNotice {
    Found(PathBuf),
    Lost(PathBuf),
}

pub struct ShrinkWatchHandle {
    folder: PathBuf,
    cancel: Cancel,
    rx: std::sync::mpsc::Receiver<WatchNotice>,
}

impl ShrinkWatchHandle {
    pub fn start(folder: PathBuf) -> Result<Self, String> {
        if !folder.is_dir() {
            return Err(folder.to_string_lossy().into_owned());
        }
        let watcher = QueueWatch::new(&folder).map_err(|e| e.to_string())?;
        Ok(Self::spawn(watcher))
    }

    #[cfg(test)]
    pub fn start_with_interval(folder: PathBuf, interval_ticks: i64) -> Result<Self, String> {
        if !folder.is_dir() {
            return Err(folder.to_string_lossy().into_owned());
        }
        let watcher =
            QueueWatch::with_interval(&folder, interval_ticks).map_err(|e| e.to_string())?;
        Ok(Self::spawn(watcher))
    }

    fn spawn(watcher: QueueWatch) -> Self {
        let folder = PathBuf::from(watcher.folder());
        let cancel = Cancel::default();
        let (tx, rx) = std::sync::mpsc::channel();
        let bg_cancel = cancel.clone();
        let lost_folder = folder.clone();
        let tx_lost = tx.clone();
        thread::Builder::new()
            .name("vidshrink-queue-watch".to_string())
            .spawn(move || {
                watcher.run(
                    &bg_cancel,
                    |path| {
                        let _ = tx.send(WatchNotice::Found(path));
                    },
                    move || {
                        let _ = tx_lost.send(WatchNotice::Lost(lost_folder));
                    },
                );
            })
            .ok();
        Self { folder, cancel, rx }
    }

    pub fn folder(&self) -> &Path {
        &self.folder
    }

    pub fn short_folder(&self) -> String {
        shorten(&self.folder.to_string_lossy(), SHORT_PATH_LENGTH)
    }

    pub fn stop(&self) {
        self.cancel.cancel();
    }

    pub fn drain(&self) -> Vec<WatchNotice> {
        let mut out = Vec::new();
        while let Ok(notice) = self.rx.try_recv() {
            out.push(notice);
        }
        out
    }
}

impl Drop for ShrinkWatchHandle {
    fn drop(&mut self) {
        self.cancel.cancel();
    }
}

pub fn shorten_watch_folder(path: &Path) -> String {
    shorten(&path.to_string_lossy(), SHORT_PATH_LENGTH)
}

pub fn preset_from_options(name: &str, opts: &ShrinkUiOptions) -> PresetProfile {
    let trimmed = name.trim().to_string();
    PresetProfile {
        id: trimmed.clone(),
        name: Some(trimmed),
        kind: PresetKind::User,
        target_mb: opts.size_capped.then_some(opts.target_mb),
        size_capped: opts.size_capped,
        intent: opts.intent,
        codec: match opts.codec {
            ShrinkCodec::H264 => CodecPreference::Compatible,
            ShrinkCodec::Av1 => CodecPreference::MaxCompression,
            _ => CodecPreference::Auto,
        },
        fill: opts.fill_policy,
        container: opts.container,
        locked_codec: match opts.codec {
            ShrinkCodec::Hevc => Some("libx265".into()),
            ShrinkCodec::Vp9 => Some("libvpx-vp9".into()),
            _ => None,
        },
        max_short_edge: opts.fixed_resolution,
        audio_kbps: opts.locked_audio_kbps,
        drop_metadata: opts.drop_metadata,
        ..PresetProfile::default()
    }
}

pub fn apply_preset_to_options(
    preset: &PresetProfile,
    opts: &mut ShrinkUiOptions,
    source_mb: Option<f64>,
) {
    let half = source_mb
        .filter(|mb| *mb > 0.0 && preset.size_capped)
        .map(|mb| vidshrink_core::sayi::yuvarla(mb / 2.0, 1));
    if let Some(mb) = preset.target_mb.or(half) {
        opts.set_target(mb);
    }
    opts.size_capped = preset.size_capped;
    opts.intent = preset.intent;
    opts.fill_policy = preset.fill;
    opts.container = preset.container;
    opts.drop_metadata = preset.drop_metadata;
    if let Some(edge) = preset
        .max_short_edge
        .filter(|edge| FIXED_RES_STEPS.contains(edge))
    {
        opts.fixed_resolution = Some(edge);
        opts.allow_resolution_drop = false;
    }
    if let Some(kbps) = preset.audio_kbps {
        opts.locked_audio_kbps = Some(nearest_audio_kbps(kbps));
    }
    opts.codec = match preset.locked_codec.as_deref() {
        Some(c) if c.eq_ignore_ascii_case("libx265") || c.eq_ignore_ascii_case("hevc") => {
            ShrinkCodec::Hevc
        }
        Some(c) if c.eq_ignore_ascii_case("libvpx-vp9") || c.eq_ignore_ascii_case("vp9") => {
            ShrinkCodec::Vp9
        }
        _ => match preset.codec {
            CodecPreference::Compatible => ShrinkCodec::H264,
            CodecPreference::MaxCompression => ShrinkCodec::Av1,
            _ => ShrinkCodec::Auto,
        },
    };
}

pub fn localize_preset_error(err: &PresetError) -> String {
    crate::i18n::tr_fmt(err.locale_key(), &[&err.detail])
}

pub fn localize_preset_store_error(err: &PresetStoreError) -> String {
    match err {
        PresetStoreError::Preset(p) => localize_preset_error(p),
        PresetStoreError::Io(io_err) => io_err.to_string(),
    }
}

pub fn load_user_presets(storage_dir: &Path) -> Result<Vec<PresetProfile>, String> {
    preset_files::load_user(storage_dir).map_err(|e| localize_preset_store_error(&e))
}

pub fn save_user_preset_in_dir(
    storage_dir: &Path,
    profile: PresetProfile,
) -> Result<Vec<PresetProfile>, String> {
    preset_files::save_user(storage_dir, profile).map_err(|e| localize_preset_store_error(&e))
}

pub fn delete_preset_in_dir(storage_dir: &Path, id: &str) -> Result<Vec<PresetProfile>, String> {
    let mut remaining = load_user_presets(storage_dir)?;
    remaining.retain(|p| !p.id.eq_ignore_ascii_case(id));
    preset_files::export(&storage_dir.join(USER_FILE), &remaining).map_err(|e| e.to_string())?;
    Ok(remaining)
}

pub fn export_presets_to_file(path: &Path, current: &[PresetProfile]) -> Result<usize, String> {
    if current.is_empty() {
        return Err(crate::i18n::tr("main.preset.export-empty"));
    }
    preset_files::export(path, current).map_err(|e| e.to_string())?;
    Ok(current.len())
}

pub fn unique_preset_profile(profile: PresetProfile, stored: &[PresetProfile]) -> PresetProfile {
    let taken = |candidate: &str| {
        presets::find(presets::built_in(), candidate).is_some()
            || stored.iter().any(|p| p.id.eq_ignore_ascii_case(candidate))
    };
    if !taken(&profile.id) {
        return profile;
    }
    let mut n = 2usize;
    while taken(&format!("{}-{n}", profile.id)) {
        n += 1;
    }
    let base_name = profile.name.clone().unwrap_or_else(|| profile.id.clone());
    PresetProfile {
        id: format!("{}-{n}", profile.id),
        name: Some(format!("{base_name} ({n})")),
        ..profile
    }
}

pub fn format_handbrake_notes(translations: &[Translation]) -> Vec<String> {
    let mut lines = Vec::new();
    for t in translations {
        let fields: Vec<_> = t
            .notes
            .iter()
            .filter(|n| n.reason != NoteReason::Structural)
            .collect();
        let carried = fields
            .iter()
            .filter(|n| n.outcome == NoteOutcome::Carried)
            .count();
        let approximated: Vec<_> = fields
            .iter()
            .filter(|n| n.outcome == NoteOutcome::Approximated)
            .copied()
            .collect();
        let dropped: Vec<_> = fields
            .iter()
            .filter(|n| n.outcome == NoteOutcome::Dropped)
            .copied()
            .collect();
        lines.push(crate::i18n::tr_fmt(
            "main.preset.import.summary",
            &[
                &t.preset_name,
                &carried.to_string(),
                &approximated.len().to_string(),
                &dropped.len().to_string(),
            ],
        ));
        for note in approximated {
            lines.push(format!(
                "{}: {}",
                note.field,
                crate::i18n::tr(&note.locale_key())
            ));
        }
        if !dropped.is_empty() {
            const MAX_DROPPED_SHOWN: usize = 6;
            let mut shown: Vec<String> = dropped
                .iter()
                .take(MAX_DROPPED_SHOWN)
                .map(|n| n.field.clone())
                .collect();
            if dropped.len() > MAX_DROPPED_SHOWN {
                let extra = dropped.len() - MAX_DROPPED_SHOWN;
                shown.push(crate::i18n::tr_fmt(
                    "rust.ui.preset.handbrake_more",
                    &[&extra.to_string()],
                ));
            }
            lines.push(crate::i18n::tr_fmt(
                "rust.ui.preset.handbrake_dropped",
                &[&shown.join(", ")],
            ));
        }
    }
    lines
}

#[derive(Debug, Clone)]
pub struct PresetImportReport {
    pub stored: Vec<PresetProfile>,
    pub imported_count: usize,
    pub lines: Vec<String>,
}

pub fn import_presets_into_dir(
    path: &Path,
    storage_dir: &Path,
) -> Result<PresetImportReport, String> {
    let mut stored = load_user_presets(storage_dir)?;
    let mut detail_lines = Vec::new();
    let incoming = match preset_files::import(path) {
        Ok(list) => list,
        Err(PresetStoreError::Preset(err)) if err.error == PresetFileError::HandBrakeFile => {
            let translations =
                preset_files::translate(path).map_err(|e| localize_preset_store_error(&e))?;
            detail_lines = format_handbrake_notes(&translations);
            translations.into_iter().map(|t| t.profile).collect()
        }
        Err(err) => return Err(localize_preset_store_error(&err)),
    };
    let imported_count = incoming.len();
    for profile in incoming {
        let unique = unique_preset_profile(profile, &stored);
        stored = presets::save(stored, unique).map_err(|e| localize_preset_error(&e))?;
    }
    preset_files::export(&storage_dir.join(USER_FILE), &stored).map_err(|e| e.to_string())?;
    let mut lines = Vec::with_capacity(1 + detail_lines.len());
    lines.push(crate::i18n::tr_fmt(
        "main.preset.imported",
        &[&imported_count.to_string()],
    ));
    lines.extend(detail_lines);
    Ok(PresetImportReport {
        stored,
        imported_count,
        lines,
    })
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

#[allow(clippy::too_many_arguments)]
pub fn unique_output_path_for_shrink(
    input: &Path,
    output_dir: Option<&Path>,
    extension: &str,
    pattern: &str,
    target_mb: Option<f64>,
    codec_name: Option<&str>,
    height: Option<i32>,
    fps: Option<f64>,
) -> PathBuf {
    if vidshrink_core::naming::SHRINK.check(pattern).is_err() {
        return unique_output_path_in(input, output_dir, extension);
    }
    let raw_stem = input
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    let source_folder = input
        .parent()
        .and_then(|p| p.file_name())
        .map(|s| s.to_string_lossy().into_owned());
    let mut info = vidshrink_core::naming::NameInfo {
        stem: &raw_stem,
        counter: Some(1),
        target_mb,
        height,
        codec: codec_name,
        date: crate::recorder::current_name_date(),
        fps,
        source_folder: source_folder.as_deref(),
        ..Default::default()
    };
    let make = |file_name: String| match output_dir {
        Some(dir) => dir.join(file_name),
        None => input.with_file_name(file_name),
    };
    if pattern.contains("{sayac}") {
        for counter in 1..=9999 {
            info.counter = Some(counter);
            let rendered = vidshrink_core::naming::SHRINK.apply(pattern, &info);
            let candidate = make(format!("{rendered}.{extension}"));
            if candidate != input && !candidate.exists() {
                return candidate;
            }
        }
    }
    let rendered = vidshrink_core::naming::SHRINK.apply(pattern, &info);
    let mut candidate = make(format!("{rendered}.{extension}"));
    let mut index = 2;
    while candidate == input || candidate.exists() {
        candidate = make(format!("{rendered}_{index}.{extension}"));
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
    mark_own(&output);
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
    let input_mb = std::fs::metadata(input_path)
        .map(|m| megabytes(m.len()))
        .unwrap_or(0.0);

    let fail_at = |msg: String, target_mb: f64| ShrinkOutcome {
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

    let fail = |msg: String| fail_at(msg, options.target_mb);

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
    let target_mb = options.plan_target_mb(&info);
    let fail = |msg: String| fail_at(msg, target_mb);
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
    let plan_options = options.to_plan_options(&info);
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
    let output = unique_output_path_for_shrink(
        &input,
        options.output_dir.as_deref(),
        extension_of(container),
        &options.output_name_pattern,
        options.size_capped.then_some(options.target_mb),
        Some(&decided.plan.codec),
        Some(decided.plan.height),
        Some(decided.plan.fps),
    );
    mark_own(&output);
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
        let info = MediaInfo {
            duration_seconds: 20.0,
            ..MediaInfo::default()
        };
        let plan_opts = opts.to_plan_options(&info);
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

    #[test]
    fn queue_watch_finds_new_file_skips_own_output_and_reports_lost_folder() {
        let dir = std::env::temp_dir().join(format!(
            "vidshrink-watch-test-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("mkdir");

        let pre_existing = dir.join("old.mp4");
        std::fs::write(&pre_existing, b"existing").expect("write old");

        let handle =
            ShrinkWatchHandle::start_with_interval(dir.clone(), 500_000).expect("start watch");

        let own_out = dir.join("video_kucult.mp4");
        mark_own(&own_out);
        std::fs::write(&own_out, b"own-output").expect("write own");

        let fresh = dir.join("incoming.mp4");
        std::fs::write(&fresh, b"fresh-clip").expect("write fresh");

        let deadline = std::time::Instant::now() + Duration::from_secs(3);
        let mut found = Vec::new();
        while std::time::Instant::now() < deadline {
            for notice in handle.drain() {
                if let WatchNotice::Found(p) = notice {
                    found.push(p);
                }
            }
            if !found.is_empty() {
                break;
            }
            thread::sleep(Duration::from_millis(30));
        }

        assert!(
            found
                .iter()
                .any(|p| p.file_name().and_then(|n| n.to_str()) == Some("incoming.mp4")),
            "fresh file should be discovered: {found:?}"
        );
        assert!(
            !found
                .iter()
                .any(|p| p.file_name().and_then(|n| n.to_str()) == Some("old.mp4")),
            "pre-existing file must not be re-queued"
        );
        assert!(
            !found
                .iter()
                .any(|p| p.file_name().and_then(|n| n.to_str()) == Some("video_kucult.mp4")),
            "own output must not be re-queued"
        );

        std::fs::remove_dir_all(&dir).expect("remove watched dir");
        let lost_deadline = std::time::Instant::now() + Duration::from_secs(3);
        let mut lost = false;
        while std::time::Instant::now() < lost_deadline {
            for notice in handle.drain() {
                if matches!(notice, WatchNotice::Lost(_)) {
                    lost = true;
                }
            }
            if lost {
                break;
            }
            thread::sleep(Duration::from_millis(30));
        }
        assert!(
            lost,
            "disappearing watched folder must emit WatchNotice::Lost"
        );
    }

    #[test]
    fn user_presets_save_apply_export_import_handbrake_and_preserve_on_corrupt() {
        let dir = std::env::temp_dir().join(format!(
            "vidshrink-preset-test-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("mkdir");

        let opts = ShrinkUiOptions {
            target_mb: 14.0,
            codec: ShrinkCodec::Hevc,
            intent: Intent::Archive,
            fill_policy: FillPolicy::QualityCeiling,
            container: Some(OutputContainer::Mkv),
            drop_metadata: true,
            ..ShrinkUiOptions::default()
        };
        let profile = preset_from_options("Klip Profilim", &opts);
        let saved = save_user_preset_in_dir(&dir, profile).expect("save user preset");
        assert_eq!(saved.len(), 1);
        assert_eq!(saved[0].id, "Klip Profilim");

        let mut applied = ShrinkUiOptions::default();
        apply_preset_to_options(&saved[0], &mut applied, None);
        assert!((applied.target_mb - 14.0).abs() < 0.01);
        assert_eq!(applied.codec, ShrinkCodec::Hevc);
        assert_eq!(applied.intent, Intent::Archive);
        assert_eq!(applied.fill_policy, FillPolicy::QualityCeiling);
        assert_eq!(applied.container, Some(OutputContainer::Mkv));
        assert!(applied.drop_metadata);

        let export_path = dir.join("exported.json");
        assert_eq!(
            export_presets_to_file(&export_path, &saved).expect("export"),
            1
        );

        let corrupt_path = dir.join("corrupt.json");
        std::fs::write(&corrupt_path, "{ not valid json").expect("write corrupt");
        assert!(
            import_presets_into_dir(&corrupt_path, &dir).is_err(),
            "corrupt file must fail"
        );
        let still_there = load_user_presets(&dir).expect("reload after corrupt");
        assert_eq!(still_there.len(), 1);
        assert_eq!(still_there[0].id, "Klip Profilim");

        let hb_path = dir.join("handbrake.json");
        std::fs::write(
            &hb_path,
            r#"{
                "PresetList": [{
                    "PresetName": "Discord 10 MB H264",
                    "FileFormat": "av_mp4",
                    "VideoEncoder": "x264",
                    "VideoQualitySlider": 22.0,
                    "PictureDeblock": 5
                }]
            }"#,
        )
        .expect("write hb");
        let report = import_presets_into_dir(&hb_path, &dir).expect("import hb");
        assert_eq!(report.imported_count, 1);
        assert_eq!(report.stored.len(), 2);
        let joined = report.lines.join("\n");
        assert!(
            joined.contains("Discord") && joined.contains("H264"),
            "{joined}"
        );
        assert!(joined.contains("VideoEncoder"), "{joined}");
        assert!(joined.contains("VideoQualitySlider"), "{joined}");
        assert!(joined.contains("PictureDeblock"), "{joined}");

        let after_del = delete_preset_in_dir(&dir, "Klip Profilim").expect("del");
        assert_eq!(after_del.len(), 1);
        assert_eq!(load_user_presets(&dir).expect("reload").len(), 1);

        let broken = dir.join("bozuk");
        std::fs::create_dir_all(&broken).expect("mkdir");
        let store = broken.join(USER_FILE);
        std::fs::write(&store, "{ yarim").expect("write broken store");
        assert!(import_presets_into_dir(&export_path, &broken).is_err());
        assert!(delete_preset_in_dir(&broken, "Klip Profilim").is_err());
        assert_eq!(
            std::fs::read_to_string(&store).expect("read store"),
            "{ yarim"
        );

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn watched_enqueue_appends_during_run_skips_duplicates_and_completed() {
        let a = PathBuf::from("watch/clip_a.mp4");
        let b = PathBuf::from("watch/clip_b.mp4");
        let mut running_item = ShrinkQueueItem::new(a.clone());
        running_item.status = ShrinkStatus::Running;
        let state = Arc::new(Mutex::new(ShrinkJobState {
            running: true,
            active_index: Some(0),
            items: vec![running_item],
            progress: None,
            outcome: None,
            overshoot: None,
            overshoot_decision: None,
        }));
        let handle = ShrinkBatchHandle {
            cancel: Cancel::default(),
            state: Arc::clone(&state),
            decision_cv: Arc::new(Condvar::new()),
        };

        assert_eq!(handle.try_enqueue(a.clone()), EnqueueResult::Duplicate);
        assert_eq!(handle.try_enqueue(b.clone()), EnqueueResult::Appended);
        assert_eq!(handle.try_enqueue(b.clone()), EnqueueResult::Duplicate);
        assert_eq!(handle.snapshot().2.len(), 2);

        state.lock().unwrap_or_else(|e| e.into_inner()).running = false;
        assert_eq!(
            handle.try_enqueue(PathBuf::from("watch/clip_c.mp4")),
            EnqueueResult::NotRunning
        );

        let filtered = filter_watched_candidates(
            vec![
                a.clone(),
                b.clone(),
                b.clone(),
                PathBuf::from("watch/clip_c.mp4"),
            ],
            std::slice::from_ref(&a),
        );
        assert_eq!(filtered, vec![b, PathBuf::from("watch/clip_c.mp4")]);
    }

    #[test]
    fn uncapped_preset_plans_to_the_quality_ceiling() {
        assert_eq!(nearest_audio_kbps(150), 160);
        assert_eq!(nearest_audio_kbps(112), 128);

        let uncapped = PresetProfile {
            id: "HandBrake".to_string(),
            name: Some("HandBrake".to_string()),
            target_mb: None,
            size_capped: false,
            audio_kbps: Some(150),
            max_short_edge: Some(720),
            ..PresetProfile::default()
        };
        let mut opts = ShrinkUiOptions {
            target_mb: 18.0,
            ..ShrinkUiOptions::default()
        };
        apply_preset_to_options(&uncapped, &mut opts, Some(40.0));
        assert_eq!(opts.target_mb, 18.0);
        assert_eq!(opts.locked_audio_kbps, Some(160));
        assert_eq!(opts.fixed_resolution, Some(720));
        assert!(!opts.allow_resolution_drop);
        assert!(!opts.size_capped);

        let info = MediaInfo {
            duration_seconds: 60.0,
            file_size_bytes: 40 * 1024 * 1024,
            ..MediaInfo::default()
        };
        let plan_opts = opts.to_plan_options(&info);
        assert_eq!(
            plan_opts.target_mb,
            calculator::quality_ceiling_target_mb(&info)
        );
        assert!(plan_opts.target_mb > opts.target_mb);
        assert_eq!(plan_opts.locked_audio_kbps, Some(160));
        assert_eq!(plan_opts.fixed_resolution, Some(720));

        let saved = preset_from_options("My Audio", &opts);
        assert_eq!(saved.audio_kbps, Some(160));
        assert_eq!(saved.max_short_edge, Some(720));
        assert_eq!((saved.target_mb, saved.size_capped), (None, false));

        opts.set_target(12.0);
        assert!(opts.size_capped);
        assert_eq!(opts.to_plan_options(&info).target_mb, 12.0);

        let half = PresetProfile {
            id: "half".to_string(),
            target_mb: None,
            size_capped: true,
            ..PresetProfile::default()
        };
        apply_preset_to_options(&half, &mut opts, Some(40.5));
        assert_eq!((opts.target_mb, opts.size_capped), (20.2, true));
    }

    #[test]
    fn shrink_output_path_uses_naming_pattern_and_avoids_overwrite() {
        let dir = temp_dir("naming-pattern");
        let input = dir.join("tatil.mp4");
        std::fs::write(&input, b"src").expect("write input");

        let out1 = unique_output_path_for_shrink(
            &input,
            Some(&dir),
            "mp4",
            "{ad}_{hedef}_{kodek}",
            Some(10.0),
            Some("libx264"),
            Some(1080),
            Some(30.0),
        );
        let name1 = out1.file_name().unwrap().to_string_lossy().into_owned();
        assert_eq!(name1, "tatil_10mb_h264.mp4");

        std::fs::write(&out1, b"existing").expect("write existing");
        let out2 = unique_output_path_for_shrink(
            &input,
            Some(&dir),
            "mp4",
            "{ad}_{hedef}_{kodek}",
            Some(10.0),
            Some("libx264"),
            Some(1080),
            Some(30.0),
        );
        let name2 = out2.file_name().unwrap().to_string_lossy().into_owned();
        assert_eq!(name2, "tatil_10mb_h264_2.mp4");

        let numbered = || {
            unique_output_path_for_shrink(
                &input,
                Some(&dir),
                "mp4",
                "{ad}_{sayac}",
                Some(10.0),
                None,
                None,
                None,
            )
        };
        assert_eq!(numbered(), dir.join("tatil_001.mp4"));
        std::fs::write(numbered(), b"existing").expect("write existing");
        assert_eq!(numbered(), dir.join("tatil_002.mp4"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
