use std::sync::OnceLock;

use serde::Deserialize;

use super::text::FALLBACK;

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Labels {
    pub language: String,
    pub open: String,
    pub shrink: String,
    pub enqueue: String,
    pub targets: Vec<String>,
}

pub fn all() -> &'static [Labels] {
    static ALL: OnceLock<Vec<Labels>> = OnceLock::new();
    ALL.get_or_init(|| {
        include_str!("labels.jsonl")
            .lines()
            .filter_map(|line| serde_json::from_str(line).ok())
            .collect()
    })
}

pub fn labels(language: &str) -> &'static Labels {
    let find = |name: &str| all().iter().find(|l| l.language == name);
    find(language)
        .or_else(|| find(FALLBACK))
        .unwrap_or(&all()[0])
}

pub fn resolve(choice: &str, system: &str) -> &'static str {
    let names: Vec<&'static str> = all().iter().map(|l| l.language.as_str()).collect();
    super::text::matching(choice, &names)
        .or_else(|| super::text::matching(system, &names))
        .unwrap_or(FALLBACK)
}
