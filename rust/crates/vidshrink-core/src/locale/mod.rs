mod chars;
mod culture;
mod line;
mod title;
mod validation;
mod words;

use std::collections::HashMap;

pub use culture::{Culture, LocalTime, culture};
pub use line::{bind, bind_end, isolate};
pub use title::title;

pub const FALLBACK: &str = "en";
pub const APP_NAME: &str = "VidShrink Player";
const APP_TOKEN: &str = "{app}";
const RIGHT_TO_LEFT: &[&str] = &["ar", "fa", "he", "ur"];
const UNTRACKED: &[&str] = &["ar", "fa", "he", "ur", "hi", "bn"];
const REVIEWED: &[&str] = &["en", "tr"];

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Catalog(HashMap<String, String>);

impl Catalog {
    pub fn parse<'a>(files: impl IntoIterator<Item = &'a str>) -> Self {
        let mut all = HashMap::new();
        for file in files {
            let body = file.strip_prefix('\u{feff}').unwrap_or(file);
            let texts: HashMap<String, String> = serde_json::from_str(body).unwrap_or_default();
            all.extend(
                texts
                    .into_iter()
                    .map(|(key, text)| (key, text.replace(APP_TOKEN, APP_NAME))),
            );
        }
        Self(all)
    }

    pub fn get(&self, key: &str) -> Option<&str> {
        self.0.get(key).map(String::as_str)
    }

    pub fn keys(&self) -> impl Iterator<Item = &str> {
        self.0.keys().map(String::as_str)
    }
}

#[derive(Debug, Clone)]
pub struct Strings {
    language: String,
    texts: Catalog,
    fallback: Catalog,
    culture: &'static Culture,
}

impl Strings {
    pub fn new(language: &str, texts: Catalog, fallback: Catalog) -> Self {
        Self {
            language: language.to_owned(),
            texts,
            fallback,
            culture: culture(language),
        }
    }

    pub fn language(&self) -> &str {
        &self.language
    }

    pub fn culture(&self) -> &'static Culture {
        self.culture
    }

    pub fn get<'a>(&'a self, key: &'a str) -> &'a str {
        self.texts
            .get(key)
            .or_else(|| self.fallback.get(key))
            .unwrap_or(key)
    }

    pub fn format(&self, key: &str, args: &[&str]) -> String {
        format_text(self.get(key), args)
    }

    pub fn display(&self, key: &str) -> String {
        self.shown(self.get(key))
    }

    pub fn display_format(&self, key: &str, args: &[&str]) -> String {
        self.shown(&self.format(key, args))
    }

    pub fn validation(&self, english: &str) -> String {
        let text = match validation::key_of(english) {
            Some((key, first, second)) => self.format(key, &[first.trim(), second.trim()]),
            None => self.format("main.validation.untranslated-engine", &[english]),
        };
        title(&text, &self.language)
    }

    pub fn encode_marker(&self, pass: u32, pass_count: u32, attempt: u32) -> String {
        let args = [pass, pass_count, attempt].map(|n| n.to_string());
        let args = args.each_ref().map(String::as_str);
        title(
            &self.format("main.playback.encode-marker", &args),
            &self.language,
        )
    }

    fn shown(&self, text: &str) -> String {
        bind(&title(text, &self.language))
    }
}

pub fn format_text(text: &str, args: &[&str]) -> String {
    if args.is_empty() {
        return text.to_owned();
    }
    fill(text, args).unwrap_or_else(|| text.to_owned())
}

fn fill(text: &str, args: &[&str]) -> Option<String> {
    let mut out = String::with_capacity(text.len() + 16);
    let mut rest = text;
    while let Some(at) = rest.find(['{', '}']) {
        out.push_str(&rest[..at]);
        let brace = &rest[at..=at];
        rest = &rest[at + 1..];
        if let Some(after) = rest.strip_prefix(brace) {
            out.push_str(brace);
            rest = after;
            continue;
        }
        if brace == "}" {
            return None;
        }
        let (index, after) = rest.split_once('}')?;
        if index.is_empty() || !index.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        out.push_str(args.get(index.parse::<usize>().ok()?)?);
        rest = after;
    }
    out.push_str(rest);
    Some(out)
}

pub fn resolve<'a>(known: &[&'a str], saved: Option<&str>, system: Option<&str>) -> &'a str {
    let starts = |name: &str, code: &str| {
        name.get(..code.len())
            .is_some_and(|head| head.eq_ignore_ascii_case(code))
    };
    known
        .iter()
        .find(|code| saved.is_some_and(|s| s.eq_ignore_ascii_case(code)))
        .or_else(|| {
            known
                .iter()
                .find(|code| system.is_some_and(|s| starts(s, code)))
        })
        .copied()
        .unwrap_or(FALLBACK)
}

pub fn label(language: &str, name: &str, unreviewed: &str) -> String {
    if in_list(REVIEWED, language) {
        name.to_owned()
    } else {
        fill(unreviewed, &[name]).unwrap_or_else(|| name.to_owned())
    }
}

pub fn is_right_to_left(language: &str) -> bool {
    in_list(RIGHT_TO_LEFT, language)
}

pub fn is_untracked(language: &str) -> bool {
    in_list(UNTRACKED, language)
}

fn in_list(list: &[&str], language: &str) -> bool {
    let head = language.trim().split('-').next().unwrap_or_default();
    list.iter().any(|code| code.eq_ignore_ascii_case(head))
}
