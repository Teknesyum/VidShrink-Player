use vidshrink_core::locale::{Catalog, FALLBACK, Strings, label, resolve};

struct Source {
    code: &'static str,
    name: &'static str,
    unreviewed: &'static str,
    files: &'static [&'static str],
}

include!(concat!(env!("OUT_DIR"), "/languages.rs"));

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Language {
    pub code: &'static str,
    pub label: String,
}

pub fn languages() -> Vec<Language> {
    LANGUAGES
        .iter()
        .map(|l| Language {
            code: l.code,
            label: label(l.code, l.name, l.unreviewed),
        })
        .collect()
}

pub fn choose(saved: Option<&str>, system: Option<&str>) -> &'static str {
    let known: Vec<&'static str> = LANGUAGES.iter().map(|l| l.code).collect();
    resolve(&known, saved, system)
}

pub fn load(language: &str) -> Strings {
    let code = choose(Some(language), None);
    let texts = if code == FALLBACK {
        Catalog::default()
    } else {
        catalog(code)
    };
    Strings::new(code, texts, catalog(FALLBACK))
}

fn catalog(code: &str) -> Catalog {
    let source = LANGUAGES.iter().find(|l| l.code == code);
    Catalog::parse(source.into_iter().flat_map(|l| l.files.iter().copied()))
}
