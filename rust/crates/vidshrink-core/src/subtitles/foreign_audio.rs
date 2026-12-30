use std::collections::HashMap;

use crate::engine::streams::{
    is_image_subtitle, is_text_subtitle, language_matches, primary_audio,
};
use crate::media::{MediaInfo, SourceStream, StreamKind};

pub const SPARSE_SHARE: f64 = 0.10;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ForeignAudioOutcome {
    Flagged,
    Sparse,
    NoSubtitles,
    NotMeasured,
    NoCandidate,
    Ambiguous,
}

impl ForeignAudioOutcome {
    pub fn slug(self) -> &'static str {
        match self {
            Self::Flagged => "flagged",
            Self::Sparse => "sparse",
            Self::NoSubtitles => "no-subtitles",
            Self::NotMeasured => "not-measured",
            Self::NoCandidate => "no-candidate",
            Self::Ambiguous => "ambiguous",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ForeignAudioPick {
    pub outcome: ForeignAudioOutcome,
    pub number: Option<usize>,
    pub packets: i32,
    pub fullest_packets: i32,
}

impl ForeignAudioPick {
    fn none(outcome: ForeignAudioOutcome) -> Self {
        Self {
            outcome,
            number: None,
            packets: 0,
            fullest_packets: 0,
        }
    }
}

#[derive(Clone, Copy)]
struct Entry<'a> {
    stream: &'a SourceStream,
    number: usize,
    packets: i32,
    fullest: i32,
}

impl Entry<'_> {
    fn group(&self) -> (String, bool) {
        let language = self.stream.language.as_deref().unwrap_or_default();
        (
            language.to_lowercase(),
            is_image_subtitle(&self.stream.codec),
        )
    }
}

fn burnable(info: &MediaInfo) -> Vec<Entry<'_>> {
    info.streams
        .iter()
        .filter(|stream| stream.kind == StreamKind::Subtitle)
        .zip(1..)
        .filter(|(stream, _)| is_text_subtitle(&stream.codec) || is_image_subtitle(&stream.codec))
        .map(|(stream, number)| Entry {
            stream,
            number,
            packets: 0,
            fullest: 0,
        })
        .collect()
}

fn by_language<'a>(
    entries: &[Entry<'a>],
    info: &MediaInfo,
    preferred: Option<&str>,
) -> Option<Entry<'a>> {
    let audio = primary_audio(info, preferred).and_then(|stream| stream.language.as_deref());
    let language = |entry: &Entry<'a>| entry.stream.language.as_deref();
    entries
        .iter()
        .find(|entry| language_matches(language(entry), preferred))
        .or_else(|| {
            let audio = audio?;
            entries
                .iter()
                .find(|entry| language(entry).is_some_and(|l| l.eq_ignore_ascii_case(audio)))
        })
        .copied()
}

pub fn flagged(info: &MediaInfo, preferred: Option<&str>) -> Option<ForeignAudioPick> {
    let mut forced = burnable(info);
    forced.retain(|entry| entry.stream.is_forced);
    let pick = by_language(&forced, info, preferred).or_else(|| forced.first().copied())?;
    Some(ForeignAudioPick {
        number: Some(pick.number),
        ..ForeignAudioPick::none(ForeignAudioOutcome::Flagged)
    })
}

pub fn decide(
    info: &MediaInfo,
    packets: Option<&HashMap<i32, i32>>,
    preferred: Option<&str>,
) -> ForeignAudioPick {
    let mut tracks = burnable(info);
    if tracks.is_empty() {
        return ForeignAudioPick::none(ForeignAudioOutcome::NoSubtitles);
    }
    let Some(packets) = packets else {
        return ForeignAudioPick::none(ForeignAudioOutcome::NotMeasured);
    };
    let mut fullest = HashMap::new();
    for entry in &mut tracks {
        entry.packets = packets.get(&entry.stream.index).copied().unwrap_or(0);
        let most = fullest.entry(entry.group()).or_insert(0);
        *most = entry.packets.max(*most);
    }
    for entry in &mut tracks {
        entry.fullest = fullest[&entry.group()];
    }
    tracks.retain(|entry| {
        entry.packets > 0 && f64::from(entry.packets) <= f64::from(entry.fullest) * SPARSE_SHARE
    });
    let mut sparse = HashMap::new();
    for entry in &tracks {
        *sparse.entry(entry.group()).or_insert(0) += 1;
    }
    let unsure = sparse.values().any(|count| *count > 1);
    tracks.retain(|entry| sparse[&entry.group()] == 1);

    let only = || match tracks.as_slice() {
        [single] if !unsure => Some(*single),
        _ => None,
    };
    match by_language(&tracks, info, preferred).or_else(only) {
        Some(pick) => ForeignAudioPick {
            outcome: ForeignAudioOutcome::Sparse,
            number: Some(pick.number),
            packets: pick.packets,
            fullest_packets: pick.fullest,
        },
        None if unsure || !tracks.is_empty() => {
            ForeignAudioPick::none(ForeignAudioOutcome::Ambiguous)
        }
        None => ForeignAudioPick::none(ForeignAudioOutcome::NoCandidate),
    }
}
