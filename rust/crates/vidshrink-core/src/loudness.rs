#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LoudnessReport {
    pub integrated_lufs: f64,
    pub true_peak_dbfs: Option<f64>,
}

pub fn arguments(path: &str) -> Vec<String> {
    [
        "-hide_banner",
        "-nostdin",
        "-nostats",
        "-threads",
        "2",
        "-i",
        path,
        "-map",
        "0:a:0",
        "-vn",
        "-sn",
        "-dn",
        "-af",
        "ebur128=peak=true:framelog=quiet",
        "-f",
        "null",
        "-",
    ]
    .map(str::to_owned)
    .into()
}

pub fn parse(stderr: &str) -> Option<LoudnessReport> {
    let summary = &stderr[stderr.rfind("Summary:")?..];
    Some(LoudnessReport {
        integrated_lufs: reading(summary, "I:", "LUFS")?.parse().ok()?,
        true_peak_dbfs: reading(summary, "Peak:", "dBFS")
            .and_then(|text| text.parse().ok())
            .filter(|value: &f64| value.is_finite()),
    })
}

fn reading<'a>(text: &'a str, label: &str, unit: &str) -> Option<&'a str> {
    text.match_indices(label).find_map(|(at, _)| {
        let rest = &text[at + label.len()..];
        let value = rest.trim_start();
        let end = value.find(char::is_whitespace)?;
        let (number, after) = value.split_at(end);
        (value.len() < rest.len()
            && is_number(number, unit == "dBFS")
            && after.trim_start().starts_with(unit))
        .then_some(number)
    })
}

fn is_number(text: &str, infinite: bool) -> bool {
    let digits = |part: &str| !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit());
    let text = text.strip_prefix('-').unwrap_or(text);
    match text.split_once('.') {
        Some((whole, rest)) => digits(whole) && digits(rest),
        None => digits(text) || (infinite && text == "inf"),
    }
}
