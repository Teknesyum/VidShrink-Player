use std::borrow::Cow;

use vidshrink_core::{
    engine::{PlanError, codec, retry},
    sayi::bicim,
};

use crate::{
    audio::{AudioCapturePlan, uses_loopback},
    geometry::{WEBCAM_MARGIN, *},
    hdr::*,
    *,
};

mod validation;
pub use validation::{
    DimensionTarget, ValidationError, ValidationKind, validate, validate_messages,
};
mod paths;
pub use paths::*;

pub const MAX_FPS: i32 = 240;
pub const MAX_KEYFRAME_SECONDS: i32 = 60;
pub const AUDIO_BITRATE: &str = "160k";
pub const OPUS_AUDIO_CODEC: &str = "libopus";
pub const DEFAULT_DISPLAY: &str = ":0.0";
pub const DEVICE_FRAME_FPS: i32 = 1;
pub const MAC_CAMERA_FPS: i32 = 30;
pub const V4L2_DEVICE_PREFIX: &str = "/dev/";
pub const MIN_WEBCAM_WIDTH: i32 = 64;
pub const MAX_WEBCAM_WIDTH: i32 = 1920;
pub const DEFAULT_WEBCAM_WIDTH: i32 = 240;
pub const WEBCAM_BUFFER_SIZE: &str = "256M";
pub const WEBCAM_OUTPUT_LABEL: &str = "vout";
pub const STATIC_BACKGROUND_KEY: &str = "backgroundkey=threshold=0.8:similarity=0.1:blend=0";
pub const GREEN_SCREEN_KEY: &str = "chromakey=color=0x00FF00:similarity=0.15:blend=0.05";
pub const PREVIEW_WIDTH: i32 = 320;
pub const PREVIEW_FPS: i32 = 1;
pub const TAIL_TOLERANCE_TICKS: i64 = TICKS_PER_SECOND / 4;
pub const MASK_BLUR_RADIUS: i32 = 20;
pub const MASK_BLUR_POWER: i32 = 3;

pub const PIXEL_FORMATS: &[&str] = &[
    "yuv420p",
    "yuv422p",
    "yuv444p",
    "yuv420p10le",
    "yuv422p10le",
    "yuv444p10le",
];
pub const COLOR_SPACES: &[&str] = &[
    "bt709",
    "bt470bg",
    "smpte170m",
    "smpte240m",
    "bt2020nc",
    "bt2020c",
];
pub const COLOR_RANGES: &[&str] = &["tv", "pc", "limited", "full", "mpeg", "jpeg"];
pub(crate) const H264_PROFILES: &[&str] =
    &["baseline", "main", "high", "high10", "high422", "high444"];
pub(crate) const HEVC_PROFILES: &[&str] = &["main", "main10", "rext"];
pub(crate) const VP9_PROFILES: &[&str] = &["0", "1", "2", "3"];

#[derive(Debug, PartialEq)]
pub enum RecorderError {
    InvalidRequest(Vec<String>),
    MissingPath(&'static str),
    InvalidRemuxTarget,
    AudioOnlySnapshot,
    DesktopDuplication(DdagrabFallback),
    Codec(PlanError),
}

impl std::fmt::Display for RecorderError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::InvalidRequest(errors) => f.write_str(&errors.join("\n")),
            Self::MissingPath(message) => f.write_str(message),
            Self::InvalidRemuxTarget => {
                f.write_str("The remux target must be an .mp4 file. (Parameter 'target')")
            }
            Self::AudioOnlySnapshot => {
                f.write_str("Audio-only recording has no picture to snapshot.")
            }
            Self::DesktopDuplication(reason) => {
                write!(f, "ddagrab cannot capture this request ({reason:?}).")
            }
            Self::Codec(error) => error.fmt(f),
        }
    }
}

impl std::error::Error for RecorderError {}

pub fn audio_codecs_for(container: RecorderContainer) -> &'static [&'static str] {
    match container {
        RecorderContainer::Mp4 | RecorderContainer::Mkv => &[DEFAULT_AUDIO_CODEC, OPUS_AUDIO_CODEC],
        RecorderContainer::Mov => &[DEFAULT_AUDIO_CODEC],
        RecorderContainer::Gif => &[],
    }
}

pub fn audio_first_input_index_for(target: RecorderTargetKind) -> i32 {
    i32::from(target != RecorderTargetKind::AudioOnly)
}

pub fn profiles_for(codec: &str) -> &'static [&'static str] {
    let codec = codec.to_ascii_lowercase();
    if codec.contains("av1") {
        &[]
    } else if codec == "libvpx-vp9" {
        VP9_PROFILES
    } else if codec.contains("vp9") {
        &[]
    } else if codec.contains("265") || codec.contains("hevc") {
        HEVC_PROFILES
    } else if codec.contains("264") {
        H264_PROFILES
    } else {
        &[]
    }
}

pub fn vp9_profile_for(format: &str) -> Option<&'static str> {
    match format.to_ascii_lowercase().as_str() {
        "yuv420p" => Some("0"),
        "yuv422p" | "yuv444p" => Some("1"),
        "yuv420p10le" => Some("2"),
        "yuv422p10le" | "yuv444p10le" => Some("3"),
        _ => None,
    }
}

pub fn tunes_for(codec: &str) -> &'static [&'static str] {
    match codec.to_ascii_lowercase().as_str() {
        "libx264" => &[
            "film",
            "animation",
            "grain",
            "stillimage",
            "fastdecode",
            "zerolatency",
            "psnr",
            "ssim",
        ],
        "libx265" => &[
            "psnr",
            "ssim",
            "grain",
            "zerolatency",
            "fastdecode",
            "animation",
        ],
        c if c.contains("nvenc") => &["hq", "ll", "ull", "lossless"],
        _ => &[],
    }
}

pub fn pixel_formats_for(codec: &str) -> &'static [&'static str] {
    match codec.to_ascii_lowercase().as_str() {
        "libx264" | "libx265" | "libvpx-vp9" => PIXEL_FORMATS,
        "libsvtav1" | "hevc_qsv" | "h264_amf" | "hevc_amf" | "av1_qsv" | "av1_amf" => {
            &["yuv420p", "yuv420p10le"]
        }
        "h264_nvenc" | "hevc_nvenc" | "av1_nvenc" => &["yuv420p", "yuv444p", "yuv420p10le"],
        "h264_qsv" | "h264_videotoolbox" | "hevc_videotoolbox" | "h264_vaapi" | "hevc_vaapi" => {
            &["yuv420p"]
        }
        _ => &[],
    }
}

pub fn stored_pixel_format(stored: Option<&str>) -> &'static str {
    match stored
        .unwrap_or_default()
        .trim()
        .to_ascii_lowercase()
        .as_str()
    {
        "p010le" => "yuv420p10le",
        format => PIXEL_FORMATS
            .iter()
            .copied()
            .find(|&p| p == format)
            .unwrap_or(DEFAULT_PIXEL_FORMAT),
    }
}

pub fn pixel_format_argument<'a>(codec: &str, format: &'a str) -> &'a str {
    let c = codec.to_ascii_lowercase();
    let qsv = matches!(c.as_str(), "h264_qsv" | "hevc_qsv" | "av1_qsv");
    let packed10 = qsv
        || matches!(
            c.as_str(),
            "h264_nvenc" | "hevc_nvenc" | "av1_nvenc" | "h264_amf" | "hevc_amf" | "av1_amf"
        );
    if qsv && format.eq_ignore_ascii_case("yuv420p") {
        "nv12"
    } else if packed10 && format.eq_ignore_ascii_case("yuv420p10le") {
        "p010le"
    } else {
        format
    }
}

pub fn capture_request(mut request: RecorderRequest) -> RecorderRequest {
    if request.container == RecorderContainer::Gif {
        request.container = capture_container(request.container);
        request.gif_capture = true;
    }
    request
}

pub fn keeps_device_frame(request: &RecorderRequest) -> bool {
    request.target == RecorderTargetKind::Device && request.max_megabytes.is_none()
}

pub fn direct_show_video_input(device: &str, mode: Option<CameraMode>) -> Vec<String> {
    let mut result = args(["-f", "dshow", "-rtbufsize", WEBCAM_BUFFER_SIZE]);
    if let Some(mode) = mode {
        result.extend(args([
            "-video_size",
            &mode.size(),
            "-framerate",
            &mode.frame_rate_argument(),
        ]));
    }
    result.extend(args(["-i", &format!("video={device}")]));
    result
}

pub fn camera_input(platform: HostPlatform, device: &str, mode: Option<CameraMode>) -> Vec<String> {
    match platform {
        HostPlatform::Windows => direct_show_video_input(device, mode),
        HostPlatform::MacOs => args([
            "-f",
            "avfoundation",
            "-framerate",
            &MAC_CAMERA_FPS.to_string(),
            "-i",
            &format!("{device}:none"),
        ]),
        HostPlatform::Linux => args(["-f", "v4l2", "-i", device]),
    }
}

fn input(r: &RecorderRequest) -> Vec<String> {
    if r.target == RecorderTargetKind::Device {
        return camera_input(
            r.platform,
            r.device.as_deref().unwrap_or_default(),
            r.device_mode,
        );
    }
    if r.platform == HostPlatform::Windows && r.capture == RecorderCapture::Ddagrab {
        return ddagrab_input(r);
    }

    let fps = r.fps.to_string();
    let cursor = u8::from(r.show_cursor).to_string();
    if r.platform == HostPlatform::MacOs {
        let mut result = args([
            "-f",
            "avfoundation",
            "-framerate",
            &fps,
            "-capture_cursor",
            &cursor,
        ]);
        if r.show_clicks {
            result.extend(args(["-capture_mouse_clicks", "1"]));
        }
        result.extend(args([
            "-i",
            &format!("Capture screen {}:none", r.screen_index),
        ]));
        return result;
    }

    let area = match r.target {
        RecorderTargetKind::Region => r.region,
        RecorderTargetKind::Screen => screen_capture(&r.screens, r.screen_index),
        _ => None,
    };
    if r.platform == HostPlatform::Windows {
        let mut result = args(["-f", "gdigrab", "-framerate", &fps, "-draw_mouse", &cursor]);
        if let Some(area) = area {
            result.extend(args([
                "-offset_x",
                &area.x.to_string(),
                "-offset_y",
                &area.y.to_string(),
                "-video_size",
                &area.size(),
            ]));
        }
        let source = if r.target == RecorderTargetKind::Window {
            Cow::Owned(format!(
                "title={}",
                r.window_title.as_deref().unwrap_or_default()
            ))
        } else {
            Cow::Borrowed("desktop")
        };
        result.extend(args(["-i", &source]));
        return result;
    }

    let mut result = args(["-f", "x11grab", "-framerate", &fps, "-draw_mouse", &cursor]);
    let display = nonblank(r.display.as_deref()).unwrap_or(DEFAULT_DISPLAY);
    if let Some(area) = area {
        result.extend(args([
            "-video_size",
            &area.size(),
            "-i",
            &format!("{display}+{},{}", area.x, area.y),
        ]));
    } else {
        if r.target == RecorderTargetKind::Window {
            result.extend(args([
                "-window_id",
                r.window_id.as_deref().unwrap_or_default(),
            ]));
        }
        result.extend(args(["-i", display]));
    }
    result
}
pub fn build(request: &RecorderRequest, path: &str) -> Result<Vec<String>, RecorderError> {
    check(request, path)?;
    if request.container == RecorderContainer::Gif {
        return build(
            &capture_request(request.clone()),
            &capture_path(path, request.container),
        );
    }

    let mut result = args(["-hide_banner", "-y"]);
    let audio = request.audio.as_ref().filter(|plan| plan.input_count > 0);
    if request.target == RecorderTargetKind::AudioOnly {
        let audio = audio.expect("validated audio-only input");
        result.extend(audio.inputs.iter().cloned());
        if let Some(graph) = audio.filter_complex.as_deref().filter(|s| !s.is_empty()) {
            result.extend(args(["-filter_complex", graph]));
        }
        result.extend(audio_output_args(Some(audio), None, &request.audio_codec));
        result.push("-vn".into());
        result.extend(limit_and_container_args(request));
        result.push(path.into());
        return Ok(result);
    }

    result.extend(codec::device_args(&request.video_codec));
    result.extend(input(request));
    if let Some(audio) = audio {
        result.extend(audio.inputs.iter().cloned());
    }
    let webcam = webcam_graph_with_audio(request, audio);
    if let Some(cam) = &request.webcam {
        result.extend(camera_input(request.platform, &cam.device, None));
    }
    if webcam.is_none() {
        let mut links = coloured_filter(request).into_iter().collect::<Vec<_>>();
        links.extend(codec::upload_filters(
            &request.video_codec,
            &output_pixel_format(request),
        ));
        if !links.is_empty() {
            result.extend(args(["-vf", &links.join(",")]));
        }
    }

    let graphs: Vec<_> = [
        webcam.as_deref(),
        audio.and_then(|a| a.filter_complex.as_deref()),
    ]
    .into_iter()
    .flatten()
    .filter(|g| !g.is_empty())
    .collect();
    if !graphs.is_empty() {
        result.extend(args(["-filter_complex", &graphs.join(";")]));
    }

    result.extend(args(["-c:v", &request.video_codec]));
    if codec::takes_preset(&request.video_codec) {
        result.extend(args(["-preset", &request.preset]));
    }
    result.extend(rate_control_args(request)?);
    result.extend(stream_shape_args(request));
    result.extend(colour_args(request));
    let video_map = if webcam.is_some() { "[vout]" } else { "0:v" };
    result.extend(audio_output_args(
        audio,
        Some(video_map),
        &request.audio_codec,
    ));
    result.extend(limit_and_container_args(request));
    let mode = match request.frame_rate_mode {
        RecorderFrameRateMode::Auto => None,
        RecorderFrameRateMode::Constant => Some("cfr"),
        RecorderFrameRateMode::Variable => Some("vfr"),
    };
    if let Some(mode) = mode {
        result.extend(args(["-fps_mode", mode]));
    }
    result.push(path.into());
    result.extend(preview_args(request));
    result.extend(frame_args(request));
    Ok(result)
}

fn check(request: &RecorderRequest, path: &str) -> Result<(), RecorderError> {
    let errors = validate_messages(request, path);
    if errors.is_empty() {
        Ok(())
    } else {
        Err(RecorderError::InvalidRequest(errors))
    }
}

pub fn build_ddagrab_probe(request: &RecorderRequest) -> Result<Vec<String>, RecorderError> {
    check_ddagrab(request)?;
    let mut result = args(["-hide_banner", "-nostdin"]);
    result.extend(ddagrab_input(request));
    result.extend(args(["-frames:v", "1", "-f", "null", "-"]));
    Ok(result)
}

pub fn build_frame_grab(
    request: &RecorderRequest,
    raw_path: &str,
) -> Result<Vec<String>, RecorderError> {
    if raw_path.trim().is_empty() {
        return Err(RecorderError::MissingPath(
            "The value cannot be an empty string or composed entirely of whitespace. (Parameter 'rawPath')",
        ));
    }
    check_ddagrab(request)?;
    let mut result = args(["-hide_banner", "-nostdin", "-v", "error", "-y"]);
    result.extend(ddagrab_input(request));
    result.extend(args([
        "-frames:v",
        "1",
        "-f",
        "rawvideo",
        "-pix_fmt",
        "rgb24",
        raw_path,
    ]));
    Ok(result)
}

fn check_ddagrab(request: &RecorderRequest) -> Result<(), RecorderError> {
    let blocker = ddagrab_blocker(request);
    if blocker == DdagrabFallback::None {
        Ok(())
    } else {
        Err(RecorderError::DesktopDuplication(blocker))
    }
}

pub fn build_snapshot(
    request: &RecorderRequest,
    image_path: &str,
) -> Result<Vec<String>, RecorderError> {
    if request.target == RecorderTargetKind::AudioOnly {
        return Err(RecorderError::AudioOnlySnapshot);
    }
    if image_path.trim().is_empty() {
        return Err(RecorderError::MissingPath(
            "Image path is required. (Parameter 'imagePath')",
        ));
    }
    let probe = RecorderRequest {
        capture: RecorderCapture::Gdigrab,
        container: RecorderContainer::Mp4,
        audio: None,
        webcam: None,
        max_duration_ticks: None,
        split: None,
        frame_path: None,
        ..request.clone()
    };
    check(&probe, "snapshot.mp4")?;
    let mut result = args(["-hide_banner", "-nostdin", "-y"]);
    result.extend(input(&probe));
    if let Some(filter) = video_filter(request) {
        result.extend(args(["-vf", &filter]));
    }
    result.extend(args(["-frames:v", "1", "-an", image_path]));
    Ok(result)
}

fn rate_control_args(r: &RecorderRequest) -> Result<Vec<String>, RecorderError> {
    if r.rate_control == RecorderRateControl::Quality {
        return codec::quality_args(&r.video_codec, r.quality).map_err(RecorderError::Codec);
    }
    let mut result = codec::bitrate_rate_control_args(&r.video_codec);
    for (flag, value) in [
        ("-b:v", r.bitrate_kbps),
        ("-maxrate", r.max_bitrate_kbps),
        ("-bufsize", r.buffer_kbits),
    ] {
        if let Some(value) = value {
            result.extend(args([flag, &format!("{value}k")]));
        }
    }
    Ok(result)
}

fn stream_shape_args(r: &RecorderRequest) -> Vec<String> {
    let mut result = Vec::new();
    if r.keyframe_seconds > 0 {
        result.extend(args([
            "-g",
            &(r.keyframe_seconds * r.fps).max(1).to_string(),
        ]));
    }
    let profile = if hdr_capture(r) {
        hdr_pixel_format(r).and_then(|p| hdr_profile(r, p))
    } else {
        nonblank(r.profile.as_deref())
    };
    if let Some(profile) = profile {
        result.extend(args(["-profile:v", profile]));
    }
    if let Some(tune) = nonblank(r.tune.as_deref()) {
        result.extend(args(["-tune", tune]));
    }
    result
}

fn colour_args(r: &RecorderRequest) -> Vec<String> {
    if hdr_capture(r)
        && let Some(format) = hdr_pixel_format(r)
    {
        let mut result = args([
            "-pix_fmt",
            pixel_format_argument(&r.video_codec, format),
            "-color_primaries",
            "bt2020",
            "-color_trc",
            "smpte2084",
            "-colorspace",
            "bt2020nc",
            "-color_range",
            "tv",
        ]);
        result.extend(hdr_static_args(r));
        return result;
    }
    let mut result = Vec::new();
    let format = output_pixel_format(r);
    if codec::takes_pixel_format_flag(&r.video_codec) {
        result.extend(args(["-pix_fmt", &format]));
    }
    if nonblank(r.profile.as_deref()).is_none()
        && let Some(profile) = codec::output_profile(&r.video_codec, &format)
    {
        result.extend(args(["-profile:v", profile]));
    }
    if sdr_colour(r) {
        result.extend(args([
            "-color_primaries",
            "bt709",
            "-color_trc",
            "bt709",
            "-colorspace",
            sdr_color_space(r),
            "-color_range",
            sdr_color_range(r),
        ]));
    } else {
        for (flag, value) in [
            ("-colorspace", r.color_space.as_deref()),
            ("-color_range", r.color_range.as_deref()),
        ] {
            if let Some(value) = nonblank(value) {
                result.extend(args([flag, value]));
            }
        }
    }
    result
}

fn audio_output_args(
    audio: Option<&AudioCapturePlan>,
    video_map: Option<&str>,
    codec: &str,
) -> Vec<String> {
    let Some(audio) = audio else {
        return match video_map {
            None | Some("0:v") => args(["-an"]),
            Some(map) => args(["-map", map, "-an"]),
        };
    };
    let mut result = Vec::new();
    for map in video_map
        .into_iter()
        .chain(audio.maps.iter().map(String::as_str))
    {
        result.extend(args(["-map", map]));
    }
    if audio.maps.len() <= 1 {
        result.extend(args(["-c:a", codec, "-b:a", AUDIO_BITRATE]));
    } else {
        for track in 0..audio.maps.len() {
            result.extend(args([
                &format!("-c:a:{track}"),
                codec,
                &format!("-b:a:{track}"),
                AUDIO_BITRATE,
            ]));
        }
    }
    result
}

fn time_args(r: &RecorderRequest) -> Vec<String> {
    r.max_duration_ticks.map_or_else(Vec::new, |ticks| {
        args([
            "-t",
            &bicim(ticks as f64 / TICKS_PER_SECOND as f64, "0.###"),
        ])
    })
}

fn limit_and_container_args(r: &RecorderRequest) -> Vec<String> {
    let mut result = time_args(r);
    if let Some(mb) = r.max_megabytes {
        result.extend(args(["-fs", &limit_bytes(mb).to_string()]));
    }
    match r.container {
        RecorderContainer::Mp4 | RecorderContainer::Mov => {
            result.extend(args(["-movflags", "+faststart"]))
        }
        RecorderContainer::Mkv => {
            result.extend(args(["-flush_packets", "1", "-cluster_time_limit", "500"]))
        }
        RecorderContainer::Gif => {}
    }
    result
}

pub fn limit_bytes(mb: f64) -> i64 {
    if mb >= 0.0 {
        return i64::try_from(retry::ceiling_bytes(mb)).unwrap_or(i64::MIN);
    }
    let bytes = (mb * (1.0 / retry::megabytes(1))).floor();
    if bytes >= i64::MIN as f64 {
        bytes as i64
    } else {
        i64::MIN
    }
}

pub fn for_segment(
    mut r: RecorderRequest,
    captured_before_ticks: i64,
    written_mb: f64,
) -> Option<RecorderRequest> {
    let duration = r.split.and_then(|s| s.duration_ticks);
    r.max_duration_ticks = match r.max_duration_ticks {
        Some(limit) => {
            let left = limit - captured_before_ticks;
            if left < TICKS_PER_SECOND / 1000 {
                return None;
            }
            Some(duration.map_or(left, |every| every.min(left)))
        }
        None => duration,
    };
    let split_size = r.split.and_then(|s| s.megabytes);
    r.max_megabytes = match r.max_megabytes {
        Some(limit) => {
            let left = limit - written_mb;
            if limit_bytes(left) < 1 {
                return None;
            }
            Some(split_size.filter(|&v| v < left).unwrap_or(left))
        }
        None => split_size,
    };
    r.split = None;
    Some(r)
}

pub fn natural_exit_continues(
    r: &RecorderRequest,
    captured_start_ticks: i64,
    written_mb: f64,
    captured_exit_ticks: i64,
) -> bool {
    let Some(split) = r.split.filter(|s| s.is_set()) else {
        return false;
    };
    if r.max_duration_ticks
        .is_some_and(|total| total - captured_exit_ticks < TAIL_TOLERANCE_TICKS)
    {
        return false;
    }
    split.duration_ticks.is_some_and(|every| {
        r.max_duration_ticks
            .is_none_or(|limit| every < limit - captured_start_ticks)
    }) || split
        .megabytes
        .is_some_and(|mb| r.max_megabytes.is_none_or(|limit| mb < limit - written_mb))
}

pub fn frame_args(r: &RecorderRequest) -> Vec<String> {
    let Some(path) = nonblank(r.frame_path.as_deref()) else {
        return Vec::new();
    };
    let mut result = args([
        "-map",
        "0:v",
        "-vf",
        &format!("fps={DEVICE_FRAME_FPS}"),
        "-an",
    ]);
    result.extend(time_args(r));
    result.extend(args(["-f", "image2", "-update", "1", path]));
    result
}

pub fn preview_args(r: &RecorderRequest) -> Vec<String> {
    let Some(path) = nonblank(r.preview_path.as_deref()) else {
        return Vec::new();
    };
    let mut links = mac_crop(r)
        .map(|area| area.crop())
        .into_iter()
        .collect::<Vec<_>>();
    links.push(format!("fps={PREVIEW_FPS},scale={PREVIEW_WIDTH}:-2"));
    let mut result = args(["-map", "0:v", "-vf", &links.join(","), "-an"]);
    result.extend(time_args(r));
    result.extend(args(["-f", "image2", "-update", "1", "-q:v", "6", path]));
    result
}
fn video_filter(r: &RecorderRequest) -> Option<String> {
    let mut links = mac_crop(r)
        .map(|area| area.crop())
        .into_iter()
        .collect::<Vec<_>>();
    for (i, area) in mask_boxes(r).into_iter().enumerate() {
        let radius = (area.width.min(area.height) / 4 - 1).clamp(1, MASK_BLUR_RADIUS);
        let crop = area.crop();
        let (x, y) = (area.x, area.y);
        links.push(format!("split[pm{i}][pb{i}];[pb{i}]{crop},boxblur=luma_radius={radius}:luma_power={MASK_BLUR_POWER}[pk{i}];[pm{i}][pk{i}]overlay={x}:{y}:format=auto"));
    }
    if let Some(scale) = r.scale {
        links.push(format!("scale={}:{}", scale.width, scale.height));
    }
    (!links.is_empty()).then(|| links.join(","))
}

fn coloured_filter(r: &RecorderRequest) -> Option<String> {
    let filter = video_filter(r);
    if !sdr_colour(r) {
        return filter;
    }
    let colour = sdr_colour_link(r);
    Some(match filter {
        Some(filter) => format!("{filter},{colour}"),
        None => colour,
    })
}

pub fn webcam_position(corner: WebcamCorner) -> String {
    let left = WEBCAM_MARGIN.to_string();
    let right = format!("main_w-overlay_w-{WEBCAM_MARGIN}");
    let top = WEBCAM_MARGIN.to_string();
    let bottom = format!("main_h-overlay_h-{WEBCAM_MARGIN}");
    let (x, y) = match corner {
        WebcamCorner::TopLeft => (left, top),
        WebcamCorner::TopRight => (right, top),
        WebcamCorner::BottomLeft => (left, bottom),
        WebcamCorner::BottomRight => (right, bottom),
    };
    format!("{x}:{y}")
}

pub fn webcam_key(background: WebcamBackground) -> &'static str {
    match background {
        WebcamBackground::Keep => "",
        WebcamBackground::Static => {
            ",format=yuva420p,backgroundkey=threshold=0.8:similarity=0.1:blend=0"
        }
        WebcamBackground::Green => {
            ",format=yuva420p,chromakey=color=0x00FF00:similarity=0.15:blend=0.05"
        }
    }
}

pub fn webcam_mask(shape: WebcamShape) -> String {
    let radius = match shape {
        WebcamShape::Rectangle => return String::new(),
        WebcamShape::Circle => "min(W,H)/2",
        WebcamShape::Rounded => "min(W,H)/5",
    };
    format!(
        "geq=lum='lum(X,Y)':cb='cb(X,Y)':cr='cr(X,Y)':a='alpha(X,Y)*lte(hypot(max(abs(X-(W-1)/2)-W/2+{radius},0),max(abs(Y-(H-1)/2)-H/2+{radius},0)),{radius})'"
    )
}

pub fn webcam_graph(r: &RecorderRequest) -> Option<String> {
    webcam_graph_with_audio(r, r.audio.as_ref())
}

fn webcam_graph_with_audio(
    r: &RecorderRequest,
    audio: Option<&AudioCapturePlan>,
) -> Option<String> {
    let cam = r.webcam.as_ref()?;
    let index =
        audio_first_input_index_for(r.target).wrapping_add(audio.map_or(0, |a| a.input_count));
    let mut before = Vec::new();
    if cam.mirror {
        before.push("hflip");
    }
    if cam.shape == WebcamShape::Circle {
        before.push("crop='min(iw,ih)':'min(iw,ih)'");
    }

    let key = webcam_key(cam.background);
    let mask = webcam_mask(cam.shape);
    let after = if mask.is_empty() {
        key.into()
    } else if key.is_empty() {
        format!(",format=yuva420p,{mask}")
    } else {
        format!("{key},{mask}")
    };
    let source = video_filter(r).unwrap_or_else(|| "null".into());
    let colour = if sdr_colour(r) {
        format!(",{}", sdr_colour_link(r))
    } else {
        String::new()
    };
    let Some(place) = cam.placement else {
        let scale = format!("scale={}:-2", cam.width);
        before.push(&scale);
        let chain = before.join(",");
        let position = webcam_position(cam.corner);
        return Some(format!(
            "[0:v]{source}[base];[{index}:v]{chain}{after}[cam];[base][cam]overlay={position}:eof_action=repeat{colour}[{WEBCAM_OUTPUT_LABEL}]"
        ));
    };

    let before = if before.is_empty() {
        "null".into()
    } else {
        before.join(",")
    };
    let room = 2 * WEBCAM_MARGIN;
    let x = bicim(place.x, "0.####");
    let y = bicim(place.y, "0.####");
    let size = bicim(place.size, "0.####");
    Some(format!(
        "[0:v]{source},split[base][wref];[{index}:v]{before}[wsrc];[wsrc][wref]scale=w='trunc(rw*{size}/2)*2':h=-2{after}[cam];[base][cam]overlay=x='{WEBCAM_MARGIN}+(main_w-overlay_w-{room})*{x}':y='{WEBCAM_MARGIN}+(main_h-overlay_h-{room})*{y}':eof_action=repeat{colour}[{WEBCAM_OUTPUT_LABEL}]"
    ))
}
