use crate::media::{MediaInfo, SourceStream, StreamKind};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum AudioSelection {
    #[default]
    All,
    None,
    Track(usize),
}

impl AudioSelection {
    pub const FIRST: Self = Self::Track(0);

    pub fn from_number(number: i32) -> Self {
        match number {
            -2 => Self::All,
            -1 => Self::None,
            n => usize::try_from(n).map_or(Self::FIRST, Self::Track),
        }
    }

    pub fn number(self) -> i64 {
        match self {
            Self::All => -2,
            Self::None => -1,
            Self::Track(n) => n as i64,
        }
    }
}

pub fn streams(info: &MediaInfo) -> Vec<&SourceStream> {
    info.streams
        .iter()
        .filter(|s| s.kind == StreamKind::Audio)
        .collect()
}

pub fn resolve(info: &MediaInfo, track: AudioSelection) -> AudioSelection {
    if !info.has_audio() {
        return AudioSelection::None;
    }
    let count = streams(info).len();
    match track {
        AudioSelection::None => AudioSelection::None,
        AudioSelection::All if count > 1 => AudioSelection::All,
        AudioSelection::Track(n) if n < count => track,
        _ => AudioSelection::FIRST,
    }
}

pub fn tracks(info: &MediaInfo, track: AudioSelection) -> Vec<usize> {
    match resolve(info, track) {
        AudioSelection::None => Vec::new(),
        AudioSelection::All => (0..streams(info).len()).collect(),
        AudioSelection::Track(one) => vec![one],
    }
}

pub fn select(info: &MediaInfo, track: AudioSelection) -> MediaInfo {
    let mut picked = info.clone();
    match resolve(info, track) {
        AudioSelection::None => {
            picked.audio_codec = None;
            picked.audio_bitrate_bps = 0;
            picked.audio_channels = 0;
        }
        AudioSelection::Track(n) if n > 0 => {
            let stream = streams(info)[n];
            picked.audio_codec = Some(stream.codec.clone());
            picked.audio_bitrate_bps = stream.bitrate_bps;
            picked.audio_channels = stream.channels;
        }
        _ => {}
    }
    picked
}

pub fn language(info: &MediaInfo, track: AudioSelection) -> Option<&str> {
    match resolve(info, track) {
        AudioSelection::Track(n) => streams(info).get(n)?.language.as_deref(),
        _ => None,
    }
}
