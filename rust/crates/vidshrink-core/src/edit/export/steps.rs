use crate::edit::number;
use crate::media::MediaInfo;

use super::codec::{INTERMEDIATE_TIMESCALE, MP4, SmartCutEncoding, TRANSPORT_STREAM};
use super::paths::extension;
use super::{AUDIO_CODEC, ExportStep, FULL_CRF, SEEK_NUDGE_SECONDS, matching_encoder};

pub(super) const LIST_HEADER: &str = "ffconcat version 1.0\n";

pub(super) fn strings<const N: usize>(items: [&str; N]) -> [String; N] {
    items.map(str::to_owned)
}

pub(super) fn head() -> Vec<String> {
    strings(["-hide_banner", "-nostdin", "-y"]).into()
}

pub(super) fn list_head(list_path: &str) -> Vec<String> {
    let mut args = head();
    args.extend(strings(["-f", "concat", "-safe", "0", "-i", list_path]));
    args
}

pub(super) fn join(directory: &str, name: &str) -> String {
    if directory.is_empty() || directory.ends_with(['\\', '/']) {
        return format!("{directory}{name}");
    }
    let separator = if directory.contains('\\') { '\\' } else { '/' };
    format!("{directory}{separator}{name}")
}

pub(super) fn quote(path: &str) -> String {
    format!("'{}'", path.replace('\\', "/").replace('\'', "'\\''"))
}

pub(super) fn segment(work: &str, segments: &mut Vec<String>) -> String {
    let path = join(work, &format!("part{:04}.ts", segments.len()));
    segments.push(path.clone());
    path
}

pub(super) fn keyframe_at_or_before(keyframes: &[f64], at: f64) -> f64 {
    keyframes
        .iter()
        .copied()
        .take_while(|k| *k <= at + 1e-6)
        .last()
        .unwrap_or(0.0)
}

pub(super) fn is_mp4_family(output: &str) -> bool {
    matches!(
        extension(output).to_lowercase().as_str(),
        ".mp4" | ".m4v" | ".mov"
    )
}

pub(super) fn faststart(output: &str) -> Vec<String> {
    if is_mp4_family(output) {
        strings(["-movflags", "+faststart"]).into()
    } else {
        Vec::new()
    }
}

pub(super) fn audio_stream(track: usize) -> String {
    format!("0:a:{track}")
}

pub(super) fn audio_maps(info: &MediaInfo, tracks: &[usize]) -> Vec<String> {
    if !info.has_audio() {
        return Vec::new();
    }
    tracks
        .iter()
        .flat_map(|t| ["-map".to_owned(), audio_stream(*t)])
        .collect()
}

pub(super) fn intermediate(encoding: &SmartCutEncoding, target: &str) -> Vec<String> {
    let mut args = Vec::new();
    if encoding.container == MP4 {
        args.extend(strings(["-video_track_timescale", INTERMEDIATE_TIMESCALE]));
    }
    args.extend(strings(["-f", encoding.container, target]));
    args
}

fn seek(args: &mut Vec<String>, start: f64, nudge: f64) {
    if start > 0.0 {
        args.extend(["-ss".to_owned(), number(start + nudge)]);
    }
}

pub(super) fn smart_copy(
    info: &MediaInfo,
    encoding: &SmartCutEncoding,
    at: f64,
    length: f64,
    frames: usize,
    target: &str,
) -> ExportStep {
    let mut args = head();
    args.extend(strings([
        "-ss",
        &number(at),
        "-i",
        &info.file_path,
        "-t",
        &number(length),
        "-map",
        "0:v:0",
        "-an",
        "-c",
        "copy",
        "-frames:v",
        &frames.to_string(),
        "-avoid_negative_ts",
        "make_zero",
    ]));
    args.extend(intermediate(encoding, target));
    ExportStep::new(args, length)
}

pub(super) fn audio_copy(
    info: &MediaInfo,
    start: f64,
    length: f64,
    target: &str,
    track: usize,
) -> ExportStep {
    let mut args = head();
    seek(&mut args, start, 0.0);
    args.extend(strings([
        "-i",
        &info.file_path,
        "-ss",
        "0",
        "-t",
        &number(length),
        "-map",
        &audio_stream(track),
        "-vn",
        "-c",
        "copy",
        "-avoid_negative_ts",
        "make_zero",
        "-f",
        TRANSPORT_STREAM,
        target,
    ]));
    ExportStep::new(args, length)
}

pub(super) fn audio_encode(
    info: &MediaInfo,
    start: f64,
    length: f64,
    motion: &str,
    target: &str,
    track: usize,
) -> ExportStep {
    let mut args = head();
    seek(&mut args, start, 0.0);
    args.extend(strings([
        "-t",
        &number(length),
        "-i",
        &info.file_path,
        "-map",
        &audio_stream(track),
        "-vn",
        "-af",
        &format!("asetpts=PTS-STARTPTS{motion}"),
        "-c:a",
        AUDIO_CODEC,
        "-b:a",
        "192k",
        "-f",
        TRANSPORT_STREAM,
        target,
    ]));
    ExportStep::new(args, length)
}

pub(super) fn copy(
    info: &MediaInfo,
    start: f64,
    length: f64,
    target: &str,
    tracks: &[usize],
) -> ExportStep {
    let mut args = head();
    seek(&mut args, start, SEEK_NUDGE_SECONDS);
    args.extend(strings([
        "-i",
        &info.file_path,
        "-t",
        &number(length),
        "-map",
        "0:v:0",
    ]));
    args.extend(audio_maps(info, tracks));
    args.extend(strings([
        "-c",
        "copy",
        "-avoid_negative_ts",
        "make_zero",
        "-f",
        "mpegts",
        target,
    ]));
    ExportStep::new(args, length)
}

pub(super) fn encode(
    info: &MediaInfo,
    start: f64,
    length: f64,
    (video_motion, audio_motion): (&str, &str),
    target: &str,
    tracks: &[usize],
) -> ExportStep {
    let mut args = head();
    seek(&mut args, start, 0.0);
    args.extend(strings([
        "-t",
        &number(length),
        "-i",
        &info.file_path,
        "-map",
        "0:v:0",
    ]));
    args.extend(audio_maps(info, tracks));
    args.extend(strings([
        "-vf",
        &format!("setpts=PTS-STARTPTS{video_motion}"),
    ]));
    if info.has_audio() {
        args.extend(strings([
            "-af",
            &format!("asetpts=PTS-STARTPTS{audio_motion}"),
        ]));
    }
    let pixel_format = info
        .pixel_format
        .as_deref()
        .filter(|f| !f.is_empty())
        .unwrap_or("yuv420p");
    args.extend(strings([
        "-c:v",
        matching_encoder(&info.video_codec).unwrap_or_default(),
        "-preset",
        "medium",
        "-crf",
        FULL_CRF,
        "-pix_fmt",
        pixel_format,
    ]));
    if info.has_audio() {
        args.extend(strings(["-c:a", AUDIO_CODEC, "-b:a", "192k"]));
    }
    args.extend(strings(["-f", "mpegts", target]));
    ExportStep::new(args, length)
}

#[cfg(test)]
mod tests {
    use super::join;

    #[test]
    fn klasor_ve_ad_tek_ayracla_birlesir() {
        for (klasor, beklenen) in [
            ("", "a"),
            ("/", "/a"),
            ("/k", "/k/a"),
            ("/k/", "/k/a"),
            (r"C:\k", r"C:\k\a"),
            (r"C:\k\", r"C:\k\a"),
        ] {
            assert_eq!(join(klasor, "a"), beklenen, "{klasor}");
        }
    }
}
