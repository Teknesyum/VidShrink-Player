use std::collections::{BTreeMap, HashMap, HashSet};
use std::fmt::Write;

use crate::media_address::{is_address, unescape};
use crate::metin::upper;
use crate::sayi::yuvarla;
use crate::setup::lists::PLAYLIST;
use crate::subtitles::charset::SubtitleCharset;

pub const NAMED_FOLDER: &str = "oynatma-listeleri";
pub const NAMED_EXTENSION: &str = ".m3u8";
pub const MAX_NAME_LENGTH: usize = 100;
const FORBIDDEN: [char; 9] = ['<', '>', ':', '"', '/', '\\', '|', '?', '*'];

#[derive(Debug, Clone, Default, PartialEq)]
pub struct PlaylistEntry {
    pub path: String,
    pub seconds: Option<f64>,
    pub title: Option<String>,
}

impl PlaylistEntry {
    pub fn new(path: impl Into<String>) -> Self {
        Self {
            path: path.into(),
            ..Self::default()
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PathStyle {
    Windows,
    Unix,
}

impl PathStyle {
    pub const NATIVE: Self = if cfg!(windows) {
        Self::Windows
    } else {
        Self::Unix
    };

    fn separator(self) -> char {
        match self {
            Self::Windows => '\\',
            Self::Unix => '/',
        }
    }

    fn file_name(self, path: &str) -> &str {
        let cut = match self {
            Self::Windows => path.rfind(['/', '\\', ':']),
            Self::Unix => path.rfind('/'),
        };
        cut.map_or(path, |at| &path[at + 1..])
    }

    fn stem(self, path: &str) -> &str {
        let name = self.file_name(path);
        name.rfind('.').map_or(name, |at| &name[..at])
    }

    fn extension(self, path: &str) -> &str {
        let name = self.file_name(path);
        name.rfind('.').map_or("", |at| &name[at + 1..])
    }

    fn root(self, path: &str) -> usize {
        match self {
            Self::Unix => usize::from(path.starts_with('/')),
            Self::Windows => {
                let bytes = path.as_bytes();
                if let Some(share) = path.strip_prefix("\\\\") {
                    share
                        .match_indices('\\')
                        .nth(1)
                        .map_or(path.len(), |(at, _)| at + 3)
                } else if bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' {
                    2 + usize::from(bytes.get(2) == Some(&b'\\'))
                } else {
                    usize::from(path.starts_with('\\'))
                }
            }
        }
    }

    pub fn is_absolute(self, path: &str) -> bool {
        match self {
            Self::Unix => path.starts_with('/'),
            Self::Windows => {
                let path = path.replace('/', "\\");
                path.starts_with("\\\\") || self.root(&path) == 3
            }
        }
    }

    fn absolute(self, path: &str, folder: &str) -> Option<String> {
        if path.contains('\0') {
            return None;
        }
        let path = match self {
            Self::Windows => path.replace('/', "\\"),
            Self::Unix => path.to_owned(),
        };
        if self == Self::Windows && (path.starts_with("\\\\?\\") || path.starts_with("\\\\.\\")) {
            return Some(path);
        }
        let separator = self.separator();
        let joined = match self.root(&path) {
            0 => format!("{folder}{separator}{path}"),
            1 if self == Self::Windows => {
                format!("{}{path}", &folder[..self.root(folder)])
            }
            _ => path,
        };
        let root = self.root(&joined);
        let mut parts: Vec<&str> = Vec::new();
        for part in joined[root..].split(separator) {
            match part {
                "" | "." => {}
                ".." => {
                    parts.pop();
                }
                _ => parts.push(part),
            }
        }
        if self == Self::Windows
            && let Some(last) = parts.last_mut()
        {
            *last = last.trim_end_matches(['.', ' ']);
        }
        let mut full = joined[..root].to_owned();
        if !full.ends_with(separator) {
            full.push(separator);
        }
        full.push_str(&parts.join(separator.encode_utf8(&mut [0; 4])));
        if joined.ends_with(separator) && !full.ends_with(separator) {
            full.push(separator);
        }
        Some(full)
    }

    fn below<'p>(self, path: &'p str, folder: &str) -> Option<&'p str> {
        let folder = folder.trim_end_matches(self.separator());
        let mut cut = 0;
        let mut chars = path.char_indices();
        for wanted in folder.chars() {
            let (at, found) = chars.next()?;
            let same = match self {
                Self::Windows => {
                    let mut buffers = ([0; 4], [0; 4]);
                    found == wanted
                        || upper(found.encode_utf8(&mut buffers.0))
                            == upper(wanted.encode_utf8(&mut buffers.1))
                }
                Self::Unix => found == wanted,
            };
            if !same {
                return None;
            }
            cut = at + found.len_utf8();
        }
        path[cut..]
            .strip_prefix(self.separator())
            .filter(|rest| !rest.is_empty())
    }
}

pub fn is_playlist(path: &str) -> bool {
    let kind = PathStyle::NATIVE.extension(path);
    PLAYLIST.iter().any(|e| e.eq_ignore_ascii_case(kind))
}

pub fn decode(bytes: &[u8], ansi_code_page: i32) -> String {
    if let Some(rest) = bytes.strip_prefix(&[0xef, 0xbb, 0xbf]) {
        return String::from_utf8_lossy(rest).into_owned();
    }
    if let Ok(text) = std::str::from_utf8(bytes) {
        return text.to_owned();
    }
    match SubtitleCharset::read(bytes, ansi_code_page) {
        SubtitleCharset::Converted { text, .. } => text,
        _ => String::from_utf8_lossy(bytes).into_owned(),
    }
}

pub fn parse(text: &str, extension: &str, folder: &str, style: PathStyle) -> Vec<String> {
    let raw = match extension.to_ascii_lowercase().as_str() {
        "pls" => pls(text),
        "wpl" | "zpl" => attributes(text, "<media", "src"),
        "asx" | "wax" | "wvx" | "wmx" => attributes(text, "<ref", "href"),
        _ => lines(text)
            .filter(|line| !line.starts_with('#'))
            .map(str::to_owned)
            .collect(),
    };
    let mut seen = HashSet::new();
    raw.iter()
        .filter_map(|entry| resolve(entry, folder, style))
        .filter(|entry| is_remote(entry) || !is_playlist(entry))
        .filter(|entry| {
            seen.insert(match style {
                PathStyle::Windows => upper(entry),
                PathStyle::Unix => entry.clone(),
            })
        })
        .collect()
}

pub fn format(entries: &[PlaylistEntry], folder: &str, style: PathStyle) -> String {
    let mut text = String::from("#EXTM3U\n");
    for entry in entries {
        let remote = is_remote(&entry.path);
        let fallback = if remote { "" } else { style.stem(&entry.path) };
        let title = one_line(entry.title.as_deref().unwrap_or(fallback));
        let known = entry.seconds.filter(|s| *s > 0.0);
        if !title.is_empty() || known.is_some() {
            let seconds = known.map_or(-1, |s| yuvarla(s, 0) as i64);
            let _ = writeln!(text, "#EXTINF:{seconds},{title}");
        }
        if remote {
            text.push_str(&entry.path);
        } else {
            text.push_str(&local(&entry.path, folder, style));
        }
        text.push('\n');
    }
    text
}

fn local(path: &str, folder: &str, style: PathStyle) -> String {
    let relative = (!folder.is_empty() && style.is_absolute(path))
        .then(|| style.below(path, folder))
        .flatten();
    let Some(relative) = relative else {
        return path.to_owned();
    };
    let relative = relative.replace(style.separator(), "/");
    if relative.starts_with(|c: char| c == '#' || c.is_whitespace()) || has_scheme(&relative) {
        format!("./{relative}")
    } else {
        relative
    }
}

pub fn pls_title(text: &str) -> Option<String> {
    let mut first: Option<i32> = None;
    let mut titles = HashMap::new();
    for line in lines(text) {
        if let Some((index, value)) = numbered(line, "File")
            && !value.is_empty()
        {
            first = Some(first.map_or(index, |known| known.min(index)));
        }
        if let Some((index, value)) = numbered(line, "Title") {
            titles.insert(index, one_line(value));
        }
    }
    titles.remove(&first?).filter(|title| !title.is_empty())
}

pub fn clean_name(name: &str) -> Option<String> {
    let replaced: String = name
        .chars()
        .map(|c| {
            if c.is_control() || FORBIDDEN.contains(&c) {
                '_'
            } else {
                c
            }
        })
        .collect();
    let mut clean = replaced.trim().trim_end_matches(['.', ' ']).trim();
    let mut units = 0;
    if let Some((at, _)) = clean.char_indices().find(|(_, c)| {
        units += c.len_utf16();
        units > MAX_NAME_LENGTH
    }) {
        clean = clean[..at].trim_end_matches(['.', ' ']);
    }
    if clean.trim_matches(['_', '.']).is_empty() {
        return None;
    }
    let stem = clean.split('.').next().unwrap_or_default().trim();
    Some(if is_reserved(stem) {
        format!("_{clean}")
    } else {
        clean.to_owned()
    })
}

fn is_reserved(stem: &str) -> bool {
    let stem = stem.to_ascii_uppercase();
    matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || stem
            .strip_prefix("COM")
            .or_else(|| stem.strip_prefix("LPT"))
            .is_some_and(|n| matches!(n.as_bytes(), [b'1'..=b'9']))
}

fn one_line(text: &str) -> String {
    text.replace(['\r', '\n'], " ").trim().to_owned()
}

fn lines(text: &str) -> impl Iterator<Item = &str> {
    text.split('\n')
        .map(|line| line.trim().trim_start_matches('\u{feff}'))
        .filter(|line| !line.is_empty())
}

fn pls(text: &str) -> Vec<String> {
    let files: BTreeMap<i32, &str> = lines(text)
        .filter_map(|line| numbered(line, "File"))
        .collect();
    files.into_values().map(str::to_owned).collect()
}

fn numbered<'a>(line: &'a str, key: &str) -> Option<(i32, &'a str)> {
    let head = line.get(..key.len())?;
    let (number, value) = line[key.len()..].split_once('=')?;
    let number = number.trim_end();
    let valid = head.eq_ignore_ascii_case(key)
        && !number.is_empty()
        && number.bytes().all(|b| b.is_ascii_digit());
    valid
        .then(|| Some((number.parse().ok()?, value.trim())))
        .flatten()
}

fn attributes(text: &str, tag: &str, name: &str) -> Vec<String> {
    let lower = text.to_ascii_lowercase();
    let mut found = Vec::new();
    let mut at = 0;
    while let Some(start) = lower[at..].find(tag).map(|i| at + i + tag.len()) {
        at = start;
        if lower[start..].starts_with(is_word) {
            continue;
        }
        let end = lower[start..].find('>').map_or(lower.len(), |i| start + i);
        let value = lower[start..end].match_indices(name).find_map(|(i, _)| {
            let key = start + i;
            if lower[..key].ends_with(is_word) {
                return None;
            }
            let rest = text[key + name.len()..].trim_start().strip_prefix('=')?;
            let rest = rest.trim_start();
            let quote = rest.chars().next().filter(|c| matches!(c, '"' | '\''))?;
            let (value, after) = rest[1..].split_once(quote)?;
            Some((value, text.len() - after.len()))
        });
        if let Some((value, next)) = value {
            found.push(html_decode(value).trim().to_owned());
            at = next;
        }
    }
    found
}

fn is_word(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

fn html_decode(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find('&') {
        out.push_str(&rest[..at]);
        let tail = &rest[at + 1..];
        let entity = tail
            .find([';', '&'])
            .filter(|end| tail.as_bytes()[*end] == b';')
            .and_then(|end| Some((entity(&tail[..end])?, end)));
        match entity {
            Some((c, end)) => {
                out.push(c);
                rest = &tail[end + 1..];
            }
            None => {
                out.push('&');
                rest = tail;
            }
        }
    }
    out.push_str(rest);
    out
}

fn entity(name: &str) -> Option<char> {
    let Some(number) = name.strip_prefix('#') else {
        return match name {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            "nbsp" => Some('\u{a0}'),
            _ => None,
        };
    };
    let code = match number.strip_prefix(['x', 'X']) {
        Some(hex) => u32::from_str_radix(hex, 16),
        None => number.parse(),
    };
    code.ok().filter(|c| *c != 0).and_then(char::from_u32)
}

fn scheme(entry: &str) -> Option<&str> {
    let (scheme, _) = entry.split_once(':')?;
    let valid = scheme.len() > 1
        && scheme.starts_with(|c: char| c.is_ascii_alphabetic())
        && scheme
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"+-.".contains(&b));
    valid.then_some(scheme)
}

fn has_scheme(entry: &str) -> bool {
    scheme(entry).is_some_and(|scheme| {
        let web = ["http", "https"]
            .iter()
            .any(|s| s.eq_ignore_ascii_case(scheme));
        !web || is_address(entry)
    })
}

pub fn is_remote(entry: &str) -> bool {
    has_scheme(entry) && !scheme(entry).is_some_and(|s| s.eq_ignore_ascii_case("file"))
}

fn resolve(entry: &str, folder: &str, style: PathStyle) -> Option<String> {
    if entry.is_empty() {
        return None;
    }
    if is_remote(entry) {
        return Some(entry.to_owned());
    }
    let entry = if has_scheme(entry) {
        file_path(entry, style)
    } else {
        entry.to_owned()
    };
    let entry = match style {
        PathStyle::Windows => entry,
        PathStyle::Unix => entry.replace('\\', "/"),
    };
    style.absolute(&entry, folder)
}

fn file_path(entry: &str, style: PathStyle) -> String {
    let path = &entry["file:".len()..];
    let path = unescape(path.split(['?', '#']).next().unwrap_or_default());
    let path = path.replace('\\', "/");
    let Some(rest) = path.strip_prefix("//") else {
        return path;
    };
    let (host, tail) = rest.split_at(rest.find('/').unwrap_or(rest.len()));
    let own = host.is_empty() || host.eq_ignore_ascii_case("localhost");
    match style {
        PathStyle::Windows if !own => path,
        PathStyle::Windows if tail.as_bytes().get(2) == Some(&b':') => tail[1..].to_owned(),
        _ => tail.to_owned(),
    }
}
