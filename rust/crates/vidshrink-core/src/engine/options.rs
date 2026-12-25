use serde::{Deserialize, Serialize};

use super::filters::{CropRect, VideoFilterOptions};
use super::plan::{
    AudioChannelOverride, AudioCodecChoice, CodecPreference, EncodeMode, EncodePriority,
    EncoderPathOverride, FrameRateMode, HdrPolicy, Intent,
};
use super::strategy::{CompressionRegime, SpeedMode};
use super::streams::{ExternalAudio, ExternalSubtitle, OutputContainer};
use super::trim::TrimWindow;

pub const DEFAULT_MODULUS: i32 = 2;

pub fn modulus(value: i32, modulus: i32) -> i32 {
    let modulus = if modulus < 2 {
        DEFAULT_MODULUS
    } else {
        modulus
    };
    if value <= modulus {
        modulus
    } else {
        value - value % modulus
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum FillPolicy {
    #[default]
    FillTarget,
    QualityCeiling,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct PlanOptions {
    pub target_mb: f64,
    pub intent: Intent,
    pub codec: CodecPreference,
    pub allow_resolution_drop: bool,
    pub allow_fps_drop: bool,
    pub hdr_policy: HdrPolicy,
    pub fill_policy: FillPolicy,
    pub speed_mode: SpeedMode,
    pub scale_modulus: i32,
    pub locked_codec: Option<String>,
    pub trim: Option<TrimWindow>,
    pub locked_mode: Option<EncodeMode>,
    pub locked_crf: Option<f64>,
    pub locked_preset: Option<String>,
    pub locked_tune: Option<String>,
    pub locked_audio_kbps: Option<i32>,
    pub audio_channels: AudioChannelOverride,
    pub audio_codec: AudioCodecChoice,
    pub min_resolution_height: Option<i32>,
    pub fixed_resolution: Option<i32>,
    pub min_fps: Option<f64>,
    pub encoder_path: EncoderPathOverride,
    pub keep_all_tracks: bool,
    pub platform_delivery: bool,
    pub delivered_container: Option<OutputContainer>,
    pub preferred_language: Option<String>,
    pub filters: VideoFilterOptions,
    pub detected_crop: Option<CropRect>,
    pub audio_loudnorm: bool,
    pub audio_denoise: bool,
    pub audio_gain_db: Option<f64>,
    pub external_subtitles: Vec<ExternalSubtitle>,
    pub external_audio: Option<ExternalAudio>,
    pub drop_metadata: bool,
    pub subtitle_languages: Vec<String>,
    pub first_subtitle_only: bool,
    pub frame_rate: FrameRateMode,
    pub max_fps: Option<f64>,
    pub encoder_threads: Option<i32>,
    pub priority: EncodePriority,
    pub audio_sample_rate: Option<i32>,
    pub audio_drc_scale: Option<f64>,
}

impl Default for PlanOptions {
    fn default() -> Self {
        Self {
            target_mb: 25.0,
            intent: Intent::Sharing,
            codec: CodecPreference::Compatible,
            allow_resolution_drop: true,
            allow_fps_drop: true,
            hdr_policy: HdrPolicy::Preserve,
            fill_policy: FillPolicy::FillTarget,
            speed_mode: SpeedMode::Quality,
            scale_modulus: DEFAULT_MODULUS,
            locked_codec: None,
            trim: None,
            locked_mode: None,
            locked_crf: None,
            locked_preset: None,
            locked_tune: None,
            locked_audio_kbps: None,
            audio_channels: AudioChannelOverride::Auto,
            audio_codec: AudioCodecChoice::Auto,
            min_resolution_height: None,
            fixed_resolution: None,
            min_fps: None,
            encoder_path: EncoderPathOverride::Auto,
            keep_all_tracks: false,
            platform_delivery: false,
            delivered_container: None,
            preferred_language: None,
            filters: VideoFilterOptions::default(),
            detected_crop: None,
            audio_loudnorm: false,
            audio_denoise: false,
            audio_gain_db: None,
            external_subtitles: Vec::new(),
            external_audio: None,
            drop_metadata: false,
            subtitle_languages: Vec::new(),
            first_subtitle_only: false,
            frame_rate: FrameRateMode::Auto,
            max_fps: None,
            encoder_threads: None,
            priority: EncodePriority::Normal,
            audio_sample_rate: None,
            audio_drc_scale: None,
        }
    }
}

impl PlanOptions {
    pub fn with_target(&self, target_mb: f64) -> Self {
        Self {
            target_mb,
            ..self.clone()
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FillBand {
    pub lower_mb: f64,
    pub hard_floor_mb: f64,
    pub upper_mb: f64,
}

impl FillBand {
    pub fn of(target_mb: f64) -> Self {
        let (lower, floor) = if target_mb >= 50.0 {
            (0.972, 0.944)
        } else if target_mb >= 10.0 {
            (0.95, 0.90)
        } else {
            (0.92, 0.85)
        };
        Self {
            lower_mb: target_mb * lower,
            hard_floor_mb: target_mb * floor,
            upper_mb: target_mb,
        }
    }

    pub fn center_mb(&self) -> f64 {
        (self.lower_mb + self.upper_mb) / 2.0
    }

    pub fn relative_width(&self) -> f64 {
        if self.upper_mb <= 0.0 {
            0.0
        } else {
            (self.upper_mb - self.lower_mb) / self.upper_mb
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AdviceCode {
    BudgetIsGenerous,
    QualityCeilingReached,
    CodecUpgradeRecommended,
    HardwareCodecCostsQuality,
    ResolutionReduced,
    FrameRateReduced,
    AudioReduced,
    AudioMono,
    TargetEnforcedTwoPass,
    ExtremeRatioWarning,
    ContentIsSimple,
    ContentIsComplex,
    ScaleSavesLittle,
    ScaleSavesMuch,
    TargetBelowCodecFloor,
    FrameRateCutForFloor,
    MotionCutIsCheap,
    MotionCutIsExpensive,
    EncoderFallback,
    HdrTonemapped,
}

#[derive(Debug, Clone, PartialEq)]
pub struct StrategyAdvice {
    pub regime: CompressionRegime,
    pub ratio: f64,
    pub suggested_codec: String,
    pub suggested_preference: CodecPreference,
    pub predicted_quality: f64,
    pub notes: Vec<AdviceCode>,
}
