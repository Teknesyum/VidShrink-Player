use super::PlanError;
use crate::sayi::{bicim, yuvarla};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EncoderVendor {
    Software,
    Nvenc,
    Qsv,
    Amf,
    VideoToolbox,
    MediaFoundation,
    Vaapi,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HostPlatform {
    Windows,
    Linux,
    MacOs,
}

impl HostPlatform {
    pub const fn current() -> Self {
        if cfg!(target_os = "macos") {
            Self::MacOs
        } else if cfg!(target_os = "windows") {
            Self::Windows
        } else {
            Self::Linux
        }
    }
}

pub const PRIOR_QUALITY_AT_REFERENCE: f64 = 93.0;
pub const PRIOR_QUALITY_PER_HALVING: f64 = 6.0;
pub const DETAIL_CONCENTRATION_EXPONENT: f64 = 0.25;
pub const SCALE_PENALTY_SCALE: f64 = 10.0;
pub const SCALE_PENALTY_EXPONENT: f64 = 1.1;
pub const NVENC_H264_LAYOUT_PENALTY_WEIGHT: f64 = 2.5;
pub const NVENC_HEVC_AV1_LAYOUT_PENALTY_WEIGHT: f64 = 4.5;
pub const NVENC_LAYOUT_WEIGHT_RAMP_START: f64 = 1.0;
pub const NVENC_LAYOUT_WEIGHT_RAMP_END: f64 = 1.86;
pub const FPS_PENALTY_PER_HALVING: f64 = 5.0;
pub const SOFTWARE_QUALITY_CEILING: f64 = 99.0;
pub const HARDWARE_QUALITY_CEILING: f64 = 96.0;
pub const HARDWARE_AV1_QUALITY_CEILING: f64 = 98.0;
pub const HARDWARE_BITRATE_YIELD: f64 = 0.877;
pub const HARDWARE_FLOOR_FACTOR: f64 = 1.52;
pub const HARDWARE_MIN_BITRATE_PER_PIXEL_FRAME: f64 = 4.29e-3;
pub const HARDWARE_MIN_BITRATE_PER_PIXEL_SECOND: f64 = 0.0756;
pub const HARDWARE_MIN_BITRATE_MARGIN: f64 = 1.15;
pub const HARDWARE_MIN_BITRATE_FLOOR_K: i32 = 39;
pub const HARDWARE_MIN_BITRATE_HEADROOM: f64 = 2.0;
pub const VAAPI_DEVICE: &str = "/dev/dri/renderD128";

pub fn family(codec: &str) -> String {
    let c = codec.to_lowercase();
    let bilinen = if c.contains("av1") {
        "av1"
    } else if c.contains("265") || c.contains("hevc") {
        "hevc"
    } else if c.contains("vp9") {
        "vp9"
    } else if c.contains("vp8") {
        "vp8"
    } else if c.contains("264") || c.contains("avc") {
        "h264"
    } else {
        return c;
    };
    bilinen.to_owned()
}

pub fn floor_bppf(codec: &str) -> f64 {
    let base = match family(codec).as_str() {
        "av1" => 0.0095,
        "hevc" => 0.025,
        _ => 0.035,
    };
    if is_hardware(codec) {
        base * HARDWARE_FLOOR_FACTOR
    } else {
        base
    }
}

pub fn min_bitrate_k(codec: &str, width: i32, height: i32, fps: f64) -> i32 {
    if !is_hardware(codec) {
        return 0;
    }
    let pixels = f64::from(width.max(2)) * f64::from(height.max(2));
    let bps = pixels
        * (HARDWARE_MIN_BITRATE_PER_PIXEL_FRAME * fps.max(1.0)
            + HARDWARE_MIN_BITRATE_PER_PIXEL_SECOND);
    HARDWARE_MIN_BITRATE_FLOOR_K.max((bps * HARDWARE_MIN_BITRATE_MARGIN / 1000.0).ceil() as i32)
}

pub fn usable_bitrate_k(codec: &str, width: i32, height: i32, fps: f64) -> i32 {
    (f64::from(min_bitrate_k(codec, width, height, fps)) * HARDWARE_MIN_BITRATE_HEADROOM).ceil()
        as i32
}

pub fn reference_crf(codec: &str) -> f64 {
    match family(codec).as_str() {
        "hevc" => 28.0,
        "av1" => 35.0,
        "vp9" => 33.0,
        _ => 23.0,
    }
}

pub fn relative_bitrate_need(codec: &str) -> f64 {
    match codec.to_lowercase().as_str() {
        "libx265" => 0.68,
        "libsvtav1" => 0.55,
        "libvpx-vp9" => 0.6,
        "h264_nvenc" => 1.28,
        "hevc_nvenc" => 0.88,
        "h264_qsv" => 1.25,
        "hevc_qsv" => 0.90,
        "av1_nvenc" => 0.60,
        "av1_qsv" => 0.62,
        "av1_amf" => 0.66,
        "hevc_amf" => 0.95,
        "h264_amf" => 1.30,
        _ => 1.0,
    }
}

pub fn crf_halving_step(codec: &str) -> f64 {
    match family(codec).as_str() {
        "av1" => 7.0,
        "vp9" => 9.5,
        _ => 6.0,
    }
}

pub fn quality_limit(codec: &str) -> f64 {
    if !is_hardware(codec) {
        SOFTWARE_QUALITY_CEILING
    } else if codec.eq_ignore_ascii_case("av1_nvenc") {
        HARDWARE_AV1_QUALITY_CEILING
    } else {
        HARDWARE_QUALITY_CEILING
    }
}

pub fn hardware_floor_bppf(fps: f64) -> f64 {
    (HARDWARE_MIN_BITRATE_PER_PIXEL_FRAME + HARDWARE_MIN_BITRATE_PER_PIXEL_SECOND / fps.max(1.0))
        * HARDWARE_MIN_BITRATE_MARGIN
}

pub fn layout_penalty_weight(codec: &str, source_floor_ratio: f64) -> f64 {
    if vendor(codec) != EncoderVendor::Nvenc {
        return 1.0;
    }
    let full = if codec.to_lowercase().starts_with("h264") {
        NVENC_H264_LAYOUT_PENALTY_WEIGHT
    } else {
        NVENC_HEVC_AV1_LAYOUT_PENALTY_WEIGHT
    };
    let t = ((source_floor_ratio - NVENC_LAYOUT_WEIGHT_RAMP_START)
        / (NVENC_LAYOUT_WEIGHT_RAMP_END - NVENC_LAYOUT_WEIGHT_RAMP_START))
        .clamp(0.0, 1.0);
    1.0 + (full - 1.0) * t
}

pub fn vendor(codec: &str) -> EncoderVendor {
    let c = codec.to_lowercase();
    if c.contains("nvenc") {
        EncoderVendor::Nvenc
    } else if c.contains("qsv") {
        EncoderVendor::Qsv
    } else if c.contains("amf") {
        EncoderVendor::Amf
    } else if c.contains("videotoolbox") {
        EncoderVendor::VideoToolbox
    } else if c.ends_with("_mf") {
        EncoderVendor::MediaFoundation
    } else if c.ends_with("_vaapi") {
        EncoderVendor::Vaapi
    } else {
        EncoderVendor::Software
    }
}

pub fn only_platform(codec: &str) -> Option<HostPlatform> {
    match vendor(codec) {
        EncoderVendor::MediaFoundation => Some(HostPlatform::Windows),
        EncoderVendor::VideoToolbox => Some(HostPlatform::MacOs),
        EncoderVendor::Vaapi => Some(HostPlatform::Linux),
        _ => None,
    }
}

pub fn is_offered_on(codec: &str, platform: HostPlatform) -> bool {
    only_platform(codec).is_none_or(|only| only == platform)
}

fn platform_api(codec: &str) -> bool {
    matches!(
        vendor(codec),
        EncoderVendor::VideoToolbox | EncoderVendor::MediaFoundation | EncoderVendor::Vaapi
    )
}

pub fn has_quality_scale(codec: &str) -> bool {
    !platform_api(codec)
}

pub fn is_hardware(codec: &str) -> bool {
    vendor(codec) != EncoderVendor::Software
}

pub fn device_args(codec: &str) -> Vec<String> {
    if vendor(codec) == EncoderVendor::Vaapi {
        args(&["-vaapi_device", VAAPI_DEVICE])
    } else {
        Vec::new()
    }
}

pub fn upload_filters(codec: &str, pixel_format: &str) -> Vec<String> {
    if vendor(codec) == EncoderVendor::Vaapi {
        vec![format!("format={pixel_format}"), "hwupload".to_owned()]
    } else {
        Vec::new()
    }
}

pub fn takes_pixel_format_flag(codec: &str) -> bool {
    vendor(codec) != EncoderVendor::Vaapi
}

pub fn single_pass_rate_control(codec: &str) -> bool {
    is_hardware(codec)
}

pub fn takes_preset(codec: &str) -> bool {
    !platform_api(codec) && !is_vp9(codec)
}

pub fn is_vp9(codec: &str) -> bool {
    codec.eq_ignore_ascii_case("libvpx-vp9")
}

pub fn fits_webm(codec: &str) -> bool {
    matches!(family(codec).as_str(), "vp8" | "vp9" | "av1")
}

pub fn output_pixel_format(codec: &str, resolved: &str) -> String {
    if matches!(
        vendor(codec),
        EncoderVendor::MediaFoundation | EncoderVendor::Vaapi
    ) {
        "nv12".to_owned()
    } else if resolved == "yuv420p" && codec.eq_ignore_ascii_case("hevc_videotoolbox") {
        "p010le".to_owned()
    } else {
        resolved.to_owned()
    }
}

pub fn output_profile(codec: &str, pixel_format: &str) -> Option<&'static str> {
    (codec.eq_ignore_ascii_case("hevc_videotoolbox") && pixel_format == "p010le")
        .then_some("main10")
}

struct TurboFirstPass {
    ceiling: &'static str,
    safe: bool,
    params: Option<&'static str>,
}

fn turbo(codec: &str) -> Option<TurboFirstPass> {
    match codec.to_lowercase().as_str() {
        "libx264" => Some(TurboFirstPass {
            ceiling: "veryfast",
            safe: false,
            params: None,
        }),
        "libx265" => Some(TurboFirstPass {
            ceiling: "veryslow",
            safe: true,
            params: Some("slow-firstpass=0"),
        }),
        _ => None,
    }
}

pub fn turbo_first_pass_params(codec: &str) -> Option<&'static str> {
    turbo(codec)?.params
}

pub fn supports_turbo_first_pass(codec: &str) -> bool {
    turbo(codec).is_some()
}

pub fn turbo_first_pass_ceiling(codec: &str) -> Option<&'static str> {
    turbo(codec).map(|t| t.ceiling)
}

pub fn turbo_first_pass_is_safe(codec: &str) -> bool {
    turbo(codec).is_some_and(|t| t.safe)
}

pub fn costs_quality_in_hardware(codec: &str) -> bool {
    is_hardware(codec)
        && !codec.eq_ignore_ascii_case("av1_nvenc")
        && !codec.eq_ignore_ascii_case("av1_qsv")
}

pub(crate) fn args(values: &[&str]) -> Vec<String> {
    values.iter().map(|v| (*v).to_owned()).collect()
}

pub fn quality_args(codec: &str, quality: f64) -> Result<Vec<String>, PlanError> {
    let exact = bicim(quality, "0.#");
    let whole = bicim(yuvarla(quality, 0), "0");
    Ok(match vendor(codec) {
        EncoderVendor::VideoToolbox | EncoderVendor::Vaapi | EncoderVendor::MediaFoundation => {
            return Err(PlanError::NoQualityScale(codec.to_owned()));
        }
        EncoderVendor::Nvenc => args(&["-rc", "vbr", "-multipass", "fullres", "-cq", &exact]),
        EncoderVendor::Qsv if codec.eq_ignore_ascii_case("h264_qsv") => {
            args(&["-global_quality", &whole, "-look_ahead", "1"])
        }
        EncoderVendor::Qsv => args(&["-global_quality", &whole]),
        EncoderVendor::Amf => args(&[
            "-rc", "cqp", "-qp_i", &whole, "-qp_p", &whole, "-qp_b", &whole,
        ]),
        EncoderVendor::Software if is_vp9(codec) => args(&["-crf", &whole, "-b:v", "0"]),
        EncoderVendor::Software => args(&["-crf", &exact]),
    })
}

pub fn bitrate_rate_control_args(codec: &str) -> Vec<String> {
    match vendor(codec) {
        EncoderVendor::Nvenc => args(&["-rc", "vbr", "-multipass", "fullres"]),
        EncoderVendor::Amf => args(&["-rc", "vbr_peak"]),
        EncoderVendor::Qsv if codec.eq_ignore_ascii_case("h264_qsv") => args(&["-look_ahead", "1"]),
        EncoderVendor::MediaFoundation => args(&["-rate_control", "pc_vbr"]),
        EncoderVendor::Vaapi => args(&["-rc_mode", "VBR"]),
        _ => Vec::new(),
    }
}

pub fn crf_range(codec: &str) -> (i32, i32) {
    match family(codec).as_str() {
        "av1" => (18, 55),
        "vp9" => (10, 63),
        _ => (10, 45),
    }
}

pub fn source_bitrate_need(source_codec: &str) -> f64 {
    match family(source_codec).as_str() {
        "av1" => 0.55,
        "hevc" => 0.68,
        "vp9" => 0.72,
        "h264" => 1.0,
        "vp8" => 1.35,
        "mpeg4" => 1.8,
        "mpeg2video" => 2.4,
        "wmv3" | "vc1" => 1.5,
        _ => 1.15,
    }
}
