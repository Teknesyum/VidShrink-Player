use serde::{Deserialize, Serialize};
use vidshrink_core::sayi::{bicim, yuvarla};

use crate::{HostPlatform, audio::AudioCapturePlan};

pub const DEFAULT_FPS: i32 = 30;
pub const DEFAULT_VIDEO_CODEC: &str = "libx264";
pub const DEFAULT_AUDIO_CODEC: &str = "aac";
pub const DEFAULT_PRESET: &str = "veryfast";
pub const DEFAULT_QUALITY: f64 = 23.0;
pub const DEFAULT_KEYFRAME_SECONDS: i32 = 2;
pub const DEFAULT_PIXEL_FORMAT: &str = "yuv420p";
pub const TICKS_PER_SECOND: i64 = 10_000_000;

#[derive(Debug, Deserialize, Serialize)]
#[serde(remote = "HostPlatform")]
enum Platform {
    Windows,
    #[serde(rename = "MacOs")]
    MacOs,
    Linux,
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
pub enum RecorderTargetKind {
    #[default]
    Screen,
    Window,
    Region,
    AudioOnly,
    Device,
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
pub enum RecorderContainer {
    #[default]
    Mp4,
    Mkv,
    Mov,
    Gif,
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
pub enum RecorderRateControl {
    #[default]
    Quality,
    Bitrate,
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
pub enum RecorderFrameRateMode {
    #[default]
    Auto,
    Constant,
    Variable,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RecorderRegion {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RecorderScale {
    pub width: i32,
    pub height: i32,
}

#[derive(Debug, Clone, Copy, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ScreenBounds {
    pub index: i32,
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
pub enum RecorderCapture {
    #[default]
    Gdigrab,
    Ddagrab,
}

#[derive(Debug, Clone, Copy, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DdaOutput {
    pub index: i32,
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
    #[serde(default)]
    pub hdr: bool,
    pub display: Option<DdaDisplayInfo>,
    pub sdr_white_nits: Option<f64>,
}

#[derive(Debug, Clone, Copy, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DdaDisplayInfo {
    pub red_x: f64,
    pub red_y: f64,
    pub green_x: f64,
    pub green_y: f64,
    pub blue_x: f64,
    pub blue_y: f64,
    pub white_x: f64,
    pub white_y: f64,
    pub min_nits: f64,
    pub max_nits: f64,
    pub max_full_frame_nits: f64,
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
pub enum DdagrabFallback {
    #[default]
    None,
    Unavailable,
    NoOutputs,
    NoWindowRect,
    OutsideOneOutput,
}

#[derive(Debug, Default, Clone, Copy, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RecorderSplit {
    pub duration_ticks: Option<i64>,
    pub megabytes: Option<f64>,
}

impl RecorderSplit {
    pub fn is_set(self) -> bool {
        self.duration_ticks.is_some() || self.megabytes.is_some()
    }
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", default)]
pub struct RecorderRequest {
    #[serde(with = "Platform")]
    pub platform: HostPlatform,
    pub target: RecorderTargetKind,
    pub fps: i32,
    pub show_cursor: bool,
    pub show_clicks: bool,
    pub screen_index: i32,
    pub screens: Vec<ScreenBounds>,
    pub display: Option<String>,
    pub window_title: Option<String>,
    pub window_id: Option<String>,
    pub window_region: Option<RecorderRegion>,
    pub privacy_masks: Vec<RecorderRegion>,
    pub capture: RecorderCapture,
    pub dda_outputs: Vec<DdaOutput>,
    pub hdr_to_sdr: bool,
    pub can_tonemap: bool,
    pub gif_capture: bool,
    pub capture_fallback: DdagrabFallback,
    pub region: Option<RecorderRegion>,
    pub container: RecorderContainer,
    pub video_codec: String,
    pub audio_codec: String,
    pub preset: String,
    pub rate_control: RecorderRateControl,
    pub quality: f64,
    pub bitrate_kbps: Option<i32>,
    pub max_bitrate_kbps: Option<i32>,
    pub buffer_kbits: Option<i32>,
    pub keyframe_seconds: i32,
    pub profile: Option<String>,
    pub tune: Option<String>,
    pub frame_rate_mode: RecorderFrameRateMode,
    pub scale: Option<RecorderScale>,
    pub pixel_format: String,
    pub color_space: Option<String>,
    pub color_range: Option<String>,
    pub max_duration_ticks: Option<i64>,
    pub max_megabytes: Option<f64>,
    pub split: Option<RecorderSplit>,
    pub audio: Option<AudioCapturePlan>,
    pub webcam: Option<RecorderWebcam>,
    pub device: Option<String>,
    pub device_mode: Option<CameraMode>,
    pub frame_path: Option<String>,
    pub preview_path: Option<String>,
}

impl Default for RecorderRequest {
    fn default() -> Self {
        Self {
            platform: HostPlatform::Windows,
            target: RecorderTargetKind::Screen,
            fps: DEFAULT_FPS,
            show_cursor: true,
            show_clicks: false,
            screen_index: 0,
            screens: Vec::new(),
            display: None,
            window_title: None,
            window_id: None,
            window_region: None,
            privacy_masks: Vec::new(),
            capture: RecorderCapture::Gdigrab,
            dda_outputs: Vec::new(),
            hdr_to_sdr: false,
            can_tonemap: true,
            gif_capture: false,
            capture_fallback: DdagrabFallback::None,
            region: None,
            container: RecorderContainer::Mp4,
            video_codec: DEFAULT_VIDEO_CODEC.into(),
            audio_codec: DEFAULT_AUDIO_CODEC.into(),
            preset: DEFAULT_PRESET.into(),
            rate_control: RecorderRateControl::Quality,
            quality: DEFAULT_QUALITY,
            bitrate_kbps: None,
            max_bitrate_kbps: None,
            buffer_kbits: None,
            keyframe_seconds: DEFAULT_KEYFRAME_SECONDS,
            profile: None,
            tune: None,
            frame_rate_mode: RecorderFrameRateMode::Auto,
            scale: None,
            pixel_format: DEFAULT_PIXEL_FORMAT.into(),
            color_space: None,
            color_range: None,
            max_duration_ticks: None,
            max_megabytes: None,
            split: None,
            audio: None,
            webcam: None,
            device: None,
            device_mode: None,
            frame_path: None,
            preview_path: None,
        }
    }
}

#[derive(Debug, Default, Clone, Copy, Deserialize, Serialize)]
pub enum WebcamCorner {
    #[default]
    BottomRight,
    BottomLeft,
    TopRight,
    TopLeft,
}

#[derive(Debug, Default, Clone, Copy, Deserialize, Serialize)]
pub enum WebcamBackground {
    #[default]
    Keep,
    Static,
    Green,
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
pub enum WebcamShape {
    #[default]
    Rectangle,
    Rounded,
    Circle,
}

#[derive(Debug, Clone, Copy, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WebcamPlacement {
    pub x: f64,
    pub y: f64,
    pub size: f64,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RecorderWebcam {
    pub device: String,
    pub width: i32,
    #[serde(default)]
    pub corner: WebcamCorner,
    #[serde(default)]
    pub background: WebcamBackground,
    #[serde(default)]
    pub shape: WebcamShape,
    #[serde(default)]
    pub mirror: bool,
    pub placement: Option<WebcamPlacement>,
}

#[derive(Debug, Clone, Copy, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CameraMode {
    pub width: i32,
    pub height: i32,
    pub fps: f64,
}

impl CameraMode {
    pub fn is_valid(self) -> bool {
        self.width > 0 && self.height > 0 && self.fps > 0.0 && self.fps.is_finite()
    }

    pub fn size(self) -> String {
        format!("{}x{}", self.width, self.height)
    }

    pub fn frame_rate_argument(self) -> String {
        let units = TICKS_PER_SECOND as f64;
        let interval = yuvarla(units / self.fps, 0) as i64;
        bicim(units / (interval as f64 + 0.5), "0.######")
    }
}
