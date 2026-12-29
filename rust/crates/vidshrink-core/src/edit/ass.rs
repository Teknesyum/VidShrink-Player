use std::collections::BTreeSet;
use std::fmt::Write as _;

use unicode_segmentation::UnicodeSegmentation;

use super::preview::{EdlPart, EdlPreview};
use super::{ClipSpeed, EditError, TICKS_PER_SECOND, TextLayer};
use crate::sayi::{bicim, yuvarla, yuvarla_uzak};

pub const TICKS_PER_CENTISECOND: i64 = TICKS_PER_SECOND / 100;
pub const TICKS_PER_MILLISECOND: i64 = TICKS_PER_SECOND / 1000;

const SCRIPT_INFO: &str = "[Script Info]\nScriptType: v4.00+\nWrapStyle: 0\n\
    ScaledBorderAndShadow: yes\nYCbCr Matrix: None\n";
const STYLE_FORMAT: &str = "[V4+ Styles]\nFormat: Name, Fontname, Fontsize, PrimaryColour, \
    SecondaryColour, OutlineColour, BackColour, Bold, Italic, Underline, StrikeOut, ScaleX, \
    ScaleY, Spacing, Angle, BorderStyle, Outline, Shadow, Alignment, MarginL, MarginR, MarginV, \
    Encoding\n";
const EVENT_FORMAT: &str = "\n[Events]\n\
    Format: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text\n";

struct Line {
    start: i64,
    end: i64,
    from: i64,
    to: i64,
    reversed: bool,
}

pub fn write(texts: &[TextLayer], width: i32, height: i32) -> Result<String, EditError> {
    document(texts, width, height, None)
}

pub fn write_preview(
    texts: &[TextLayer],
    width: i32,
    height: i32,
    preview: &EdlPreview,
) -> Result<String, EditError> {
    let identity = preview
        .parts()
        .iter()
        .all(|p| !p.is_blend() && p.clip.speed() == ClipSpeed::NORMAL && !p.clip.reversed());
    document(texts, width, height, (!identity).then_some(preview))
}

pub fn bytes(document: &str) -> Vec<u8> {
    [&b"\xEF\xBB\xBF"[..], document.as_bytes()].concat()
}

pub fn timestamp(ticks: i64) -> String {
    let cs = (ticks.max(0) + TICKS_PER_CENTISECOND / 2) / TICKS_PER_CENTISECOND;
    format!(
        "{}:{:02}:{:02}.{:02}",
        cs / 360_000,
        cs / 6000 % 60,
        cs / 100 % 60,
        cs % 100
    )
}

pub fn escape(text: &str) -> String {
    let mut result = String::with_capacity(text.len() + 8);
    let mut chars = text.chars().peekable();
    while let Some(ch) = chars.next() {
        match ch {
            '\\' => result.push_str("\\\u{2060}"),
            '{' => result.push_str("\\{"),
            '}' => result.push_str("\\}"),
            '\r' => {
                chars.next_if_eq(&'\n');
                result.push_str("\\N");
            }
            '\n' => result.push_str("\\N"),
            _ => result.push(ch),
        }
    }
    result
}

pub fn color(rgb: u32) -> String {
    let [_, r, g, b] = rgb.to_be_bytes();
    format!("&H00{b:02X}{g:02X}{r:02X}")
}

pub fn font_pixels(text: &TextLayer, height: i32) -> i32 {
    (yuvarla_uzak(text.size / 100.0 * f64::from(height), 0) as i32).max(1)
}

pub fn has_right_to_left(text: &str) -> bool {
    text.chars().any(|c| {
        matches!(c, '\u{0590}'..='\u{08FF}' | '\u{FB1D}'..='\u{FDFF}' | '\u{FE70}'..='\u{FEFF}')
    })
}

fn document(
    texts: &[TextLayer],
    width: i32,
    height: i32,
    preview: Option<&EdlPreview>,
) -> Result<String, EditError> {
    if width <= 0 || height <= 0 {
        return Err(EditError::FrameSize);
    }
    let mut doc = format!("{SCRIPT_INFO}PlayResX: {width}\nPlayResY: {height}\n\n{STYLE_FORMAT}");
    for (index, text) in texts.iter().enumerate() {
        doc.push_str(&style(index, text, height));
    }
    doc.push_str(EVENT_FORMAT);
    for (index, text) in texts.iter().enumerate() {
        for line in lines(text, preview) {
            doc.push_str(&dialogue(index, text, &line, width, height));
        }
    }
    Ok(doc)
}

fn style(index: usize, text: &TextLayer, height: i32) -> String {
    let px = font_pixels(text, height);
    let outline = text
        .outline
        .unwrap_or_else(|| yuvarla_uzak(f64::from(px) / 16.0, 0).max(1.0));
    let font = text.font_name.replace(',', "");
    let ink = color(text.color);
    let flag = |on: bool| if on { "-1" } else { "0" };
    let (edge, border) = if text.boxed {
        ("&H80000000", 3)
    } else {
        ("&H00000000", 1)
    };
    format!(
        "Style: T{index},{},{px},{ink},{ink},{edge},&H00000000,{},{},0,0,100,100,0,0,{border},{},{},5,0,0,0,{}\n",
        font.trim(),
        flag(text.bold),
        flag(text.italic),
        bicim(outline, "0.##"),
        bicim(text.shadow, "0.##"),
        if has_right_to_left(&text.text) {
            "-1"
        } else {
            "1"
        },
    )
}

fn lines(text: &TextLayer, preview: Option<&EdlPreview>) -> Vec<Line> {
    let length = text.length();
    let mut cuts: BTreeSet<i64> = text
        .keyframes
        .iter()
        .map(|k| k.offset)
        .chain(text.motion_cuts())
        .filter(|cut| (1..length).contains(cut))
        .collect();
    cuts.extend([0, length]);
    let cuts: Vec<i64> = cuts.into_iter().collect();
    let mut found = Vec::new();
    for pair in cuts.windows(2) {
        let (from, to) = (pair[0], pair[1]);
        let Some(preview) = preview else {
            found.push(Line {
                start: text.start + from,
                end: text.start + to,
                from,
                to,
                reversed: false,
            });
            continue;
        };
        for part in preview.parts() {
            let a = (text.start + from).max(part.timeline_start);
            let b = (text.start + to).min(part.timeline_end());
            if b <= a {
                continue;
            }
            let (ea, eb) = (edl_at(part, a), edl_at(part, b));
            found.push(Line {
                start: ea.min(eb),
                end: ea.max(eb),
                from: a - text.start,
                to: b - text.start,
                reversed: part.clip.reversed(),
            });
        }
    }
    found
}

fn edl_at(part: &EdlPart, time: i64) -> i64 {
    let fraction = (time - part.timeline_start) as f64 / part.timeline_length() as f64;
    let offset = yuvarla_uzak(fraction * part.edl_length() as f64, 0) as i64;
    if part.clip.reversed() {
        part.edl_end() - offset
    } else {
        part.edl_start + offset
    }
}

fn dialogue(index: usize, text: &TextLayer, line: &Line, width: i32, height: i32) -> String {
    let (begin, end) = if line.reversed {
        (line.to, line.from)
    } else {
        (line.from, line.to)
    };
    let pixel = |offset: i64| {
        let (x, y) = text.position_at(offset);
        let px = |fraction: f64, size: i32| yuvarla_uzak(fraction * f64::from(size), 0) as i32;
        (px(x, width), px(y, height))
    };
    let (p0, p1) = (pixel(begin), pixel(end));
    let mut tags = String::from("\\an5");
    if p0 == p1 {
        let _ = write!(tags, "\\pos({},{})", p0.0, p0.1);
    } else {
        let _ = write!(tags, "\\move({},{},{},{})", p0.0, p0.1, p1.0, p1.1);
    }
    tags.push_str(&fade(text, line));
    format!(
        "Dialogue: {index},{},{},T{index},,0,0,0,,{{{tags}}}{}\n",
        timestamp(line.start),
        timestamp(line.end),
        revealed(&text.text, text.revealed_at((line.from + line.to) / 2))
    )
}

fn revealed(text: &str, shown: usize) -> String {
    match text.grapheme_indices(true).nth(shown) {
        None => escape(text),
        Some((at, _)) => format!(
            "{}{{\\alpha&HFF&}}{}",
            escape(&text[..at]),
            escape(&text[at..])
        ),
    }
}

fn fade(text: &TextLayer, line: &Line) -> String {
    if text.fade_in == 0 && text.fade_out == 0 {
        return String::new();
    }
    let span = line.to - line.from;
    let duration = line.end - line.start;
    let scale = if span == 0 {
        0.0
    } else {
        duration as f64 / span as f64
    };
    let in_end = text.fade_in;
    let out_start = text.length() - text.fade_out;
    let (first, last, rise, fall) = if line.reversed {
        (line.to, line.from, line.to - out_start, line.to - in_end)
    } else {
        (
            line.from,
            line.to,
            in_end - line.from,
            out_start - line.from,
        )
    };
    let (a_begin, a_end) = (alpha(text, first), alpha(text, last));
    let (rise, fall) = (rise.clamp(0, span), fall.clamp(0, span));
    if (a_begin, a_end, rise, fall) == (0, 0, 0, span) {
        return String::new();
    }
    let scaled = |ticks: i64| milliseconds(yuvarla(ticks as f64 * scale, 0) as i64);
    let (t2, t3, total) = (scaled(rise), scaled(fall), milliseconds(duration));
    if rise == span && a_end != 0 {
        return format!("\\fade({a_begin},{a_end},{a_end},0,{total},{total},{total})");
    }
    if fall == 0 && a_begin != 0 {
        return format!("\\fade({a_begin},{a_begin},{a_end},0,0,0,{total})");
    }
    let simple_head = a_begin == 255 || (a_begin == 0 && rise == 0);
    let simple_tail = a_end == 255 || (a_end == 0 && fall == span);
    if simple_head && simple_tail {
        let fade_in = if a_begin == 255 { t2 } else { 0 };
        let fade_out = if a_end == 255 { total - t3 } else { 0 };
        return format!("\\fad({fade_in},{fade_out})");
    }
    format!("\\fade({a_begin},0,{a_end},0,{t2},{t3},{total})")
}

fn alpha(text: &TextLayer, offset: i64) -> i32 {
    let share = |part: i64, whole: i64| yuvarla_uzak(255.0 * part as f64 / whole as f64, 0) as i32;
    let out_start = text.length() - text.fade_out;
    if text.fade_in > 0 && offset < text.fade_in {
        share(text.fade_in - offset, text.fade_in)
    } else if text.fade_out > 0 && offset > out_start {
        share(offset - out_start, text.fade_out)
    } else {
        0
    }
}

fn milliseconds(ticks: i64) -> i64 {
    (ticks + TICKS_PER_MILLISECOND / 2) / TICKS_PER_MILLISECOND
}
