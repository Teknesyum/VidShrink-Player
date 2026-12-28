use serde::Serialize;

pub const FORBIDDEN_OPTIONS: [&str; 7] = ["-i", "-y", "-n", "-f", "-progress", "-", "--"];

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub enum CustomArgumentProblem {
    UnclosedQuote,
    Forbidden(String),
    StrayValue(String),
}

impl std::fmt::Display for CustomArgumentProblem {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::UnclosedQuote => f.write_str("UnclosedQuote"),
            Self::Forbidden(token) | Self::StrayValue(token) => f.write_str(token),
        }
    }
}

pub fn parse(text: &str) -> Result<Vec<String>, CustomArgumentProblem> {
    let tokens = split(text).ok_or(CustomArgumentProblem::UnclosedQuote)?;
    check(&tokens)?;
    Ok(tokens)
}

pub fn check(tokens: &[String]) -> Result<(), CustomArgumentProblem> {
    let mut previous_is_option = false;
    for token in tokens {
        if is_option(token) {
            if is_forbidden(token) {
                return Err(CustomArgumentProblem::Forbidden(token.clone()));
            }
            previous_is_option = true;
        } else if previous_is_option {
            previous_is_option = false;
        } else {
            return Err(CustomArgumentProblem::StrayValue(token.clone()));
        }
    }
    Ok(())
}

pub fn split(text: &str) -> Option<Vec<String>> {
    let mut tokens = Vec::new();
    let mut current: Option<String> = None;
    let mut quote = None;
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if let Some(open) = quote {
            let token = current.get_or_insert_default();
            if c == open {
                quote = None;
            } else if open == '"' && c == '\\' && chars.peek() == Some(&'"') {
                chars.next();
                token.push('"');
            } else {
                token.push(c);
            }
        } else if c.is_whitespace() {
            tokens.extend(current.take());
        } else {
            let token = current.get_or_insert_default();
            if matches!(c, '"' | '\'') {
                quote = Some(c);
            } else {
                token.push(c);
            }
        }
    }
    if quote.is_some() {
        return None;
    }
    tokens.extend(current);
    Some(tokens)
}

fn is_option(token: &str) -> bool {
    token.starts_with('-') && !is_number(token)
}

fn is_number(token: &str) -> bool {
    let trimmed = token.trim_matches(|c: char| matches!(c, '\t'..='\r' | ' '));
    let digits = trimmed.trim_start_matches(['-', '+']);
    if digits.starts_with(|c: char| c.is_ascii_alphabetic()) {
        return trimmed.len() - digits.len() <= 1
            && (digits.eq_ignore_ascii_case("infinity") || digits.eq_ignore_ascii_case("nan"));
    }
    trimmed.parse::<f64>().is_ok()
}

fn is_forbidden(token: &str) -> bool {
    let name = format!("-{}", token.trim_start_matches('-'));
    FORBIDDEN_OPTIONS.contains(&name.as_str())
}
