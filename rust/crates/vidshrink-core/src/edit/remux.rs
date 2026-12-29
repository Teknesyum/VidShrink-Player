use thiserror::Error;

use crate::media::{MediaInfo, StreamKind};
use crate::sayi::bicim;

use super::export::paths;

pub type SamePath<'a> = &'a dyn Fn(&str, &str) -> bool;

#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum RemuxError {
    #[error("at least one track is required")]
    NoTracks,
    #[error("'{0}' is not a three-letter language code")]
    Language(String),
    #[error("rotation {rotation} is not allowed on track {track}")]
    Rotation { track: i32, rotation: i32 },
    #[error("'{0}' is not a PNG or JPEG image")]
    CoverImage(String),
    #[error("'{0}' cannot carry a cover")]
    CoverTarget(String),
}

#[derive(Debug, Clone, PartialEq)]
pub struct RemuxTrack {
    pub index: i32,
    pub kind: StreamKind,
    pub language: Option<String>,
    pub title: Option<String>,
    pub is_default: bool,
    pub offset_ms: i64,
    pub rotation: Option<i32>,
    pub source: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct RemuxRequest {
    pub source: String,
    pub output: String,
    pub tracks: Vec<RemuxTrack>,
    pub file_title: Option<String>,
    pub cover: Option<String>,
}

enum Cover<'a> {
    Video(&'a str),
    Attachment {
        path: &'a str,
        mime: &'static str,
        name: &'static str,
    },
}

fn extension(path: &str) -> String {
    paths::extension(path).to_lowercase()
}

fn is_mp4(path: &str) -> bool {
    matches!(extension(path).as_str(), ".mp4" | ".m4v")
}

fn normal(code: &str) -> String {
    code.trim().to_lowercase()
}

pub fn is_language(code: &str) -> bool {
    code.len() == 3 && code.bytes().all(|b| b.is_ascii_lowercase())
}

pub fn carries_cover(output: &str) -> bool {
    is_mp4(output) || extension(output) == ".mkv"
}

pub fn tracks_of(info: &MediaInfo) -> Vec<RemuxTrack> {
    info.streams
        .iter()
        .filter(|stream| stream.kind != StreamKind::Data)
        .map(|stream| RemuxTrack {
            index: stream.index,
            kind: stream.kind,
            language: stream.language.clone(),
            title: stream.title.clone(),
            is_default: stream.is_default,
            offset_ms: 0,
            rotation: None,
            source: None,
        })
        .collect()
}

fn cover_of<'a>(cover: &'a str, output: &str) -> Result<Cover<'a>, RemuxError> {
    let (mime, name) = match extension(cover).as_str() {
        ".png" => ("image/png", "cover.png"),
        ".jpg" | ".jpeg" => ("image/jpeg", "cover.jpg"),
        _ => return Err(RemuxError::CoverImage(cover.to_owned())),
    };
    if is_mp4(output) {
        Ok(Cover::Video(cover))
    } else if extension(output) == ".mkv" {
        Ok(Cover::Attachment {
            path: cover,
            mime,
            name,
        })
    } else {
        Err(RemuxError::CoverTarget(paths::extension(output).to_owned()))
    }
}

fn check(tracks: &[RemuxTrack]) -> Result<(), RemuxError> {
    if tracks.is_empty() {
        return Err(RemuxError::NoTracks);
    }
    for track in tracks {
        if let Some(language) = &track.language
            && !is_language(&normal(language))
        {
            return Err(RemuxError::Language(language.clone()));
        }
        if let Some(rotation) = track.rotation
            && !(track.kind == StreamKind::Video && matches!(rotation, 0 | 90 | 180 | 270))
        {
            return Err(RemuxError::Rotation {
                track: track.index,
                rotation,
            });
        }
    }
    Ok(())
}

pub fn arguments(request: &RemuxRequest, same: SamePath<'_>) -> Result<Vec<String>, RemuxError> {
    check(&request.tracks)?;
    let cover = match &request.cover {
        Some(cover) => Some(cover_of(cover, &request.output)?),
        None => None,
    };
    let count = |kind| request.tracks.iter().filter(|t| t.kind == kind).count();
    let mut inputs: Vec<(&str, i64)> = vec![(&request.source, 0)];
    let mut places = Vec::new();
    for track in &request.tracks {
        let file = track.source.as_deref().unwrap_or(&request.source);
        let found = inputs
            .iter()
            .position(|(path, offset)| *offset == track.offset_ms && same(path, file));
        places.push(found.unwrap_or(inputs.len()));
        if found.is_none() {
            inputs.push((file, track.offset_ms));
        }
    }

    let mut args: Vec<String> = ["-hide_banner", "-nostdin", "-y"]
        .map(str::to_owned)
        .to_vec();
    let mut add = |name: &str, value: String| args.extend([name.to_owned(), value]);
    for (i, (file, offset)) in inputs.iter().enumerate() {
        if *offset != 0 {
            add("-itsoffset", bicim(*offset as f64 / 1000.0, "0.###"));
        }
        for (track, place) in request.tracks.iter().zip(&places) {
            if let Some(rotation) = track.rotation
                && *place == i
            {
                add(
                    &format!("-display_rotation:{}", track.index),
                    ((360 - rotation) % 360).to_string(),
                );
            }
        }
        add("-i", (*file).to_owned());
    }
    if let Some(Cover::Video(path)) = cover {
        add("-i", path.to_owned());
    }
    for (track, place) in request.tracks.iter().zip(&places) {
        add("-map", format!("{place}:{}", track.index));
    }
    if let Some(Cover::Video(_)) = cover {
        add("-map", format!("{}:0", inputs.len()));
    }
    add("-c", "copy".to_owned());
    if let Some(title) = &request.file_title {
        add("-metadata", format!("title={title}"));
    }
    for (i, track) in request.tracks.iter().enumerate() {
        let metadata = format!("-metadata:s:{i}");
        if let Some(language) = &track.language {
            add(&metadata, format!("language={}", normal(language)));
        }
        if let Some(title) = &track.title {
            add(&metadata, format!("title={title}"));
        }
        let default = if track.is_default {
            "+default"
        } else {
            "-default"
        };
        add(&format!("-disposition:{i}"), default.to_owned());
    }
    match cover {
        Some(Cover::Video(_)) => add(
            &format!("-disposition:v:{}", count(StreamKind::Video)),
            "attached_pic".to_owned(),
        ),
        Some(Cover::Attachment { path, mime, name }) => {
            let metadata = format!("-metadata:s:t:{}", count(StreamKind::Attachment));
            add("-attach", path.to_owned());
            add(&metadata, format!("mimetype={mime}"));
            add(&metadata, format!("filename={name}"));
        }
        None => {}
    }
    args.push(request.output.clone());
    Ok(args)
}

pub fn extract_arguments(source: &str, track: &RemuxTrack, output: &str) -> Vec<String> {
    [
        "-hide_banner",
        "-nostdin",
        "-y",
        "-i",
        track.source.as_deref().unwrap_or(source),
        "-map",
        &format!("0:{}", track.index),
        "-c",
        "copy",
        output,
    ]
    .map(str::to_owned)
    .to_vec()
}

pub fn extract_extension(codec: &str) -> &'static str {
    match codec.to_lowercase().as_str() {
        "aac" | "alac" => ".m4a",
        "mp3" => ".mp3",
        "opus" => ".opus",
        "vorbis" => ".ogg",
        "flac" => ".flac",
        "ac3" => ".ac3",
        "eac3" => ".eac3",
        pcm if pcm.starts_with("pcm_") => ".wav",
        "subrip" => ".srt",
        "ass" | "ssa" => ".ass",
        "webvtt" => ".vtt",
        "hdmv_pgs_subtitle" => ".sup",
        "mov_text" => ".mp4",
        _ => ".mkv",
    }
}
