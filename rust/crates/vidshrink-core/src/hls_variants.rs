use crate::media_address::{is_address, without_query};

const STREAM_INF: &str = "#EXT-X-STREAM-INF:";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HlsVariant {
    pub bandwidth: i64,
    pub width: i32,
    pub height: i32,
}

pub fn is_candidate(path: &str) -> bool {
    is_address(path)
        && without_query(path)
            .rsplit('/')
            .next()
            .and_then(|name| name.rsplit_once('.'))
            .is_some_and(|(_, kind)| kind.eq_ignore_ascii_case("m3u8"))
}

pub fn parse(text: &str) -> Vec<HlsVariant> {
    let mut variants: Vec<HlsVariant> = Vec::new();
    for line in text.split('\n').map(str::trim) {
        let Some(attributes) = line
            .get(..STREAM_INF.len())
            .filter(|head| head.eq_ignore_ascii_case(STREAM_INF))
            .map(|head| &line[head.len()..])
        else {
            continue;
        };
        let Some(bandwidth) = attribute(attributes, "BANDWIDTH")
            .and_then(digits::<i64>)
            .filter(|b| *b > 0 && variants.iter().all(|v| v.bandwidth != *b))
        else {
            continue;
        };
        let (width, height) = attribute(attributes, "RESOLUTION")
            .and_then(resolution)
            .unwrap_or_default();
        variants.push(HlsVariant {
            bandwidth,
            width,
            height,
        });
    }
    variants.sort_by_key(|v| std::cmp::Reverse(v.bandwidth));
    variants
}

fn digits<T: std::str::FromStr>(text: &str) -> Option<T> {
    text.bytes()
        .all(|b| b.is_ascii_digit())
        .then(|| text.parse().ok())
        .flatten()
}

fn resolution(value: &str) -> Option<(i32, i32)> {
    let (width, height) = value.split_once(['x', 'X'])?;
    let size = (digits(width)?, digits(height)?);
    (size.0 > 0 && size.1 > 0).then_some(size)
}

fn attribute<'a>(attributes: &'a str, name: &str) -> Option<&'a str> {
    let mut rest = attributes;
    loop {
        let (key, tail) = rest.split_once('=')?;
        let (value, after) = match tail.strip_prefix('"') {
            Some(quoted) => {
                let (value, after) = quoted.split_once('"')?;
                (value, after.split_once(',').map(|(_, next)| next))
            }
            None => match tail.split_once(',') {
                Some((value, next)) => (value.trim(), Some(next)),
                None => (tail.trim(), None),
            },
        };
        if key.trim().eq_ignore_ascii_case(name) {
            return Some(value);
        }
        rest = after?;
    }
}
