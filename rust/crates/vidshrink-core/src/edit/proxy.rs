use crate::media::MediaInfo;
use crate::sayi::yuvarla_uzak;

use super::{EditError, filters::Size};

pub const FOLDER_NAME: &str = "vekiller";
pub const EXTENSION: &str = ".mp4";
pub const TARGET_HEIGHT: i32 = 540;

const HEAVY_CODECS: [&str; 7] = ["hevc", "av1", "vp9", "prores", "dnxhd", "cfhd", "ffv1"];

pub fn is_heavy(info: &MediaInfo) -> bool {
    info.width > 0
        && info.height > 0
        && (info.pixels() > 1920 * 1080
            || info.bit_depth > 8
            || HEAVY_CODECS
                .iter()
                .any(|codec| codec.eq_ignore_ascii_case(&info.video_codec)))
}

pub fn size((width, height): Size) -> Result<Size, EditError> {
    let even = |value: i32| (value - (value & 1)).max(2);
    if width <= 0 || height <= 0 {
        return Err(EditError::FrameSize);
    }
    if height <= TARGET_HEIGHT {
        return Ok((even(width), even(height)));
    }
    let scaled = f64::from(width) * f64::from(TARGET_HEIGHT) / f64::from(height);
    Ok((even(yuvarla_uzak(scaled, 0) as i32), TARGET_HEIGHT))
}

pub fn arguments(source: &str, output: &str, frame: Size) -> Result<Vec<String>, EditError> {
    if source.is_empty() || output.is_empty() {
        return Err(EditError::Path);
    }
    let (width, height) = size(frame)?;
    let scale = format!("scale={width}:{height}");
    Ok([
        "-hide_banner",
        "-nostdin",
        "-y",
        "-threads",
        "2",
        "-filter_threads",
        "2",
        "-i",
        source,
        "-map",
        "0:v:0",
        "-map",
        "0:a?",
        "-vf",
        &scale,
        "-c:v",
        "libx264",
        "-preset",
        "veryfast",
        "-tune",
        "fastdecode",
        "-crf",
        "26",
        "-g",
        "12",
        "-keyint_min",
        "12",
        "-sc_threshold",
        "0",
        "-bf",
        "0",
        "-pix_fmt",
        "yuv420p",
        "-c:a",
        "aac",
        "-b:a",
        "128k",
        "-sn",
        "-dn",
        "-map_metadata",
        "-1",
        "-threads",
        "2",
        "-movflags",
        "+faststart",
        output,
    ]
    .map(str::to_owned)
    .to_vec())
}
