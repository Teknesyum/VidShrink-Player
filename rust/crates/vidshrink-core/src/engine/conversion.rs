use serde::{Deserialize, Serialize};

use super::PlanError;
use super::arguments::{
    default_preset, preset_ladder, speed_args, supports_rate_limits, tunes_for,
};
use super::chapters::{self, ChapterEntry};
use super::codec::{
    self, args, crf_range, device_args, output_pixel_format, quality_args, takes_pixel_format_flag,
    upload_filters,
};
use super::conversion_support::{
    audio_codec_for_audio_container, copies_audio, copies_video, encodes_audio, encodes_video,
    extension, external_audio_codecs, fallback_audio_encoder,
};
use super::custom_arguments::{self, CustomArgumentProblem};
use super::filters::{self, ColorRangeTarget, DeinterlaceMode, VideoFilterOptions};
use super::hdr;
use super::intermediate;
use super::plan::{EncoderAvailability, FrameRateMode, HdrPolicy};
use super::streams::{
    self, DEFAULT_SAMPLE_RATE, ExternalAudio, ExternalSubtitle, LOUDNORM_FILTER, OutputContainer,
    SAMPLE_RATES, StreamNote, StreamRequest, SubtitleTrack,
};
use super::ticks::Ticks;
use crate::media::{ImageSequence, MediaInfo, SourceStream, StreamKind};
use crate::sayi::{bicim, yuvarla};

pub const ANIMATED_WEBP_ENCODER: &str = "libwebp_anim";
pub const ANIMATED_AVIF_ENCODER: &str = "libsvtav1";
pub const AUDIO_VIDEO_SIZE: (i32, i32) = (1280, 720);
pub const AUDIO_VIDEO_FPS: f64 = 25.0;
pub const WAVEFORM_COLOR: &str = "white";
pub const REPAIR_INPUT_ARGS: [&str; 4] = [
    "-fflags",
    "+genpts+discardcorrupt",
    "-err_detect",
    "ignore_err",
];
pub const REPAIR_OUTPUT_ARGS: [&str; 2] = ["-avoid_negative_ts", "make_zero"];
pub const GIF_DITHERS: [&str; 9] = [
    "none",
    "bayer",
    "heckbert",
    "floyd_steinberg",
    "sierra2",
    "sierra2_4a",
    "sierra3",
    "burkes",
    "atkinson",
];
const H264_PROFILES: [&str; 3] = ["baseline", "main", "high"];
const H264_LEVELS: [&str; 8] = ["3.0", "3.1", "4.0", "4.1", "4.2", "5.0", "5.1", "5.2"];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum ConversionQualityMode {
    #[default]
    Crf,
    Bitrate,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ConversionNote {
    WebpBitrateIgnored,
    GifFitsTarget,
    FiltersReencode,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum AudioVisual {
    #[default]
    None,
    Cover,
    Waveform,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct ConversionPlan {
    pub container: String,
    pub video_codec: String,
    pub video_profile: Option<String>,
    pub quality_mode: ConversionQualityMode,
    pub crf: i32,
    pub video_bitrate_k: i32,
    pub height: Option<i32>,
    pub width: Option<i32>,
    pub fps: Option<f64>,
    pub audio_codec: Option<String>,
    pub audio_bitrate_k: i32,
    pub audio_loudnorm: bool,
    pub audio_channels: Option<i32>,
    pub audio_sample_rate: Option<i32>,
    pub start: Option<Ticks>,
    pub end: Option<Ticks>,
    pub hdr_policy: HdrPolicy,
    pub encoder_preset: Option<String>,
    pub tune: Option<String>,
    pub codec_profile: Option<String>,
    pub level: Option<String>,
    pub two_pass: bool,
    pub color_range: ColorRangeTarget,
    pub drop_metadata: bool,
    pub title: Option<String>,
    pub artist: Option<String>,
    pub year: Option<String>,
    pub comment: Option<String>,
    pub cover_path: Option<String>,
    pub repair: bool,
    pub subtitle_tracks: Option<Vec<i32>>,
    pub audio_tracks: Option<Vec<i32>>,
    pub external_audio: Option<ExternalAudio>,
    pub end_at_shortest: bool,
    pub external_subtitles: Vec<ExternalSubtitle>,
    pub burn_subtitle: Option<i32>,
    pub burn_font: Option<String>,
    pub burn_font_size: Option<i32>,
    pub burn_color: Option<String>,
    pub burn_box: bool,
    pub filters: VideoFilterOptions,
    pub letterbox: bool,
    pub frame_rate: FrameRateMode,
    pub interpolate: bool,
    pub single_frame: bool,
    pub chapters: Option<Vec<ChapterEntry>>,
    pub target_bytes: Option<i64>,
    pub gif_colors: Option<i32>,
    pub gif_loop: Option<i32>,
    pub extra_args: Vec<String>,
    pub audio_visual: AudioVisual,
    pub gif_dither: Option<String>,
}

impl Default for ConversionPlan {
    fn default() -> Self {
        Self {
            container: "mp4".into(),
            video_codec: "libx264".into(),
            video_profile: None,
            quality_mode: ConversionQualityMode::Crf,
            crf: 23,
            video_bitrate_k: 2500,
            height: None,
            width: None,
            fps: None,
            audio_codec: Some("aac".into()),
            audio_bitrate_k: 128,
            audio_loudnorm: false,
            audio_channels: None,
            audio_sample_rate: None,
            start: None,
            end: None,
            hdr_policy: HdrPolicy::Preserve,
            encoder_preset: None,
            tune: None,
            codec_profile: None,
            level: None,
            two_pass: false,
            color_range: ColorRangeTarget::Keep,
            drop_metadata: false,
            title: None,
            artist: None,
            year: None,
            comment: None,
            cover_path: None,
            repair: false,
            subtitle_tracks: None,
            audio_tracks: None,
            external_audio: None,
            end_at_shortest: false,
            external_subtitles: Vec::new(),
            burn_subtitle: None,
            burn_font: None,
            burn_font_size: None,
            burn_color: None,
            burn_box: false,
            filters: VideoFilterOptions {
                deinterlace: DeinterlaceMode::Off,
                ..Default::default()
            },
            letterbox: false,
            frame_rate: FrameRateMode::Auto,
            interpolate: false,
            single_frame: false,
            chapters: None,
            target_bytes: None,
            gif_colors: None,
            gif_loop: None,
            extra_args: Vec::new(),
            audio_visual: AudioVisual::None,
            gif_dither: None,
        }
    }
}

impl ConversionPlan {
    pub fn processes_audio(&self) -> bool {
        self.audio_loudnorm || self.audio_channels.is_some() || self.audio_sample_rate.is_some()
    }

    pub fn pads_to_frame(&self) -> bool {
        self.letterbox && self.width.is_some() && self.height.is_some()
    }

    pub fn burn_options(&self) -> VideoFilterOptions {
        let mut options = VideoFilterOptions {
            burn_subtitle: self.burn_subtitle,
            burn_file: None,
            ..self.filters.clone()
        };
        if self.burn_subtitle.is_some() {
            options.burn_font = self.burn_font.clone();
            options.burn_font_size = self.burn_font_size;
            options.burn_color = self.burn_color.clone();
            options.burn_box = self.burn_box;
        }
        options
    }

    pub fn audio_only(&self) -> bool {
        audio_only_container(&self.container)
    }

    pub fn gif(&self) -> bool {
        self.container == "gif"
    }

    pub fn animated_image(&self) -> bool {
        matches!(self.container.as_str(), "webp" | "avif" | "apng")
    }

    pub fn image_sequence_output(&self) -> bool {
        matches!(self.container.as_str(), "png" | "jpg")
    }

    pub fn carries_audio(&self) -> bool {
        !self.gif() && !self.animated_image() && !self.image_sequence_output()
    }

    fn copies(&self) -> bool {
        self.video_codec == "copy"
    }

    fn writes_video_stream(&self) -> bool {
        !self.audio_only() && self.carries_audio()
    }

    fn encodes_video(&self) -> bool {
        self.writes_video_stream() && !self.copies()
    }

    fn encodes_with_tuning(&self) -> bool {
        self.encodes_video()
            && intermediate::find(&self.video_codec, self.video_profile.as_deref()).is_none()
    }

    fn cover(&self) -> Option<&str> {
        self.cover_path.as_deref().filter(|p| !p.trim().is_empty())
    }

    fn added_audio(&self) -> Option<&ExternalAudio> {
        self.external_audio
            .as_ref()
            .filter(|_| self.carries_audio() && self.audio_codec.is_some())
    }

    fn replaces_audio(&self) -> bool {
        self.external_audio.as_ref().is_some_and(|a| a.replace)
    }
}

#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum ConversionError {
    #[error("{}", .0.join("\n"))]
    Invalid(Vec<String>),
    #[error("Rejected extra argument: {0}")]
    ExtraArgument(CustomArgumentProblem),
    #[error("Unsupported {codec} profile: {profile}")]
    UnsupportedProfile { codec: String, profile: String },
    #[error(transparent)]
    Plan(#[from] PlanError),
}

#[derive(Clone, Copy)]
pub struct ConversionContext<'a> {
    pub palette: Option<&'a str>,
    pub availability: Option<&'a dyn EncoderAvailability>,
    pub pass: u8,
    pub pass_log: Option<&'a str>,
    pub null_sink: &'a str,
}

pub fn default_audio_codec(container: &str) -> Option<&'static str> {
    Some(match container {
        "mp3" => "libmp3lame",
        "wav" => "pcm_s16le",
        "flac" => "flac",
        "opus" | "ogg" => "libopus",
        "aiff" => "pcm_s16be",
        "ac3" => "ac3",
        "m4a" => "aac",
        _ => return None,
    })
}

pub fn audio_only_container(container: &str) -> bool {
    matches!(
        container,
        "mp3" | "m4a" | "wav" | "flac" | "opus" | "ogg" | "aiff" | "ac3"
    )
}

fn resolved(info: &MediaInfo, plan: &ConversionPlan) -> ConversionPlan {
    resolve_video(info, &resolve_audio(info, plan))
}

pub fn validate(info: &MediaInfo, plan: &ConversionPlan) -> Vec<String> {
    errors_of(info, &resolved(info, plan))
}

fn errors_of(info: &MediaInfo, plan: &ConversionPlan) -> Vec<String> {
    let mut errors: Vec<String> = Vec::new();
    let mut when = |wrong: bool, message: &str| {
        if wrong {
            errors.push(message.to_owned());
        }
    };
    let container = plan.container.as_str();
    let shown = container.to_uppercase();
    let ends_early = matches!((plan.start, plan.end), (Some(s), Some(e)) if e <= s);
    let from_audio = makes_video_from_audio(info, plan);
    let source_audio = source_audio(info, plan);
    let added = plan.added_audio();
    let cover = plan.cover();

    when(
        plan.start.is_some_and(|s| s < Ticks::ZERO),
        "Start time cannot be negative.",
    );
    when(
        plan.end.is_some_and(|e| e <= Ticks::ZERO),
        "End time must be greater than zero.",
    );
    when(ends_early, "End time must be after start time.");
    when(
        plan.start
            .is_some_and(|s| s.seconds() >= info.duration_seconds),
        "Start time must be before the end of the source.",
    );
    when(
        [plan.width, plan.height].iter().flatten().any(|v| *v <= 0),
        "Resolution dimensions must be positive.",
    );
    when(
        [plan.width, plan.height]
            .iter()
            .flatten()
            .any(|v| v % 2 != 0),
        "Resolution dimensions must be even for the selected pixel format.",
    );
    when(
        plan.fps.is_some_and(|f| f <= 0.0),
        "Frame rate must be greater than zero.",
    );
    when(
        plan.copies() && (plan.height.is_some() || plan.width.is_some() || plan.fps.is_some()),
        "Stream copy cannot change resolution or frame rate.",
    );
    when(
        plan.copies() && plan.gif(),
        "GIF requires video encoding and cannot use stream copy.",
    );
    when(
        plan.copies() && plan.image_sequence_output(),
        "Image sequence output requires video encoding and cannot use stream copy.",
    );
    when(
        plan.carries_audio()
            && plan.audio_codec.as_deref() == Some("copy")
            && !info.has_audio()
            && added.is_none(),
        "The source has no audio stream to copy.",
    );
    when(
        plan.audio_only() && !info.has_audio() && plan.external_audio.is_none(),
        "The source has no audio stream to extract.",
    );
    when(
        info.is_audio_only && !plan.audio_only() && !from_audio,
        "The source has no video stream; choose an audio container.",
    );
    when(
        from_audio && (plan.copies() || intermediate::is_intermediate(&plan.video_codec)),
        "Making video from audio needs an H.264, H.265, VP9 or AV1 encoder.",
    );
    when(
        from_audio
            && plan.audio_visual == AudioVisual::Cover
            && audio_video_cover_source(info, plan).is_none(),
        "The audio file has no embedded cover; pick a cover image.",
    );
    when(
        plan.encodes_video() && !encodes_video(container, &plan.video_codec),
        &format!(
            "The {shown} container does not support the selected {} video encoder.",
            plan.video_codec
        ),
    );
    let audio_codec = plan.audio_codec.as_deref().filter(|_| plan.carries_audio());
    let encoded_audio = audio_codec.filter(|c| *c != "copy");
    if let Some(codec) = encoded_audio {
        when(
            !encodes_audio(container, codec),
            &format!("The {shown} container does not support the selected {codec} audio encoder."),
        );
    }
    let source = info.video_codec.to_lowercase();
    when(
        plan.copies()
            && !plan.image_sequence_output()
            && !from_audio
            && !copies_video(container, &source),
        &format!(
            "The {shown} container does not support copying the source {source} video stream."
        ),
    );
    when(ends_early, "The trim end must come after the trim start.");
    if audio_codec == Some("copy") {
        for codec in copied_audio_codecs(info, plan, &source_audio) {
            when(
                !copies_audio(container, codec),
                &format!(
                    "The {shown} container does not support copying the source {} audio stream.",
                    codec.unwrap_or_default()
                ),
            );
        }
    }
    if audio_codec.is_some() && (plan.audio_tracks.is_some() || plan.external_audio.is_some()) {
        let selected = source_audio.len() + usize::from(added.is_some());
        when(
            selected > 1
                && matches!(
                    container,
                    "mp3" | "wav" | "flac" | "opus" | "ogg" | "aiff" | "ac3"
                ),
            &format!("The {shown} container carries only one audio track."),
        );
        when(
            selected == 0 && plan.audio_only() && info.has_audio(),
            "No audio track is selected.",
        );
    }
    if let Some(codec) = encoded_audio {
        when(
            plan.audio_channels.is_some_and(|c| c <= 0),
            "Audio channel count must be positive.",
        );
        if let Some(rate) = plan.audio_sample_rate {
            if container == "mxf" && rate != 48000 {
                when(true, "The MXF container carries only 48000 Hz audio.");
            } else {
                when(
                    !SAMPLE_RATES.contains(&rate)
                        || streams::sample_rates_for(codec).is_some_and(|r| !r.contains(&rate)),
                    &format!("The {codec} audio encoder does not support {rate} Hz."),
                );
            }
        }
    }
    when(
        plan.burn_subtitle.is_some() && !plan.encodes_video(),
        "Burning subtitles requires video encoding.",
    );
    if plan.gif() {
        when(
            plan.gif_colors.is_some_and(|c| !(2..=256).contains(&c)),
            "GIF palette colors must be between 2 and 256.",
        );
        when(
            plan.gif_loop.is_some_and(|l| !(-1..=65535).contains(&l)),
            "GIF loop count must be between -1 and 65535.",
        );
        when(
            plan.gif_dither
                .as_deref()
                .is_some_and(|d| !GIF_DITHERS.contains(&d)),
            "The GIF dither mode is not supported.",
        );
    }
    if let Some(cover) = cover {
        when(
            cover_image(cover).is_none(),
            "Cover art must be a PNG or JPEG image.",
        );
        if from_audio {
            return errors;
        }
        if !matches!(container, "mp4" | "mkv") {
            when(true, "Cover art can be written only to MP4 or MKV.");
        } else {
            when(
                container == "mp4" && !plan.copies(),
                "Cover art in MP4 requires video stream copy.",
            );
        }
    }
    if !from_audio && (plan.burn_subtitle.is_some() || !plan.audio_only()) {
        for message in filters::validate(info, &plan.burn_options()) {
            when(true, message);
        }
    }
    if plan.encodes_with_tuning() {
        for value in tuning_errors(plan) {
            when(
                true,
                &format!(
                    "The {} encoder does not support the {value} setting.",
                    plan.video_codec
                ),
            );
        }
    }
    errors
}

fn copied_audio_codecs<'a>(
    info: &'a MediaInfo,
    plan: &ConversionPlan,
    source: &[&'a SourceStream],
) -> Vec<Option<&'a str>> {
    if plan.replaces_audio() {
        return Vec::new();
    }
    if plan.audio_tracks.is_none() {
        if plan.external_audio.is_some() && !info.has_audio() {
            return Vec::new();
        }
        return vec![auto_audio(info).map_or(info.audio_codec.as_deref(), |s| Some(&s.codec))];
    }
    let mut codecs = Vec::new();
    for stream in source {
        let codec = Some(stream.codec.as_str());
        if !codecs.contains(&codec) {
            codecs.push(codec);
        }
    }
    codecs
}

pub fn preset_options(codec: &str) -> &'static [&'static str] {
    let ladder = preset_ladder(codec);
    if ladder.len() > 1 { ladder } else { &[] }
}

pub fn tune_options(codec: &str) -> &'static [&'static str] {
    if is_one_of(codec, &["libx264", "libx265"]) {
        tunes_for(codec)
    } else {
        &[]
    }
}

pub fn profile_options(codec: &str) -> &'static [&'static str] {
    if is_one_of(codec, &["libx264", "h264_nvenc"]) {
        &H264_PROFILES
    } else {
        &[]
    }
}

pub fn level_options(codec: &str) -> &'static [&'static str] {
    if is_one_of(codec, &["libx264", "h264_nvenc"]) {
        &H264_LEVELS
    } else {
        &[]
    }
}

pub fn two_pass_available(codec: &str) -> bool {
    is_one_of(codec, &["libx264", "libx265", "libvpx-vp9"])
}

fn is_one_of(codec: &str, codecs: &[&str]) -> bool {
    codecs.iter().any(|c| c.eq_ignore_ascii_case(codec))
}

pub fn uses_two_pass(info: &MediaInfo, plan: &ConversionPlan) -> bool {
    two_pass_of(&resolved(info, plan))
}

fn two_pass_of(plan: &ConversionPlan) -> bool {
    plan.two_pass
        && plan.quality_mode == ConversionQualityMode::Bitrate
        && plan.encodes_with_tuning()
        && two_pass_available(&plan.video_codec)
}

fn tuning_errors(plan: &ConversionPlan) -> Vec<&str> {
    let codec = plan.video_codec.as_str();
    let mut wrong = Vec::new();
    for (value, options) in [
        (&plan.encoder_preset, preset_options(codec)),
        (&plan.tune, tune_options(codec)),
        (&plan.codec_profile, profile_options(codec)),
    ] {
        wrong.extend(value.as_deref().filter(|v| !is_one_of(v, options)));
    }
    wrong.extend(
        plan.level
            .as_deref()
            .filter(|v| !level_options(codec).contains(v)),
    );
    wrong
}

pub fn container_available(container: &str, encoders: Option<&dyn EncoderAvailability>) -> bool {
    match (
        encoders,
        super::conversion_support::required_encoder(container),
    ) {
        (Some(encoders), Some(encoder)) => encoders.has_encoder(encoder),
        _ => true,
    }
}

pub fn notes(plan: &ConversionPlan, info: Option<&MediaInfo>) -> Vec<ConversionNote> {
    let mut notes = Vec::new();
    if plan.copies() && info.is_some_and(|i| filters_video(i, plan)) {
        notes.push(ConversionNote::FiltersReencode);
    }
    if plan.container == "webp" && plan.quality_mode == ConversionQualityMode::Bitrate {
        notes.push(ConversionNote::WebpBitrateIgnored);
    }
    if plan.gif() && plan.target_bytes.is_some_and(|b| b > 0) {
        notes.push(ConversionNote::GifFitsTarget);
    }
    notes
}

pub fn container_fits_source(container: &str, source: &MediaInfo, visual: AudioVisual) -> bool {
    !source.is_audio_only
        || audio_only_container(container)
        || visual != AudioVisual::None && carries_audio_video(container)
}

fn carries_audio_video(container: &str) -> bool {
    matches!(container, "mp4" | "mkv" | "mov" | "webm")
}

pub fn makes_video_from_audio(info: &MediaInfo, plan: &ConversionPlan) -> bool {
    info.is_audio_only
        && plan.audio_visual != AudioVisual::None
        && carries_audio_video(&plan.container)
}

pub fn audio_video_cover_source<'a>(
    info: &'a MediaInfo,
    plan: &'a ConversionPlan,
) -> Option<&'a str> {
    plan.cover().or_else(|| {
        info.streams
            .iter()
            .any(|s| s.is_attached_picture)
            .then_some(info.file_path.as_str())
    })
}

pub fn audio_video_seconds(info: &MediaInfo, plan: &ConversionPlan) -> f64 {
    let end = plan.end.map_or(info.duration_seconds, Ticks::seconds);
    (end.min(info.duration_seconds) - plan.start.map_or(0.0, Ticks::seconds)).max(0.0)
}

pub fn audio_video_size(plan: &ConversionPlan) -> (i32, i32) {
    match (plan.width, plan.height) {
        (Some(w), Some(h)) => (w, h),
        (None, Some(h)) => (yuvarla(f64::from(h * 16) / 9.0 / 2.0, 0) as i32 * 2, h),
        _ => AUDIO_VIDEO_SIZE,
    }
}

pub fn build(
    info: &MediaInfo,
    plan: &ConversionPlan,
    output: &str,
    context: ConversionContext<'_>,
) -> Result<Vec<String>, ConversionError> {
    let plan = &resolved(info, plan);
    let errors = errors_of(info, plan);
    if !errors.is_empty() {
        return Err(ConversionError::Invalid(errors));
    }
    custom_arguments::check(&plan.extra_args).map_err(ConversionError::ExtraArgument)?;
    let profile = intermediate::find(&plan.video_codec, plan.video_profile.as_deref());
    if plan.writes_video_stream()
        && intermediate::is_intermediate(&plan.video_codec)
        && profile.is_none()
    {
        return Err(ConversionError::UnsupportedProfile {
            codec: plan.video_codec.clone(),
            profile: plan.video_profile.clone().unwrap_or_else(|| "none".into()),
        });
    }
    if makes_video_from_audio(info, plan) {
        return audio_video_args(info, plan, output);
    }

    let added = plan.added_audio();
    let encodes = plan.encodes_video();
    let burn = plan.burn_options();
    let burns_image = encodes && filters::image_burn_stream(info, &burn).is_some();
    let mp4_cover = plan.cover().filter(|_| plan.container == "mp4");
    let subtitles: Option<Vec<SubtitleTrack>> = if maps_streams(info, plan) {
        Some(subtitles(info, plan, &mut Vec::new()))
    } else {
        (burns_image || mp4_cover.is_some()).then(Vec::new)
    };
    let seek: Vec<String> = plan
        .start
        .map(|s| vec!["-ss".into(), s.ffmpeg()])
        .unwrap_or_default();

    let mut a = args(&["-hide_banner", "-y"]);
    if encodes {
        a.extend(device_args(&plan.video_codec));
    }
    a.extend(seek.iter().cloned());
    if plan.repair {
        a.extend(args(&REPAIR_INPUT_ARGS));
    }
    a.extend(match &info.sequence {
        Some(sequence) => sequence.input_args(info.fps),
        None => args(&["-i", &info.file_path]),
    });
    let mut inputs = 1;
    let extra_inputs = added.map(|audio| audio.path.as_str()).into_iter().chain(
        subtitles
            .iter()
            .flatten()
            .filter_map(|t| t.input_path.as_deref()),
    );
    for path in extra_inputs {
        a.extend(seek.iter().cloned());
        a.extend(args(&["-i", path]));
        inputs += 1;
    }
    let mut cover_map = None;
    if let Some(cover) = mp4_cover {
        a.extend(args(&["-i", cover]));
        cover_map = Some(format!("{inputs}:v:0"));
        inputs += 1;
    }
    let mut chapter_map = None;
    if chapters::writes(info, plan) {
        if chapters::metadata(info, plan).is_some() {
            let path = chapters::metadata_path(output);
            a.extend(args(&["-f", "ffmetadata", "-i", &path]));
            chapter_map = Some(inputs.to_string());
        } else {
            chapter_map = Some("-1".into());
        }
    }
    if let Some(end) = plan.end {
        let length = end.seconds() - plan.start.map_or(0.0, Ticks::seconds);
        a.extend(args(&["-t", &Ticks::from_seconds(length).ffmpeg()]));
    }
    if let Some(subtitles) = &subtitles {
        a.extend(map_arguments(info, plan, subtitles, burns_image));
    }
    if let Some(map) = &cover_map {
        a.extend(args(&["-map", map]));
    }

    if plan.audio_only() {
        a.push("-vn".into());
        add_audio(&mut a, info, plan);
        finish(&mut a, info, plan, subtitles.as_deref(), None, output);
        return Ok(a);
    }

    let (mut before, mut after) = video_filters(info, plan);
    let joined = before
        .iter()
        .chain(&after)
        .cloned()
        .collect::<Vec<_>>()
        .join(",");
    if plan.gif() {
        gif_args(&mut a, plan, &joined, context.palette, output);
        return Ok(a);
    }
    if !encodes && !joined.is_empty() {
        a.extend(args(&["-vf", &joined]));
    }
    if plan.animated_image() || plan.image_sequence_output() {
        if plan.animated_image() {
            a.extend(animated_image_args(plan)?);
            a.extend(metadata_args(info, plan, None));
        } else {
            a.extend(image_output_args(plan));
        }
        a.extend(plan.extra_args.iter().cloned());
        a.push(output.into());
        return Ok(a);
    }

    let mut dolby_vision = false;
    if plan.copies() {
        a.extend(args(&["-c:v", "copy"]));
        if cover_map.is_some() {
            a.extend(args(&[
                "-c:v:1",
                "copy",
                "-disposition:v:1",
                "attached_pic",
            ]));
        }
    } else {
        let codec = plan.video_codec.as_str();
        let hdr = hdr::resolve(
            info,
            plan.hdr_policy,
            codec,
            context.availability,
            !supports_rate_limits(codec),
        );
        dolby_vision = hdr.dolby_vision_carried;
        let tonemap = hdr.video_filter.clone().filter(|f| !f.is_empty());
        after.extend(tonemap);
        let recolors = hdr.video_filter.is_none() && hdr.color_args.is_empty();
        if recolors {
            after.extend(filters::conversion_color_filter(
                info,
                plan.filters.color_matrix,
                plan.color_range,
            ));
        }
        let pixel_format = output_pixel_format(codec, &hdr.pixel_format);
        after.extend(upload_filters(codec, &pixel_format));
        before.extend(filters::burn_filter(
            info,
            &burn,
            plan.start.map_or(0.0, Ticks::seconds),
        ));
        if burns_image {
            let map = format!("0:{}", video_index(info));
            let graph = filters::overlay_graph_of(info, &burn, &map, &before, &after);
            a.extend(args(&["-filter_complex", &graph.unwrap_or_default()]));
        } else if !before.is_empty() || !after.is_empty() {
            before.extend(after);
            a.extend(args(&["-vf", &before.join(",")]));
        }
        a.extend(args(&["-c:v", codec]));
        if let Some(profile) = profile {
            if profile.options.is_empty() {
                a.extend(args(&["-profile:v", profile.profile]));
            } else {
                a.extend(args(profile.options));
            }
            if !profile.pixel_format.is_empty() {
                a.extend(args(&["-pix_fmt", profile.pixel_format]));
            }
        } else {
            let preset = plan.encoder_preset.as_deref();
            a.extend(speed_args(
                codec,
                preset.unwrap_or_else(|| default_preset(codec)),
            ));
            for (flag, value) in [
                ("-tune", &plan.tune),
                ("-profile:v", &plan.codec_profile),
                ("-level:v", &plan.level),
            ] {
                if let Some(value) = value {
                    a.extend(args(&[flag, value]));
                }
            }
            a.extend(rate_args(plan, codec, f64::from(plan.crf))?);
            if context.pass > 0 && two_pass_of(plan) {
                a.extend(args(&["-pass", &context.pass.to_string()]));
                if let Some(prefix) = context.pass_log {
                    a.extend(args(&["-passlogfile", prefix]));
                }
            }
            if takes_pixel_format_flag(codec) {
                a.extend(args(&["-pix_fmt", &pixel_format]));
            }
        }
        let rate = plan.fps.unwrap_or(info.fps);
        a.extend(filters::frame_rate_args(plan.frame_rate, rate, rate, ""));
        if !hdr.color_args.is_empty() {
            a.extend(hdr.color_args.iter().cloned());
        } else if recolors {
            a.extend(filters::conversion_color_args(
                plan.filters.color_matrix,
                plan.color_range,
            ));
        }
        if dolby_vision {
            a.extend(args(&hdr::DOLBY_VISION_ARGS));
        }
        if context.pass == 1 && two_pass_of(plan) {
            a.extend(plan.extra_args.iter().cloned());
            a.extend(args(&[
                "-an",
                "-sn",
                "-dn",
                "-f",
                "null",
                context.null_sink,
            ]));
            return Ok(a);
        }
    }

    add_audio(&mut a, info, plan);
    if let Some(subtitles) = &subtitles {
        a.extend(streams::subtitle_codec_arguments(subtitles));
        let mut tagged = subtitles.clone();
        if plan.drop_metadata {
            tagged.iter_mut().for_each(|t| t.title = None);
        }
        a.extend(streams::subtitle_tag_arguments(&tagged));
    }
    if matches!(plan.container.as_str(), "mp4" | "mov") {
        a.extend(args(&["-movflags", "+faststart"]));
        if dolby_vision {
            a.extend(args(&hdr::MP4_DOLBY_VISION_ARGS));
        }
    }
    if let Some(cover) = plan.cover().filter(|_| plan.container == "mkv")
        && let Some((mime, extension)) = cover_image(cover)
    {
        a.extend(args(&[
            "-attach",
            cover,
            "-metadata:s:t:0",
            &format!("mimetype={mime}"),
            "-metadata:s:t:0",
            &format!("filename=cover.{extension}"),
        ]));
    }
    finish(
        &mut a,
        info,
        plan,
        subtitles.as_deref(),
        chapter_map,
        output,
    );
    Ok(a)
}

fn finish(
    a: &mut Vec<String>,
    info: &MediaInfo,
    plan: &ConversionPlan,
    subtitles: Option<&[SubtitleTrack]>,
    chapter_map: Option<String>,
    output: &str,
) {
    if plan.repair {
        a.extend(args(&REPAIR_OUTPUT_ARGS));
    }
    a.extend(metadata_args(info, plan, subtitles));
    if let Some(map) = chapter_map {
        a.extend(args(&["-map_chapters", &map]));
    }
    a.extend(tag_args(plan));
    if plan.end_at_shortest && plan.added_audio().is_some() {
        a.push("-shortest".into());
    }
    a.extend(plan.extra_args.iter().cloned());
    a.push(output.into());
}

fn rate_args(
    plan: &ConversionPlan,
    codec: &str,
    quality: f64,
) -> Result<Vec<String>, ConversionError> {
    Ok(match plan.quality_mode {
        ConversionQualityMode::Crf => quality_args(codec, quality)?,
        ConversionQualityMode::Bitrate => args(&["-b:v", &format!("{}k", plan.video_bitrate_k)]),
    })
}

fn gif_args(
    a: &mut Vec<String>,
    plan: &ConversionPlan,
    filters: &str,
    palette: Option<&str>,
    output: &str,
) {
    let Some(palette) = palette else {
        let mut graph = filters.to_owned();
        if !graph.is_empty() {
            graph.push(',');
        }
        graph.push_str("palettegen=stats_mode=diff");
        if let Some(colors) = plan.gif_colors {
            graph.push_str(&format!(":max_colors={colors}"));
        }
        a.extend(args(&["-vf", &graph, output]));
        return;
    };
    let dither = plan.gif_dither.as_deref().unwrap_or("sierra2_4a");
    let graph = if filters.is_empty() {
        format!("[0:v][1:v]paletteuse=dither={dither}")
    } else {
        format!("{filters}[x];[x][1:v]paletteuse=dither={dither}")
    };
    a.extend(args(&["-i", palette, "-lavfi", &graph]));
    if let Some(count) = plan.gif_loop {
        a.extend(args(&["-loop", &count.to_string()]));
    }
    a.extend(plan.extra_args.iter().cloned());
    a.push(output.into());
}

fn animated_image_args(plan: &ConversionPlan) -> Result<Vec<String>, ConversionError> {
    if plan.container == "apng" {
        return Ok(args(&["-c:v", "apng", "-an", "-plays", "0", "-f", "apng"]));
    }
    let (min, max) = crf_range(&plan.video_codec);
    let share = (f64::from(plan.crf - min) / f64::from(max - min)).clamp(0.0, 1.0);
    let mut a = Vec::new();
    if plan.container == "webp" {
        a.extend(args(&["-c:v", ANIMATED_WEBP_ENCODER]));
        if plan.quality_mode == ConversionQualityMode::Crf {
            let quality = yuvarla(100.0 - share * 100.0, 0);
            a.extend(args(&["-quality", &bicim(quality, "0")]));
        }
    } else {
        let codec = ANIMATED_AVIF_ENCODER;
        let (min, max) = crf_range(codec);
        a.extend(args(&["-c:v", codec]));
        a.extend(speed_args(codec, default_preset(codec)));
        let quality = yuvarla(f64::from(min) + share * f64::from(max - min), 0);
        a.extend(rate_args(plan, codec, quality)?);
        a.extend(args(&["-pix_fmt", "yuv420p"]));
    }
    a.extend(args(&["-an", "-loop", "0", "-f", &plan.container]));
    Ok(a)
}

fn image_output_args(plan: &ConversionPlan) -> Vec<String> {
    let mut a = if plan.container == "jpg" {
        args(&["-c:v", "mjpeg", "-q:v", "2", "-an"])
    } else {
        args(&["-c:v", "png", "-an"])
    };
    a.extend(if plan.single_frame {
        args(&["-frames:v", "1", "-update", "1"])
    } else {
        args(&["-f", "image2", "-start_number", "1"])
    });
    a
}

pub fn sequence_output_name(stem: &str, container: &str) -> String {
    format!("{}_%05d.{container}", ImageSequence::escape(stem))
}

fn audio_video_args(
    info: &MediaInfo,
    plan: &ConversionPlan,
    output: &str,
) -> Result<Vec<String>, ConversionError> {
    let codec = plan.video_codec.as_str();
    let mut a = args(&["-hide_banner", "-y"]);
    a.extend(device_args(codec));
    if let Some(start) = plan.start {
        a.extend(args(&["-ss", &start.ffmpeg()]));
    }
    a.extend(args(&["-i", &info.file_path]));
    let (width, height) = audio_video_size(plan);
    let fps = bicim(plan.fps.unwrap_or(AUDIO_VIDEO_FPS), "0.###");
    let audio = auto_audio(info).map_or_else(|| "0:a:0".into(), |s| format!("0:{}", s.index));
    let pixel_format = output_pixel_format(codec, "yuv420p");
    let mut graph = if plan.audio_visual == AudioVisual::Waveform {
        format!(
            "[{audio}]showwaves=s={width}x{height}:mode=cline:rate={fps}:colors={WAVEFORM_COLOR},format=yuv420p"
        )
    } else {
        let picture = if let Some(cover) = plan.cover() {
            a.extend(args(&["-loop", "1", "-i", cover]));
            "[1:v:0]".to_owned()
        } else {
            a.extend(args(&["-i", &info.file_path]));
            let cover = info.streams.iter().find(|s| s.is_attached_picture);
            let index = cover.map_or(0, |s| s.index);
            format!("[1:{index}]loop=loop=-1:size=1:start=0,")
        };
        format!(
            "{picture}fps={fps},scale={width}:{height}:force_original_aspect_ratio=decrease,pad={width}:{height}:(ow-iw)/2:(oh-ih)/2,setsar=1,format=yuv420p"
        )
    };
    for filter in upload_filters(codec, &pixel_format) {
        graph.push(',');
        graph.push_str(&filter);
    }
    graph.push_str("[v]");
    let length = Ticks::from_seconds(audio_video_seconds(info, plan)).ffmpeg();
    a.extend(args(&[
        "-filter_complex",
        &graph,
        "-map",
        "[v]",
        "-map",
        &audio,
        "-t",
        &length,
        "-c:v",
        codec,
    ]));
    a.extend(speed_args(codec, default_preset(codec)));
    a.extend(rate_args(plan, codec, f64::from(plan.crf))?);
    if codec::takes_pixel_format_flag(codec) {
        a.extend(args(&["-pix_fmt", &pixel_format]));
    }
    add_audio(&mut a, info, plan);
    if matches!(plan.container.as_str(), "mp4" | "mov") {
        a.extend(args(&["-movflags", "+faststart"]));
    }
    a.extend(metadata_args(info, plan, None));
    a.extend(tag_args(plan));
    a.extend(plan.extra_args.iter().cloned());
    a.push(output.into());
    Ok(a)
}

fn tag_args(plan: &ConversionPlan) -> Vec<String> {
    [
        ("title", &plan.title),
        ("artist", &plan.artist),
        ("date", &plan.year),
        ("comment", &plan.comment),
    ]
    .into_iter()
    .filter_map(|(key, value)| {
        let value = value.as_deref()?.trim();
        (!value.is_empty()).then(|| ["-metadata".to_owned(), format!("{key}={value}")])
    })
    .flatten()
    .collect()
}

fn cover_image(path: &str) -> Option<(&'static str, &'static str)> {
    match extension(path).as_str() {
        ".png" => Some(("image/png", "png")),
        ".jpg" | ".jpeg" => Some(("image/jpeg", "jpg")),
        _ => None,
    }
}

fn metadata_args(
    info: &MediaInfo,
    plan: &ConversionPlan,
    mapped: Option<&[SubtitleTrack]>,
) -> Vec<String> {
    let mut languages: Vec<Option<&str>> = source_audio(info, plan)
        .iter()
        .map(|s| s.language.as_deref())
        .collect();
    let added = plan.added_audio();
    languages.extend(added.map(|audio| audio.language.as_deref()));
    if !plan.drop_metadata {
        return added
            .and_then(|audio| audio.language.as_deref())
            .map(|language| {
                vec![
                    format!("-metadata:s:a:{}", languages.len() - 1),
                    format!("language={language}"),
                ]
            })
            .unwrap_or_default();
    }
    let subtitle: Vec<Option<&str>> = if let Some(mapped) = mapped {
        mapped
            .iter()
            .map(|t| t.language.as_deref().filter(|_| t.input_path.is_none()))
            .collect()
    } else {
        let own: Vec<_> = info
            .streams
            .iter()
            .filter(|s| s.kind == StreamKind::Subtitle)
            .collect();
        match own.as_slice() {
            [only] if !plan.audio_only() && !plan.animated_image() => {
                vec![only.language.as_deref()]
            }
            _ => Vec::new(),
        }
    };
    streams::metadata_arguments(true, &languages, &subtitle)
}

pub fn subtitle_container(plan: &ConversionPlan) -> Option<OutputContainer> {
    match plan.container.as_str() {
        "mp4" => Some(OutputContainer::Mp4),
        "mov" => Some(OutputContainer::Mov),
        "mkv" => Some(OutputContainer::Mkv),
        "webm" => Some(OutputContainer::WebM),
        _ => None,
    }
}

pub fn maps_streams(info: &MediaInfo, plan: &ConversionPlan) -> bool {
    let has_subtitles = !plan.external_subtitles.is_empty()
        || info.streams.iter().any(|s| s.kind == StreamKind::Subtitle);
    subtitle_container(plan).is_some() && has_subtitles
        || (plan.audio_tracks.is_some() || plan.external_audio.is_some())
            && plan.carries_audio()
            && plan.audio_codec.is_some()
}

pub fn source_audio<'a>(info: &'a MediaInfo, plan: &ConversionPlan) -> Vec<&'a SourceStream> {
    if !plan.carries_audio() || plan.audio_codec.is_none() || plan.replaces_audio() {
        return Vec::new();
    }
    let Some(tracks) = &plan.audio_tracks else {
        return auto_audio(info).into_iter().collect();
    };
    info.streams
        .iter()
        .filter(|s| s.kind == StreamKind::Audio)
        .zip(0..)
        .filter(|(_, ordinal)| tracks.contains(ordinal))
        .map(|(stream, _)| stream)
        .collect()
}

pub fn subtitles(
    info: &MediaInfo,
    plan: &ConversionPlan,
    notes: &mut Vec<StreamNote>,
) -> Vec<SubtitleTrack> {
    let Some(container) = subtitle_container(plan) else {
        return Vec::new();
    };
    let request = StreamRequest {
        external_subtitles: plan.external_subtitles.clone(),
        burned_subtitle: plan.burn_subtitle,
        ..Default::default()
    };
    streams::subtitle_tracks(
        info,
        &request,
        container,
        usize::from(plan.added_audio().is_some()),
        notes,
        auto_audio(info).and_then(|s| s.language.as_deref()),
        plan.subtitle_tracks.as_deref(),
    )
}

fn map_arguments(
    info: &MediaInfo,
    plan: &ConversionPlan,
    subtitles: &[SubtitleTrack],
    burns_image: bool,
) -> Vec<String> {
    let mut maps = Vec::new();
    if !plan.audio_only() {
        maps.push(if burns_image {
            filters::OVERLAY_OUTPUT.to_owned()
        } else {
            format!("0:{}", video_index(info))
        });
    }
    let source = source_audio(info, plan);
    if source.is_empty()
        && plan.audio_tracks.is_none()
        && !plan.replaces_audio()
        && plan.carries_audio()
        && plan.audio_codec.is_some()
        && info.has_audio()
    {
        maps.push("0:a:0?".into());
    }
    maps.extend(source.iter().map(|s| format!("0:{}", s.index)));
    if plan.added_audio().is_some() {
        maps.push("1:a:0".into());
    }
    maps.extend(subtitles.iter().map(|t| t.map.clone()));
    maps.into_iter()
        .flat_map(|map| ["-map".to_owned(), map])
        .collect()
}

pub fn external_audio_copies(container: &str, audio: &ExternalAudio) -> bool {
    external_audio_codecs(&extension(&audio.path))
        .iter()
        .all(|codec| copies_audio(container, *codec))
}

pub fn resolve_audio(info: &MediaInfo, plan: &ConversionPlan) -> ConversionPlan {
    let mut plan = plan.clone();
    let Some(codec) = plan.audio_codec.as_deref().filter(|_| plan.carries_audio()) else {
        return plan;
    };
    if codec == "copy" {
        if plan.processes_audio() {
            plan.audio_codec = Some(fallback_audio_encoder(&plan.container).into());
        }
        return plan;
    }
    if !plan.audio_only()
        || plan.processes_audio()
        || plan.external_audio.is_some()
        || codec != audio_codec_for_audio_container(&plan.container)
    {
        return plan;
    }
    let source = source_audio(info, &plan);
    let copies = !source.is_empty()
        && source.iter().all(|s| {
            copies_audio(&plan.container, Some(&s.codec))
                && (plan.container != "m4a" || matches!(s.codec.as_str(), "aac" | "alac"))
        });
    if copies {
        plan.audio_codec = Some("copy".into());
    }
    plan
}

pub fn auto_audio(info: &MediaInfo) -> Option<&SourceStream> {
    let score = |s: &SourceStream| i64::from(s.channels) + if s.is_default { 5_000_000 } else { 0 };
    info.streams
        .iter()
        .filter(|s| s.kind == StreamKind::Audio)
        .fold(None, |best, s| match best {
            Some(b) if score(s) <= score(b) => best,
            _ => Some(s),
        })
}

fn video_index(info: &MediaInfo) -> String {
    info.streams
        .iter()
        .find(|s| s.kind == StreamKind::Video && !s.is_attached_picture)
        .map_or_else(|| "v:0".into(), |s| s.index.to_string())
}

fn video_filters(info: &MediaInfo, plan: &ConversionPlan) -> (Vec<String>, Vec<String>) {
    let before = filters::picture_filters(info, &plan.filters);
    let flags = filters::scale_flags(plan.filters.scaler);
    let anamorphic = info.is_anamorphic();
    let square = format!("scale=trunc(iw*sar/2)*2:ih:flags={flags}");
    let mut after = Vec::new();
    match (plan.width, plan.height) {
        (Some(w), Some(h)) if plan.letterbox => {
            if anamorphic {
                after.push(square);
                after.push(filters::SQUARE_PIXEL_FILTER.into());
            }
            after.extend(filters::letterbox_filters(w, h, plan.filters.scaler));
        }
        (width, height) => {
            match (width, height) {
                (Some(w), Some(h)) => after.push(format!("scale={w}:{h}:flags={flags}")),
                (None, Some(h)) if anamorphic => {
                    after.push(format!("scale=trunc(iw*sar*{h}/ih/2)*2:{h}:flags={flags}"))
                }
                (None, Some(h)) => after.push(format!("scale=-2:{h}:flags={flags}")),
                _ if anamorphic => after.push(square),
                _ => {}
            }
            if anamorphic {
                after.push(filters::SQUARE_PIXEL_FILTER.into());
            }
        }
    }
    if let Some(fps) = plan.fps
        && plan.frame_rate != FrameRateMode::Peak
        && (fps - info.fps).abs() > 0.01
    {
        after.push(if plan.interpolate {
            filters::interpolate(fps)
        } else {
            format!("fps={}", bicim(fps, "0.###"))
        });
    }
    (before, after)
}

pub fn filters_video(info: &MediaInfo, plan: &ConversionPlan) -> bool {
    plan.writes_video_stream()
        && (plan.filters.changes_picture_for(info)
            || plan.frame_rate != FrameRateMode::Auto
            || plan.pads_to_frame()
            || plan.color_range != ColorRangeTarget::Keep)
}

pub fn resolve_video(info: &MediaInfo, plan: &ConversionPlan) -> ConversionPlan {
    let mut plan = plan.clone();
    if !plan.copies() || !filters_video(info, &plan) {
        return plan;
    }
    plan.video_codec = match plan.container.as_str() {
        "webm" => "libvpx-vp9",
        "mxf" => {
            plan.video_profile = Some("dnxhr_hq".into());
            intermediate::DNXHR
        }
        _ => "libx264",
    }
    .into();
    plan
}

fn add_audio(a: &mut Vec<String>, info: &MediaInfo, plan: &ConversionPlan) {
    let external = plan.added_audio();
    let source = source_audio(info, plan);
    let silent = plan.audio_tracks.is_some() && source.is_empty() && external.is_none();
    let bitrate = format!("{}k", plan.audio_bitrate_k);
    let Some(codec) = plan.audio_codec.as_deref().filter(|_| !silent) else {
        a.push("-an".into());
        return;
    };
    if codec == "copy" {
        a.extend(args(&["-c:a", "copy"]));
        if external.is_some_and(|e| !external_audio_copies(&plan.container, e)) {
            let stream = source.len();
            let encoder = fallback_audio_encoder(&plan.container);
            a.extend(args(&[&format!("-c:a:{stream}"), encoder]));
            if !matches!(encoder, "pcm_s16le" | "flac") {
                a.extend(args(&[&format!("-b:a:{stream}"), &bitrate]));
            }
        }
    } else {
        a.extend(args(&["-c:a", codec, "-b:a", &bitrate]));
        if plan.audio_loudnorm {
            let own = source.iter().map(|s| s.sample_rate).find(|r| *r > 0);
            let rate = plan
                .audio_sample_rate
                .or(own)
                .filter(|r| *r > 0)
                .unwrap_or(DEFAULT_SAMPLE_RATE);
            a.extend(args(&[
                "-af",
                &format!("{LOUDNORM_FILTER},aresample={rate}"),
            ]));
        }
        if let Some(channels) = plan.audio_channels {
            a.extend(args(&["-ac", &channels.to_string()]));
        }
        if let Some(rate) = plan.audio_sample_rate {
            a.extend(args(&["-ar", &rate.to_string()]));
        }
    }
    if plan.container == "mxf" && !a.iter().any(|x| x == "-ar") {
        a.extend(args(&["-ar", "48000"]));
    }
}
