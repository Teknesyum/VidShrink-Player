use serde::{Deserialize, Serialize};

use crate::*;

pub const FRAME_RATES: [i32; 4] = [24, 30, 60, 120];
pub const HARDWARE_CODECS: [&str; 3] = ["h264_nvenc", "h264_qsv", "h264_amf"];
pub const SOFTWARE_CODEC: &str = DEFAULT_VIDEO_CODEC;
pub const MAX_CANDIDATES: usize = 4;
pub const FALLBACK_FPS: i32 = DEFAULT_FPS;
pub const GDIGRAB_MAX_FPS: i32 = 30;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
pub enum RecorderAutoNote {
    HardwareEncoderChosen,
    SoftwareEncoderFallback,
    FpsFollowsRefreshRate,
    FpsSteppedDown,
    ResolutionKept,
    ResolutionHalved,
    ContainerSurvivesKill,
    PresetFollowsEncoder,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RecorderMachine {
    pub capture_width: i32,
    pub capture_height: i32,
    pub refresh_hz: f64,
    pub cpu_cores: i32,
    pub working_encoders: Vec<String>,
    #[serde(default)]
    pub max_capture_fps: i32,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RecorderAutoChoice {
    pub container: RecorderContainer,
    pub video_codec: String,
    pub preset: String,
    pub fps: i32,
    pub scale: Option<RecorderScale>,
    pub quality: f64,
    pub keyframe_seconds: i32,
    pub pixel_format: String,
    pub notes: Vec<RecorderAutoNote>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
pub enum RecorderBudgetVerdict {
    NotRequested,
    Invalid,
    TooSmall,
    Usable,
}

#[derive(Debug, Clone, Copy, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RecorderBudget {
    pub verdict: RecorderBudgetVerdict,
    pub video_kbps: i32,
}

impl RecorderBudget {
    pub const AUDIO_KBPS: i32 = 160;
    pub const MINIMUM_VIDEO_KBPS: i32 = 200;

    pub fn from(megabytes: Option<f64>, seconds: Option<i32>, audio_tracks: i32) -> Self {
        use RecorderBudgetVerdict::*;
        let (verdict, video_kbps) = match (megabytes, seconds) {
            (Some(mb), Some(seconds))
                if mb.is_finite() && mb > 0.0 && seconds > 0 && audio_tracks >= 0 =>
            {
                let video = (mb * 8000.0 / f64::from(seconds)
                    - f64::from(Self::AUDIO_KBPS) * f64::from(audio_tracks))
                .floor();
                if video < f64::from(Self::MINIMUM_VIDEO_KBPS) || video > f64::from(i32::MAX) {
                    (TooSmall, 0)
                } else {
                    (Usable, video as i32)
                }
            }
            (Some(_), Some(_)) => (Invalid, 0),
            _ => (NotRequested, 0),
        };
        Self {
            verdict,
            video_kbps,
        }
    }
}

pub fn preset_for(codec: &str) -> &'static str {
    let codec = codec.to_ascii_lowercase();
    if codec.contains("nvenc") {
        "p4"
    } else if codec.contains("amf") {
        "speed"
    } else if codec.contains("qsv") {
        "veryfast"
    } else {
        DEFAULT_PRESET
    }
}

pub fn fps_for(refresh_hz: f64) -> i32 {
    if refresh_hz.is_nan() || refresh_hz <= 0.0 {
        return FALLBACK_FPS;
    }
    FRAME_RATES
        .into_iter()
        .rfind(|&step| f64::from(step) <= refresh_hz + 0.5)
        .unwrap_or(FRAME_RATES[0])
}

pub fn step_down(fps: i32) -> Option<i32> {
    FRAME_RATES.into_iter().rfind(|&step| step < fps)
}

pub fn halved(width: i32, height: i32) -> Option<RecorderScale> {
    let width = width / 2 / 2 * 2;
    let height = height / 2 / 2 * 2;
    (width >= 2 && height >= 2).then_some(RecorderScale { width, height })
}

pub fn codec_for(working: &[String]) -> &'static str {
    HARDWARE_CODECS
        .into_iter()
        .find(|preferred| {
            working
                .iter()
                .any(|codec| codec.eq_ignore_ascii_case(preferred))
        })
        .unwrap_or(SOFTWARE_CODEC)
}

pub fn candidates(machine: &RecorderMachine) -> Vec<RecorderAutoChoice> {
    use RecorderAutoNote::*;
    let codec = codec_for(&machine.working_encoders);
    let refresh = fps_for(machine.refresh_hz);
    let fps = if machine.max_capture_fps > 0 && refresh > machine.max_capture_fps {
        fps_for(f64::from(machine.max_capture_fps))
    } else {
        refresh
    };
    let slower = step_down(fps);
    let half = halved(machine.capture_width, machine.capture_height);
    let ladder = [
        Some((fps, None)),
        slower.map(|rate| (rate, None)),
        half.map(|scale| (fps, Some(scale))),
        slower.zip(half).map(|(rate, scale)| (rate, Some(scale))),
    ];

    ladder
        .into_iter()
        .flatten()
        .take(MAX_CANDIDATES)
        .map(|(rate, scale)| RecorderAutoChoice {
            container: RecorderContainer::Mkv,
            video_codec: codec.into(),
            preset: preset_for(codec).into(),
            fps: rate,
            scale,
            quality: DEFAULT_QUALITY,
            keyframe_seconds: DEFAULT_KEYFRAME_SECONDS,
            pixel_format: DEFAULT_PIXEL_FORMAT.into(),
            notes: vec![
                if codec == SOFTWARE_CODEC {
                    SoftwareEncoderFallback
                } else {
                    HardwareEncoderChosen
                },
                PresetFollowsEncoder,
                ContainerSurvivesKill,
                if rate == refresh {
                    FpsFollowsRefreshRate
                } else {
                    FpsSteppedDown
                },
                if scale.is_some() {
                    ResolutionHalved
                } else {
                    ResolutionKept
                },
            ],
        })
        .collect()
}

pub fn apply(mut request: RecorderRequest, choice: &RecorderAutoChoice) -> RecorderRequest {
    request.container = choice.container;
    request.video_codec.clone_from(&choice.video_codec);
    request.preset.clone_from(&choice.preset);
    request.fps = choice.fps;
    request.scale = choice.scale;
    request.rate_control = RecorderRateControl::Quality;
    request.quality = choice.quality;
    request.bitrate_kbps = None;
    request.max_bitrate_kbps = None;
    request.buffer_kbits = None;
    request.keyframe_seconds = choice.keyframe_seconds;
    request.pixel_format.clone_from(&choice.pixel_format);
    request.profile = None;
    request.tune = None;
    request
}

pub fn apply_budget(mut request: RecorderRequest, budget: RecorderBudget) -> RecorderRequest {
    if budget.verdict == RecorderBudgetVerdict::Usable {
        request.rate_control = RecorderRateControl::Bitrate;
        request.bitrate_kbps = Some(budget.video_kbps);
        request.max_bitrate_kbps = Some(budget.video_kbps);
        request.buffer_kbits = Some(budget.video_kbps.wrapping_mul(2));
    }
    request
}
