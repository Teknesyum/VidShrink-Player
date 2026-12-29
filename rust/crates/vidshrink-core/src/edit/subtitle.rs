use std::fmt::Write as _;

use super::ass::{self, TICKS_PER_MILLISECOND};
use super::export::paths;
use super::{EditError, TextKeyframe, TextLayer};

pub const LINE_Y: f64 = 0.9;
const ASS_FIELDS: [&str; 10] = [
    "layer", "start", "end", "style", "name", "marginl", "marginr", "marginv", "effect", "text",
];
const MARKUP_TAGS: [&str; 10] = ["b", "i", "u", "s", "c", "v", "lang", "ruby", "rt", "font"];
const ENTITIES: [(&str, &str); 6] = [
    ("&lt;", "<"),
    ("&gt;", ">"),
    ("&nbsp;", "\u{a0}"),
    ("&lrm;", "\u{200e}"),
    ("&rlm;", "\u{200f}"),
    ("&amp;", "&"),
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SubtitleFormat {
    Srt,
    Vtt,
    Ass,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SubtitleCue {
    pub start: i64,
    pub end: i64,
    pub text: String,
}

impl SubtitleFormat {
    pub const ALL: [Self; 3] = [Self::Srt, Self::Vtt, Self::Ass];

    pub fn of(path: &str) -> Option<Self> {
        match paths::extension(path).to_ascii_lowercase().as_str() {
            ".srt" => Some(Self::Srt),
            ".vtt" => Some(Self::Vtt),
            ".ass" | ".ssa" => Some(Self::Ass),
            _ => None,
        }
    }

    pub fn can_write(self) -> bool {
        self != Self::Vtt
    }
}

pub fn read(format: SubtitleFormat, content: &str) -> Option<Vec<SubtitleCue>> {
    let text = content
        .trim_start_matches('\u{feff}')
        .replace("\r\n", "\n")
        .replace('\r', "\n");
    let cues = match format {
        SubtitleFormat::Ass => read_ass(&text),
        _ => read_timed(&text, format == SubtitleFormat::Vtt),
    };
    (!cues.is_empty()).then_some(cues)
}

pub fn to_layers(cues: &[SubtitleCue], duration: i64) -> Vec<TextLayer> {
    cues.iter()
        .filter(|cue| !cue.text.trim().is_empty())
        .filter_map(|cue| {
            let mut layer = TextLayer::new(&cue.text, cue.start, cue.end.min(duration)).ok()?;
            layer.keyframes = vec![TextKeyframe {
                offset: 0,
                x: 0.5,
                y: LINE_Y,
            }];
            Some(layer)
        })
        .collect()
}

pub fn write_srt(texts: &[TextLayer]) -> String {
    let mut sorted: Vec<_> = texts.iter().collect();
    sorted.sort_by_key(|t| t.start);
    let mut out = String::new();
    let mut index = 0;
    for layer in sorted {
        let text = layer.text.replace("\r\n", "\n");
        let mut lines = text.split('\n').filter(|l| !l.trim().is_empty()).peekable();
        if lines.peek().is_none() {
            continue;
        }
        if index > 0 {
            out.push_str("\r\n");
        }
        index += 1;
        let (start, end) = (srt_time(layer.start), srt_time(layer.end));
        let _ = write!(out, "{index}\r\n{start} --> {end}\r\n");
        for line in lines {
            out.push_str(line);
            out.push_str("\r\n");
        }
    }
    out
}

pub fn bytes(
    format: SubtitleFormat,
    texts: &[TextLayer],
    width: i32,
    height: i32,
) -> Result<Vec<u8>, EditError> {
    match format {
        SubtitleFormat::Srt => Ok(write_srt(texts).into_bytes()),
        SubtitleFormat::Ass => Ok(ass::bytes(&ass::write(texts, width, height)?)),
        SubtitleFormat::Vtt => Err(EditError::ReadOnlyFormat),
    }
}

pub fn srt_time(ticks: i64) -> String {
    let ms = (ticks.max(0) + TICKS_PER_MILLISECOND / 2) / TICKS_PER_MILLISECOND;
    format!(
        "{:02}:{:02}:{:02},{:03}",
        ms / 3_600_000,
        ms / 60_000 % 60,
        ms / 1000 % 60,
        ms % 1000
    )
}

fn read_timed(text: &str, vtt: bool) -> Vec<SubtitleCue> {
    let mut cues = Vec::new();
    let mut lines = text.split('\n').peekable();
    while let Some(line) = lines.next() {
        let Some((start, end)) = timing(line) else {
            continue;
        };
        let mut body = Vec::new();
        while let Some(line) = lines.next_if(|l| !l.trim().is_empty() && !l.contains("-->")) {
            body.push(clean(line, vtt));
        }
        if end > start {
            cues.push(SubtitleCue {
                start,
                end,
                text: body.join("\n"),
            });
        }
    }
    cues
}

fn timing(line: &str) -> Option<(i64, i64)> {
    let (start, rest) = stamp(line.trim_start(), &[',', '.'], 3)?;
    let rest = rest.trim_start().strip_prefix("-->")?;
    let (end, _) = stamp(rest.trim_start(), &[',', '.'], 3)?;
    Some((start, end))
}

fn stamp<'a>(text: &'a str, points: &[char], places: usize) -> Option<(i64, &'a str)> {
    let (first, rest) = digits(text, usize::MAX)?;
    let rest = rest.strip_prefix(':')?;
    let (second, rest) = digits(rest, 2)?;
    let (hours, minutes, seconds, rest) = match rest.strip_prefix(':') {
        Some(rest) => {
            let (third, rest) = digits(rest, 2)?;
            (first, second, third, rest)
        }
        None => ("0", first, second, rest),
    };
    if minutes.len() > 2 {
        return None;
    }
    let (fraction, rest) = digits(rest.strip_prefix(points)?, places)?;
    let number = |t: &str| t.parse::<i64>().ok();
    let ms = number(hours)?
        .checked_mul(60)?
        .checked_add(number(minutes)?)?
        .checked_mul(60)?
        .checked_add(number(seconds)?)?
        .checked_mul(1000)?
        .checked_add(number(&format!("{fraction:0<3}"))?)?;
    Some((ms.checked_mul(TICKS_PER_MILLISECOND)?, rest))
}

fn digits(text: &str, most: usize) -> Option<(&str, &str)> {
    let count = text
        .bytes()
        .take(most)
        .take_while(u8::is_ascii_digit)
        .count();
    (count > 0).then(|| text.split_at(count))
}

fn clean(line: &str, vtt: bool) -> String {
    let text = strip(line, '<', markup_tag);
    let text = if vtt {
        ENTITIES
            .iter()
            .fold(strip(&text, '<', timestamp_tag), |text, (from, to)| {
                text.replace(from, to)
            })
    } else {
        strip(&text, '{', ass_block)
    };
    text.trim_end().to_owned()
}

fn strip(text: &str, open: char, tag: fn(&str) -> Option<usize>) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find(open) {
        out.push_str(&rest[..at]);
        rest = &rest[at..];
        let skipped = tag(rest).unwrap_or_else(|| {
            out.push(open);
            open.len_utf8()
        });
        rest = &rest[skipped..];
    }
    out + rest
}

fn markup_tag(text: &str) -> Option<usize> {
    let body = text.strip_prefix('<')?;
    let body = body.strip_prefix('/').unwrap_or(body);
    let end = body.find(|c: char| c == '.' || c == '>' || c.is_whitespace())?;
    MARKUP_TAGS
        .iter()
        .any(|tag| tag.eq_ignore_ascii_case(&body[..end]))
        .then(|| text.find('>').map(|at| at + 1))?
}

fn timestamp_tag(text: &str) -> Option<usize> {
    let inner = &text[1..text.find('>')?];
    let (clock, fraction) = inner.split_once('.')?;
    let parts: Vec<_> = clock.split(':').collect();
    let whole = |t: &str| t.bytes().all(|b| b.is_ascii_digit());
    let shaped = (2..=3).contains(&parts.len())
        && (1..=2).contains(&parts[0].len())
        && parts[1..].iter().all(|p| p.len() == 2)
        && parts.iter().all(|p| whole(p))
        && fraction.len() == 3
        && whole(fraction);
    shaped.then_some(inner.len() + 2)
}

fn ass_block(text: &str) -> Option<usize> {
    text.starts_with("{\\")
        .then(|| text.find('}').map(|at| at + 1))?
}

fn after<'a>(line: &'a str, key: &str) -> Option<&'a str> {
    line.get(..key.len())?
        .eq_ignore_ascii_case(key)
        .then(|| &line[key.len()..])
}

fn read_ass(text: &str) -> Vec<SubtitleCue> {
    let mut cues: Vec<SubtitleCue> = Vec::new();
    let mut fields: Vec<String> = ASS_FIELDS.map(str::to_owned).to_vec();
    let mut last_style = String::new();
    let mut in_events = false;
    for raw in text.split('\n') {
        let line = raw.trim();
        if line.starts_with('[') {
            in_events = line.eq_ignore_ascii_case("[Events]");
            continue;
        }
        if !in_events {
            continue;
        }
        if let Some(names) = after(line, "Format:") {
            fields = names.split(',').map(|f| f.trim().to_lowercase()).collect();
            continue;
        }
        let Some((cue, style)) =
            after(raw.trim_start(), "Dialogue:").and_then(|rest| dialogue(rest, &fields))
        else {
            continue;
        };
        match cues.last_mut() {
            Some(last) if last_style == style && last.text == cue.text && last.end == cue.start => {
                last.end = cue.end;
            }
            _ => cues.push(cue),
        }
        last_style = style;
    }
    cues
}

fn dialogue(rest: &str, fields: &[String]) -> Option<(SubtitleCue, String)> {
    let values: Vec<_> = rest.trim_start().splitn(fields.len(), ',').collect();
    if values.len() != fields.len() {
        return None;
    }
    let value = |name: &str| {
        let at = fields.iter().position(|f| f == name)?;
        Some((at, values[at]))
    };
    let start = ass_time(value("start")?.1)?;
    let end = ass_time(value("end")?.1)?;
    let (at, text) = value("text")?;
    if at + 1 != fields.len() || end <= start {
        return None;
    }
    let style = value("style").map_or("", |(_, v)| v.trim()).to_owned();
    let cue = SubtitleCue {
        start,
        end,
        text: ass_text(text),
    };
    Some((cue, style))
}

fn ass_time(value: &str) -> Option<i64> {
    let value = value.trim();
    if value.matches(':').count() != 2 {
        return None;
    }
    let (time, rest) = stamp(value, &['.'], 2)?;
    rest.is_empty().then_some(time)
}

fn ass_text(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    let mut chars = value.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '{' {
            if !chars.any(|c| c == '}') {
                break;
            }
            continue;
        }
        let replaced = (c == '\\')
            .then(|| match chars.peek()? {
                'N' | 'n' => Some('\n'),
                'h' => Some('\u{a0}'),
                '{' => Some('{'),
                '}' => Some('}'),
                '\u{2060}' => Some('\\'),
                _ => None,
            })
            .flatten();
        if replaced.is_some() {
            chars.next();
        }
        out.push(replaced.unwrap_or(c));
    }
    out
}
