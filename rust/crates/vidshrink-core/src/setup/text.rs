use std::collections::HashMap;
use std::sync::OnceLock;

use serde::Deserialize;

pub const FALLBACK: &str = "en";
const LANGUAGES: &[&str] = &["tr", "en"];

#[derive(Deserialize)]
struct Row {
    key: String,
    tr: String,
    en: String,
}

fn table() -> &'static HashMap<String, Row> {
    static TABLE: OnceLock<HashMap<String, Row>> = OnceLock::new();
    TABLE.get_or_init(|| {
        include_str!("texts.jsonl")
            .lines()
            .filter_map(|line| serde_json::from_str::<Row>(line).ok())
            .map(|row| (row.key.clone(), row))
            .collect()
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Texts {
    turkish: bool,
}

impl Texts {
    pub fn new(language: &str) -> Self {
        Self {
            turkish: language.eq_ignore_ascii_case("tr"),
        }
    }

    pub fn resolve(choice: &str, system: &str) -> Self {
        Self::new(
            matching(choice, LANGUAGES)
                .or_else(|| matching(system, LANGUAGES))
                .unwrap_or(FALLBACK),
        )
    }

    pub fn language(self) -> &'static str {
        if self.turkish { "tr" } else { FALLBACK }
    }

    pub fn get(self, key: &str) -> String {
        table().get(key).map_or_else(
            || key.to_owned(),
            |row| {
                if self.turkish {
                    row.tr.clone()
                } else {
                    row.en.clone()
                }
            },
        )
    }

    pub fn with(self, key: &str, values: &[&dyn std::fmt::Display]) -> String {
        let template = self.get(key);
        let mut out = String::with_capacity(template.len() + 32);
        let mut rest = template.as_str();
        while let Some(start) = rest.find('{') {
            out.push_str(&rest[..start]);
            let tail = &rest[start + 1..];
            let slot = tail
                .find('}')
                .and_then(|end| Some((end, tail[..end].parse::<usize>().ok()?)))
                .and_then(|(end, index)| Some((end, values.get(index)?)));
            match slot {
                Some((end, value)) => {
                    out.push_str(&value.to_string());
                    rest = &tail[end + 1..];
                }
                None => {
                    out.push('{');
                    rest = tail;
                }
            }
        }
        out.push_str(rest);
        out
    }
}

pub fn keys() -> impl Iterator<Item = &'static str> {
    table().keys().map(String::as_str)
}

pub(super) fn matching(tag: &str, available: &[&'static str]) -> Option<&'static str> {
    let parts: Vec<&str> = tag.trim().split('-').filter(|p| !p.is_empty()).collect();
    (1..=parts.len()).rev().find_map(|length| {
        let candidate = parts[..length].join("-");
        available
            .iter()
            .copied()
            .find(|name| name.eq_ignore_ascii_case(&candidate))
    })
}
