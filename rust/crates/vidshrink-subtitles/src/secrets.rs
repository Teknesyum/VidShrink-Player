use std::ops::Range;

const HIDDEN: &str = "***";
const FIELD: &str = "\"password\"";

pub fn mask(text: &str, secrets: &[&str]) -> String {
    let mut masked = text.to_owned();
    for secret in secrets.iter().filter(|secret| !secret.is_empty()) {
        masked = masked.replace(secret, HIDDEN);
    }
    let masked = replace_all(&masked, "\"password\":\"***\"", password_field);
    replace_all(&masked, HIDDEN, token)
}

fn replace_all(
    text: &str,
    with: &str,
    find: impl Fn(&str, usize) -> Option<Range<usize>>,
) -> String {
    let mut out = String::with_capacity(text.len());
    let mut from = 0;
    while let Some(found) = find(text, from) {
        out.push_str(&text[from..found.start]);
        out.push_str(with);
        from = found.end;
    }
    out.push_str(&text[from..]);
    out
}

fn password_field(text: &str, from: usize) -> Option<Range<usize>> {
    text[from..]
        .match_indices('"')
        .map(|(at, _)| from + at)
        .find_map(|start| {
            let name = text.get(start..start + FIELD.len())?;
            if !name.eq_ignore_ascii_case(FIELD) {
                return None;
            }
            let value = text[start + FIELD.len()..]
                .trim_start()
                .strip_prefix(':')?
                .trim_start()
                .strip_prefix('"')?;
            let end = text.len() - value.len() + value.find('"')? + 1;
            Some(start..end)
        })
}

fn token(text: &str, from: usize) -> Option<Range<usize>> {
    text[from..]
        .match_indices("eyJ")
        .map(|(at, _)| from + at)
        .find_map(|start| {
            let head = run(text, start + 3)?;
            let body = run(text, dot(text, head)?)?;
            let end = run(text, dot(text, body)?)?;
            Some(start..end)
        })
}

fn dot(text: &str, at: usize) -> Option<usize> {
    text[at..].starts_with('.').then_some(at + 1)
}

fn run(text: &str, from: usize) -> Option<usize> {
    let length = text[from..]
        .bytes()
        .take_while(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
        .count();
    (length >= 4).then_some(from + length)
}
