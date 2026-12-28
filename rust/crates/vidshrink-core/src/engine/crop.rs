use super::arguments::flag;
use super::codec::args;
use super::filters::CropRect;
use crate::sayi::{bicim, yuvarla};

pub const SAMPLE_COUNT: usize = 10;
pub const FILTER: &str = "cropdetect=limit=24:round=2:skip=0:reset=0";

pub fn sample_times(duration: f64) -> Vec<f64> {
    let duration = if duration.is_finite() && duration > 0.0 {
        duration
    } else {
        0.0
    };
    (0..SAMPLE_COUNT)
        .map(|i| yuvarla(duration * (i as f64 + 0.5) / SAMPLE_COUNT as f64, 3))
        .collect()
}

pub fn sample_args(path: &str, second: f64) -> Vec<String> {
    let mut a = args(&["-hide_banner", "-nostdin", "-nostats"]);
    a.extend(flag("-ss", bicim(second, "0.###")));
    a.extend(flag("-i", path));
    a.extend(args(&[
        "-map",
        "0:v:0",
        "-frames:v",
        "2",
        "-vf",
        FILTER,
        "-an",
        "-sn",
        "-dn",
        "-f",
        "null",
        "-",
    ]));
    a
}

fn leading_number(text: &str) -> Option<(i32, &str)> {
    let end = text
        .find(|c: char| !c.is_ascii_digit())
        .unwrap_or(text.len());
    Some((text[..end].parse().ok()?, &text[end..]))
}

fn rect_at(text: &str) -> Option<CropRect> {
    let (width, rest) = leading_number(text)?;
    let (height, rest) = leading_number(rest.strip_prefix(':')?)?;
    let (x, rest) = leading_number(rest.strip_prefix(':')?)?;
    let (y, _) = leading_number(rest.strip_prefix(':')?)?;
    Some(CropRect {
        width,
        height,
        x,
        y,
    })
}

pub fn parse_last(stderr: &str) -> Option<CropRect> {
    stderr
        .rmatch_indices("crop=")
        .find_map(|(at, key)| rect_at(&stderr[at + key.len()..]))
}

pub fn decide(samples: &[CropRect], width: i32, height: i32) -> Option<CropRect> {
    let mut groups: Vec<(CropRect, usize)> = Vec::new();
    for sample in samples {
        match groups.iter_mut().find(|(rect, _)| rect == sample) {
            Some((_, count)) => *count += 1,
            None => groups.push((*sample, 1)),
        }
    }
    let area = |r: &CropRect| i64::from(r.width) * i64::from(r.height);
    groups.sort_by_key(|(rect, count)| std::cmp::Reverse((*count, area(rect))));
    let (mode, _) = groups.first()?;
    let empty = mode.width <= 0 || mode.height <= 0;
    let whole = mode.width >= width && mode.height >= height;
    (!empty && !whole).then_some(*mode)
}

fn even_span(start: i32, end: i32, source: i32) -> (i32, i32) {
    let start = start.max(0);
    let end = end.min(source);
    let length = end - start;
    if length % 2 == 0 {
        (start, length)
    } else if end < source {
        (start, length + 1)
    } else if start > 0 {
        (start - 1, length + 1)
    } else {
        (start, length - 1)
    }
}

pub fn decide_conservative(samples: &[CropRect], width: i32, height: i32) -> Option<CropRect> {
    let valid = || samples.iter().filter(|r| r.width > 0 && r.height > 0);
    let (x, w) = even_span(
        valid().map(|r| r.x).min()?,
        valid().map(|r| r.x + r.width).max()?,
        width,
    );
    let (y, h) = even_span(
        valid().map(|r| r.y).min()?,
        valid().map(|r| r.y + r.height).max()?,
        height,
    );
    let empty = w <= 0 || h <= 0;
    let whole = w >= width && h >= height;
    (!empty && !whole).then_some(CropRect {
        width: w,
        height: h,
        x,
        y,
    })
}
