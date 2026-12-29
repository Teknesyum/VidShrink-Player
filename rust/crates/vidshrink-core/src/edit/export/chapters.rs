use std::collections::BTreeMap;

use crate::edit::{EditError, EditMarker, EditTimeline, TICKS_PER_SECOND, seconds, ticks};
use crate::engine::chapters::OutputChapter;
use crate::engine::ticks::Ticks;
use crate::media::ChapterMark;

pub const DEFAULT_TITLE: &str = "Chapter {0}";
const JOIN_TOLERANCE: i64 = TICKS_PER_SECOND / 1000;

struct Piece {
    start: i64,
    end: i64,
    source: usize,
    number: i32,
    title: String,
}

pub fn relative(chapters: &[ChapterMark], start_time: f64) -> Vec<ChapterMark> {
    if start_time == 0.0 {
        return chapters.to_vec();
    }
    chapters
        .iter()
        .filter(|c| c.end_seconds - start_time > 0.0)
        .map(|c| ChapterMark {
            start_seconds: (c.start_seconds - start_time).max(0.0),
            end_seconds: c.end_seconds - start_time,
            ..c.clone()
        })
        .collect()
}

pub fn shifted(
    timeline: &EditTimeline,
    source_chapters: &BTreeMap<usize, Vec<ChapterMark>>,
    title_format: &str,
    leads: &[f64],
) -> Result<Vec<OutputChapter>, EditError> {
    let mut pieces = Vec::new();
    let mut at = 0;
    for (i, clip) in timeline.clips().iter().enumerate() {
        at -= timeline.transition_length(i)?;
        let lead = leads.get(i).map_or(0, |l| ticks(*l));
        for chapter in source_chapters.get(&clip.source).into_iter().flatten() {
            let Some((from, to)) =
                clip.offsets_of(ticks(chapter.start_seconds), ticks(chapter.end_seconds))
            else {
                continue;
            };
            pieces.push(Piece {
                start: at + lead + from,
                end: at + lead + to,
                source: clip.source,
                number: chapter.number,
                title: match &chapter.title {
                    Some(title) if !title.trim().is_empty() => title.clone(),
                    _ => titled(title_format, chapter.number),
                },
            });
        }
        at += clip.timeline_length() + lead;
    }
    pieces.sort_by_key(|p| (p.start, p.end));
    let mut joined: Vec<Piece> = Vec::with_capacity(pieces.len());
    for piece in pieces {
        if let Some(last) = joined.last_mut() {
            if last.source == piece.source
                && last.number == piece.number
                && (piece.start - last.end).abs() <= JOIN_TOLERANCE
            {
                last.end = last.end.max(piece.end);
                continue;
            }
            last.end = last.end.min(piece.start);
        }
        joined.push(piece);
    }
    Ok(joined
        .into_iter()
        .filter(|p| p.end - p.start >= TICKS_PER_SECOND)
        .map(|p| OutputChapter {
            start: span(p.start),
            end: span(p.end),
            title: p.title,
        })
        .collect())
}

pub fn from_clips(
    timeline: &EditTimeline,
    title_format: &str,
    leads: &[f64],
) -> Result<Vec<OutputChapter>, EditError> {
    let clips = timeline.clips();
    if clips.len() < 2 {
        return Ok(Vec::new());
    }
    let mut starts = Vec::with_capacity(clips.len() + 1);
    let mut at = 0;
    for (i, clip) in clips.iter().enumerate() {
        at -= timeline.transition_length(i)?;
        starts.push(at);
        at += clip.timeline_length() + leads.get(i).map_or(0, |l| ticks(*l));
    }
    starts.push(at);
    Ok(clips
        .iter()
        .zip(starts.windows(2))
        .zip(1..)
        .map(|((clip, edges), number)| OutputChapter {
            start: span(edges[0]),
            end: span(edges[1]),
            title: clip
                .label()
                .map_or_else(|| titled(title_format, number), str::to_owned),
        })
        .collect())
}

pub fn markers(chapters: &[ChapterMark], start_time: f64) -> Result<Vec<EditMarker>, EditError> {
    chapters
        .iter()
        .map(|c| {
            EditMarker::new(
                ticks(c.start_seconds - start_time).max(0),
                c.title.as_deref(),
            )
        })
        .collect()
}

fn span(at: i64) -> Ticks {
    Ticks::from_seconds(seconds(at))
}

pub(crate) fn titled(format: &str, number: i32) -> String {
    format.replace("{0}", &number.to_string())
}
