use super::*;
use vidshrink_core::engine::gif;

const KNOWN_VIDEO_CODECS: &[&str] = &[
    "libx264",
    "libx265",
    "libsvtav1",
    "libvpx-vp9",
    "h264_nvenc",
    "hevc_nvenc",
    "av1_nvenc",
    "h264_qsv",
    "hevc_qsv",
    "av1_qsv",
    "h264_amf",
    "hevc_amf",
    "av1_amf",
    "h264_videotoolbox",
    "hevc_videotoolbox",
    "h264_vaapi",
    "hevc_vaapi",
];

pub fn validate(r: &RecorderRequest, path: &str) -> Vec<String> {
    let mut errors = Vec::new();
    match (path.trim().is_empty(), container_of(path)) {
        (true, _) => errors.push("Output path is required.".into()),
        (false, None) => errors.push(format!(
            "The {} output extension is not one of the recorder's containers (mp4, mkv, mov, gif).",
            path_extension(path)
        )),
        (false, Some(written)) if written != r.container => errors.push(format!(
            "The output extension says {} but the selected container is {}.",
            extension(written),
            extension(r.container)
        )),
        _ => {}
    }
    if r.target == RecorderTargetKind::AudioOnly {
        audio_only_errors(r, &mut errors);
        return errors;
    }

    if r.fps <= 0 {
        errors.push("Frame rate must be greater than zero.".into());
    }
    if r.fps > MAX_FPS {
        errors.push(format!("Frame rate must not exceed {MAX_FPS}."));
    }
    if r.screen_index < 0 {
        errors.push("Screen index cannot be negative.".into());
    }
    if r.preset.trim().is_empty() {
        errors.push("Encoder preset is required.".into());
    }
    if !contains_ignore_case(KNOWN_VIDEO_CODECS, &r.video_codec) {
        errors.push(format!(
            "The {} video encoder is not one of the recorder's measured encoders.",
            r.video_codec
        ));
    } else {
        if let Some(platform) = codec::only_platform(&r.video_codec)
            && platform != r.platform
        {
            let name = match platform {
                HostPlatform::MacOs => "MacOS",
                HostPlatform::Windows => "Windows",
                HostPlatform::Linux => "Linux",
            };
            errors.push(format!(
                "The {} video encoder only runs on {name}.",
                r.video_codec
            ));
        }
        if r.rate_control == RecorderRateControl::Quality
            && !codec::has_quality_scale(&r.video_codec)
        {
            errors.push(format!(
                "The {} video encoder has no quality scale; use the bitrate arm.",
                r.video_codec
            ));
        }
    }

    region_errors(r, &mut errors);
    if let Some(scale) = r.scale {
        dimensions(scale.width, scale.height, "Output scale", &mut errors);
    }
    rate_control_errors(r, &mut errors);
    stream_shape_errors(r, &mut errors);
    colour_errors(r, &mut errors);
    limit_errors(r, &mut errors);
    gif_errors(r, &mut errors);
    webcam_errors(r, &mut errors);
    preview_errors(r, &mut errors);
    mask_errors(r, &mut errors);
    device_errors(r, &mut errors);
    device_mode_errors(r, &mut errors);
    frame_errors(r, &mut errors);
    if r.target == RecorderTargetKind::Window {
        window_errors(r, &mut errors);
    }
    screen_selection_errors(r, &mut errors);
    capture_errors(r, &mut errors);
    loopback_errors(r, &mut errors);
    audio_codec_errors(r, &mut errors);
    errors
}

fn has_audio(r: &RecorderRequest) -> bool {
    r.audio.as_ref().is_some_and(|a| a.input_count > 0)
}

fn audio_only_errors(r: &RecorderRequest, errors: &mut Vec<String>) {
    if !has_audio(r) {
        errors.push("Audio-only recording needs at least one audio input.".into());
    }
    if r.container == RecorderContainer::Gif {
        errors.push("Audio-only recording cannot be written to gif.".into());
    }
    if r.webcam.is_some() {
        errors.push("Audio-only recording has no picture to place a webcam on.".into());
    }
    if nonblank(r.preview_path.as_deref()).is_some() {
        errors.push("Audio-only recording has no picture to preview.".into());
    }
    if r.capture == RecorderCapture::Ddagrab {
        errors.push("Audio-only recording does not capture the screen.".into());
    }
    limit_errors(r, errors);
    loopback_errors(r, errors);
    device_mode_errors(r, errors);
    frame_errors(r, errors);
    audio_codec_errors(r, errors);
}

fn audio_codec_errors(r: &RecorderRequest, errors: &mut Vec<String>) {
    if (has_audio(r) || r.target == RecorderTargetKind::AudioOnly)
        && r.container != RecorderContainer::Gif
        && !audio_codecs_for(r.container).contains(&r.audio_codec.as_str())
    {
        errors.push(format!(
            "The {} audio encoder cannot be written to {}.",
            r.audio_codec,
            extension(r.container)
        ));
    }
}

fn loopback_errors(r: &RecorderRequest, errors: &mut Vec<String>) {
    if r.platform != HostPlatform::Windows && uses_loopback(r.audio.as_ref()) {
        errors.push("System audio loopback capture is only available on Windows.".into());
    }
}

fn dimensions(width: i32, height: i32, label: &str, errors: &mut Vec<String>) {
    if width <= 0 || height <= 0 {
        errors.push(format!("{label} dimensions must be positive."));
    } else if width % 2 != 0 || height % 2 != 0 {
        errors.push(format!(
            "{label} dimensions must be even for the selected pixel format."
        ));
    }
}

fn region_errors(r: &RecorderRequest, errors: &mut Vec<String>) {
    if r.target != RecorderTargetKind::Region {
        return;
    }
    let Some(region) = r.region else {
        errors.push("Region capture needs a rectangle.".into());
        return;
    };
    dimensions(region.width, region.height, "Region", errors);
    if region.x < 0 || region.y < 0 {
        let valid = if r.platform == HostPlatform::MacOs {
            mac_crop(r).is_some_and(|crop| crop.x >= 0 && crop.y >= 0)
        } else {
            !r.screens.is_empty() && covered(&r.screens, region)
        };
        if !valid {
            errors.push("Region offsets cannot be negative.".into());
        }
    }
}

fn rate_control_errors(r: &RecorderRequest, errors: &mut Vec<String>) {
    if r.rate_control != RecorderRateControl::Bitrate {
        if r.bitrate_kbps.is_some() || r.max_bitrate_kbps.is_some() || r.buffer_kbits.is_some() {
            errors.push("Bitrate values only belong to the bitrate rate-control arm; the quality arm ignores them.".into());
        }
        return;
    }
    let Some(rate) = r.bitrate_kbps else {
        errors.push("The bitrate arm needs a target video bitrate; the recorder has no measured default to fall back on.".into());
        return;
    };
    if rate <= 0 {
        errors.push("Target video bitrate must be greater than zero.".into());
    }
    if let Some(peak) = r.max_bitrate_kbps {
        if peak <= 0 {
            errors.push("Peak video bitrate must be greater than zero.".into());
        } else if peak < rate {
            errors.push("Peak video bitrate cannot be below the target video bitrate.".into());
        }
    }
    if r.buffer_kbits.is_some_and(|b| b <= 0) {
        errors.push("Rate-control buffer must be greater than zero.".into());
    }
}

fn stream_shape_errors(r: &RecorderRequest, errors: &mut Vec<String>) {
    if r.keyframe_seconds < 0 {
        errors.push("Keyframe interval cannot be negative.".into());
    } else if r.keyframe_seconds > MAX_KEYFRAME_SECONDS {
        errors.push(format!(
            "Keyframe interval must not exceed {MAX_KEYFRAME_SECONDS} seconds."
        ));
    }
    let codec = &r.video_codec;
    if let Some(profile) = nonblank(r.profile.as_deref()) {
        let allowed = profiles_for(codec);
        if allowed.is_empty() {
            errors.push(format!(
                "The {codec} encoder takes no -profile:v in the recorder arm."
            ));
        } else if !contains_ignore_case(allowed, profile) {
            errors.push(format!(
                "The {profile} profile is not one of the {codec} profiles ({}).",
                allowed.join(", ")
            ));
        } else if allowed == VP9_PROFILES
            && let Some(needed) = vp9_profile_for(&r.pixel_format)
            && needed != profile
        {
            errors.push(format!("The libvpx-vp9 profile {profile} cannot carry the {} pixel format; that format needs profile {needed}.", r.pixel_format));
        }
    }
    if let Some(tune) = nonblank(r.tune.as_deref()) {
        let allowed = tunes_for(codec);
        if allowed.is_empty() {
            errors.push(format!(
                "The {codec} encoder takes no -tune in the recorder arm."
            ));
        } else if !contains_ignore_case(allowed, tune) {
            errors.push(format!(
                "The {tune} tune is not one of the {codec} tunes ({}).",
                allowed.join(", ")
            ));
        }
    }
}

fn colour_errors(r: &RecorderRequest, errors: &mut Vec<String>) {
    let format = &r.pixel_format;
    let allowed = pixel_formats_for(&r.video_codec);
    if format.trim().is_empty() {
        errors.push("Pixel format is required.".into());
    } else if !contains_ignore_case(PIXEL_FORMATS, format) {
        errors.push(format!(
            "The {format} pixel format is not one of the recorder's pixel formats."
        ));
    } else if !contains_ignore_case(allowed, format) {
        errors.push(format!(
            "The {} encoder does not take the {format} pixel format ({}).",
            r.video_codec,
            allowed.join(", ")
        ));
    }
    if let Some(space) = nonblank(r.color_space.as_deref())
        && !contains_ignore_case(COLOR_SPACES, space)
    {
        errors.push(format!(
            "The {space} colour space is not one of the recorder's colour spaces."
        ));
    }
    if let Some(range) = nonblank(r.color_range.as_deref())
        && !contains_ignore_case(COLOR_RANGES, range)
    {
        errors.push(format!(
            "The {range} colour range is not one of the recorder's colour ranges."
        ));
    }
}

fn limit_errors(r: &RecorderRequest, errors: &mut Vec<String>) {
    if r.max_duration_ticks.is_some_and(|d| d <= 0) {
        errors.push("Recording time limit must be greater than zero.".into());
    }
    if r.max_megabytes
        .is_some_and(|cap| !cap.is_finite() || cap <= 0.0)
    {
        errors.push("Recording size limit must be greater than zero.".into());
    }
    if let Some(split) = r.split {
        if !split.is_set() {
            errors.push("Automatic splitting needs a duration or a size to split on.".into());
        }
        if split.duration_ticks.is_some_and(|d| d <= 0) {
            errors.push("Split duration must be greater than zero.".into());
        }
        if split.megabytes.is_some_and(|mb| mb <= 0.0) {
            errors.push("Split size must be greater than zero.".into());
        }
        if r.max_duration_ticks
            .zip(split.duration_ticks)
            .is_some_and(|(max, every)| every > max)
        {
            errors.push("Split duration cannot be longer than the recording time limit.".into());
        }
    }
}

fn gif_errors(r: &RecorderRequest, errors: &mut Vec<String>) {
    if r.container != RecorderContainer::Gif {
        return;
    }
    if has_audio(r) {
        errors.push("A GIF has no audio track; turn the audio inputs off.".into());
    }
    if r.split.is_some() {
        errors.push("A GIF recording is converted as one file and cannot be split.".into());
    }
    if r.max_megabytes.is_some() {
        errors.push(
            "A GIF is converted after capture, so its size cannot be capped while recording."
                .into(),
        );
    }
    if r.fps > gif::MAX_FPS {
        errors.push(format!("A GIF frame delay is counted in hundredths of a second; the frame rate must not exceed {}.", gif::MAX_FPS));
    }
}

fn camera_name_error(platform: HostPlatform, device: &str) -> Option<String> {
    match platform {
        HostPlatform::Windows if device.contains('"') => Some("A camera device name cannot contain a quotation mark.".into()),
        HostPlatform::MacOs if device.contains(':') => Some("An AVFoundation camera name cannot contain a colon; avfoundation splits its input at the first colon.".into()),
        HostPlatform::Linux if !device.starts_with(V4L2_DEVICE_PREFIX) => Some(format!("A Video4Linux camera is opened by its device file, which starts with {V4L2_DEVICE_PREFIX}.")),
        _ => None,
    }
}

fn webcam_errors(r: &RecorderRequest, errors: &mut Vec<String>) {
    let Some(cam) = &r.webcam else {
        return;
    };
    if cam.device.trim().is_empty() {
        errors.push("The webcam overlay needs a camera device.".into());
    } else if let Some(error) = camera_name_error(r.platform, &cam.device) {
        errors.push(error);
    }
    if !(MIN_WEBCAM_WIDTH..=MAX_WEBCAM_WIDTH).contains(&cam.width) || cam.width % 2 != 0 {
        errors.push(format!("The webcam width must be an even number between {MIN_WEBCAM_WIDTH} and {MAX_WEBCAM_WIDTH} pixels."));
    }
    if cam.placement.is_some_and(|p| {
        !((0.0..=1.0).contains(&p.x)
            && (0.0..=1.0).contains(&p.y)
            && (MIN_WEBCAM_SIZE..=MAX_WEBCAM_SIZE).contains(&p.size))
    }) {
        errors.push("The webcam position must lie between 0 and 1 and its size between 0.05 and 0.5 of the frame width.".into());
    }
}

fn preview_errors(r: &RecorderRequest, errors: &mut Vec<String>) {
    let Some(path) = nonblank(r.preview_path.as_deref()) else {
        return;
    };
    if !path_extension(path).eq_ignore_ascii_case(".jpg") {
        errors.push("The live preview image must be a .jpg file.".into());
    }
    if r.max_megabytes.is_some() {
        errors.push("The live preview cannot run with a size limit: ffmpeg keeps the preview output open after -fs closes the recording.".into());
    }
}

fn mask_errors(r: &RecorderRequest, errors: &mut Vec<String>) {
    if r.privacy_masks.is_empty() {
        return;
    }
    if r.privacy_masks
        .iter()
        .any(|m| m.width <= 0 || m.height <= 0)
    {
        errors.push("Every privacy mask must have a positive width and height.".into());
    }
    if matches!(
        r.target,
        RecorderTargetKind::Window | RecorderTargetKind::Device
    ) {
        errors.push("A privacy mask needs a screen or region target; the window frame does not follow desktop pixels.".into());
    } else if capture_area(r).is_none() {
        errors
            .push("The privacy mask cannot be placed because the capture area is unknown.".into());
    }
}
fn device_errors(r: &RecorderRequest, errors: &mut Vec<String>) {
    if r.target != RecorderTargetKind::Device {
        return;
    }
    let Some(device) = nonblank(r.device.as_deref()) else {
        errors.push("Device capture needs a camera or capture card name.".into());
        return;
    };
    if let Some(error) = camera_name_error(r.platform, device) {
        errors.push(error);
    } else if r
        .webcam
        .as_ref()
        .is_some_and(|cam| audio::ordinal_ignore_case(&cam.device, device))
    {
        errors.push(
            "The webcam overlay cannot use the device that is already the main picture.".into(),
        );
    }
}

fn device_mode_errors(r: &RecorderRequest, errors: &mut Vec<String>) {
    let Some(mode) = r.device_mode else {
        return;
    };
    if r.target != RecorderTargetKind::Device {
        errors.push(
            "A device resolution is only used when a camera or capture card is the main picture."
                .into(),
        );
    } else if r.platform != HostPlatform::Windows {
        errors.push(
            "A device resolution is read from DirectShow and is only available on Windows.".into(),
        );
    }
    if !mode.is_valid() {
        errors.push("A device resolution needs a positive width, height and frame rate.".into());
    }
}

fn frame_errors(r: &RecorderRequest, errors: &mut Vec<String>) {
    let Some(path) = nonblank(r.frame_path.as_deref()) else {
        return;
    };
    if r.target != RecorderTargetKind::Device {
        errors.push(
            "The last frame file is only kept when a camera or capture card is the main picture."
                .into(),
        );
    }
    if !path_extension(path).eq_ignore_ascii_case(".png") {
        errors.push("The last frame file must be a .png file.".into());
    }
    if r.max_megabytes.is_some() {
        errors.push("The last frame file cannot be kept with a size limit: ffmpeg keeps that output open after -fs closes the recording.".into());
    }
}

fn window_errors(r: &RecorderRequest, errors: &mut Vec<String>) {
    match r.platform {
        HostPlatform::Windows if r.capture != RecorderCapture::Ddagrab && nonblank(r.window_title.as_deref()).is_none() => {
            errors.push("Window capture on gdigrab needs the window title.".into());
        }
        HostPlatform::Linux if nonblank(r.window_id.as_deref()).is_none() => {
            errors.push("Window capture on x11grab needs the window id.".into());
        }
        HostPlatform::MacOs => match r.window_region {
            Some(rect) => {
                dimensions(rect.width, rect.height, "Window crop", errors);
                if rect.x < 0 || rect.y < 0 {
                    errors.push("Window crop offsets cannot be negative.".into());
                }
            }
            None => errors.push("avfoundation exposes screens and devices, not single windows; the window rectangle must be resolved to a screen crop first.".into()),
        },
        _ => {}
    }
}

fn screen_selection_errors(r: &RecorderRequest, errors: &mut Vec<String>) {
    if r.platform != HostPlatform::Windows {
        return;
    }
    if r.target != RecorderTargetKind::Screen {
        if r.screen_index != 0 {
            errors.push("A screen index only selects a monitor for whole-screen capture; window and region capture ignore it.".into());
        }
        if r.target == RecorderTargetKind::Region
            && !r.screens.is_empty()
            && let Some(region) = r.region
            && !covered(&r.screens, region)
        {
            errors.push(format!("The capture region {} at {},{} is not fully covered by the enumerated monitors; gdigrab records the uncovered part as black.", region.size(), region.x, region.y));
        }
    } else if if r.screens.is_empty() {
        r.screen_index != 0
    } else {
        region_for_screen(&r.screens, r.screen_index).is_none()
    } {
        errors.push(format!("gdigrab captures the whole desktop and does not take a screen index; monitor {} is not in the enumerated monitor bounds, so no region offset could be derived.", r.screen_index));
    }
}

fn capture_errors(r: &RecorderRequest, errors: &mut Vec<String>) {
    if r.capture != RecorderCapture::Ddagrab {
        return;
    }
    if r.target == RecorderTargetKind::Device {
        errors.push(
            "ddagrab captures the desktop; a camera or capture card is read through DirectShow."
                .into(),
        );
        return;
    }
    if r.platform != HostPlatform::Windows {
        errors.push("ddagrab (Desktop Duplication) exists only on Windows.".into());
        return;
    }
    let reason = match ddagrab_blocker(r) {
        DdagrabFallback::None => return,
        DdagrabFallback::NoOutputs => {
            "no DXGI output of the first graphics adapter was enumerated."
        }
        DdagrabFallback::NoWindowRect => "the window rectangle is unknown.",
        _ => "the capture area is not inside a single DXGI output.",
    };
    errors.push(format!("ddagrab cannot capture this request: {reason}"));
}
