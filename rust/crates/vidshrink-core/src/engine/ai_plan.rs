use super::arguments;
use super::calculator;
use super::codec::{self, HostPlatform};
use super::intermediate;
use super::options::PlanOptions;
use super::plan::{EncodeMode, EncodePlan};
use crate::json::Json;
use crate::media::MediaInfo;
use crate::sayi::bicim;

const VIDEO_CODECS: [&str; 21] = [
    "libx264",
    "libx265",
    "libsvtav1",
    "h264_nvenc",
    "hevc_nvenc",
    "h264_qsv",
    "hevc_qsv",
    "av1_nvenc",
    "av1_qsv",
    "h264_amf",
    "hevc_amf",
    "av1_amf",
    "h264_mf",
    "hevc_mf",
    "av1_mf",
    "h264_videotoolbox",
    "hevc_videotoolbox",
    "h264_vaapi",
    "hevc_vaapi",
    "av1_vaapi",
    "libvpx-vp9",
];
const AUDIO_CODECS: [&str; 7] = [
    "aac",
    "libopus",
    "libmp3lame",
    "ac3",
    "eac3",
    "flac",
    "copy",
];
const TUNES: [&str; 8] = [
    "film",
    "animation",
    "grain",
    "stillimage",
    "fastdecode",
    "zerolatency",
    "psnr",
    "ssim",
];
const PROFILES: [&str; 5] = ["baseline", "main", "high", "high10", "main10"];
const ASPECT_TOLERANCE: f64 = 0.015;
const FPS_TOLERANCE: f64 = 0.01;
const SIZE_TOLERANCE: f64 = 1.05;

#[derive(Debug, Clone, Default)]
pub struct AiPlan {
    pub plan: Option<EncodePlan>,
    pub reason: String,
    pub errors: Vec<String>,
    pub warnings: Vec<String>,
}

impl AiPlan {
    fn rejected(error: String) -> Self {
        Self {
            errors: vec![error],
            ..Self::default()
        }
    }
}

struct Raw {
    plan: EncodePlan,
    mode: String,
    reason: String,
}

struct BadField(&'static str);

fn one_of(list: &[&str], value: &str) -> bool {
    list.iter().any(|x| x.eq_ignore_ascii_case(value))
}

fn integer(name: &'static str, value: &Json) -> Result<i32, BadField> {
    value.as_i32().ok_or(BadField(name))
}

fn optional_integer(name: &'static str, value: &Json) -> Result<Option<i32>, BadField> {
    match value {
        Json::Null => Ok(None),
        value => integer(name, value).map(Some),
    }
}

fn text(name: &'static str, value: &Json) -> Result<Option<String>, BadField> {
    match value {
        Json::Null => Ok(None),
        Json::Str(text) => Ok(Some(text.clone())),
        _ => Err(BadField(name)),
    }
}

fn texts(name: &'static str, value: &Json) -> Result<Vec<String>, BadField> {
    match value {
        Json::Null => Ok(Vec::new()),
        Json::Arr(items) => items
            .iter()
            .map(|item| text(name, item)?.ok_or(BadField(name)))
            .collect(),
        _ => Err(BadField(name)),
    }
}

fn read(json: &Json) -> Result<Raw, BadField> {
    let mut plan = EncodePlan::default();
    let mut mode = "2pass".to_owned();
    let mut reason = String::new();
    for (key, value) in json.members().ok_or(BadField("$"))? {
        match key.to_ascii_lowercase().as_str() {
            "codec" => plan.codec = text("codec", value)?.unwrap_or_default(),
            "mode" => mode = text("mode", value)?.unwrap_or_default(),
            "videobitratek" => plan.video_bitrate_k = integer("videoBitrateK", value)?,
            "crf" => plan.crf = optional_integer("crf", value)?,
            "audiocodec" => plan.audio_codec = text("audioCodec", value)?,
            "audiobitratek" => plan.audio_bitrate_k = integer("audioBitrateK", value)?,
            "audiochannels" => plan.audio_channels = optional_integer("audioChannels", value)?,
            "width" => plan.width = integer("width", value)?,
            "height" => plan.height = integer("height", value)?,
            "fps" => {
                plan.fps = value
                    .as_f64()
                    .filter(|fps| fps.is_finite())
                    .ok_or(BadField("fps"))?;
            }
            "preset" => plan.preset = text("preset", value)?.unwrap_or_default(),
            "tune" => plan.tune = text("tune", value)?,
            "pixelformat" => {
                if let Some(format) = text("pixelFormat", value)? {
                    plan.pixel_format = format;
                }
            }
            "extraargs" => plan.extra_args = texts("extraArgs", value)?,
            "reason" => reason = text("reason", value)?.unwrap_or_default(),
            _ => {}
        }
    }
    Ok(Raw { plan, mode, reason })
}

fn fenced(raw: &str) -> Option<&str> {
    const FENCE: &str = "```";
    raw.match_indices(FENCE).find_map(|(at, _)| {
        let rest = &raw[at + FENCE.len()..];
        let rest = rest.strip_prefix("json").unwrap_or(rest).trim_start();
        if !rest.starts_with('{') {
            return None;
        }
        rest.match_indices('}')
            .find(|(end, _)| rest[end + 1..].trim_start().starts_with(FENCE))
            .map(|(end, _)| &rest[..=end])
    })
}

fn extract(raw: &str) -> Option<&str> {
    fenced(raw).or_else(|| {
        let start = raw.find('{')?;
        let end = raw.rfind('}')?;
        (end > start).then(|| &raw[start..=end])
    })
}

const fn platform_name(platform: Option<HostPlatform>) -> &'static str {
    match platform {
        Some(HostPlatform::MacOs) => "macOS",
        Some(HostPlatform::Linux) => "Linux",
        Some(HostPlatform::Windows) => "Windows",
        None => "another system",
    }
}

fn is_level(value: &str) -> bool {
    let value = value.strip_suffix('\n').unwrap_or(value);
    match *value.as_bytes() {
        [a] => a.is_ascii_digit(),
        [a, b'.', b] => a.is_ascii_digit() && b.is_ascii_digit(),
        _ => false,
    }
}

fn is_safe(flag: &str, value: &str) -> bool {
    match flag.to_ascii_lowercase().as_str() {
        "-tune" => one_of(&TUNES, value),
        "-profile:v" => one_of(&PROFILES, value),
        "-level:v" => is_level(value),
        "-aq-mode" => value
            .trim()
            .parse::<i32>()
            .is_ok_and(|n| (0..=4).contains(&n)),
        "-aq-strength" => value
            .trim()
            .parse::<f64>()
            .is_ok_and(|n| (0.0..=3.0).contains(&n)),
        _ => false,
    }
}

fn sanitize(raw: Vec<String>, warnings: &mut Vec<String>) -> Vec<String> {
    let mut kept = Vec::new();
    let mut rest = raw.into_iter().peekable();
    while let Some(flag) = rest.next() {
        match rest.next_if(|value| is_safe(&flag, value)) {
            Some(value) => kept.extend([flag, value]),
            None => warnings.push(format!(
                "Unsafe or unsupported extra argument was removed: {flag}"
            )),
        }
    }
    kept
}

pub fn parse(raw: &str, info: &MediaInfo, options: &PlanOptions) -> AiPlan {
    parse_on(raw, info, options, HostPlatform::current())
}

pub fn parse_on(
    raw: &str,
    info: &MediaInfo,
    options: &PlanOptions,
    platform: HostPlatform,
) -> AiPlan {
    let Some(json) = extract(raw) else {
        return AiPlan::rejected("No JSON object found in the pasted text.".into());
    };
    let json = match Json::parse_lenient(json) {
        Ok(json) => json,
        Err(error) => {
            return AiPlan::rejected(format!(
                "JSON could not be parsed: line {} is not valid.",
                error.line
            ));
        }
    };
    let Raw { plan, mode, reason } = match read(&json) {
        Ok(raw) => raw,
        Err(BadField(name)) => {
            return AiPlan::rejected(format!(
                "JSON could not be parsed: the value of {name} has the wrong type."
            ));
        }
    };
    let mut errors = Vec::new();
    let mut warnings = Vec::new();
    let mut plan = plan;
    check_codec(&plan.codec, &mode, platform, &mut errors);
    plan.pixel_format = codec::output_pixel_format(&plan.codec, &plan.pixel_format);

    let mode_text = mode;
    let mode = match mode_text.to_ascii_lowercase().as_str() {
        "crf" => EncodeMode::Crf,
        "passthrough" => EncodeMode::PassThrough,
        _ => EncodeMode::TwoPass,
    };
    if !one_of(&["crf", "2pass"], &mode_text) {
        errors.push(format!("Unsupported mode: {mode_text}"));
    }
    plan.mode = mode;
    if let Some(audio) = plan
        .audio_codec
        .as_deref()
        .filter(|a| !one_of(&AUDIO_CODECS, a))
    {
        errors.push(format!("Unsupported audio codec: {audio}"));
    }

    check_resolution(&mut plan, info, options, &mut errors, &mut warnings);
    check_fps(&mut plan, info, options, &mut warnings);

    if mode == EncodeMode::TwoPass && plan.video_bitrate_k <= 0 {
        errors.push("2pass mode requires a positive videoBitrateK.".into());
    }
    if mode == EncodeMode::Crf && plan.crf.is_none() {
        errors.push("crf mode requires a crf value.".into());
    }
    if let Some(crf) = plan.crf.filter(|crf| !(0..=51).contains(crf)) {
        errors.push(format!("crf out of range: {crf}"));
    }
    if !info.has_audio() && plan.audio_codec.is_some() {
        plan.audio_codec = None;
        plan.audio_bitrate_k = 0;
        warnings.push("The source has no audio track, audio settings were dropped.".into());
    }
    if plan.preset.trim().is_empty() {
        plan.preset = arguments::default_preset(&plan.codec).into();
    }
    if !arguments::is_valid_preset(&plan.codec, &plan.preset) {
        errors.push(format!(
            "Preset '{}' is invalid for codec '{}'.",
            plan.preset, plan.codec
        ));
    }
    if mode == EncodeMode::TwoPass
        && errors.is_empty()
        && let Some(estimated) = calculator::estimated_mb(&plan, info.duration_seconds)
        && estimated > options.target_mb * SIZE_TOLERANCE
    {
        warnings.push(format!(
            "These settings estimate to {} MB, above the {} MB target. The size-correction retry will fix it if it overshoots.",
            bicim(estimated, "0.0"),
            bicim(options.target_mb, "0.##")
        ));
    }
    plan.extra_args = sanitize(std::mem::take(&mut plan.extra_args), &mut warnings);
    AiPlan {
        plan: errors.is_empty().then_some(plan),
        reason,
        errors,
        warnings,
    }
}

fn check_codec(codec: &str, mode: &str, platform: HostPlatform, errors: &mut Vec<String>) {
    if intermediate::is_intermediate(codec) {
        errors.push(format!("Codec {codec} is an intermediate codec with a fixed bitrate per profile and cannot aim at a target size; use the Convert tab for it."));
    } else if !one_of(&VIDEO_CODECS, codec) {
        errors.push(format!("Unsupported codec: {codec}"));
    } else if !codec::is_offered_on(codec, platform) {
        errors.push(format!(
            "Codec {codec} is only available on {}.",
            platform_name(codec::only_platform(codec))
        ));
    }
    if !codec::has_quality_scale(codec) && mode.eq_ignore_ascii_case("crf") {
        errors.push(format!(
            "Codec {codec} has no measured quality scale, so it runs in 2pass mode only."
        ));
    }
}

fn check_resolution(
    plan: &mut EncodePlan,
    info: &MediaInfo,
    options: &PlanOptions,
    errors: &mut Vec<String>,
    warnings: &mut Vec<String>,
) {
    if plan.width <= 0 || plan.height <= 0 {
        (plan.width, plan.height) = (info.width, info.height);
        warnings.push("Resolution was missing, fell back to the source resolution.".into());
    }
    if plan.width % 2 != 0 {
        plan.width = plan.width.wrapping_add(1);
        warnings.push("Width was odd, rounded up by one pixel.".into());
    }
    if plan.height % 2 != 0 {
        plan.height = plan.height.wrapping_add(1);
        warnings.push("Height was odd, rounded up by one pixel.".into());
    }
    if !options.allow_resolution_drop && (plan.width, plan.height) != (info.width, info.height) {
        plan.width = info.width - info.width % 2;
        plan.height = info.height - info.height % 2;
        warnings.push(
            "Resolution reduction is disabled, so the source resolution was restored.".into(),
        );
        return;
    }
    if plan.width > info.width || plan.height > info.height {
        errors.push("AI plans cannot upscale beyond the source resolution.".into());
    }
    let aspect = |width: i32, height: i32| f64::from(width) / f64::from(height.max(1));
    let ratio = aspect(plan.width, plan.height) / aspect(info.width, info.height);
    if (ratio - 1.0).abs() > ASPECT_TOLERANCE {
        errors.push("AI plan resolution must preserve the source aspect ratio.".into());
    }
}

fn check_fps(
    plan: &mut EncodePlan,
    info: &MediaInfo,
    options: &PlanOptions,
    warnings: &mut Vec<String>,
) {
    if plan.fps <= 0.0 {
        plan.fps = info.fps;
        warnings.push("Frame rate was missing, fell back to the source frame rate.".into());
    }
    if plan.fps > info.fps + FPS_TOLERANCE {
        plan.fps = info.fps;
        warnings.push("Frame rate above the source was requested, clamped to the source.".into());
    }
    if !options.allow_fps_drop && plan.fps < info.fps - FPS_TOLERANCE {
        plan.fps = info.fps;
        warnings.push(
            "Frame-rate reduction is disabled, so the source frame rate was restored.".into(),
        );
    }
}

const fn mode_name(mode: EncodeMode) -> &'static str {
    match mode {
        EncodeMode::Crf => "crf",
        EncodeMode::TwoPass => "2pass",
        EncodeMode::PassThrough => "passthrough",
    }
}

pub fn prompt(info: &MediaInfo, options: &PlanOptions, local: &EncodePlan) -> String {
    let yes = |value: bool| if value { "yes" } else { "no" };
    let audio = match &info.audio_codec {
        Some(codec) => format!(
            "{codec}, {} kbps, {} channel(s)",
            info.audio_bitrate_bps / 1000,
            info.audio_channels
        ),
        None => "none".into(),
    };
    format!(
        r#"You are a video encoding expert. Pick ffmpeg settings that shrink the source below to the target size with the least possible visual quality loss.

SOURCE
- duration: {duration} s
- resolution: {width}x{height} @ {fps} fps
- video codec: {codec}, pixel format: {pixel_format}, HDR: {hdr}
- current size: {size} MB, total bitrate: {bitrate} kbps
- audio: {audio}

GOAL
- target size: {target} MB (hard ceiling)
- intent: {intent:?}
- codec preference: {preference:?}
- resolution may be reduced: {resolution_drop}
- frame rate may be reduced: {fps_drop}

BASELINE (what this program would do on its own — beat it or confirm it)
- {local_codec} / {local_mode} / {local_video}k video / {local_audio}k audio / {local_width}x{local_height} @ {local_fps} / preset {local_preset}

ANSWER FORMAT
Reply with a single JSON object and nothing else. No markdown fences, no commentary.
{{
  "codec": "libx264 | libx265 | libsvtav1",
  "mode": "crf | 2pass",
  "videoBitrateK": 0,
  "crf": null,
  "audioCodec": "aac | libopus | null",
  "audioBitrateK": 0,
  "width": 0,
  "height": 0,
  "fps": 0,
  "preset": "slow",
  "extraArgs": [],
  "reason": "one or two sentences"
}}
Rules: width and height must be even numbers. If mode is "2pass", videoBitrateK must be set and crf must be null. If mode is "crf", crf must be set. videoBitrateK + audioBitrateK must not exceed the target size for the given duration.
"#,
        duration = bicim(info.duration_seconds, "0.##"),
        width = info.width,
        height = info.height,
        fps = bicim(info.fps, "0.##"),
        codec = info.video_codec,
        pixel_format = info.pixel_format.as_deref().unwrap_or("unknown"),
        hdr = yes(info.is_hdr),
        size = bicim(info.file_size_mb(), "0.0"),
        bitrate = info.total_bitrate_bps / 1000,
        target = bicim(options.target_mb, "0.##"),
        intent = options.intent,
        preference = options.codec,
        resolution_drop = yes(options.allow_resolution_drop),
        fps_drop = yes(options.allow_fps_drop),
        local_codec = local.codec,
        local_mode = mode_name(local.mode),
        local_video = local.video_bitrate_k,
        local_audio = local.audio_bitrate_k,
        local_width = local.width,
        local_height = local.height,
        local_fps = bicim(local.fps, "0.##"),
        local_preset = local.preset,
    )
}

pub fn differences(from: &EncodePlan, to: &EncodePlan) -> Vec<String> {
    let number = |value: Option<i32>, missing: &str| {
        value.map_or_else(|| missing.to_owned(), |n| n.to_string())
    };
    let mut list = Vec::new();
    let mut add = |changed: bool, name: &str, before: String, after: String| {
        if changed {
            list.push(format!("{name}: {before} → {after}"));
        }
    };
    add(
        from.codec != to.codec,
        "codec",
        from.codec.clone(),
        to.codec.clone(),
    );
    add(
        from.mode != to.mode,
        "mode",
        mode_name(from.mode).into(),
        mode_name(to.mode).into(),
    );
    add(
        from.video_bitrate_k != to.video_bitrate_k,
        "video bitrate",
        format!("{}k", from.video_bitrate_k),
        format!("{}k", to.video_bitrate_k),
    );
    add(
        from.crf != to.crf,
        "crf",
        number(from.crf, "-"),
        number(to.crf, "-"),
    );
    add(
        from.audio_codec != to.audio_codec,
        "audio codec",
        from.audio_codec.clone().unwrap_or_default(),
        to.audio_codec.clone().unwrap_or_default(),
    );
    add(
        from.audio_bitrate_k != to.audio_bitrate_k,
        "audio bitrate",
        format!("{}k", from.audio_bitrate_k),
        format!("{}k", to.audio_bitrate_k),
    );
    add(
        from.audio_channels != to.audio_channels,
        "audio channels",
        number(from.audio_channels, "source"),
        number(to.audio_channels, "source"),
    );
    add(
        (from.width, from.height) != (to.width, to.height),
        "resolution",
        format!("{}x{}", from.width, from.height),
        format!("{}x{}", to.width, to.height),
    );
    add(
        (from.fps - to.fps).abs() > FPS_TOLERANCE,
        "fps",
        bicim(from.fps, "0.##"),
        bicim(to.fps, "0.##"),
    );
    add(
        from.preset != to.preset,
        "preset",
        from.preset.clone(),
        to.preset.clone(),
    );
    add(
        from.tune != to.tune,
        "tune",
        from.tune.clone().unwrap_or_else(|| "-".into()),
        to.tune.clone().unwrap_or_else(|| "-".into()),
    );
    list
}
