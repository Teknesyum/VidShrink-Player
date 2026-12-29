use std::fmt::Write as _;

use super::{CutListEntry, lines};
use crate::edit::export::chapters::titled;
use crate::edit::{EditError, EditTimeline, TICKS_PER_SECOND, ticks};

const CUE_FRAME_TICKS: i64 = TICKS_PER_SECOND / 75;

pub(super) fn write_csv(timeline: &EditTimeline) -> String {
    timeline.clips().iter().fold(String::new(), |mut out, c| {
        let _ = writeln!(
            out,
            "{},{},{}",
            seconds(c.source_start()),
            seconds(c.source_end()),
            quote(c.label().unwrap_or_default())
        );
        out
    })
}

pub(super) fn read_csv(text: &str) -> Option<Vec<CutListEntry>> {
    let mut list = Vec::new();
    let rows = lines(text);
    for (at, row) in rows.iter().filter(|r| !r.trim().is_empty()).enumerate() {
        let mut fields = fields(row)?.into_iter();
        let start = fields.next().and_then(|f| time(&f, 0));
        let end = fields.next().and_then(|f| time(&f, i64::MAX));
        match (start, end) {
            (Some(start), Some(end)) => {
                list.push(CutListEntry::new(start, end, fields.next()));
            }
            _ if at == 0 => {}
            _ => return None,
        }
    }
    Some(list)
}

pub(super) fn write_youtube(
    timeline: &EditTimeline,
    chapter_title: &str,
) -> Result<String, EditError> {
    let mut starts = Vec::new();
    let mut at = 0;
    for (index, clip) in timeline.clips().iter().enumerate() {
        at -= timeline.transition_length(index)?;
        starts.push(at.max(0) / TICKS_PER_SECOND);
        at += clip.timeline_length();
    }
    let hours = at >= 3600 * TICKS_PER_SECOND;
    let mut out = String::new();
    for (number, (clip, s)) in (1..).zip(timeline.clips().iter().zip(starts)) {
        if hours {
            let _ = write!(out, "{}:{:02}:{:02} ", s / 3600, s / 60 % 60, s % 60);
        } else {
            let _ = write!(out, "{:02}:{:02} ", s / 60, s % 60);
        }
        match clip.label() {
            Some(label) => out.push_str(label),
            None => out.push_str(&titled(chapter_title, number)),
        }
        out.push('\n');
    }
    Ok(out)
}

pub(super) fn read_cue(text: &str) -> Option<Vec<CutListEntry>> {
    #[derive(Default)]
    struct Track {
        start: Option<i64>,
        title: Option<String>,
    }
    let mut tracks: Vec<Track> = Vec::new();
    for raw in lines(text) {
        let line = raw.trim();
        let (keyword, rest) = line.split_once(' ').unwrap_or((line, ""));
        let rest = rest.trim();
        if keyword.eq_ignore_ascii_case("TRACK") {
            tracks.push(Track::default());
            continue;
        }
        let Some(track) = tracks.last_mut() else {
            continue;
        };
        if keyword.eq_ignore_ascii_case("TITLE") {
            track.title = Some(unquote(rest).to_owned());
        } else if keyword.eq_ignore_ascii_case("INDEX") {
            let parts: Vec<_> = rest.split(' ').filter(|p| !p.is_empty()).collect();
            let [index, at] = parts[..] else {
                return None;
            };
            if index == "01" {
                track.start = Some(cue_time(at)?);
            }
        }
    }
    let starts: Vec<_> = tracks
        .into_iter()
        .filter_map(|t| Some((t.start?, t.title)))
        .collect();
    let ends: Vec<_> = starts
        .iter()
        .skip(1)
        .map(|(start, _)| *start)
        .chain([i64::MAX])
        .collect();
    (!starts.is_empty()).then(|| {
        starts
            .into_iter()
            .zip(ends)
            .map(|((start, title), end)| CutListEntry::new(start, end, title))
            .collect()
    })
}

fn cue_time(text: &str) -> Option<i64> {
    let parts = text
        .split(':')
        .map(|p| {
            digits(p)
                .then(|| p.parse::<i32>().ok().map(i64::from))
                .flatten()
        })
        .collect::<Option<Vec<_>>>()?;
    let [minutes, seconds, frames] = parts[..] else {
        return None;
    };
    (seconds < 60 && frames < 75)
        .then(|| (minutes * 60 + seconds) * TICKS_PER_SECOND + frames * CUE_FRAME_TICKS)
}

fn time(text: &str, empty: i64) -> Option<i64> {
    let value = text.trim();
    if value.is_empty() {
        return Some(empty);
    }
    let parts: Vec<_> = value.split(':').collect();
    if parts.len() > 3 {
        return None;
    }
    let last = parts.len() - 1;
    let mut total = 0.0;
    for (at, part) in parts.iter().enumerate() {
        let whole = if at == last {
            part.replacen('.', "", 1)
        } else {
            (*part).to_owned()
        };
        if !digits(&whole) {
            return None;
        }
        let number: f64 = part.parse().ok()?;
        if at > 0 && number >= 60.0 {
            return None;
        }
        total = total * 60.0 + number;
    }
    (total <= i64::MAX as f64 / TICKS_PER_SECOND as f64).then(|| ticks(total))
}

fn digits(text: &str) -> bool {
    !text.is_empty() && text.bytes().all(|b| b.is_ascii_digit())
}

fn seconds(at: i64) -> String {
    let micros = (i128::from(at) * 1_000_000 + i128::from(TICKS_PER_SECOND / 2))
        / i128::from(TICKS_PER_SECOND);
    let text = format!("{}.{:06}", micros / 1_000_000, micros % 1_000_000);
    text.trim_end_matches('0').trim_end_matches('.').to_owned()
}

fn quote(value: &str) -> String {
    if value.contains([',', '"', '\n', '\r']) {
        format!("\"{}\"", value.replace('"', "\"\""))
    } else {
        value.to_owned()
    }
}

fn unquote(value: &str) -> &str {
    value
        .strip_prefix('"')
        .and_then(|v| v.strip_suffix('"'))
        .unwrap_or(value)
}

fn fields(line: &str) -> Option<Vec<String>> {
    let mut fields = Vec::new();
    let mut field = String::new();
    let mut quoted = false;
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '"' if quoted && chars.next_if_eq(&'"').is_some() => field.push('"'),
            '"' => quoted = !quoted,
            ',' if !quoted => fields.push(std::mem::take(&mut field)),
            _ => field.push(c),
        }
    }
    fields.push(field);
    (!quoted).then_some(fields)
}
