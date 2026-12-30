use thiserror::Error;

use crate::media::{MediaInfo, SourceStream, StreamKind};

#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum ExtractionError {
    #[error("the source has no subtitle track {0}")]
    NoTrack(usize),
    #[error("the {0} subtitle track is not text and cannot be extracted")]
    NotText(String),
}

pub fn extension(codec: &str) -> Option<&'static str> {
    match codec.to_lowercase().as_str() {
        "subrip" | "srt" | "mov_text" | "text" => Some(".srt"),
        "ass" | "ssa" => Some(".ass"),
        "webvtt" => Some(".vtt"),
        _ => None,
    }
}

pub fn track(info: &MediaInfo, ordinal: usize) -> Option<&SourceStream> {
    info.streams
        .iter()
        .filter(|stream| stream.kind == StreamKind::Subtitle)
        .nth(ordinal)
}

pub fn build(
    info: &MediaInfo,
    ordinal: usize,
    output: &str,
) -> Result<Vec<String>, ExtractionError> {
    let track = track(info, ordinal).ok_or(ExtractionError::NoTrack(ordinal))?;
    if extension(&track.codec).is_none() {
        return Err(ExtractionError::NotText(track.codec.clone()));
    }
    let codec = match track.codec.to_lowercase().as_str() {
        "mov_text" | "text" => "srt",
        _ => "copy",
    };
    let map = format!("0:{}", track.index);
    Ok([
        "-hide_banner",
        "-y",
        "-i",
        &info.file_path,
        "-map",
        &map,
        "-c:s",
        codec,
        output,
    ]
    .map(String::from)
    .to_vec())
}
