pub use super::PlanError;
use super::codec::{self, EncoderVendor, HostPlatform, args};
use super::filters;
use super::hdr;
use super::plan::{EncodeMode, EncodePlan, EncoderAvailability};
use super::streams;
use super::trim::TrimWindow;
use crate::media::MediaInfo;
use crate::sayi::{bicim, yuvarla};

pub const SINGLE_STEP_PRESET: &str = "default";
pub const WIDE_PEAK_FACTOR: f64 = 1.5;
pub const TIGHT_PEAK_FACTOR: f64 = 1.02;
pub const HARDWARE_PEAK_CEILING: f64 = 1.10;
pub const PEAK_OPENS_AT_FLOOR_RATIO: f64 = 6.0;
pub const PEAK_WIDEST_AT_FLOOR_RATIO: f64 = 11.4;
pub const NVENC_PEAK_FACTOR: f64 = 2.0;
pub const NVENC_BUFFER_FACTOR: f64 = 2.0;
pub const CRF_VBV_PEAK_FACTOR: f64 = 2.0;
pub const CRF_VBV_BUFFER_FACTOR: f64 = 4.0;
pub const KEYFRAME_FLOOR_SECONDS: f64 = 1.0;
pub const KEYFRAME_CEILING_DEFAULT_SECONDS: f64 = 10.0;
pub const KEYFRAME_CEILING_MIN_SECONDS: f64 = 5.0;
pub const KEYFRAME_CEILING_MAX_SECONDS: f64 = 10.0;
pub const HARDWARE_KEYFRAME_CEILING_SECONDS: f64 = 5.0;

const X26X: &[&str] = &[
    "ultrafast",
    "superfast",
    "veryfast",
    "faster",
    "fast",
    "medium",
    "slow",
    "slower",
    "veryslow",
];
const VP9: &[&str] = &["0", "1", "2", "3", "4", "5", "6", "7", "8"];
const SVT: &[&str] = &[
    "0", "1", "2", "3", "4", "5", "6", "7", "8", "9", "10", "11", "12", "13",
];
const NVENC: &[&str] = &["p1", "p2", "p3", "p4", "p5", "p6", "p7"];
const QSV: &[&str] = &[
    "veryfast", "faster", "fast", "medium", "slow", "slower", "veryslow",
];
const AMF: &[&str] = &["speed", "balanced", "quality", "high_quality"];
const SINGLE: &[&str] = &[SINGLE_STEP_PRESET];

const PRESETS: [(&str, &[&str]); 21] = [
    ("libx264", X26X),
    ("libx265", X26X),
    ("libvpx-vp9", VP9),
    ("libsvtav1", SVT),
    ("h264_nvenc", NVENC),
    ("hevc_nvenc", NVENC),
    ("h264_qsv", QSV),
    ("hevc_qsv", QSV),
    ("av1_nvenc", NVENC),
    ("av1_qsv", QSV),
    ("h264_amf", AMF),
    ("hevc_amf", AMF),
    ("av1_amf", AMF),
    ("h264_mf", SINGLE),
    ("hevc_mf", SINGLE),
    ("av1_mf", SINGLE),
    ("h264_videotoolbox", SINGLE),
    ("hevc_videotoolbox", SINGLE),
    ("h264_vaapi", SINGLE),
    ("hevc_vaapi", SINGLE),
    ("av1_vaapi", SINGLE),
];

const JOINED_PARAM_FLAGS: [&str; 3] = ["-x264-params", "-x265-params", "-svtav1-params"];

pub fn known_codecs() -> impl Iterator<Item = &'static str> {
    PRESETS.iter().map(|(codec, _)| *codec)
}

pub fn offered_codecs(platform: HostPlatform) -> Vec<&'static str> {
    known_codecs()
        .filter(|c| codec::is_offered_on(c, platform))
        .collect()
}

pub fn default_preset(codec: &str) -> &'static str {
    match codec.to_lowercase().as_str() {
        "libsvtav1" => "8",
        "libvpx-vp9" => "1",
        "h264_nvenc" | "hevc_nvenc" => "p4",
        "av1_nvenc" => "p6",
        "h264_qsv" | "hevc_qsv" | "av1_qsv" => "medium",
        "h264_amf" | "hevc_amf" | "av1_amf" => "quality",
        kodek if preset_ladder(kodek) == SINGLE => SINGLE_STEP_PRESET,
        _ => "slow",
    }
}

pub fn peak_rate_factor(codec: &str, video_bitrate_k: i32, w: i32, h: i32, fps: f64) -> f64 {
    if !codec::is_hardware(codec) {
        return WIDE_PEAK_FACTOR;
    }
    if codec::vendor(codec) == EncoderVendor::Nvenc {
        return NVENC_PEAK_FACTOR;
    }
    let floor_k = f64::from(codec::min_bitrate_k(codec, w, h, fps));
    let opening = (f64::from(video_bitrate_k) / floor_k - PEAK_OPENS_AT_FLOOR_RATIO)
        / (PEAK_WIDEST_AT_FLOOR_RATIO - PEAK_OPENS_AT_FLOOR_RATIO);
    (TIGHT_PEAK_FACTOR + (HARDWARE_PEAK_CEILING - TIGHT_PEAK_FACTOR) * opening)
        .clamp(TIGHT_PEAK_FACTOR, HARDWARE_PEAK_CEILING)
}

pub fn buffer_factor(codec: &str, peak_factor: f64) -> f64 {
    if codec::vendor(codec) == EncoderVendor::Nvenc {
        NVENC_BUFFER_FACTOR
    } else {
        1.0 + 2.0 * (peak_factor - 1.0)
    }
}

pub fn keyframe_ceiling_seconds(scene_seconds: Option<&[f64]>) -> f64 {
    let mut lengths: Vec<f64> = scene_seconds
        .unwrap_or_default()
        .iter()
        .copied()
        .filter(|s| *s > 0.0)
        .collect();
    if lengths.is_empty() {
        return KEYFRAME_CEILING_DEFAULT_SECONDS;
    }
    lengths.sort_by(f64::total_cmp);
    let mid = lengths.len() / 2;
    let median = if lengths.len() % 2 == 1 {
        lengths[mid]
    } else {
        (lengths[mid - 1] + lengths[mid]) / 2.0
    };
    median.clamp(KEYFRAME_CEILING_MIN_SECONDS, KEYFRAME_CEILING_MAX_SECONDS)
}

pub fn keyframe_interval(codec: &str, fps: f64, scene_seconds: Option<&[f64]>) -> (i32, i32) {
    let rate = if fps.is_finite() && fps > 0.0 {
        fps
    } else {
        30.0
    };
    let ceiling = if codec::is_hardware(codec) {
        HARDWARE_KEYFRAME_CEILING_SECONDS
    } else {
        keyframe_ceiling_seconds(scene_seconds)
    };
    let min = (yuvarla(rate * KEYFRAME_FLOOR_SECONDS, 0) as i32).max(1);
    let max = (yuvarla(rate * ceiling, 0) as i32).max(min);
    (min, max)
}

pub fn keyframe_args(codec: &str, fps: f64, scene_seconds: Option<&[f64]>) -> Vec<String> {
    let (min, max) = keyframe_interval(codec, fps, scene_seconds);
    let mut a = vec!["-g".to_owned(), max.to_string()];
    if codec.eq_ignore_ascii_case("libx265") {
        a.extend([
            "-x265-params".into(),
            format!("keyint={max}:min-keyint={min}:scenecut=40"),
        ]);
    } else if codec.eq_ignore_ascii_case("libsvtav1") {
        a.extend(["-svtav1-params".into(), format!("keyint={max}:scd=1")]);
    } else if !codec::is_hardware(codec) {
        a.extend(["-keyint_min".into(), min.to_string()]);
    }
    a
}

pub fn supports_rate_limits(codec: &str) -> bool {
    !codec.eq_ignore_ascii_case("libsvtav1")
}

pub fn needs_two_passes(codec: &str) -> bool {
    !codec::single_pass_rate_control(codec)
}

pub fn preset_ladder(codec: &str) -> &'static [&'static str] {
    PRESETS
        .iter()
        .find(|(c, _)| c.eq_ignore_ascii_case(codec))
        .map_or(&[], |(_, ladder)| ladder)
}

fn rung_of(ladder: &[&str], preset: &str) -> Option<usize> {
    ladder.iter().position(|p| p.eq_ignore_ascii_case(preset))
}

pub fn first_pass_preset(codec: &str, preset: &str, turbo: bool) -> String {
    let ladder = preset_ladder(codec);
    let cap = codec::turbo_first_pass_ceiling(codec)
        .filter(|_| turbo)
        .and_then(|ceiling| rung_of(ladder, ceiling));
    match rung_of(ladder, preset).zip(cap) {
        Some((at, cap)) if at > cap => ladder[cap].to_owned(),
        _ => preset.to_owned(),
    }
}

pub fn is_valid_preset(codec: &str, preset: &str) -> bool {
    rung_of(preset_ladder(codec), preset).is_some()
}

pub fn is_known_preset(preset: &str) -> bool {
    PRESETS
        .iter()
        .any(|(_, ladder)| rung_of(ladder, preset).is_some())
}

pub fn tunes_for(codec: &str) -> &'static [&'static str] {
    match codec.to_lowercase().as_str() {
        "libx264" => &["film", "animation", "grain"],
        "libx265" => &["animation", "grain"],
        "libsvtav1" => &["0", "1", "2"],
        _ => &[],
    }
}

pub fn is_valid_tune(codec: &str, tune: &str) -> bool {
    rung_of(tunes_for(codec), tune).is_some()
}

pub fn is_known_tune(tune: &str) -> bool {
    is_valid_tune("libx264", tune) || is_valid_tune("libsvtav1", tune)
}

pub fn benefits_from_hardware_decode(video_codec: &str) -> bool {
    [
        "h264",
        "hevc",
        "av1",
        "vp9",
        "vp8",
        "mpeg1video",
        "mpeg2video",
        "mpeg4",
        "vc1",
        "wmv3",
    ]
    .iter()
    .any(|c| c.eq_ignore_ascii_case(video_codec))
}

fn seconds(value: f64) -> String {
    bicim(value, "0.###")
}

pub(crate) fn flag(name: &str, value: impl Into<String>) -> [String; 2] {
    [name.to_owned(), value.into()]
}

fn extension(path: &str) -> String {
    std::path::Path::new(path)
        .extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .unwrap_or_default()
}

pub fn build_trim_copy(info: &MediaInfo, trim: TrimWindow, output_path: &str) -> Vec<String> {
    let mut a = args(&["-hide_banner", "-y"]);
    if trim.lead_seconds() > 0.0 {
        a.extend(flag("-ss", seconds(trim.lead_seconds())));
    }
    a.extend(flag("-i", &info.file_path));
    a.extend(flag("-ss", seconds(trim.remainder_seconds())));
    a.extend(flag("-t", seconds(trim.duration_seconds())));
    a.extend(args(&[
        "-map",
        "0",
        "-map",
        "-0:d",
        "-c",
        "copy",
        "-map_metadata",
        "0",
        "-map_chapters",
        "-1",
        "-avoid_negative_ts",
        "make_zero",
    ]));
    if matches!(extension(output_path).as_str(), "mp4" | "m4v" | "mov") {
        a.extend(flag("-movflags", "+faststart"));
    }
    a.push(output_path.into());
    a
}

pub fn thread_args(codec: &str, threads: Option<i32>) -> Vec<String> {
    let honours = codec.eq_ignore_ascii_case("libx264") || codec::is_vp9(codec);
    threads
        .filter(|n| *n > 0 && honours)
        .map(|n| flag("-threads", n.to_string()).to_vec())
        .unwrap_or_default()
}

pub fn speed_args(codec: &str, preset: &str) -> Vec<String> {
    if codec::is_vp9(codec) {
        args(&["-deadline", "good", "-cpu-used", preset, "-row-mt", "1"])
    } else if codec::vendor(codec) == EncoderVendor::MediaFoundation {
        args(&["-hw_encoding", "1"])
    } else if codec::takes_preset(codec) {
        args(&["-preset", preset])
    } else {
        Vec::new()
    }
}

#[derive(Clone, Copy)]
pub struct BuildContext<'a> {
    pub availability: Option<&'a dyn EncoderAvailability>,
    pub scene_seconds: Option<&'a [f64]>,
    pub null_sink: &'a str,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pass<'a> {
    Single,
    First(Option<&'a str>),
    Second(Option<&'a str>),
}

impl<'a> Pass<'a> {
    fn arguments(self) -> Vec<String> {
        let (number, prefix) = match self {
            Self::Single => return Vec::new(),
            Self::First(prefix) => ("1", prefix),
            Self::Second(prefix) => ("2", prefix),
        };
        let mut a = flag("-pass", number).to_vec();
        if let Some(prefix) = prefix {
            a.extend(flag("-passlogfile", prefix));
        }
        a
    }
}

pub fn build(
    info: &MediaInfo,
    plan: &EncodePlan,
    output_path: &str,
    pass: Pass<'_>,
    context: BuildContext<'_>,
) -> Result<Vec<String>, PlanError> {
    let kodek = plan.codec.as_str();
    let first = matches!(pass, Pass::First(_));
    let mut a = args(&["-hide_banner", "-y"]);
    a.extend(codec::device_args(kodek));
    if benefits_from_hardware_decode(&info.video_codec) {
        a.extend(flag("-hwaccel", "auto"));
    }
    let mut streams = streams::for_output(info, plan, output_path);
    let cover = !first && streams.cover_map.is_some();
    let v = |ad: &str, kapakli: &str| if cover { kapakli } else { ad }.to_owned();

    let lead = plan
        .trim
        .map(|t| t.lead_seconds())
        .filter(|lead| *lead > 0.0);
    if let Some(lead) = lead {
        a.extend(flag("-ss", seconds(lead)));
    }
    if let Some(disc) = plan.disc {
        a.extend(flag("-f", "dvdvideo"));
        a.extend(flag("-title", disc.title.to_string()));
        if let Some(angle) = disc.angle {
            a.extend(flag("-angle", angle.to_string()));
        }
    }
    a.extend(streams.input_arguments());
    a.extend(flag("-i", &info.file_path));
    if !first {
        let external_audio = streams.audio.iter().find_map(|t| t.input_path.as_deref());
        for extra in streams.extra_inputs() {
            if let Some(lead) = lead {
                a.extend(flag("-ss", seconds(lead)));
            } else if plan.trim.is_none()
                && Some(extra) == external_audio
                && info.duration_seconds > 0.0
            {
                a.extend(flag("-t", seconds(info.duration_seconds)));
            }
            a.extend(flag("-i", extra));
        }
    }
    if let Some(trim) = plan.trim {
        a.extend(flag("-ss", seconds(trim.remainder_seconds())));
        a.extend(flag("-t", seconds(trim.duration_seconds())));
    }

    let upload = codec::upload_filters(kodek, &plan.pixel_format);
    if let Some(overlay) = filters::overlay_graph(info, plan, &streams.video_map) {
        streams.video_map = filters::OVERLAY_OUTPUT.into();
        let graph = if upload.is_empty() {
            overlay
        } else {
            let body = overlay
                .strip_suffix(filters::OVERLAY_OUTPUT)
                .unwrap_or(&overlay);
            format!("{body},{}{}", upload.join(","), filters::OVERLAY_OUTPUT)
        };
        a.extend(flag("-filter_complex", graph));
    } else {
        let mut chain = filters::filters(info, plan);
        chain.extend(upload);
        if !chain.is_empty() {
            a.extend([v("-vf", "-filter:v:0"), chain.join(",")]);
        }
    }
    a.extend(filters::plan_frame_rate_args(
        info,
        plan,
        if cover { ":v:0" } else { "" },
    ));
    a.extend([v("-c:v", "-c:v:0"), kodek.to_owned()]);
    let preset = if first {
        first_pass_preset(kodek, &plan.preset, plan.turbo_first_pass)
    } else {
        plan.preset.clone()
    };
    a.extend(speed_args(kodek, &preset));
    a.extend(thread_args(kodek, plan.encoder_threads));
    let tune = plan.tune.as_deref().filter(|t| is_valid_tune(kodek, t));
    let svt = kodek.eq_ignore_ascii_case("libsvtav1");
    if let Some(tune) = tune.filter(|_| !svt) {
        a.extend(flag("-tune", tune));
    }
    a.extend(rate_control_args(plan, pass)?);
    a.extend(keyframe_args(kodek, plan.fps, context.scene_seconds));
    if codec::takes_pixel_format_flag(kodek) {
        a.extend([v("-pix_fmt", "-pix_fmt:v:0"), plan.pixel_format.clone()]);
    }
    if let Some(profile) = codec::output_profile(kodek, &plan.pixel_format) {
        a.extend([v("-profile:v", "-profile:v:0"), profile.to_owned()]);
    }
    let mut psychovisual = psychovisual_args(kodek, context.availability);
    if let Some(tune) = tune.filter(|_| svt) {
        lock_svt_tune(&mut psychovisual, tune);
    }
    a.extend(psychovisual);
    a.extend(plan.hdr_color_args.iter().cloned());
    if let Some(path) = plan
        .hdr10_plus_metadata_path
        .as_deref()
        .filter(|p| !p.is_empty() && kodek.eq_ignore_ascii_case("libx265"))
    {
        a.extend(flag(
            "-x265-params",
            format!("dhdr10-info={}", escape_for_x265_params(path)),
        ));
    }
    a.extend(filters::color_args(plan));
    let dolby_vision = plan.dolby_vision_carried
        && plan.hdr_video_filter.as_deref().is_none_or(str::is_empty)
        && filters::color_matrix_filter(info, plan.filters.color_matrix).is_none()
        && hdr::carries_dolby_vision(info, kodek);
    if dolby_vision {
        a.extend(args(&hdr::DOLBY_VISION_ARGS));
    }
    if first {
        if let Some(turbo) = codec::turbo_first_pass_params(kodek).filter(|_| plan.turbo_first_pass)
        {
            a.extend(flag("-x265-params", turbo));
        }
        a.extend(plan.extra_args.iter().cloned());
        a.extend(flag("-map", &streams.video_map));
        a.extend(args(&["-an", "-sn", "-f", "null", context.null_sink]));
        return Ok(merge_encoder_params(&a));
    }
    a.extend(streams.output_arguments(plan.trim.is_some()));
    let mp4 = streams::is_mp4_family(streams.container);
    if mp4 {
        a.extend(flag("-movflags", "+faststart"));
    }
    if dolby_vision && mp4 {
        a.extend(args(&hdr::MP4_DOLBY_VISION_ARGS));
    }
    a.extend(streams.cover_attach_arguments(plan.cover_attachment_path.as_deref()));
    a.extend(plan.extra_args.iter().map(|arg| {
        if cover && matches!(arg.as_str(), "-level" | "-level:v") {
            "-level:v:0".to_owned()
        } else {
            arg.clone()
        }
    }));
    a.push(output_path.into());
    Ok(merge_encoder_params(&a))
}

fn rate_control_args(plan: &EncodePlan, pass: Pass<'_>) -> Result<Vec<String>, PlanError> {
    let kodek = plan.codec.as_str();
    let rate = plan.video_bitrate_k;
    let hardware = codec::is_hardware(kodek);
    let limits = |peak: f64, buffer: f64| {
        let k = |factor: f64| format!("{}k", (f64::from(rate) * factor) as i32);
        args(&["-maxrate", &k(peak), "-bufsize", &k(buffer)])
    };
    if plan.mode == EncodeMode::Crf {
        let crf = plan.crf.ok_or(PlanError::MissingCrf)?;
        let mut a = codec::quality_args(kodek, f64::from(crf))?;
        if supports_rate_limits(kodek) && !hardware && !codec::is_vp9(kodek) {
            a.extend(limits(CRF_VBV_PEAK_FACTOR, CRF_VBV_BUFFER_FACTOR));
        }
        return Ok(a);
    }
    let mut a = flag("-b:v", format!("{rate}k")).to_vec();
    if supports_rate_limits(kodek) {
        if plan.peak_equals_rate {
            a.extend(limits(1.0, 1.0));
        } else {
            let peak = peak_rate_factor(kodek, rate, plan.width, plan.height, plan.fps);
            a.extend(limits(peak, buffer_factor(kodek, peak)));
        }
    }
    if hardware {
        a.extend(codec::bitrate_rate_control_args(kodek));
    } else {
        a.extend(pass.arguments());
    }
    Ok(a)
}

fn lock_svt_tune(psychovisual: &mut Vec<String>, tune: &str) {
    let at = psychovisual
        .iter()
        .position(|p| p.eq_ignore_ascii_case("-svtav1-params"));
    if let Some(value) = at.and_then(|i| psychovisual.get_mut(i + 1)) {
        *value = value
            .split(':')
            .map(|part| {
                if part.to_ascii_lowercase().starts_with("tune=") {
                    format!("tune={tune}")
                } else {
                    part.to_owned()
                }
            })
            .collect::<Vec<_>>()
            .join(":");
    } else {
        psychovisual.extend(flag("-svtav1-params", format!("tune={tune}")));
    }
}

pub fn escape_for_x265_params(path: &str) -> String {
    let mut sonuc = String::with_capacity(path.len());
    for c in path.replace('\\', "/").chars() {
        if matches!(c, ':' | '=' | '\'') {
            sonuc.push('\\');
        }
        sonuc.push(c);
    }
    sonuc
}

pub fn merge_encoder_params(arguments: &[String]) -> Vec<String> {
    let mut merged: Vec<String> = Vec::with_capacity(arguments.len());
    let mut value_at: Vec<(String, usize)> = Vec::new();
    let mut it = arguments.iter().peekable();
    while let Some(arg) = it.next() {
        let joined = JOINED_PARAM_FLAGS
            .iter()
            .any(|f| f.eq_ignore_ascii_case(arg));
        let Some(value) = it.next_if(|_| joined) else {
            merged.push(arg.clone());
            continue;
        };
        if value.is_empty() {
            continue;
        }
        if let Some((_, at)) = value_at.iter().find(|(f, _)| f.eq_ignore_ascii_case(arg)) {
            merged[*at] = format!("{}:{value}", merged[*at]);
            continue;
        }
        merged.extend([arg.clone(), value.clone()]);
        value_at.push((arg.clone(), merged.len() - 1));
    }
    merged
}

pub fn psychovisual_args(
    codec: &str,
    availability: Option<&dyn EncoderAvailability>,
) -> Vec<String> {
    let supported = |option, value| {
        availability.is_some_and(|a| a.supports_encoder_option(codec, option, value))
    };
    for (kodek, option, value) in [
        ("libx265", "-x265-params", "psy-rd=2:psy-rdoq=1:aq-mode=2"),
        (
            "libsvtav1",
            "-svtav1-params",
            "tune=1:enable-variance-boost=0",
        ),
    ] {
        if codec.eq_ignore_ascii_case(kodek) {
            return if supported(option, value) {
                args(&[option, value])
            } else {
                Vec::new()
            };
        }
    }
    if codec::vendor(codec) == EncoderVendor::Nvenc && supported("-lookahead_level", "3") {
        return args(&["-rc-lookahead", "20", "-lookahead_level", "3"]);
    }
    Vec::new()
}

pub fn build_segment(
    info: &MediaInfo,
    plan: &EncodePlan,
    start_seconds: f64,
    duration_seconds: f64,
    output_path: &str,
    context: BuildContext<'_>,
) -> Result<Vec<String>, PlanError> {
    let start = plan.trim.map_or(0.0, |t| t.start_seconds) + start_seconds;
    if plan.mode == EncodeMode::PassThrough {
        let mut a = args(&["-hide_banner", "-y"]);
        a.extend(flag("-ss", seconds(start)));
        a.extend(flag("-i", &info.file_path));
        a.extend(flag("-t", seconds(duration_seconds)));
        a.extend(args(&["-map", "0:v:0", "-an", "-sn", "-c:v", "copy"]));
        if extension(output_path) == "mp4" {
            a.extend(flag("-movflags", "+faststart"));
        }
        a.push(output_path.into());
        return Ok(a);
    }
    let flat = EncodePlan {
        trim: None,
        ..plan.clone()
    };
    let mut a = build(info, &flat, output_path, Pass::Single, context)?;
    let input = a
        .iter()
        .position(|x| x == "-i")
        .ok_or(PlanError::MissingInput)?;
    a.splice(input..input, flag("-ss", seconds(start)));
    let last = a
        .iter()
        .rposition(|x| x == "-i")
        .ok_or(PlanError::MissingInput)?
        + 2;
    a.splice(last..last, flag("-t", seconds(duration_seconds)));
    Ok(a)
}

pub fn to_command_line(arguments: &[String]) -> String {
    std::iter::once("ffmpeg".to_owned())
        .chain(arguments.iter().map(|arg| {
            if arg.contains(' ') {
                format!("\"{arg}\"")
            } else {
                arg.clone()
            }
        }))
        .collect::<Vec<_>>()
        .join(" ")
}
