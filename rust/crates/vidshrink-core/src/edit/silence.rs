use crate::sayi::bicim;

use super::{EditError, clip::Range, ticks};

pub const SCAN_MIN_SECONDS: f64 = 0.1;
pub const SPEED_FACTOR: super::ClipSpeed = super::ClipSpeed::IDLE;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct IdleSpan {
    pub start: f64,
    pub end: f64,
}

impl IdleSpan {
    pub fn length(&self) -> f64 {
        self.end - self.start
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum IdleAction {
    #[default]
    Cut,
    Keep,
    Speed,
}

impl IdleAction {
    pub fn next(self) -> Self {
        match self {
            Self::Cut => Self::Keep,
            Self::Keep => Self::Speed,
            Self::Speed => Self::Cut,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct SilenceCutOptions {
    pub silence: bool,
    pub black: bool,
    pub threshold_db: f64,
    pub min_seconds: f64,
    pub padding_start_seconds: f64,
    pub padding_end_seconds: f64,
    pub audio_track: i32,
}

impl Default for SilenceCutOptions {
    fn default() -> Self {
        Self {
            silence: true,
            black: false,
            threshold_db: -35.0,
            min_seconds: 0.5,
            padding_start_seconds: 0.1,
            padding_end_seconds: 0.1,
            audio_track: 0,
        }
    }
}

impl SilenceCutOptions {
    pub const MIN_THRESHOLD_DB: f64 = -90.0;
    pub const MAX_THRESHOLD_DB: f64 = -5.0;
    pub const MAX_SECONDS: f64 = 60.0;

    pub fn is_valid(&self) -> bool {
        (self.silence || self.black)
            && (Self::MIN_THRESHOLD_DB..=Self::MAX_THRESHOLD_DB).contains(&self.threshold_db)
            && self.min_seconds > 0.0
            && self.min_seconds <= Self::MAX_SECONDS
            && (0.0..=Self::MAX_SECONDS).contains(&self.padding_start_seconds)
            && (0.0..=Self::MAX_SECONDS).contains(&self.padding_end_seconds)
            && self.audio_track >= 0
    }

    pub fn same_scan(&self, other: &Self) -> bool {
        self.silence == other.silence
            && self.black == other.black
            && (self.threshold_db == other.threshold_db
                || self.threshold_db.is_nan() && other.threshold_db.is_nan())
            && self.audio_track == other.audio_track
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct SilenceScan {
    pub silence: Vec<IdleSpan>,
    pub black: Vec<IdleSpan>,
    pub options: SilenceCutOptions,
}

impl SilenceScan {
    pub fn all(&self) -> impl Iterator<Item = IdleSpan> + '_ {
        self.silence.iter().chain(&self.black).copied()
    }
}

pub fn arguments(source: &str, options: &SilenceCutOptions) -> Result<Vec<String>, EditError> {
    if source.is_empty() {
        return Err(EditError::Path);
    }
    if !options.is_valid() {
        return Err(EditError::SilenceOptions);
    }
    let shortest = bicim(SCAN_MIN_SECONDS, "0.###");
    let mut args = vec![
        "-hide_banner",
        "-nostdin",
        "-nostats",
        "-threads",
        "2",
        "-i",
        source,
    ];
    let track = format!("0:a:{}?", options.audio_track);
    let silence = format!(
        "silencedetect=noise={}dB:d={shortest}",
        bicim(options.threshold_db, "0.###")
    );
    let black = format!("blackdetect=d={shortest}:pic_th=0.98:pix_th=0.10");
    if options.silence {
        args.extend(["-map", &track, "-af", &silence]);
    } else {
        args.push("-an");
    }
    if options.black {
        args.extend(["-map", "0:v:0?", "-vf", &black]);
    } else {
        args.push("-vn");
    }
    args.extend([
        "-sn",
        "-dn",
        "-threads",
        "2",
        "-progress",
        "pipe:1",
        "-f",
        "null",
        "-",
    ]);
    Ok(args.into_iter().map(str::to_owned).collect())
}

fn digits(text: &str) -> usize {
    text.bytes().take_while(u8::is_ascii_digit).count()
}

fn unsigned(text: &str) -> Option<usize> {
    let whole = digits(text);
    if whole == 0 {
        return None;
    }
    let fraction = text[whole..].strip_prefix('.').map_or(0, digits);
    Some(if fraction > 0 {
        whole + 1 + fraction
    } else {
        whole
    })
}

fn signed(text: &str) -> Option<usize> {
    let sign = usize::from(text.starts_with('-'));
    let end = sign + unsigned(&text[sign..])?;
    let Some(rest) = text[end..].strip_prefix(['e', 'E']) else {
        return Some(end);
    };
    let sign = usize::from(rest.starts_with(['+', '-']));
    match digits(&rest[sign..]) {
        0 => Some(end),
        count => Some(end + 1 + sign + count),
    }
}

fn take(text: &str, length: fn(&str) -> Option<usize>) -> Option<(f64, &str)> {
    let text = text.trim_start();
    let (value, rest) = text.split_at(length(text)?);
    Some((value.parse().ok()?, rest))
}

pub fn parse_silence(standard_error: &str, duration_seconds: f64) -> Vec<IdleSpan> {
    let mut spans = Vec::new();
    let mut open = None;
    for (at, mark) in standard_error.match_indices("silence_") {
        let rest = &standard_error[at + mark.len()..];
        let (is_start, rest) = if let Some(rest) = rest.strip_prefix("start:") {
            (true, rest)
        } else if let Some(rest) = rest.strip_prefix("end:") {
            (false, rest)
        } else {
            continue;
        };
        let Some((value, _)) = take(rest, signed) else {
            continue;
        };
        if is_start {
            open = Some(value.max(0.0));
        } else if let Some(start) = open.take()
            && value > start
        {
            spans.push(IdleSpan { start, end: value });
        }
    }
    if let Some(start) = open
        && duration_seconds > start
    {
        spans.push(IdleSpan {
            start,
            end: duration_seconds,
        });
    }
    spans
}

pub fn parse_black(standard_error: &str) -> Vec<IdleSpan> {
    const START: &str = "black_start:";
    standard_error
        .match_indices(START)
        .filter_map(|(at, _)| {
            let (start, rest) = take(&standard_error[at + START.len()..], unsigned)?;
            let next = rest.trim_start();
            if next.len() == rest.len() {
                return None;
            }
            let (end, _) = take(next.strip_prefix("black_end:")?, unsigned)?;
            Some(IdleSpan { start, end })
        })
        .filter(|span| span.end > span.start)
        .collect()
}

pub fn parse_progress(text: &str) -> Option<f64> {
    text.split('\n').find_map(|line| {
        let value = line
            .strip_prefix("out_time_us=")
            .or_else(|| line.strip_prefix("out_time_ms="))?;
        let (value, rest) = value.split_at(digits(value));
        if !rest.trim().is_empty() {
            return None;
        }
        Some(value.parse::<i64>().ok()? as f64 / 1_000_000.0)
    })
}

pub fn plan(
    detected: impl IntoIterator<Item = IdleSpan>,
    duration_seconds: f64,
    options: &SilenceCutOptions,
) -> Vec<IdleSpan> {
    if duration_seconds.is_nan() || duration_seconds <= 0.0 {
        return Vec::new();
    }
    let mut spans: Vec<_> = detected
        .into_iter()
        .map(|s| IdleSpan {
            start: s.start.max(0.0),
            end: s.end.min(duration_seconds),
        })
        .filter(|s| s.end > s.start)
        .collect();
    spans.sort_by(|a, b| a.start.total_cmp(&b.start));
    let mut merged: Vec<IdleSpan> = Vec::new();
    for span in spans {
        match merged.last_mut() {
            Some(last) if span.start <= last.end => last.end = last.end.max(span.end),
            _ => merged.push(span),
        }
    }
    merged
        .into_iter()
        .filter(|span| span.length() >= options.min_seconds)
        .map(|span| IdleSpan {
            start: if span.start <= 0.0 {
                0.0
            } else {
                span.start + options.padding_start_seconds
            },
            end: if span.end >= duration_seconds {
                duration_seconds
            } else {
                span.end - options.padding_end_seconds
            },
        })
        .filter(|cut| cut.end > cut.start)
        .collect()
}

pub fn to_ticks(spans: &[IdleSpan]) -> Vec<Range> {
    spans
        .iter()
        .map(|s| (ticks(s.start), ticks(s.end)))
        .filter(|(start, end)| end > start)
        .collect()
}

pub fn total(spans: &[IdleSpan]) -> f64 {
    spans.iter().fold(0.0, |sum, span| sum + span.length())
}

pub fn split(spans: &[Range], actions: &[IdleAction]) -> (Vec<Range>, Vec<Range>) {
    let mut cut = Vec::new();
    let mut faster = Vec::new();
    for (i, span) in spans.iter().enumerate() {
        match actions.get(i).copied().unwrap_or_default() {
            IdleAction::Cut => cut.push(*span),
            IdleAction::Speed => faster.push(*span),
            IdleAction::Keep => {}
        }
    }
    (cut, faster)
}
