use super::chars::{is_digit, is_letter, is_letter_or_digit, is_punctuation};

const NO_BREAK_SPACE: char = '\u{a0}';
const WORD_JOINER: char = '\u{2060}';
const LEFT_TO_RIGHT: char = '\u{200e}';
const SHORT_BRACKET: usize = 14;
const SHORT_UNIT: usize = 7;
const SHORT_SLASH_PART: usize = 8;
const SHORT_LAST_WORD: usize = 12;

pub fn bind(text: &str) -> String {
    let source: Vec<char> = text.chars().collect();
    let mut c = source.clone();
    for i in 1..c.len().saturating_sub(1) {
        if c[i] != ' ' {
            continue;
        }
        let after_number =
            is_digit(c[i - 1]) || (c[i - 1] == LEFT_TO_RIGHT && i > 1 && is_digit(c[i - 2]));
        if (after_number && is_unit(&source[i + 1..]))
            || c[i - 1] == '×'
            || (c[i + 1] == '×' && is_digit(c[i - 1]))
        {
            c[i] = NO_BREAK_SPACE;
        }
    }
    for i in 0..c.len() {
        if c[i] != '(' {
            continue;
        }
        let Some(length) = source[i + 1..].iter().position(|x| *x == ')') else {
            continue;
        };
        let inside = &mut c[i + 1..i + 1 + length];
        if units(inside) <= SHORT_BRACKET {
            for space in inside.iter_mut().filter(|x| **x == ' ') {
                *space = NO_BREAK_SPACE;
            }
        }
    }
    let mut out = String::with_capacity(text.len() + 8);
    for i in 0..c.len() {
        out.push(c[i]);
        if i == 0 || i + 1 >= c.len() || c[i - 1].is_whitespace() || c[i + 1].is_whitespace() {
            continue;
        }
        let slash = c[i] == '/' && is_letter(c[i - 1]) && is_letter(c[i + 1]);
        if c[i] == '–' || (slash && slash_part(&c, i) <= SHORT_SLASH_PART) {
            out.push(WORD_JOINER);
        }
    }
    out
}

pub fn bind_end(text: &str) -> String {
    let bound = bind(text);
    match bound.rsplit_once(' ') {
        Some((head, last))
            if head.contains(' ') && last.encode_utf16().count() <= SHORT_LAST_WORD =>
        {
            format!("{head}{NO_BREAK_SPACE}{last}")
        }
        _ => bound,
    }
}

pub fn isolate(text: &str) -> String {
    let text = text.replace(LEFT_TO_RIGHT, "");
    if !text.chars().any(is_right_to_left) {
        return if text.chars().all(char::is_whitespace) {
            text
        } else {
            format!("{LEFT_TO_RIGHT}{text}{LEFT_TO_RIGHT}")
        };
    }
    text.split_inclusive(['\n', '\r'])
        .map(|line| {
            let body = line.trim_end_matches(['\n', '\r']);
            isolate_line(body) + &line[body.len()..]
        })
        .collect()
}

fn isolate_line(line: &str) -> String {
    let mut pieces: Vec<(String, bool)> = Vec::new();
    let mut rest = line;
    while !rest.is_empty() {
        let space = rest.starts_with(char::is_whitespace);
        let end = rest
            .find(|c: char| c.is_whitespace() != space)
            .unwrap_or(rest.len());
        let left = !space && !rest[..end].chars().any(is_right_to_left);
        pieces.push((rest[..end].to_owned(), left));
        rest = &rest[end..];
    }
    let mut at = 0;
    while at < pieces.len() {
        if !pieces[at].1 {
            at += 1;
            continue;
        }
        let mut end = at + 1;
        while end + 1 < pieces.len() && pieces[end + 1].1 {
            end += 2;
        }
        isolate_run(&mut pieces[at..end]);
        at = end;
    }
    pieces.into_iter().map(|(piece, _)| piece).collect()
}

fn isolate_run(run: &mut [(String, bool)]) {
    let solid = |(piece, _): &(String, bool)| piece.chars().any(is_letter_or_digit);
    let core = run.iter().position(solid).zip(run.iter().rposition(solid));
    for (i, (piece, _)) in run.iter_mut().enumerate() {
        if piece == "→" && core.is_none_or(|(first, last)| i < first || i > last) {
            *piece = "←".to_owned();
        }
    }
    if let Some((first, last)) = core {
        run[first].0.insert(0, LEFT_TO_RIGHT);
        let piece = &mut run[last].0;
        let end = piece.trim_end_matches(is_sentence_end).len();
        piece.insert(end, LEFT_TO_RIGHT);
    }
}

fn is_sentence_end(c: char) -> bool {
    matches!(c, '.' | ',' | ';' | ':' | '!' | '?')
}

fn is_right_to_left(c: char) -> bool {
    matches!(c, '\u{590}'..='\u{8ff}' | '\u{fb1d}'..='\u{fdff}' | '\u{fe70}'..='\u{fefc}')
}

fn is_unit(rest: &[char]) -> bool {
    let end = rest
        .iter()
        .position(|c| c.is_whitespace())
        .unwrap_or(rest.len());
    let word = &rest[..end];
    let length = word
        .iter()
        .rposition(|c| !is_punctuation(*c))
        .map_or(0, |i| i + 1);
    let word = &word[..length];
    length <= SHORT_UNIT
        && word.first().is_some_and(|c| is_letter(*c))
        && word.iter().all(|c| is_letter(*c) || matches!(c, '/' | '.'))
}

fn slash_part(c: &[char], at: usize) -> usize {
    let before = c[..at].iter().rev().take_while(|x| is_letter(**x)).count();
    let after = c[at + 1..].iter().take_while(|x| is_letter(**x)).count();
    before + after + 1
}

fn units(c: &[char]) -> usize {
    c.iter().map(|x| x.len_utf16()).sum()
}
