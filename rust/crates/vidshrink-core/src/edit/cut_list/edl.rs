use std::fmt::Write as _;

use super::{CutListContext, CutListEntry, lines};
use crate::edit::export::paths;
use crate::edit::{ClipSpeed, EditClip, EditError, EditTimeline, timecode};
use crate::sayi::yuvarla_uzak;

const REEL: &str = "AX";
const COMMENT: &str = "* COMMENT:";

pub(super) fn write(
    timeline: &EditTimeline,
    context: &CutListContext,
) -> Result<String, EditError> {
    let fps = context.fps;
    let mode = if timecode::is_drop_frame(fps)? {
        "DROP FRAME"
    } else {
        "NON-DROP FRAME"
    };
    let mut out = format!("TITLE: {}\r\nFCM: {mode}\r\n\r\n", context.document_title());
    let mut record = 0;
    for (number, clip) in (1..).zip(timeline.clips()) {
        let source_in = timecode::format(clip.source_start(), fps)?;
        let source_out = timecode::format(clip.source_end(), fps)?;
        let record_in = timecode::format(record, fps)?;
        record += clip.timeline_length();
        let record_out = timecode::format(record, fps)?;
        let _ = write!(
            out,
            "{number:03}  {REEL:<8} {:<5} C        {source_in} {source_out} {record_in} {record_out}\r\n",
            "AA/V"
        );
        if clip.speed() != ClipSpeed::NORMAL || clip.reversed() {
            let _ = write!(out, "M2   {REEL:<8} {:<8} {source_in}\r\n", rate(fps, clip));
        }
        if let Some(path) = context.source_paths.get(clip.source) {
            let _ = write!(out, "* FROM CLIP NAME: {}\r\n", paths::file_name(path));
        }
        if let Some(label) = clip.label() {
            let _ = write!(out, "{COMMENT} {}\r\n", label.replace(['\r', '\n'], " "));
        }
        out.push_str("\r\n");
    }
    Ok(out)
}

fn rate(fps: f64, clip: &EditClip) -> String {
    let text = format!("{fps:.14e}");
    let (mantissa, exponent) = text.split_once('e').unwrap_or((&text, "0"));
    let mantissa: i128 = mantissa.replace('.', "").parse().unwrap_or_default();
    let divisor = 10_i128.pow(13 - exponent.parse::<u32>().unwrap_or_default());
    let thousandths = (mantissa * i128::from(clip.speed().hundredths()) + divisor / 2) / divisor;
    let sign = if clip.reversed() { "-" } else { "" };
    let text = format!("{sign}{}.{:03}", thousandths / 1000, thousandths % 1000);
    text.trim_end_matches('0').trim_end_matches('.').to_owned()
}

pub(super) fn read(text: &str, fps: f64) -> Option<Vec<CutListEntry>> {
    let mut events: Vec<(bool, CutListEntry)> = Vec::new();
    for raw in lines(text) {
        let line = raw.trim();
        if let Some(head) = line.get(..COMMENT.len())
            && head.eq_ignore_ascii_case(COMMENT)
        {
            if let Some((_, entry)) = events.last_mut() {
                entry.label = Some(line[COMMENT.len()..].to_owned());
            }
            continue;
        }
        let tokens: Vec<_> = line.split_whitespace().collect();
        let Some(first) = tokens.first() else {
            continue;
        };
        if first.eq_ignore_ascii_case("M2") {
            let (speed, reversed) = motion(&tokens, fps)?;
            if let Some((_, entry)) = events.last_mut() {
                entry.speed = speed;
                entry.reversed = reversed;
            }
            continue;
        }
        if !first.starts_with(|c: char| c.is_ascii_digit()) {
            continue;
        }
        if tokens.len() < 8 || !first.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        let source_in = timecode::parse(tokens[tokens.len() - 4], fps)?;
        let source_out = timecode::parse(tokens[tokens.len() - 3], fps)?;
        let track = tokens[2];
        let video = track.contains(['v', 'V']) || track.eq_ignore_ascii_case("B");
        events.push((video, CutListEntry::new(source_in, source_out, None)));
    }
    let video = events.iter().any(|(v, _)| *v);
    (!events.is_empty()).then(|| {
        events
            .into_iter()
            .filter(|(v, _)| *v || !video)
            .map(|(_, entry)| entry)
            .collect()
    })
}

fn motion(tokens: &[&str], fps: f64) -> Option<(ClipSpeed, bool)> {
    let [_, _, rate, _, ..] = tokens else {
        return None;
    };
    let rate: f64 = rate.parse().ok()?;
    if rate == 0.0 || !rate.is_finite() || fps <= 0.0 {
        return None;
    }
    let hundredths = yuvarla_uzak(rate.abs() / fps * 100.0, 0) as i64;
    let limits = (ClipSpeed::MIN.hundredths(), ClipSpeed::MAX.hundredths());
    let speed = ClipSpeed::from_hundredths(hundredths.clamp(limits.0, limits.1))?;
    Some((speed, rate < 0.0))
}
