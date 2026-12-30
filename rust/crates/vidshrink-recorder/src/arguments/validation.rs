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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum ValidationKind {
    OutputRequired,
    OutputExtensionUnsupported,
    ContainerMismatch,
    FrameRateNonPositive,
    FrameRateTooHigh,
    ScreenIndexNegative,
    PresetRequired,
    UnknownVideoEncoder,
    VideoEncoderPlatform,
    NoQualityScale,
    AudioInputRequired,
    AudioOnlyGif,
    AudioOnlyWebcam,
    AudioOnlyPreview,
    AudioOnlyDdagrab,
    IncompatibleAudioEncoder,
    LoopbackPlatform,
    NonPositiveDimensions(DimensionTarget),
    OddDimensions(DimensionTarget),
    RegionRequired,
    NegativeRegionOffset,
    UnexpectedBitrate,
    BitrateRequired,
    TargetBitrateNonPositive,
    PeakBitrateNonPositive,
    PeakBelowTarget,
    BufferNonPositive,
    NegativeKeyframeInterval,
    KeyframeIntervalTooHigh,
    ProfileUnsupported,
    ProfileUnknown,
    Vp9ProfileMismatch,
    TuneUnsupported,
    TuneUnknown,
    PixelFormatRequired,
    PixelFormatUnknown,
    PixelFormatUnsupported,
    ColorSpaceUnknown,
    ColorRangeUnknown,
    DurationLimitNonPositive,
    SizeLimitNonPositive,
    SplitLimitRequired,
    SplitDurationNonPositive,
    SplitSizeNonPositive,
    SplitDurationExceedsLimit,
    GifAudio,
    GifSplit,
    GifSizeLimit,
    GifFrameRateTooHigh,
    CameraNameQuote,
    CameraNameColon,
    CameraPathRequired,
    WebcamDeviceRequired,
    WebcamWidth,
    WebcamPlacement,
    PreviewExtension,
    PreviewSizeLimit,
    MaskDimensions,
    MaskUnsupportedTarget,
    MaskUnknownArea,
    DeviceRequired,
    DeviceAlreadyUsed,
    DeviceModeUnsupportedTarget,
    DeviceModePlatform,
    DeviceModeInvalid,
    FrameUnsupportedTarget,
    FrameExtension,
    FrameSizeLimit,
    WindowTitleRequired,
    WindowIdRequired,
    NegativeWindowCrop,
    WindowCropRequired,
    UnexpectedScreenIndex,
    RegionNotCovered,
    ScreenNotFound,
    DdagrabDevice,
    DdagrabPlatform,
    DdagrabUnavailable(DdagrabFallback),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DimensionTarget {
    Region,
    OutputScale,
    WindowCrop,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ValidationError {
    pub kind: ValidationKind,
    message: String,
}

impl ValidationError {
    fn new(kind: ValidationKind, message: impl Into<String>) -> Self {
        Self {
            kind,
            message: message.into(),
        }
    }

    pub fn message(&self) -> &str {
        &self.message
    }
}

impl std::ops::Deref for ValidationError {
    type Target = str;

    fn deref(&self) -> &str {
        self.message()
    }
}

impl std::fmt::Display for ValidationError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.message())
    }
}

impl std::error::Error for ValidationError {}

pub fn validate_messages(r: &RecorderRequest, path: &str) -> Vec<String> {
    validate(r, path)
        .into_iter()
        .map(|error| error.message)
        .collect()
}

pub fn validate(r: &RecorderRequest, path: &str) -> Vec<ValidationError> {
    let mut errors = Vec::new();
    match (path.trim().is_empty(), container_of(path)) {
        (true, _) => errors.push(ValidationError::new(ValidationKind::OutputRequired, "Output path is required.")),
        (false, None) => errors.push(ValidationError::new(ValidationKind::OutputExtensionUnsupported, format!(
            "The {} output extension is not one of the recorder's containers (mp4, mkv, mov, gif).",
            path_extension(path)
        ))),
        (false, Some(written)) if written != r.container => errors.push(ValidationError::new(ValidationKind::ContainerMismatch, format!(
            "The output extension says {} but the selected container is {}.",
            extension(written),
            extension(r.container)
        ))),
        _ => {}
    }
    if r.target == RecorderTargetKind::AudioOnly {
        audio_only_errors(r, &mut errors);
        return errors;
    }

    if r.fps <= 0 {
        errors.push(ValidationError::new(
            ValidationKind::FrameRateNonPositive,
            "Frame rate must be greater than zero.",
        ));
    }
    if r.fps > MAX_FPS {
        errors.push(ValidationError::new(
            ValidationKind::FrameRateTooHigh,
            format!("Frame rate must not exceed {MAX_FPS}."),
        ));
    }
    if r.screen_index < 0 {
        errors.push(ValidationError::new(
            ValidationKind::ScreenIndexNegative,
            "Screen index cannot be negative.",
        ));
    }
    if r.preset.trim().is_empty() {
        errors.push(ValidationError::new(
            ValidationKind::PresetRequired,
            "Encoder preset is required.",
        ));
    }
    if !contains_ignore_case(KNOWN_VIDEO_CODECS, &r.video_codec) {
        errors.push(ValidationError::new(
            ValidationKind::UnknownVideoEncoder,
            format!(
                "The {} video encoder is not one of the recorder's measured encoders.",
                r.video_codec
            ),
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
            errors.push(ValidationError::new(
                ValidationKind::VideoEncoderPlatform,
                format!("The {} video encoder only runs on {name}.", r.video_codec),
            ));
        }
        if r.rate_control == RecorderRateControl::Quality
            && !codec::has_quality_scale(&r.video_codec)
        {
            errors.push(ValidationError::new(
                ValidationKind::NoQualityScale,
                format!(
                    "The {} video encoder has no quality scale; use the bitrate arm.",
                    r.video_codec
                ),
            ));
        }
    }

    region_errors(r, &mut errors);
    if let Some(scale) = r.scale {
        dimensions(
            scale.width,
            scale.height,
            DimensionTarget::OutputScale,
            &mut errors,
        );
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

fn audio_only_errors(r: &RecorderRequest, errors: &mut Vec<ValidationError>) {
    if !has_audio(r) {
        errors.push(ValidationError::new(
            ValidationKind::AudioInputRequired,
            "Audio-only recording needs at least one audio input.",
        ));
    }
    if r.container == RecorderContainer::Gif {
        errors.push(ValidationError::new(
            ValidationKind::AudioOnlyGif,
            "Audio-only recording cannot be written to gif.",
        ));
    }
    if r.webcam.is_some() {
        errors.push(ValidationError::new(
            ValidationKind::AudioOnlyWebcam,
            "Audio-only recording has no picture to place a webcam on.",
        ));
    }
    if nonblank(r.preview_path.as_deref()).is_some() {
        errors.push(ValidationError::new(
            ValidationKind::AudioOnlyPreview,
            "Audio-only recording has no picture to preview.",
        ));
    }
    if r.capture == RecorderCapture::Ddagrab {
        errors.push(ValidationError::new(
            ValidationKind::AudioOnlyDdagrab,
            "Audio-only recording does not capture the screen.",
        ));
    }
    limit_errors(r, errors);
    loopback_errors(r, errors);
    device_mode_errors(r, errors);
    frame_errors(r, errors);
    audio_codec_errors(r, errors);
}

fn audio_codec_errors(r: &RecorderRequest, errors: &mut Vec<ValidationError>) {
    if (has_audio(r) || r.target == RecorderTargetKind::AudioOnly)
        && r.container != RecorderContainer::Gif
        && !audio_codecs_for(r.container).contains(&r.audio_codec.as_str())
    {
        errors.push(ValidationError::new(
            ValidationKind::IncompatibleAudioEncoder,
            format!(
                "The {} audio encoder cannot be written to {}.",
                r.audio_codec,
                extension(r.container)
            ),
        ));
    }
}

fn loopback_errors(r: &RecorderRequest, errors: &mut Vec<ValidationError>) {
    if r.platform != HostPlatform::Windows && uses_loopback(r.audio.as_ref()) {
        errors.push(ValidationError::new(
            ValidationKind::LoopbackPlatform,
            "System audio loopback capture is only available on Windows.",
        ));
    }
}

fn dimensions(width: i32, height: i32, target: DimensionTarget, errors: &mut Vec<ValidationError>) {
    let label = match target {
        DimensionTarget::Region => "Region",
        DimensionTarget::OutputScale => "Output scale",
        DimensionTarget::WindowCrop => "Window crop",
    };
    if width <= 0 || height <= 0 {
        errors.push(ValidationError::new(
            ValidationKind::NonPositiveDimensions(target),
            format!("{label} dimensions must be positive."),
        ));
    } else if width % 2 != 0 || height % 2 != 0 {
        errors.push(ValidationError::new(
            ValidationKind::OddDimensions(target),
            format!("{label} dimensions must be even for the selected pixel format."),
        ));
    }
}

fn region_errors(r: &RecorderRequest, errors: &mut Vec<ValidationError>) {
    if r.target != RecorderTargetKind::Region {
        return;
    }
    let Some(region) = r.region else {
        errors.push(ValidationError::new(
            ValidationKind::RegionRequired,
            "Region capture needs a rectangle.",
        ));
        return;
    };
    dimensions(region.width, region.height, DimensionTarget::Region, errors);
    if region.x < 0 || region.y < 0 {
        let valid = if r.platform == HostPlatform::MacOs {
            mac_crop(r).is_some_and(|crop| crop.x >= 0 && crop.y >= 0)
        } else {
            !r.screens.is_empty() && covered(&r.screens, region)
        };
        if !valid {
            errors.push(ValidationError::new(
                ValidationKind::NegativeRegionOffset,
                "Region offsets cannot be negative.",
            ));
        }
    }
}

fn rate_control_errors(r: &RecorderRequest, errors: &mut Vec<ValidationError>) {
    if r.rate_control != RecorderRateControl::Bitrate {
        if r.bitrate_kbps.is_some() || r.max_bitrate_kbps.is_some() || r.buffer_kbits.is_some() {
            errors.push(ValidationError::new(ValidationKind::UnexpectedBitrate, "Bitrate values only belong to the bitrate rate-control arm; the quality arm ignores them."));
        }
        return;
    }
    let Some(rate) = r.bitrate_kbps else {
        errors.push(ValidationError::new(ValidationKind::BitrateRequired, "The bitrate arm needs a target video bitrate; the recorder has no measured default to fall back on."));
        return;
    };
    if rate <= 0 {
        errors.push(ValidationError::new(
            ValidationKind::TargetBitrateNonPositive,
            "Target video bitrate must be greater than zero.",
        ));
    }
    if let Some(peak) = r.max_bitrate_kbps {
        if peak <= 0 {
            errors.push(ValidationError::new(
                ValidationKind::PeakBitrateNonPositive,
                "Peak video bitrate must be greater than zero.",
            ));
        } else if peak < rate {
            errors.push(ValidationError::new(
                ValidationKind::PeakBelowTarget,
                "Peak video bitrate cannot be below the target video bitrate.",
            ));
        }
    }
    if r.buffer_kbits.is_some_and(|b| b <= 0) {
        errors.push(ValidationError::new(
            ValidationKind::BufferNonPositive,
            "Rate-control buffer must be greater than zero.",
        ));
    }
}

fn stream_shape_errors(r: &RecorderRequest, errors: &mut Vec<ValidationError>) {
    if r.keyframe_seconds < 0 {
        errors.push(ValidationError::new(
            ValidationKind::NegativeKeyframeInterval,
            "Keyframe interval cannot be negative.",
        ));
    } else if r.keyframe_seconds > MAX_KEYFRAME_SECONDS {
        errors.push(ValidationError::new(
            ValidationKind::KeyframeIntervalTooHigh,
            format!("Keyframe interval must not exceed {MAX_KEYFRAME_SECONDS} seconds."),
        ));
    }
    let codec = &r.video_codec;
    if let Some(profile) = nonblank(r.profile.as_deref()) {
        let allowed = profiles_for(codec);
        if allowed.is_empty() {
            errors.push(ValidationError::new(
                ValidationKind::ProfileUnsupported,
                format!("The {codec} encoder takes no -profile:v in the recorder arm."),
            ));
        } else if !contains_ignore_case(allowed, profile) {
            errors.push(ValidationError::new(
                ValidationKind::ProfileUnknown,
                format!(
                    "The {profile} profile is not one of the {codec} profiles ({}).",
                    allowed.join(", ")
                ),
            ));
        } else if allowed == VP9_PROFILES
            && let Some(needed) = vp9_profile_for(&r.pixel_format)
            && needed != profile
        {
            errors.push(ValidationError::new(ValidationKind::Vp9ProfileMismatch, format!("The libvpx-vp9 profile {profile} cannot carry the {} pixel format; that format needs profile {needed}.", r.pixel_format)));
        }
    }
    if let Some(tune) = nonblank(r.tune.as_deref()) {
        let allowed = tunes_for(codec);
        if allowed.is_empty() {
            errors.push(ValidationError::new(
                ValidationKind::TuneUnsupported,
                format!("The {codec} encoder takes no -tune in the recorder arm."),
            ));
        } else if !contains_ignore_case(allowed, tune) {
            errors.push(ValidationError::new(
                ValidationKind::TuneUnknown,
                format!(
                    "The {tune} tune is not one of the {codec} tunes ({}).",
                    allowed.join(", ")
                ),
            ));
        }
    }
}

fn colour_errors(r: &RecorderRequest, errors: &mut Vec<ValidationError>) {
    let format = &r.pixel_format;
    let allowed = pixel_formats_for(&r.video_codec);
    if format.trim().is_empty() {
        errors.push(ValidationError::new(
            ValidationKind::PixelFormatRequired,
            "Pixel format is required.",
        ));
    } else if !contains_ignore_case(PIXEL_FORMATS, format) {
        errors.push(ValidationError::new(
            ValidationKind::PixelFormatUnknown,
            format!("The {format} pixel format is not one of the recorder's pixel formats."),
        ));
    } else if !contains_ignore_case(allowed, format) {
        errors.push(ValidationError::new(
            ValidationKind::PixelFormatUnsupported,
            format!(
                "The {} encoder does not take the {format} pixel format ({}).",
                r.video_codec,
                allowed.join(", ")
            ),
        ));
    }
    if let Some(space) = nonblank(r.color_space.as_deref())
        && !contains_ignore_case(COLOR_SPACES, space)
    {
        errors.push(ValidationError::new(
            ValidationKind::ColorSpaceUnknown,
            format!("The {space} colour space is not one of the recorder's colour spaces."),
        ));
    }
    if let Some(range) = nonblank(r.color_range.as_deref())
        && !contains_ignore_case(COLOR_RANGES, range)
    {
        errors.push(ValidationError::new(
            ValidationKind::ColorRangeUnknown,
            format!("The {range} colour range is not one of the recorder's colour ranges."),
        ));
    }
}

fn limit_errors(r: &RecorderRequest, errors: &mut Vec<ValidationError>) {
    if r.max_duration_ticks.is_some_and(|d| d <= 0) {
        errors.push(ValidationError::new(
            ValidationKind::DurationLimitNonPositive,
            "Recording time limit must be greater than zero.",
        ));
    }
    if r.max_megabytes
        .is_some_and(|cap| !cap.is_finite() || cap <= 0.0)
    {
        errors.push(ValidationError::new(
            ValidationKind::SizeLimitNonPositive,
            "Recording size limit must be greater than zero.",
        ));
    }
    if let Some(split) = r.split {
        if !split.is_set() {
            errors.push(ValidationError::new(
                ValidationKind::SplitLimitRequired,
                "Automatic splitting needs a duration or a size to split on.",
            ));
        }
        if split.duration_ticks.is_some_and(|d| d <= 0) {
            errors.push(ValidationError::new(
                ValidationKind::SplitDurationNonPositive,
                "Split duration must be greater than zero.",
            ));
        }
        if split.megabytes.is_some_and(|mb| mb <= 0.0) {
            errors.push(ValidationError::new(
                ValidationKind::SplitSizeNonPositive,
                "Split size must be greater than zero.",
            ));
        }
        if r.max_duration_ticks
            .zip(split.duration_ticks)
            .is_some_and(|(max, every)| every > max)
        {
            errors.push(ValidationError::new(
                ValidationKind::SplitDurationExceedsLimit,
                "Split duration cannot be longer than the recording time limit.",
            ));
        }
    }
}

fn gif_errors(r: &RecorderRequest, errors: &mut Vec<ValidationError>) {
    if r.container != RecorderContainer::Gif {
        return;
    }
    if has_audio(r) {
        errors.push(ValidationError::new(
            ValidationKind::GifAudio,
            "A GIF has no audio track; turn the audio inputs off.",
        ));
    }
    if r.split.is_some() {
        errors.push(ValidationError::new(
            ValidationKind::GifSplit,
            "A GIF recording is converted as one file and cannot be split.",
        ));
    }
    if r.max_megabytes.is_some() {
        errors.push(ValidationError::new(
            ValidationKind::GifSizeLimit,
            "A GIF is converted after capture, so its size cannot be capped while recording.",
        ));
    }
    if r.fps > gif::MAX_FPS {
        errors.push(ValidationError::new(ValidationKind::GifFrameRateTooHigh, format!("A GIF frame delay is counted in hundredths of a second; the frame rate must not exceed {}.", gif::MAX_FPS)));
    }
}

fn camera_name_error(platform: HostPlatform, device: &str) -> Option<ValidationError> {
    match platform {
        HostPlatform::Windows if device.contains('"') => Some(ValidationError::new(
            ValidationKind::CameraNameQuote,
            "A camera device name cannot contain a quotation mark.",
        )),
        HostPlatform::MacOs if device.contains(':') => Some(ValidationError::new(
            ValidationKind::CameraNameColon,
            "An AVFoundation camera name cannot contain a colon; avfoundation splits its input at the first colon.",
        )),
        HostPlatform::Linux if !device.starts_with(V4L2_DEVICE_PREFIX) => {
            Some(ValidationError::new(
                ValidationKind::CameraPathRequired,
                format!(
                    "A Video4Linux camera is opened by its device file, which starts with {V4L2_DEVICE_PREFIX}."
                ),
            ))
        }
        _ => None,
    }
}

fn webcam_errors(r: &RecorderRequest, errors: &mut Vec<ValidationError>) {
    let Some(cam) = &r.webcam else {
        return;
    };
    if cam.device.trim().is_empty() {
        errors.push(ValidationError::new(
            ValidationKind::WebcamDeviceRequired,
            "The webcam overlay needs a camera device.",
        ));
    } else if let Some(error) = camera_name_error(r.platform, &cam.device) {
        errors.push(error);
    }
    if !(MIN_WEBCAM_WIDTH..=MAX_WEBCAM_WIDTH).contains(&cam.width) || cam.width % 2 != 0 {
        errors.push(ValidationError::new(ValidationKind::WebcamWidth, format!("The webcam width must be an even number between {MIN_WEBCAM_WIDTH} and {MAX_WEBCAM_WIDTH} pixels.")));
    }
    if cam.placement.is_some_and(|p| {
        !((0.0..=1.0).contains(&p.x)
            && (0.0..=1.0).contains(&p.y)
            && (MIN_WEBCAM_SIZE..=MAX_WEBCAM_SIZE).contains(&p.size))
    }) {
        errors.push(ValidationError::new(ValidationKind::WebcamPlacement, "The webcam position must lie between 0 and 1 and its size between 0.05 and 0.5 of the frame width."));
    }
}

fn preview_errors(r: &RecorderRequest, errors: &mut Vec<ValidationError>) {
    let Some(path) = nonblank(r.preview_path.as_deref()) else {
        return;
    };
    if !path_extension(path).eq_ignore_ascii_case(".jpg") {
        errors.push(ValidationError::new(
            ValidationKind::PreviewExtension,
            "The live preview image must be a .jpg file.",
        ));
    }
    if r.max_megabytes.is_some() {
        errors.push(ValidationError::new(ValidationKind::PreviewSizeLimit, "The live preview cannot run with a size limit: ffmpeg keeps the preview output open after -fs closes the recording."));
    }
}

fn mask_errors(r: &RecorderRequest, errors: &mut Vec<ValidationError>) {
    if r.privacy_masks.is_empty() {
        return;
    }
    if r.privacy_masks
        .iter()
        .any(|m| m.width <= 0 || m.height <= 0)
    {
        errors.push(ValidationError::new(
            ValidationKind::MaskDimensions,
            "Every privacy mask must have a positive width and height.",
        ));
    }
    if matches!(
        r.target,
        RecorderTargetKind::Window | RecorderTargetKind::Device
    ) {
        errors.push(ValidationError::new(ValidationKind::MaskUnsupportedTarget, "A privacy mask needs a screen or region target; the window frame does not follow desktop pixels."));
    } else if capture_area(r).is_none() {
        errors.push(ValidationError::new(
            ValidationKind::MaskUnknownArea,
            "The privacy mask cannot be placed because the capture area is unknown.",
        ));
    }
}
fn device_errors(r: &RecorderRequest, errors: &mut Vec<ValidationError>) {
    if r.target != RecorderTargetKind::Device {
        return;
    }
    let Some(device) = nonblank(r.device.as_deref()) else {
        errors.push(ValidationError::new(
            ValidationKind::DeviceRequired,
            "Device capture needs a camera or capture card name.",
        ));
        return;
    };
    if let Some(error) = camera_name_error(r.platform, device) {
        errors.push(error);
    } else if r
        .webcam
        .as_ref()
        .is_some_and(|cam| audio::ordinal_ignore_case(&cam.device, device))
    {
        errors.push(ValidationError::new(
            ValidationKind::DeviceAlreadyUsed,
            "The webcam overlay cannot use the device that is already the main picture.",
        ));
    }
}

fn device_mode_errors(r: &RecorderRequest, errors: &mut Vec<ValidationError>) {
    let Some(mode) = r.device_mode else {
        return;
    };
    if r.target != RecorderTargetKind::Device {
        errors.push(ValidationError::new(
            ValidationKind::DeviceModeUnsupportedTarget,
            "A device resolution is only used when a camera or capture card is the main picture.",
        ));
    } else if r.platform != HostPlatform::Windows {
        errors.push(ValidationError::new(
            ValidationKind::DeviceModePlatform,
            "A device resolution is read from DirectShow and is only available on Windows.",
        ));
    }
    if !mode.is_valid() {
        errors.push(ValidationError::new(
            ValidationKind::DeviceModeInvalid,
            "A device resolution needs a positive width, height and frame rate.",
        ));
    }
}

fn frame_errors(r: &RecorderRequest, errors: &mut Vec<ValidationError>) {
    let Some(path) = nonblank(r.frame_path.as_deref()) else {
        return;
    };
    if r.target != RecorderTargetKind::Device {
        errors.push(ValidationError::new(
            ValidationKind::FrameUnsupportedTarget,
            "The last frame file is only kept when a camera or capture card is the main picture.",
        ));
    }
    if !path_extension(path).eq_ignore_ascii_case(".png") {
        errors.push(ValidationError::new(
            ValidationKind::FrameExtension,
            "The last frame file must be a .png file.",
        ));
    }
    if r.max_megabytes.is_some() {
        errors.push(ValidationError::new(ValidationKind::FrameSizeLimit, "The last frame file cannot be kept with a size limit: ffmpeg keeps that output open after -fs closes the recording."));
    }
}

fn window_errors(r: &RecorderRequest, errors: &mut Vec<ValidationError>) {
    match r.platform {
        HostPlatform::Windows if r.capture != RecorderCapture::Ddagrab && nonblank(r.window_title.as_deref()).is_none() => {
            errors.push(ValidationError::new(ValidationKind::WindowTitleRequired, "Window capture on gdigrab needs the window title."));
        }
        HostPlatform::Linux if nonblank(r.window_id.as_deref()).is_none() => {
            errors.push(ValidationError::new(ValidationKind::WindowIdRequired, "Window capture on x11grab needs the window id."));
        }
        HostPlatform::MacOs => match r.window_region {
            Some(rect) => {
                dimensions(rect.width, rect.height, DimensionTarget::WindowCrop, errors);
                if rect.x < 0 || rect.y < 0 {
                    errors.push(ValidationError::new(ValidationKind::NegativeWindowCrop, "Window crop offsets cannot be negative."));
                }
            }
            None => errors.push(ValidationError::new(ValidationKind::WindowCropRequired, "avfoundation exposes screens and devices, not single windows; the window rectangle must be resolved to a screen crop first.")),
        },
        _ => {}
    }
}

fn screen_selection_errors(r: &RecorderRequest, errors: &mut Vec<ValidationError>) {
    if r.platform != HostPlatform::Windows {
        return;
    }
    if r.target != RecorderTargetKind::Screen {
        if r.screen_index != 0 {
            errors.push(ValidationError::new(ValidationKind::UnexpectedScreenIndex, "A screen index only selects a monitor for whole-screen capture; window and region capture ignore it."));
        }
        if r.target == RecorderTargetKind::Region
            && !r.screens.is_empty()
            && let Some(region) = r.region
            && !covered(&r.screens, region)
        {
            errors.push(ValidationError::new(ValidationKind::RegionNotCovered, format!("The capture region {} at {},{} is not fully covered by the enumerated monitors; gdigrab records the uncovered part as black.", region.size(), region.x, region.y)));
        }
    } else if if r.screens.is_empty() {
        r.screen_index != 0
    } else {
        region_for_screen(&r.screens, r.screen_index).is_none()
    } {
        errors.push(ValidationError::new(ValidationKind::ScreenNotFound, format!("gdigrab captures the whole desktop and does not take a screen index; monitor {} is not in the enumerated monitor bounds, so no region offset could be derived.", r.screen_index)));
    }
}

fn capture_errors(r: &RecorderRequest, errors: &mut Vec<ValidationError>) {
    if r.capture != RecorderCapture::Ddagrab {
        return;
    }
    if r.target == RecorderTargetKind::Device {
        errors.push(ValidationError::new(
            ValidationKind::DdagrabDevice,
            "ddagrab captures the desktop; a camera or capture card is read through DirectShow.",
        ));
        return;
    }
    if r.platform != HostPlatform::Windows {
        errors.push(ValidationError::new(
            ValidationKind::DdagrabPlatform,
            "ddagrab (Desktop Duplication) exists only on Windows.",
        ));
        return;
    }
    let blocker = ddagrab_blocker(r);
    let reason = match blocker {
        DdagrabFallback::None => return,
        DdagrabFallback::NoOutputs => {
            "no DXGI output of the first graphics adapter was enumerated."
        }
        DdagrabFallback::NoWindowRect => "the window rectangle is unknown.",
        _ => "the capture area is not inside a single DXGI output.",
    };
    errors.push(ValidationError::new(
        ValidationKind::DdagrabUnavailable(blocker),
        format!("ddagrab cannot capture this request: {reason}"),
    ));
}
