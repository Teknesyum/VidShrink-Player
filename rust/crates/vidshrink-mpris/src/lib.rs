use std::path::{Component, Path, PathBuf};

use sha2::{Digest, Sha256};
use url::Url;
use vidshrink_core::{media_address, sayi::yuvarla, setup::identity};

pub use vidshrink_instance::control::{Command, Status};

#[cfg(target_os = "linux")]
pub mod server;

pub const BUS_PREFIX: &str = "org.mpris.MediaPlayer2.";
pub const PLAYER_NAME: &str = "vidshrinkplayer";
pub const OBJECT_PATH: &str = "/org/mpris/MediaPlayer2";
pub const ROOT_INTERFACE: &str = "org.mpris.MediaPlayer2";
pub const PLAYER_INTERFACE: &str = "org.mpris.MediaPlayer2.Player";
pub const PROPERTIES_INTERFACE: &str = "org.freedesktop.DBus.Properties";
pub const INTROSPECTABLE_INTERFACE: &str = "org.freedesktop.DBus.Introspectable";
pub const NO_TRACK: &str = "/org/mpris/MediaPlayer2/TrackList/NoTrack";
pub const TRACK_PREFIX: &str = "/org/mpris/MediaPlayer2/vidshrinkplayer/track/t";
pub const DESKTOP_ENTRY: &str = "vidshrink-player";
pub const IDENTITY: &str = identity::NAME;
pub const SWITCH_VARIABLE: &str = "VIDSHRINK_MPRIS";
pub const SEEK_TOLERANCE: f64 = 1.5;
pub const MIME_TYPES: &[&str] = &[
    "video/mp4",
    "video/x-matroska",
    "video/webm",
    "video/quicktime",
    "video/x-msvideo",
    "video/mpeg",
    "video/mp2t",
    "video/ogg",
    "audio/mpeg",
    "audio/mp4",
    "audio/flac",
    "audio/ogg",
    "audio/x-wav",
    "audio/x-matroska",
];

const PLAYBACK_STATUS: &str = "PlaybackStatus";
const METADATA: &str = "Metadata";

#[derive(Debug, PartialEq, Eq)]
pub struct Metadata {
    pub track_id: String,
    pub url: Option<String>,
    pub title: Option<String>,
    pub length_microseconds: i64,
}

pub fn uri_schemes() -> impl Iterator<Item = &'static str> {
    std::iter::once("file").chain(media_address::SCHEMES)
}

pub fn enabled(linux: bool, variable: Option<&str>) -> bool {
    linux && variable.map(str::trim) != Some("0")
}

pub fn bus_name(instance: Option<i32>) -> String {
    match instance {
        Some(id) => format!("{BUS_PREFIX}{PLAYER_NAME}.instance{id}"),
        None => format!("{BUS_PREFIX}{PLAYER_NAME}"),
    }
}

fn loaded(status: Option<&Status>) -> Option<&Status> {
    status.filter(|status| status.player_path.is_some())
}

pub fn playback_status(status: Option<&Status>) -> &'static str {
    match loaded(status) {
        Some(status) if status.playing => "Playing",
        Some(_) => "Paused",
        None => "Stopped",
    }
}

pub fn microseconds(seconds: Option<f64>) -> i64 {
    let Some(seconds) = seconds.filter(|s| s.is_finite() && *s > 0.0) else {
        return 0;
    };
    let rounded = yuvarla(seconds * 1_000_000.0, 0);
    if rounded >= -(i64::MIN as f64) {
        i64::MIN
    } else {
        rounded as i64
    }
}

pub fn seconds(microseconds: i64) -> f64 {
    microseconds as f64 / 1_000_000.0
}

pub fn track_id(path: Option<&str>) -> String {
    use std::fmt::Write;
    let Some(path) = path.filter(|path| !path.is_empty()) else {
        return NO_TRACK.into();
    };
    let hash = Sha256::digest(path.as_bytes());
    let mut id = TRACK_PREFIX.to_owned();
    for byte in &hash[..8] {
        let _ = write!(id, "{byte:02x}");
    }
    id
}

pub fn metadata(status: Option<&Status>, cwd: &Path) -> Metadata {
    let Some((status, path)) = status.and_then(|s| Some((s, s.player_path.as_deref()?))) else {
        return Metadata {
            track_id: NO_TRACK.into(),
            url: None,
            title: None,
            length_microseconds: 0,
        };
    };
    let title = status
        .title
        .as_deref()
        .map(str::trim)
        .filter(|t| !t.is_empty())
        .unwrap_or_else(|| display_name(path));
    Metadata {
        track_id: track_id(Some(path)),
        url: url(Some(path), cwd),
        title: Some(title.into()),
        length_microseconds: microseconds(status.duration_seconds),
    }
}

fn display_name(path: &str) -> &str {
    if media_address::is_address(path) {
        return path.trim();
    }
    #[cfg(windows)]
    let name = path.rsplit(['/', '\\']).next();
    #[cfg(not(windows))]
    let name = path.rsplit('/').next();
    name.filter(|name| !name.is_empty()).unwrap_or(path)
}

pub fn url(path: Option<&str>, cwd: &Path) -> Option<String> {
    let path = path.filter(|s| !s.trim().is_empty() && !s.contains('\0'))?;
    if media_address::is_address(path) {
        return Some(path.trim().into());
    }
    let absolute = cwd.join(path);
    if !absolute.is_absolute() {
        return None;
    }
    let mut normalized = PathBuf::new();
    for component in absolute.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                normalized.pop();
            }
            component => normalized.push(component),
        }
    }
    let keep_trailing = path.ends_with(std::path::is_separator);
    let file = if keep_trailing {
        Url::from_directory_path(normalized)
    } else {
        Url::from_file_path(normalized)
    };
    file.ok().map(Into::into)
}

pub fn path_from_uri(uri: Option<&str>) -> Option<String> {
    let text = uri?.trim();
    if media_address::is_address(text) {
        return Some(text.into());
    }
    if Path::new(text).is_absolute() && !text.contains('\0') {
        return Some(text.into());
    }
    let url = Url::parse(text).ok()?;
    let path = url
        .to_file_path()
        .ok()?
        .into_os_string()
        .into_string()
        .ok()?;
    (!path.contains('\0')).then_some(path)
}

pub fn is_player_method(member: &str) -> bool {
    matches!(
        member,
        "Play"
            | "Pause"
            | "PlayPause"
            | "Stop"
            | "Seek"
            | "SetPosition"
            | "OpenUri"
            | "Next"
            | "Previous"
    )
}

pub fn command(
    member: &str,
    status: Option<&Status>,
    microseconds: i64,
    argument: Option<&str>,
) -> Option<Command> {
    if member == "OpenUri" {
        return path_from_uri(argument).map(Command::Open);
    }
    let status = loaded(status)?;
    let length = status.duration_seconds.filter(|length| *length > 0.0);
    match member {
        "Play" => Some(Command::Play),
        "Pause" | "Stop" => Some(Command::Pause),
        "PlayPause" if status.playing => Some(Command::Pause),
        "PlayPause" => Some(Command::Play),
        "Seek" => {
            let target = status.position_seconds + seconds(microseconds);
            if target.is_nan() {
                return Some(Command::Seek(target));
            }
            let target = target.max(0.0);
            Some(Command::Seek(
                length.map_or(target, |length| target.min(length)),
            ))
        }
        "SetPosition"
            if microseconds >= 0 && argument == Some(&track_id(status.player_path.as_deref())) =>
        {
            let target = seconds(microseconds);
            length
                .is_none_or(|length| target <= length)
                .then_some(Command::Seek(target))
        }
        _ => None,
    }
}

pub fn changed(before: Option<&Status>, after: Option<&Status>, cwd: &Path) -> Vec<&'static str> {
    let mut names = Vec::new();
    if playback_status(before) != playback_status(after) {
        names.push(PLAYBACK_STATUS);
    }
    if metadata(before, cwd) != metadata(after, cwd) {
        names.push(METADATA);
    }
    names
}

pub fn seeked(before: Option<&Status>, after: Option<&Status>, elapsed_seconds: f64) -> bool {
    let (Some(before), Some(after)) = (loaded(before), loaded(after)) else {
        return false;
    };
    if before.player_path != after.player_path {
        return false;
    }
    let expected = before.position_seconds + if before.playing { elapsed_seconds } else { 0.0 };
    (after.position_seconds - expected).abs() > SEEK_TOLERANCE
}
