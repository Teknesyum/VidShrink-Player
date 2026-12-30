use std::borrow::Cow;

use super::code_pages;

const UTF8_CODE_PAGE: i32 = 65001;
const SNIFF_BYTES: usize = 4096;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SubtitleCharset {
    Utf8,
    Converted {
        name: Cow<'static, str>,
        text: String,
    },
    Unknown,
}

impl SubtitleCharset {
    pub fn name(&self) -> Option<&str> {
        match self {
            Self::Utf8 => Some("UTF-8"),
            Self::Converted { name, .. } => Some(name),
            Self::Unknown => None,
        }
    }

    pub fn read(bytes: &[u8], ansi_code_page: i32) -> Self {
        if bytes.starts_with(&[0xef, 0xbb, 0xbf]) {
            return Self::Utf8;
        }
        if let Some(rest) = bytes.strip_prefix(&[0xff, 0xfe, 0, 0]) {
            return converted("UTF-32LE", utf32(rest, u32::from_le_bytes));
        }
        if let Some(rest) = bytes.strip_prefix(&[0, 0, 0xfe, 0xff]) {
            return converted("UTF-32BE", utf32(rest, u32::from_be_bytes));
        }
        if let Some(rest) = bytes.strip_prefix(&[0xff, 0xfe]) {
            return little(rest);
        }
        if let Some(rest) = bytes.strip_prefix(&[0xfe, 0xff]) {
            return big(rest);
        }
        if bytes.contains(&0) {
            return match unmarked_utf16(bytes) {
                Some(true) => little(bytes),
                Some(false) => big(bytes),
                None => Self::Unknown,
            };
        }
        if std::str::from_utf8(bytes).is_ok() {
            return Self::Utf8;
        }
        match code_pages::page(ansi_code_page) {
            Some(page) => Self::Converted {
                name: format!("Windows-{ansi_code_page}").into(),
                text: bytes
                    .iter()
                    .map(|&b| match b {
                        0..0x80 => b as char,
                        _ => char::from_u32(page[usize::from(b) - 0x80].into())
                            .unwrap_or(char::REPLACEMENT_CHARACTER),
                    })
                    .collect(),
            },
            None => Self::Unknown,
        }
    }
}

pub fn ansi_code_page(language: &str) -> i32 {
    let primary = language.split(['-', '_', '.']).next().unwrap_or_default();
    match primary.to_ascii_lowercase().as_str() {
        "" | "c" | "posix" => UTF8_CODE_PAGE,
        "th" => 874,
        "ja" => 932,
        "zh" => 936,
        "ko" => 949,
        "cs" | "hr" | "hu" | "pl" | "ro" | "sk" | "sl" | "sr" => 1250,
        "bg" | "ru" | "uk" => 1251,
        "el" => 1253,
        "tr" => 1254,
        "he" => 1255,
        "ar" | "fa" | "ur" => 1256,
        "et" | "lt" | "lv" => 1257,
        "vi" => 1258,
        "bn" | "hi" | "ta" => 0,
        _ => 1252,
    }
}

fn converted(name: &'static str, text: String) -> SubtitleCharset {
    SubtitleCharset::Converted {
        name: name.into(),
        text,
    }
}

fn little(bytes: &[u8]) -> SubtitleCharset {
    converted("UTF-16LE", utf16(bytes, u16::from_le_bytes))
}

fn big(bytes: &[u8]) -> SubtitleCharset {
    converted("UTF-16BE", utf16(bytes, u16::from_be_bytes))
}

fn utf16(bytes: &[u8], unit: fn([u8; 2]) -> u16) -> String {
    let (pairs, rest) = bytes.as_chunks::<2>();
    let units: Vec<u16> = pairs.iter().map(|pair| unit(*pair)).collect();
    let mut text = String::from_utf16_lossy(&units);
    if !rest.is_empty() {
        text.push(char::REPLACEMENT_CHARACTER);
    }
    text
}

fn utf32(bytes: &[u8], unit: fn([u8; 4]) -> u32) -> String {
    let (words, rest) = bytes.as_chunks::<4>();
    let mut text: String = words
        .iter()
        .map(|word| char::from_u32(unit(*word)).unwrap_or(char::REPLACEMENT_CHARACTER))
        .collect();
    if !rest.is_empty() {
        text.push(char::REPLACEMENT_CHARACTER);
    }
    text
}

fn unmarked_utf16(bytes: &[u8]) -> Option<bool> {
    let (pairs, _) = bytes[..bytes.len().min(SNIFF_BYTES)].as_chunks::<2>();
    let even = pairs.iter().filter(|pair| pair[0] == 0).count();
    let odd = pairs.iter().filter(|pair| pair[1] == 0).count();
    if odd * 4 >= pairs.len() && even * 10 <= odd {
        return Some(true);
    }
    (even * 4 >= pairs.len() && odd * 10 <= even).then_some(false)
}
