use std::collections::{HashMap, HashSet};
use std::sync::LazyLock;

use super::chars::{is_digit, is_letter, is_letter_or_digit, is_lower, is_upper};
use super::words::{FUNCTION_WORDS, NAMES, SMALL_WORDS, VERBATIM};
use crate::metin::upper;

const BRAND: &str = "hqdn3d";
const CLAUSE_WORDS: usize = 3;
const UNIT_LENGTH: usize = 3;

static UPPER_FUNCTION_WORDS: LazyLock<HashSet<String>> =
    LazyLock::new(|| upper_set(FUNCTION_WORDS));
static UPPER_VERBATIM: LazyLock<HashSet<String>> = LazyLock::new(|| upper_set(VERBATIM));
static UPPER_NAMES: LazyLock<HashMap<String, &str>> = LazyLock::new(|| {
    NAMES
        .iter()
        .map(|(key, name)| (upper(key), *name))
        .collect()
});

fn upper_set(words: &[&str]) -> HashSet<String> {
    words.iter().map(|word| upper(word)).collect()
}

pub fn title(text: &str, language: &str) -> String {
    if upper(text) == upper(BRAND) {
        return BRAND.to_owned();
    }
    let turkish = language.split('-').next() == Some("tr");
    if reads_as_prose(text) {
        return sentence(text, turkish);
    }
    let small = small_words(language);
    let mut previous = None;
    each_word(text, |word, line_start| {
        let unit = previous.is_some_and(|p| is_unit_after_number(word, p));
        previous = Some(word);
        let shown = if unit || is_bracketed_unit(word) {
            word.to_owned()
        } else {
            capitalise(word, turkish, small, line_start)
        };
        (shown, true)
    })
}

fn sentence(text: &str, turkish: bool) -> String {
    each_word(text, |word, line_start| {
        let shown = if line_start {
            capitalise(word, turkish, &[], true)
        } else {
            known_spelling(word).unwrap_or_else(|| word.to_owned())
        };
        (shown, word.chars().any(is_letter_or_digit))
    })
}

fn each_word<'a>(text: &'a str, mut show: impl FnMut(&'a str, bool) -> (String, bool)) -> String {
    let mut out = String::with_capacity(text.len());
    let mut line_start = true;
    let mut rest = text;
    while let Some(c) = rest.chars().next() {
        if c.is_whitespace() {
            line_start |= c == '\n';
            out.push(c);
            rest = &rest[c.len_utf8()..];
            continue;
        }
        let (word, after) = rest.split_at(rest.find(char::is_whitespace).unwrap_or(rest.len()));
        let (shown, begun) = show(word, line_start);
        out.push_str(&shown);
        line_start &= !begun;
        rest = after;
    }
    out
}

fn small_words(language: &str) -> &'static [&'static str] {
    let bare = language.split('-').next().unwrap_or_default();
    SMALL_WORDS
        .iter()
        .find(|(code, _)| *code == bare)
        .map_or(&[], |(_, words)| words)
}

fn reads_as_prose(text: &str) -> bool {
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if matches!(c, '.' | ';' | '!' | '?') && chars.peek().is_none_or(|n| n.is_whitespace()) {
            return true;
        }
    }
    let clause = text.split_once(": ").is_some_and(|(_, after)| {
        let words = after.split_whitespace();
        words.filter(|w| w.chars().any(is_letter)).count() >= CLAUSE_WORDS
    });
    clause
        || text.split_whitespace().any(|token| {
            UPPER_FUNCTION_WORDS.contains(&upper(token.trim_matches(|c| !is_letter(c))))
        })
}

fn is_unit_after_number(word: &str, previous: &str) -> bool {
    let number = previous.starts_with(is_digit)
        && previous
            .chars()
            .all(|c| is_digit(c) || matches!(c, '.' | ','));
    (number || is_placeholder(previous))
        && word.chars().count() <= UNIT_LENGTH
        && word.chars().all(|c| is_letter(c) && !is_upper(c))
}

fn is_bracketed_unit(word: &str) -> bool {
    word.trim_end_matches([':', ',', '.', ';'])
        .strip_prefix('(')
        .and_then(|w| w.strip_suffix(')'))
        .is_some_and(|unit| {
            (1..=UNIT_LENGTH).contains(&unit.chars().count()) && unit.chars().all(is_lower)
        })
}

fn is_placeholder(word: &str) -> bool {
    word.strip_prefix('{')
        .and_then(|w| w.strip_suffix('}'))
        .is_some_and(|index| !index.is_empty() && index.chars().all(is_digit))
}

fn name_start(word: &str) -> Option<usize> {
    let (at, first) = word.char_indices().find(|(_, c)| is_letter_or_digit(*c))?;
    is_letter(first).then_some(at)
}

fn known_spelling(word: &str) -> Option<String> {
    let (lead, body) = word.split_at(name_start(word)?);
    let head = |keep: fn(char) -> bool| &body[..body.find(|c| !keep(c)).unwrap_or(body.len())];
    let bare = head(is_letter);
    let token = head(is_letter_or_digit);
    let identifier = head(|c| is_letter_or_digit(c) || c == '_');
    if [identifier, token, bare]
        .iter()
        .any(|part| UPPER_VERBATIM.contains(&upper(part)))
    {
        return Some(word.to_owned());
    }
    [token, bare].iter().find_map(|part| {
        let name = UPPER_NAMES.get(&upper(part))?;
        Some(format!("{lead}{name}{}", &body[part.len()..]))
    })
}

fn capitalise(word: &str, turkish: bool, small: &[&str], line_start: bool) -> String {
    if let Some(known) = known_spelling(word) {
        return known;
    }
    let Some(at) = name_start(word) else {
        return word.to_owned();
    };
    let (lead, body) = word.split_at(at);
    let bare = &body[..body.find(|c| !is_letter(c)).unwrap_or(body.len())];
    if body.chars().any(is_upper) || (!line_start && small.contains(&bare)) {
        return word.to_owned();
    }
    let first = body.chars().next().map_or(0, char::len_utf8);
    let initial = match &body[..first] {
        "i" if turkish => "İ".to_owned(),
        "ı" => "I".to_owned(),
        other => upper(other),
    };
    format!("{lead}{initial}{}", &body[first..])
}
