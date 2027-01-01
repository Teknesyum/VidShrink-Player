use std::sync::atomic::{AtomicBool, Ordering};

use vidshrink_core::sayi::bicim;

static ENGLISH: AtomicBool = AtomicBool::new(false);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Language {
    Turkish,
    English,
}

impl Language {
    pub fn parse(text: &str) -> Option<Self> {
        let text = text.trim();
        let code = text.split(['-', '_']).next().unwrap_or_default();
        match code.to_ascii_lowercase().as_str() {
            "tr" => Some(Self::Turkish),
            "en" => Some(Self::English),
            _ => None,
        }
    }

    pub fn for_system(locale: Option<&str>) -> Self {
        match locale.and_then(Self::parse) {
            Some(Self::Turkish) => Self::Turkish,
            _ => Self::English,
        }
    }
}

pub fn number(value: f64, pattern: &str) -> String {
    let text = bicim(value, pattern);
    if is_english() {
        text
    } else {
        text.replace('.', ",")
    }
}

pub fn choose(language: Language) {
    ENGLISH.store(language == Language::English, Ordering::Relaxed);
}

pub fn is_english() -> bool {
    ENGLISH.load(Ordering::Relaxed)
}

pub fn pick<'a>(turkish: &'a str, english: &'a str) -> &'a str {
    if is_english() { english } else { turkish }
}

#[macro_export]
macro_rules! say {
    ($turkish:literal, $english:literal $($rest:tt)*) => {
        if $crate::text::is_english() {
            format!($english $($rest)*)
        } else {
            format!($turkish $($rest)*)
        }
    };
}

#[derive(Debug, PartialEq, Eq)]
pub struct Selection {
    pub rest: Vec<String>,
    pub language: Option<Language>,
    pub invalid: Option<String>,
}

pub fn split_language(args: &[String]) -> Selection {
    let flag = |text: &str| matches!(text, "--dil" | "--lang");
    let mut selection = Selection {
        rest: Vec::with_capacity(args.len()),
        language: None,
        invalid: None,
    };
    let mut args = args.iter();
    while let Some(arg) = args.next() {
        let value = if flag(arg) {
            args.next().map(String::as_str)
        } else if let Some((name, value)) = arg.split_once('=')
            && flag(name)
        {
            Some(value)
        } else {
            selection.rest.push(arg.clone());
            continue;
        };
        match value.and_then(Language::parse) {
            Some(language) => selection.language = Some(language),
            None => {
                selection
                    .invalid
                    .get_or_insert_with(|| value.unwrap_or(arg).to_owned());
            }
        }
    }
    selection
}
