use std::cmp::Ordering;

struct Version<'a> {
    parts: [i32; 4],
    prerelease: Option<&'a str>,
}

fn parse(text: &str) -> Option<Version<'_>> {
    let text = text.trim();
    let text = text.strip_prefix(['v', 'V']).unwrap_or(text);
    let text = text.split_once('+').map_or(text, |(before, _)| before);
    let (numbers, prerelease) = match text.split_once('-') {
        Some((numbers, prerelease)) => (numbers, Some(prerelease)),
        None => (text, None),
    };
    let mut segments = numbers.split('.').filter(|s| !s.is_empty()).peekable();
    segments.peek()?;
    let mut parts = [0; 4];
    for (part, segment) in parts.iter_mut().zip(segments) {
        *part = segment
            .trim_matches(|c: char| matches!(c, '\t'..='\r' | ' '))
            .parse()
            .ok()?;
    }
    Some(Version { parts, prerelease })
}

pub fn is_newer(candidate: &str, current: &str) -> bool {
    let (Some(candidate), Some(current)) = (parse(candidate), parse(current)) else {
        return false;
    };
    let prerelease = match (candidate.prerelease, current.prerelease) {
        (Some(a), Some(b)) => a.encode_utf16().cmp(b.encode_utf16()),
        (a, b) => a.is_none().cmp(&b.is_none()),
    };
    candidate.parts.cmp(&current.parts).then(prerelease) == Ordering::Greater
}
