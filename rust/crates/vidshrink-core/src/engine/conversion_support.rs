use super::intermediate::{CINEFORM, DNXHR, FFV1, PRORES, is_intermediate};

pub fn required_encoder(container: &str) -> Option<&'static str> {
    match container {
        "webp" => Some(super::conversion::ANIMATED_WEBP_ENCODER),
        "avif" => Some(super::conversion::ANIMATED_AVIF_ENCODER),
        "apng" => Some("apng"),
        _ => None,
    }
}

pub fn audio_codec_for_audio_container(container: &str) -> &'static str {
    match container {
        "mp3" => "libmp3lame",
        "wav" => "pcm_s16le",
        "flac" => "flac",
        "opus" | "ogg" => "libopus",
        "aiff" => "pcm_s16be",
        "ac3" => "ac3",
        _ => "aac",
    }
}

pub(super) fn fallback_audio_encoder(container: &str) -> &'static str {
    match container {
        "webm" | "mkv" | "opus" | "ogg" => "libopus",
        "mp3" | "avi" => "libmp3lame",
        "wav" | "mxf" => "pcm_s16le",
        "flac" => "flac",
        "aiff" => "pcm_s16be",
        "ac3" => "ac3",
        _ => "aac",
    }
}

pub(super) fn copies_video(container: &str, codec: &str) -> bool {
    match container {
        "mp4" => matches!(codec, "h264" | "hevc" | "mpeg4" | "av1"),
        "mov" => matches!(codec, "h264" | "hevc" | "mpeg4" | "prores" | "dnxhd"),
        "mxf" => codec == "dnxhd",
        "webm" => matches!(codec, "vp8" | "vp9" | "av1"),
        "avi" => matches!(codec, "h264" | "mpeg4" | "mpeg2video" | "mjpeg"),
        "mkv" => true,
        _ => false,
    }
}

pub(super) fn copies_audio(container: &str, codec: Option<&str>) -> bool {
    if container == "mkv" {
        return true;
    }
    let Some(codec) = codec else { return false };
    match container {
        "mp4" => matches!(
            codec,
            "aac" | "alac" | "mp3" | "flac" | "ac3" | "eac3" | "opus"
        ),
        "mov" | "m4a" => matches!(codec, "aac" | "alac" | "mp3"),
        "webm" => matches!(codec, "opus" | "vorbis"),
        "mp3" => codec == "mp3",
        "wav" => matches!(codec, "pcm_s16le" | "pcm_s24le" | "pcm_f32le"),
        "avi" => matches!(codec, "mp3" | "aac" | "pcm_s16le"),
        "flac" => codec == "flac",
        "opus" => codec == "opus",
        "ogg" => matches!(codec, "opus" | "vorbis" | "flac"),
        "aiff" => matches!(codec, "pcm_s16be" | "pcm_s24be"),
        "ac3" => codec == "ac3",
        _ => false,
    }
}

pub(super) fn encodes_video(container: &str, codec: &str) -> bool {
    match container {
        "mp4" => matches!(
            codec,
            "libx264"
                | "libx265"
                | "libsvtav1"
                | "libvpx-vp9"
                | "h264_nvenc"
                | "hevc_nvenc"
                | "h264_qsv"
                | "hevc_qsv"
                | "av1_nvenc"
                | "av1_qsv"
                | "h264_amf"
                | "hevc_amf"
                | "av1_amf"
        ),
        "mov" => matches!(
            codec,
            "libx264"
                | "libx265"
                | "libvpx-vp9"
                | "h264_nvenc"
                | "hevc_nvenc"
                | "h264_qsv"
                | "hevc_qsv"
                | "h264_amf"
                | "hevc_amf"
                | PRORES
                | DNXHR
                | FFV1
                | CINEFORM
        ),
        "mxf" => codec == DNXHR,
        "webm" => matches!(codec, "libvpx-vp9" | "libsvtav1"),
        "avi" => matches!(codec, "libx264" | FFV1 | CINEFORM),
        "mkv" => !is_intermediate(codec) || matches!(codec, FFV1 | CINEFORM),
        _ => false,
    }
}

pub(super) fn encodes_audio(container: &str, codec: &str) -> bool {
    match container {
        "mp4" => matches!(codec, "aac" | "libmp3lame" | "flac" | "ac3" | "eac3"),
        "m4a" => matches!(codec, "aac" | "libmp3lame"),
        "mov" => matches!(codec, "aac" | "libmp3lame" | "pcm_s16le" | "ac3" | "eac3"),
        "mxf" | "wav" => codec == "pcm_s16le",
        "webm" | "opus" => codec == "libopus",
        "mp3" => codec == "libmp3lame",
        "avi" => matches!(codec, "libmp3lame" | "pcm_s16le"),
        "flac" => codec == "flac",
        "ogg" => matches!(codec, "libopus" | "flac"),
        "aiff" => codec == "pcm_s16be",
        "ac3" => codec == "ac3",
        "mkv" => matches!(
            codec,
            "aac" | "libopus" | "libmp3lame" | "pcm_s16le" | "flac" | "ac3" | "eac3"
        ),
        _ => false,
    }
}

pub(super) fn external_audio_codecs(extension: &str) -> &'static [Option<&'static str>] {
    match extension {
        ".aac" => &[Some("aac")],
        ".ac3" => &[Some("ac3")],
        ".eac3" => &[Some("eac3")],
        ".flac" => &[Some("flac")],
        ".m4a" => &[Some("aac"), Some("alac")],
        ".mp3" => &[Some("mp3")],
        ".ogg" => &[Some("vorbis"), Some("opus"), Some("flac")],
        ".opus" => &[Some("opus")],
        ".wav" => &[
            Some("pcm_s16le"),
            Some("pcm_s24le"),
            Some("pcm_f32le"),
            None,
        ],
        ".wma" => &[Some("wmav2")],
        _ => &[None],
    }
}

pub(super) fn extension(path: &str) -> String {
    let name = path.rsplit(['/', '\\', ':']).next().unwrap_or(path);
    match name.rfind('.') {
        Some(i) if i + 1 < name.len() => name[i..].to_lowercase(),
        _ => String::new(),
    }
}
