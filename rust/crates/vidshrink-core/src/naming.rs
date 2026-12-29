use std::collections::HashMap;

use crate::edit::TICKS_PER_SECOND;
use crate::edit::export::paths::{extension, file_name};
use crate::sayi::{bicim, yuvarla};

pub const WINDOW_LIMIT: usize = 60;
pub const EDITED_SUFFIX: &str = "-duzenlenmis";
pub const EDITED_FALLBACK_EXTENSION: &str = ".mkv";
const EDITED_EXTENSIONS: [&str; 4] = [".mp4", ".m4v", ".mov", ".mkv"];
const COUNTER_LIMIT: i32 = 9999;
const FORBIDDEN: [char; 9] = ['/', '\\', ':', '*', '?', '"', '<', '>', '|'];
const SEPARATORS: [char; 4] = ['_', '-', '.', ' '];

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum PatternError {
    #[error("the name pattern is empty")]
    Empty,
    #[error("the name pattern has a character file names cannot carry")]
    BadChar,
    #[error("the name pattern has an unknown or broken placeholder")]
    BadPlaceholder,
}

impl PatternError {
    pub fn locale_key(self) -> &'static str {
        match self {
            Self::Empty => "settings-tab.output-name.empty",
            Self::BadChar => "settings-tab.output-name.bad-char",
            Self::BadPlaceholder => "settings-tab.output-name.bad-placeholder",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NameDate {
    pub year: i32,
    pub month: u8,
    pub day: u8,
    pub hour: u8,
    pub minute: u8,
    pub second: u8,
}

impl Default for NameDate {
    fn default() -> Self {
        Self {
            year: 1,
            month: 1,
            day: 1,
            hour: 0,
            minute: 0,
            second: 0,
        }
    }
}

impl NameDate {
    fn day(self) -> String {
        format!("{:04}-{:02}-{:02}", self.year, self.month, self.day)
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct NameInfo<'a> {
    pub stem: &'a str,
    pub target_mb: Option<f64>,
    pub crf: Option<f64>,
    pub video_bitrate_k: Option<i32>,
    pub height: Option<i32>,
    pub codec: Option<&'a str>,
    pub date: NameDate,
    pub fps: Option<f64>,
    pub source_folder: Option<&'a str>,
    pub counter: Option<i32>,
    pub part: Option<&'a str>,
    pub label: Option<&'a str>,
    pub time: Option<&'a str>,
    pub window: Option<&'a str>,
}

impl NameInfo<'_> {
    fn value(&self, placeholder: &str) -> String {
        let positive = |n: Option<i32>, unit: &str| {
            n.filter(|n| *n > 0)
                .map_or_else(String::new, |n| format!("{n}{unit}"))
        };
        let decimal =
            |v: f64, digits: u32, form: &str| bicim(yuvarla(v, digits), form).replace('.', "_");
        match placeholder {
            "ad" => self.stem.to_owned(),
            "hedef" => self
                .target_mb
                .filter(|mb| *mb > 0.0)
                .map_or_else(String::new, |mb| decimal(mb, 2, "0.##") + "mb"),
            "kalite" => self.crf.map_or_else(
                || positive(self.video_bitrate_k, "k"),
                |crf| format!("crf{}", decimal(crf, 1, "0.#")),
            ),
            "cozunurluk" => positive(self.height, "p"),
            "kodek" => short_codec(self.codec.unwrap_or_default()),
            "tarih" => self.date.day(),
            "saat" => format!("{:02}-{:02}", self.date.hour, self.date.minute),
            "bithizi" => positive(self.video_bitrate_k, "kbps"),
            "karehizi" => self
                .fps
                .filter(|fps| *fps > 0.0)
                .map_or_else(String::new, |fps| decimal(fps, 2, "0.##") + "fps"),
            "klasor" => clean(self.source_folder),
            "sayac" => self
                .counter
                .filter(|n| *n > 0)
                .map_or_else(String::new, |n| format!("{n:03}")),
            "damga" => format!(
                "{}_{:02}-{:02}-{:02}",
                self.date.day(),
                self.date.hour,
                self.date.minute,
                self.date.second
            ),
            "pencere" => clean(self.window),
            "parca" => self.part.unwrap_or_default().to_owned(),
            "etiket" => clean(self.label),
            "zaman" => self.time.unwrap_or_default().to_owned(),
            _ => String::new(),
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub struct NamePattern {
    pub default: &'static str,
    pub placeholders: &'static [&'static str],
}

pub const SHRINK: NamePattern = NamePattern {
    default: "{ad}_shrunk",
    placeholders: &[
        "ad",
        "hedef",
        "kalite",
        "cozunurluk",
        "kodek",
        "tarih",
        "saat",
        "bithizi",
        "karehizi",
        "klasor",
        "sayac",
    ],
};

pub const PART: NamePattern = NamePattern {
    default: "{ad}-{parca}-{etiket}",
    placeholders: &["ad", "parca", "etiket", "zaman", "tarih"],
};

pub const RECORDING: NamePattern = NamePattern {
    default: "kayit_{damga}",
    placeholders: &["damga", "tarih", "saat", "pencere", "sayac"],
};

impl NamePattern {
    fn sample(&self) -> NameInfo<'static> {
        let sample = NameInfo {
            stem: "x",
            ..NameInfo::default()
        };
        if *self == PART {
            NameInfo {
                part: Some("01"),
                label: Some("x"),
                time: Some("00h00m00s"),
                ..sample
            }
        } else if *self == RECORDING {
            NameInfo {
                window: Some("x"),
                counter: Some(1),
                ..sample
            }
        } else {
            sample
        }
    }

    pub fn check(&self, pattern: &str) -> Result<(), PatternError> {
        if pattern.trim().is_empty() {
            return Err(PatternError::Empty);
        }
        if pattern.contains(forbidden) {
            return Err(PatternError::BadChar);
        }
        let mut rest = pattern;
        while let Some(at) = rest.find(['{', '}']) {
            let name = rest[at..]
                .strip_prefix('{')
                .and_then(|tail| tail.split_once('}'))
                .filter(|(name, _)| self.placeholders.contains(name));
            rest = name.ok_or(PatternError::BadPlaceholder)?.1;
        }
        if fill(pattern, &self.sample()).is_empty() {
            return Err(PatternError::Empty);
        }
        Ok(())
    }

    fn usable<'p>(&self, pattern: &'p str) -> &'p str {
        match self.check(pattern) {
            Ok(()) => pattern,
            Err(_) => self.default,
        }
    }

    pub fn apply(&self, pattern: &str, info: &NameInfo) -> String {
        fill(self.usable(pattern), info)
    }
}

fn forbidden(c: char) -> bool {
    c < ' ' || FORBIDDEN.contains(&c)
}

fn fill(pattern: &str, info: &NameInfo) -> String {
    let mut text = String::new();
    let mut rest = pattern;
    while let Some((plain, tail)) = rest.split_once('{') {
        let (name, after) = tail.split_once('}').unwrap_or((tail, ""));
        text.push_str(plain);
        text.push_str(&info.value(name));
        rest = after;
    }
    text.push_str(rest);
    tidy(&text)
}

fn tidy(text: &str) -> String {
    let mut result = String::with_capacity(text.len());
    for c in text.chars() {
        let repeated = result.is_empty() || result.ends_with(c);
        if !(SEPARATORS.contains(&c) && repeated) {
            result.push(c);
        }
    }
    result.trim_end_matches(SEPARATORS).to_owned()
}

fn clean(text: Option<&str>) -> String {
    let text = text.unwrap_or_default().trim();
    text.chars().filter(|c| !forbidden(*c)).collect()
}

fn short_codec(encoder: &str) -> String {
    let name = encoder.to_lowercase();
    let has = |parts: &[&str]| parts.iter().any(|p| name.contains(p));
    let short = if name.trim().is_empty() {
        ""
    } else if has(&["av1"]) {
        "av1"
    } else if has(&["265", "hevc"]) {
        "hevc"
    } else if has(&["264", "avc"]) {
        "h264"
    } else if has(&["vp9"]) {
        "vp9"
    } else {
        &name
    };
    short.to_owned()
}

fn window_title(window: Option<&str>) -> String {
    let title = clean(window);
    let mut units = 0;
    let cut = title.char_indices().find(|(_, c)| {
        units += c.len_utf16();
        units > WINDOW_LIMIT
    });
    match cut {
        Some((at, _)) => title[..at].trim_end().to_owned(),
        None => title,
    }
}

pub fn recording(
    pattern: &str,
    extension: &str,
    date: NameDate,
    window: Option<&str>,
    exists: impl Fn(&str) -> bool,
) -> String {
    let window = window_title(window);
    let named = |pattern: &str, counter: i32| {
        let info = NameInfo {
            stem: "kayit",
            date,
            window: Some(&window),
            counter: Some(counter),
            ..NameInfo::default()
        };
        fill(pattern, &info)
    };
    let mut used = RECORDING.usable(pattern);
    if named(used, 1).is_empty() {
        used = RECORDING.default;
    }
    if used.contains("{sayac}") {
        let free = (1..=COUNTER_LIMIT)
            .map(|n| named(used, n) + extension)
            .find(|name| !exists(name));
        if let Some(name) = free {
            return name;
        }
    }
    let root = named(used, COUNTER_LIMIT + 1);
    let mut name = format!("{root}{extension}");
    let mut index = 2;
    while exists(&name) {
        name = format!("{root}_{index}{extension}");
        index += 1;
    }
    name
}

fn split(path: &str) -> (&str, &str, &str) {
    let name = file_name(path);
    let stem = &name[..name.rfind('.').unwrap_or(name.len())];
    (&path[..path.len() - name.len()], stem, extension(path))
}

pub fn edited_extension(source: &str) -> &str {
    let ext = extension(source);
    if EDITED_EXTENSIONS.contains(&ext.to_lowercase().as_str()) {
        ext
    } else {
        EDITED_FALLBACK_EXTENSION
    }
}

pub fn edited(source: &str, exists: impl Fn(&str) -> bool) -> String {
    let (folder, stem, _) = split(source);
    let ext = edited_extension(source);
    let mut path = format!("{folder}{stem}{EDITED_SUFFIX}{ext}");
    let mut n = 2;
    while exists(&path) {
        path = format!("{folder}{stem}{EDITED_SUFFIX}-{n}{ext}");
        n += 1;
    }
    path
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SegmentName {
    pub label: Option<String>,
    pub start: i64,
}

fn free_set(names: impl Fn(&str) -> Vec<String>, exists: impl Fn(&str) -> bool) -> Vec<String> {
    let mut paths = names("");
    let mut n = 2;
    while paths.iter().any(|p| exists(p)) {
        paths = names(&format!("-{n}"));
        n += 1;
    }
    paths
}

pub fn numbered_segments(output: &str, count: usize, exists: impl Fn(&str) -> bool) -> Vec<String> {
    let (folder, stem, ext) = split(output);
    let width = part_width(count);
    let names = |suffix: &str| {
        (1..=count)
            .map(|n| format!("{folder}{stem}{suffix}-{n:0width$}{ext}"))
            .collect()
    };
    free_set(names, exists)
}

fn part_width(count: usize) -> usize {
    count.to_string().len().max(2)
}

pub fn segments(
    output: &str,
    parts: &[SegmentName],
    pattern: &str,
    date: NameDate,
    exists: impl Fn(&str) -> bool,
) -> Vec<String> {
    let used = PART.usable(pattern);
    if used == PART.default && parts.iter().all(|p| p.label.is_none()) {
        return numbered_segments(output, parts.len(), exists);
    }
    let (folder, stem, ext) = split(output);
    let width = part_width(parts.len());
    let carries_stem = used.contains("{ad}");
    let names = |suffix: &str| {
        let (root, tail) = if carries_stem {
            (format!("{stem}{suffix}"), "")
        } else {
            (stem.to_owned(), suffix)
        };
        let bare: Vec<String> = parts
            .iter()
            .enumerate()
            .map(|(i, part)| {
                let info = NameInfo {
                    stem: &root,
                    part: Some(&format!("{:0width$}", i + 1)),
                    label: part.label.as_deref(),
                    time: Some(&stamp(part.start)),
                    date,
                    ..NameInfo::default()
                };
                let name = fill(used, &info);
                let name = if name.is_empty() { &root } else { &name };
                format!("{name}{tail}")
            })
            .collect();
        let mut seen: HashMap<String, usize> = HashMap::new();
        for name in &bare {
            *seen.entry(name.to_lowercase()).or_default() += 1;
        }
        bare.iter()
            .enumerate()
            .map(|(i, name)| {
                if seen[&name.to_lowercase()] > 1 {
                    format!("{folder}{name}-{:0width$}{ext}", i + 1)
                } else {
                    format!("{folder}{name}{ext}")
                }
            })
            .collect()
    };
    free_set(names, exists)
}

pub fn stamp(ticks: i64) -> String {
    let seconds = ticks.max(0) / TICKS_PER_SECOND;
    format!(
        "{:02}h{:02}m{:02}s",
        seconds / 3600,
        seconds / 60 % 60,
        seconds % 60
    )
}
