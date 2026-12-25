use super::filters::{CropRect, VideoFilterOptions};
use super::streams::StreamPlan;
use super::trim::TrimWindow;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum EncodeMode {
    #[serde(rename = "crf", alias = "Crf")]
    Crf,
    #[serde(rename = "2pass", alias = "TwoPass")]
    TwoPass,
    #[serde(rename = "passthrough", alias = "PassThrough")]
    PassThrough,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Intent {
    Archive,
    Sharing,
    SocialMedia,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum CodecPreference {
    Compatible,
    MaxCompression,
    Fast,
    Auto,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum HdrPolicy {
    Preserve,
    TonemapToSdr,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum AudioChannelOverride {
    Auto,
    Stereo,
    Mono,
    None,
    Source,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum AudioCodecChoice {
    Auto,
    Aac,
    Ac3,
    Eac3,
    Flac,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum EncoderPathOverride {
    Auto,
    Software,
    Hardware,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum EncoderFallbackCause {
    NotInBuild,
    NotMeasured,
    #[default]
    NotWorking,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum FrameRateMode {
    #[default]
    Auto,
    Constant,
    Peak,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum EncodePriority {
    #[default]
    Normal,
    BelowNormal,
    Low,
    AboveNormal,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReasonCode {
    ResolutionScaled,
    FrameRateReduced,
    ResolutionRestoredAtCeiling,
    BudgetExceedsCeiling,
    BudgetBelowCeilingTwoPass,
    PredictedQualityMeasured,
    PredictedQualityEstimated,
    RetryScaled,
    EncoderFallback,
    HdrTonemapped,
    FillCrfLowered,
    FillTwoPassBandCenter,
    FillTwoPassBandTooNarrowForCrf,
    HardwareBitrateBias,
    SourceAlreadyUnderTarget,
    TargetCappedToSource,
    ManualModeOverride,
    ManualCrfOverride,
    ManualPresetOverride,
    ManualTuneOverride,
    ManualCrfClamped,
    ManualModeSupersededByCrf,
    ManualPresetFirstPassRelaxed,
    ManualAudioBitrateOverride,
    ManualAudioBitrateUnmet,
    ManualAudioBitrateSupersededByChannels,
    ManualAudioChannelsOverride,
    ManualAudioChannelsUnmet,
    ManualMinResolutionOverride,
    ManualMinResolutionUnmet,
    ManualMinFpsOverride,
    ManualMinFpsUnmet,
    ManualEncoderPathOverride,
    ManualEncoderPathUnmet,
    ManualEncoderPathSupersededByCodec,
    ManualOverrideDroppedOnPassThrough,
    DarkContentHevc,
    HdrDynamicMetadataDropped,
    Vp9CrfUnmeasuredTwoPass,
    Hdr10PlusRoutedToX265,
    Hdr10PlusNotCarriedOnSvtAv1,
    Hdr10PlusDroppedInCut,
    NoQualityScaleBitrate,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ReasonNote {
    pub code: ReasonCode,
    pub width: i32,
    pub height: i32,
    pub fps: f64,
    pub scale_percent: f64,
    pub crf: f64,
    pub budget_crf: f64,
    pub mb: f64,
    pub target_mb: f64,
    pub audio_mb: f64,
    pub factor: f64,
    pub score: f64,
    pub bppf: f64,
    pub detail_exponent: f64,
    pub requested_codec: Option<String>,
    pub fallback_codec: Option<String>,
    pub band_lower_mb: f64,
    pub fallback_cause: EncoderFallbackCause,
    pub manual_override_value: Option<String>,
    pub engine_would_have_chosen: Option<String>,
}

impl ReasonNote {
    pub fn new(code: ReasonCode) -> Self {
        Self {
            code,
            width: 0,
            height: 0,
            fps: 0.0,
            scale_percent: 0.0,
            crf: 0.0,
            budget_crf: 0.0,
            mb: 0.0,
            target_mb: 0.0,
            audio_mb: 0.0,
            factor: 0.0,
            score: 0.0,
            bppf: 0.0,
            detail_exponent: 0.0,
            requested_codec: None,
            fallback_codec: None,
            band_lower_mb: 0.0,
            fallback_cause: EncoderFallbackCause::default(),
            manual_override_value: None,
            engine_would_have_chosen: None,
        }
    }

    pub fn manual(
        code: ReasonCode,
        value: impl Into<String>,
        engine: impl Into<Option<String>>,
    ) -> Self {
        Self {
            manual_override_value: Some(value.into()),
            engine_would_have_chosen: engine.into(),
            ..Self::new(code)
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DiscSource {
    pub title: i32,
    pub angle: Option<i32>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct EncodePlan {
    pub codec: String,
    pub mode: EncodeMode,
    pub video_bitrate_k: i32,
    pub crf: Option<i32>,
    pub audio_codec: Option<String>,
    pub audio_bitrate_k: i32,
    pub audio_channels: Option<i32>,
    pub width: i32,
    pub height: i32,
    pub fps: f64,
    pub preset: String,
    pub tune: Option<String>,
    pub pixel_format: String,
    pub hdr_video_filter: Option<String>,
    pub hdr_color_args: Vec<String>,
    pub dolby_vision_carried: bool,
    pub hdr10_plus_bridge: bool,
    pub hdr10_plus_metadata_path: Option<String>,
    pub cover_attachment_path: Option<String>,
    pub filters: VideoFilterOptions,
    pub suggested_crop: Option<CropRect>,
    pub frame_rate: FrameRateMode,
    pub frame_rate_ceiling: Option<f64>,
    pub encoder_threads: Option<i32>,
    pub priority: EncodePriority,
    pub extra_args: Vec<String>,
    pub reason_codes: Vec<ReasonNote>,
    pub turbo_first_pass: bool,
    pub streams: Option<StreamPlan>,
    pub disc: Option<DiscSource>,
    pub trim: Option<TrimWindow>,
    pub codec_not_measured: bool,
    pub bitrate_bias: f64,
    pub effective_target_mb: Option<f64>,
    pub layout_step_min_height: Option<i32>,
    pub peak_equals_rate: bool,
}

impl Default for EncodePlan {
    fn default() -> Self {
        Self {
            codec: "libx264".into(),
            mode: EncodeMode::TwoPass,
            video_bitrate_k: 0,
            crf: None,
            audio_codec: Some("aac".into()),
            audio_bitrate_k: 128,
            audio_channels: None,
            width: 0,
            height: 0,
            fps: 0.0,
            preset: "slow".into(),
            tune: None,
            pixel_format: "yuv420p".into(),
            hdr_video_filter: None,
            hdr_color_args: Vec::new(),
            dolby_vision_carried: false,
            hdr10_plus_bridge: false,
            hdr10_plus_metadata_path: None,
            cover_attachment_path: None,
            filters: VideoFilterOptions::default(),
            suggested_crop: None,
            frame_rate: FrameRateMode::Auto,
            frame_rate_ceiling: None,
            encoder_threads: None,
            priority: EncodePriority::Normal,
            extra_args: Vec::new(),
            reason_codes: Vec::new(),
            turbo_first_pass: false,
            streams: None,
            disc: None,
            trim: None,
            codec_not_measured: false,
            bitrate_bias: 1.0,
            effective_target_mb: None,
            layout_step_min_height: None,
            peak_equals_rate: false,
        }
    }
}

impl EncodePlan {
    pub fn non_video_k(&self) -> f64 {
        self.streams
            .as_ref()
            .map_or(f64::from(self.audio_bitrate_k), |s| s.side_k)
    }

    pub fn effective_duration_seconds(&self, source_duration_seconds: f64) -> f64 {
        self.trim
            .map_or(source_duration_seconds, |t| t.duration_seconds())
    }

    pub fn stops_short_of_band_on_purpose(&self) -> bool {
        self.mode == EncodeMode::Crf
            && !self.reason_codes.is_empty()
            && !self.reason_codes.iter().any(|note| {
                matches!(
                    note.code,
                    ReasonCode::FillCrfLowered
                        | ReasonCode::FillTwoPassBandCenter
                        | ReasonCode::FillTwoPassBandTooNarrowForCrf
                )
            })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EncoderProbeState {
    Working,
    NotWorking,
    Unmeasured,
}

pub trait EncoderAvailability {
    fn has_encoder(&self, name: &str) -> bool;
    fn works_as_encoder(&self, codec: &str) -> bool;
    fn encoder_state(&self, _codec: &str) -> EncoderProbeState {
        EncoderProbeState::Unmeasured
    }
    fn supports_encoder_option(&self, _codec: &str, _option: &str, _value: &str) -> bool {
        false
    }
    fn hdr10_pixel_format(&self, _codec: &str) -> Option<String> {
        None
    }
    fn hdr10_state(&self, _codec: &str) -> Option<EncoderProbeState> {
        None
    }
}
