use super::{ClipEffects, number};
use crate::sayi::yuvarla;

pub const SAMPLE_FRAMES: u32 = 8;
pub const SAMPLE_WIDTH: u32 = 160;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ColorStats {
    pub mean: [f64; 3],
    pub std: [f64; 3],
    pub frames: u32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Levels {
    pub in_min: f64,
    pub in_max: f64,
    pub out_min: f64,
    pub out_max: f64,
}

pub fn probe_arguments(path: &str, start: f64, length: f64, color_chain: &str) -> Vec<String> {
    let span = if length.is_finite() && length > 0.0 {
        length
    } else {
        1.0
    };
    let rate = number(f64::from(SAMPLE_FRAMES) / span);
    let color = if color_chain.is_empty() {
        String::new()
    } else {
        format!(",{color_chain}")
    };
    let chain = format!("fps={rate},scale={SAMPLE_WIDTH}:-2{color},format=gbrp,showinfo");
    let (start, span) = (number(start.max(0.0)), number(span));
    let frames = SAMPLE_FRAMES.to_string();
    [
        "-hide_banner",
        "-nostdin",
        "-nostats",
        "-threads",
        "2",
        "-ss",
        &start,
        "-t",
        &span,
        "-i",
        path,
        "-map",
        "0:v:0",
        "-vf",
        &chain,
        "-frames:v",
        &frames,
        "-an",
        "-sn",
        "-dn",
        "-f",
        "null",
        "-",
    ]
    .map(str::to_owned)
    .to_vec()
}

pub fn parse(standard_error: &str) -> Option<ColorStats> {
    let mut sum = [0.0; 3];
    let mut square = [0.0; 3];
    let mut frames = 0u32;
    for tail in standard_error.split("mean:[").skip(1) {
        let Some((mean, std)) = planes(tail) else {
            continue;
        };
        for (plane, channel) in [1, 2, 0].into_iter().enumerate() {
            sum[channel] += mean[plane];
            square[channel] += std[plane] * std[plane] + mean[plane] * mean[plane];
        }
        frames += 1;
    }
    if frames == 0 {
        return None;
    }
    let count = f64::from(frames);
    let mean = sum.map(|s| s / count);
    let std = std::array::from_fn(|c| (square[c] / count - mean[c] * mean[c]).max(0.0).sqrt());
    Some(ColorStats { mean, std, frames })
}

fn planes(tail: &str) -> Option<([f64; 3], [f64; 3])> {
    let (mean, rest) = tail.split_once("] stdev:[")?;
    let (std, _) = rest.split_once(']')?;
    Some((triple(mean)?, triple(std)?))
}

fn triple(text: &str) -> Option<[f64; 3]> {
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    let values: Vec<f64> = text
        .split(' ')
        .map(|s| {
            let (whole, fraction) = s.split_once('.').unwrap_or((s, "0"));
            (digits(whole) && digits(fraction)).then(|| s.parse().ok())?
        })
        .collect::<Option<_>>()?;
    values.try_into().ok()
}

pub fn matched(target: &ClipEffects, reference: &ColorStats, source: &ColorStats) -> ClipEffects {
    let gain: [f64; 3] = std::array::from_fn(|c| {
        let ratio = if source.std[c] > 0.5 {
            reference.std[c] / source.std[c]
        } else {
            1.0
        };
        ratio.clamp(ClipEffects::MIN_MATCH_GAIN, ClipEffects::MAX_MATCH_GAIN)
    });
    ClipEffects {
        match_gain: gain,
        match_lift: std::array::from_fn(|c| (reference.mean[c] - gain[c] * source.mean[c]) / 255.0),
        ..target.clone()
    }
    .normalized()
}

pub fn filter(effects: &ClipEffects) -> Option<String> {
    if !effects.has_match() {
        return None;
    }
    let parts: Vec<String> = ["r", "g", "b"]
        .into_iter()
        .zip(effects.match_gain.into_iter().zip(effects.match_lift))
        .map(|(name, (gain, lift))| {
            let l = levels(gain, lift);
            format!(
                "{name}imin={}:{name}imax={}:{name}omin={}:{name}omax={}",
                number(l.in_min),
                number(l.in_max),
                number(l.out_min),
                number(l.out_max)
            )
        })
        .collect();
    Some(format!("colorlevels={}", parts.join(":")))
}

pub fn levels(gain: f64, lift: f64) -> Levels {
    let (mut low, mut high) = (lift, gain + lift);
    let (mut in_min, mut in_max) = (0.0, 1.0);
    if low < 0.0 {
        in_min = (-lift / gain).min(1.0);
        low = 0.0;
    }
    if high > 1.0 {
        in_max = ((1.0 - lift) / gain).max(in_min);
        high = 1.0;
    }
    Levels {
        in_min: yuvarla(in_min, 4),
        in_max: yuvarla(in_max, 4),
        out_min: yuvarla(if low > 1.0 { 1.0 } else { low }, 4),
        out_max: yuvarla(high.clamp(0.0, 1.0), 4),
    }
}
