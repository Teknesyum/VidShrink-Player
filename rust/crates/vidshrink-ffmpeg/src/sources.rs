use std::fs;
use std::path::PathBuf;

use serde_json::Value;
use vidshrink_core::image_sequence::SequenceFrame;
use vidshrink_core::loudness::{self, LoudnessReport};
use vidshrink_core::media::{ImageSequence, MediaInfo};

use crate::tools::{Cancel, ToolError, Tools, run};

pub fn dropped_sequence(paths: impl IntoIterator<Item = PathBuf>) -> Option<ImageSequence> {
    let mut files = Vec::new();
    for path in paths {
        if path.is_dir() {
            let inside = fs::read_dir(&path).into_iter().flatten().flatten();
            files.extend(inside.map(|item| item.path()).filter(|p| p.is_file()));
        } else {
            files.push(path);
        }
    }
    let files: Vec<String> = files
        .iter()
        .map(|p| p.to_string_lossy().into_owned())
        .collect();
    ImageSequence::detect(&files)
}

pub fn open_sequence(
    tools: &Tools,
    sequence: ImageSequence,
    fps: f64,
    cancel: &Cancel,
) -> Result<Option<MediaInfo>, ToolError> {
    let Some(first) = sequence.files.first() else {
        return Ok(None);
    };
    let Some(frame) = probe_frame(tools, first, cancel)? else {
        return Ok(None);
    };
    let size: u64 = sequence
        .files
        .iter()
        .filter_map(|file| fs::metadata(file).ok())
        .map(|data| data.len())
        .sum();
    let size = i64::try_from(size).unwrap_or(i64::MAX);
    Ok(Some(sequence.to_media_info(&frame, fps, size)))
}

pub fn probe_frame(
    tools: &Tools,
    path: &str,
    cancel: &Cancel,
) -> Result<Option<SequenceFrame>, ToolError> {
    let args = [
        "-hide_banner",
        "-v",
        "error",
        "-select_streams",
        "v:0",
        "-show_entries",
        "stream=width,height,codec_name,pix_fmt",
        "-of",
        "json",
        path,
    ]
    .map(str::to_owned);
    let output = run(&tools.ffprobe, &args, None, cancel)?;
    if output.code != 0 {
        return Ok(None);
    }
    let Ok(root) = serde_json::from_str::<Value>(&output.out()) else {
        return Ok(None);
    };
    let streams = root["streams"].as_array().map_or(&[][..], Vec::as_slice);
    Ok(streams.iter().find_map(|stream| {
        let side = |name: &str| {
            stream[name]
                .as_i64()
                .and_then(|n| i32::try_from(n).ok())
                .filter(|n| *n > 0)
        };
        Some(SequenceFrame {
            width: side("width")?,
            height: side("height")?,
            codec: stream["codec_name"].as_str().unwrap_or_default().to_owned(),
            pixel_format: stream["pix_fmt"].as_str().map(str::to_owned),
        })
    }))
}

pub fn measure_loudness(
    tools: &Tools,
    path: &str,
    cancel: &Cancel,
) -> Result<Option<LoudnessReport>, ToolError> {
    let output = run(&tools.ffmpeg, &loudness::arguments(path), None, cancel)?;
    Ok(if output.code == 0 {
        loudness::parse(&output.err())
    } else {
        None
    })
}
