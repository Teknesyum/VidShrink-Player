use super::arguments::flag;
use super::codec::args as words;
use super::strategy::SpeedMode;
use crate::sayi::{bicim, yuvarla_uzak};
use std::collections::{BTreeMap, BTreeSet};

pub const WINDOW_SECONDS: f64 = 2.0;
pub const MIN_PROFILE_SECONDS: usize = 4;
pub const SCAN_POINT_SECONDS: f64 = 1.0;
pub const SCAN_WARMUP_SECONDS: f64 = 0.75;
pub const LUMA_FILTER: &str =
    "fps=4,scale=160:-2,format=yuv420p,signalstats,metadata=print:key=lavfi.signalstats.YAVG";
const MAX_WINDOWS: usize = 3;
const MIN_WINDOWS: usize = 2;
const MAX_PLANNED_WINDOWS: usize = 8;
const WINDOWS_PER_HETEROGENEITY: f64 = 3.0;
const SCAN_POINT_COUNT: usize = 40;
const SCAN_POINTS_PER_WINDOW: usize = 4;
const PACKET_FULL_READ_SECONDS: f64 = 180.0;
const PACKET_INTERVAL_COUNT: usize = 40;
const PACKET_INTERVAL_SECONDS: f64 = 2.0;
const PACKET_WINDOW_INTERVAL_SECONDS: f64 = 3.0;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PacketSample {
    pub pts_seconds: f64,
    pub size: i64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SampleWindow {
    pub start: f64,
    pub length: f64,
    pub weight: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SamplingPlan {
    Fixed,
    Profile,
    Scene,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Sample {
    pub bytes: i64,
    pub frames: i64,
}

impl Sample {
    pub fn usable(self) -> bool {
        self.bytes > 0 && self.frames > 0
    }
}

pub fn windows(duration: f64) -> Vec<f64> {
    if duration <= WINDOW_SECONDS * 1.5 {
        return vec![0.0];
    }
    let usable = (duration - WINDOW_SECONDS).max(0.0);
    let count = if duration < 12.0 { 2 } else { MAX_WINDOWS };
    (0..count)
        .map(|i| usable * (i as f64 + 0.5) / count as f64)
        .collect()
}

fn positive(bits: f64) -> bool {
    bits.is_finite() && bits > 0.0
}

pub fn heterogeneity(second_bits: &[f64]) -> f64 {
    let values: Vec<f64> = second_bits
        .iter()
        .copied()
        .filter(|b| positive(*b))
        .collect();
    if values.len() < MIN_PROFILE_SECONDS {
        return 0.0;
    }
    let mean = mean(&values);
    let variance =
        values.iter().map(|v| (v - mean) * (v - mean)).sum::<f64>() / values.len() as f64;
    let result = variance.sqrt() / mean;
    if result.is_finite() { result } else { 0.0 }
}

fn mean(values: &[f64]) -> f64 {
    values.iter().sum::<f64>() / values.len() as f64
}

pub fn plan_window_count(duration: f64, heterogeneity: f64, window_seconds: f64) -> usize {
    if !duration.is_finite() || duration <= window_seconds * 1.5 {
        return 1;
    }
    if !positive(heterogeneity) {
        return MIN_WINDOWS;
    }
    let ceiling = MIN_WINDOWS
        .max(MAX_PLANNED_WINDOWS.min((duration / window_seconds).floor().max(0.0) as usize));
    let wanted = (MIN_WINDOWS as f64 + WINDOWS_PER_HETEROGENEITY * heterogeneity).ceil() as usize;
    wanted.clamp(MIN_WINDOWS, ceiling)
}

pub fn plan_windows(
    plan: SamplingPlan,
    duration: f64,
    second_bits: Option<&[f64]>,
    scene_cuts: &[f64],
    window_count: usize,
    window_seconds: f64,
) -> Vec<SampleWindow> {
    if !positive(duration) {
        return Vec::new();
    }
    let bits = second_bits.filter(|b| b.len() >= MIN_PROFILE_SECONDS);
    let planned = match (plan, bits) {
        (SamplingPlan::Fixed, _) | (_, None) => Vec::new(),
        (_, Some(bits)) => {
            let count = if window_count > 0 {
                window_count
            } else {
                plan_window_count(duration, heterogeneity(bits), window_seconds)
            };
            if plan == SamplingPlan::Scene {
                scene_windows(duration, bits, scene_cuts, count, window_seconds)
            } else {
                profile_windows(duration, bits, count, window_seconds)
            }
        }
    };
    if !planned.is_empty() {
        return planned;
    }
    windows(duration)
        .into_iter()
        .map(|start| SampleWindow {
            start,
            length: window_seconds,
            weight: 1.0,
        })
        .collect()
}

fn profile_windows(
    duration: f64,
    second_bits: &[f64],
    count: usize,
    window_seconds: f64,
) -> Vec<SampleWindow> {
    let last = (duration - window_seconds).floor();
    if last < 0.0 {
        return Vec::new();
    }
    let mut candidates: Vec<(i64, f64)> = (0..=last as i64)
        .map(|start| {
            (
                start,
                window_bits(second_bits, start as f64, window_seconds),
            )
        })
        .filter(|(_, bits)| *bits > 0.0)
        .collect();
    if candidates.len() < MIN_PROFILE_SECONDS {
        return Vec::new();
    }
    candidates.sort_by(|a, b| a.1.total_cmp(&b.1).then(a.0.cmp(&b.0)));
    let strata = count.min(candidates.len());
    let mut taken: Vec<i64> = Vec::new();
    let mut picked = Vec::new();
    for s in 0..strata {
        let from = candidates.len() * s / strata;
        let to = candidates.len() * (s + 1) / strata;
        if to <= from {
            continue;
        }
        let stratum = &candidates[from..to];
        let target = stratum.iter().map(|c| c.1).sum::<f64>() / stratum.len() as f64;
        let Some(start) = nearest_free_start(stratum, target, &taken, window_seconds) else {
            continue;
        };
        taken.push(start);
        picked.push(SampleWindow {
            start: clamp_start(start as f64, duration, window_seconds),
            length: window_seconds,
            weight: stratum.len() as f64,
        });
    }
    picked.sort_by(|a, b| a.start.total_cmp(&b.start));
    picked
}

fn nearest_free_start(
    stratum: &[(i64, f64)],
    target: f64,
    taken: &[i64],
    window_seconds: f64,
) -> Option<i64> {
    let mut best = f64::INFINITY;
    let mut found = None;
    for (start, bits) in stratum {
        let distance = (bits - target).abs();
        let clash = taken
            .iter()
            .any(|other| ((start - other).abs() as f64) < window_seconds);
        if distance < best && !clash {
            best = distance;
            found = Some(*start);
        }
    }
    found
}

struct Segment {
    start: f64,
    length: f64,
    rate: f64,
}

fn scene_windows(
    duration: f64,
    second_bits: &[f64],
    scene_cuts: &[f64],
    count: usize,
    window_seconds: f64,
) -> Vec<SampleWindow> {
    let mut cuts = scene_cuts.to_vec();
    cuts.sort_by(f64::total_cmp);
    let mut bounds = vec![0.0];
    for cut in cuts {
        let last = bounds[bounds.len() - 1];
        if cut > 0.0 && cut < duration && cut - last >= window_seconds {
            bounds.push(cut);
        }
    }
    bounds.push(duration);
    let fallback = || profile_windows(duration, second_bits, count, window_seconds);
    if bounds.len() < 3 {
        return fallback();
    }
    let mut segments: Vec<Segment> = bounds
        .windows(2)
        .filter_map(|b| {
            let length = b[1] - b[0];
            let bits = segment_seconds(second_bits, b[0], b[1]).iter().sum::<f64>();
            (length >= window_seconds && bits > 0.0).then(|| Segment {
                start: b[0],
                length,
                rate: bits / length,
            })
        })
        .collect();
    if segments.is_empty() {
        return fallback();
    }
    segments.sort_by(|a, b| a.rate.total_cmp(&b.rate).then(a.start.total_cmp(&b.start)));
    let total: f64 = segments.iter().map(|s| s.length).sum();
    let strata = count.min(segments.len());
    let mut picked = Vec::new();
    let mut index = 0;
    let mut carried = 0.0;
    for s in 0..strata {
        let edge = total * (s + 1) as f64 / strata as f64;
        let first = index;
        while index < segments.len() && (carried < edge - 1e-9 || index == first) {
            carried += segments[index].length;
            index += 1;
        }
        let stratum = &segments[first..index];
        if stratum.is_empty() {
            continue;
        }
        let weight: f64 = stratum.iter().map(|s| s.length).sum();
        let target = stratum.iter().map(|s| s.rate * s.length).sum::<f64>() / weight;
        let mut best = &stratum[0];
        for segment in &stratum[1..] {
            if (segment.rate - target).abs() < (best.rate - target).abs() {
                best = segment;
            }
        }
        let centre = best.start + (best.length - window_seconds) / 2.0;
        picked.push(SampleWindow {
            start: clamp_start(centre, duration, window_seconds),
            length: window_seconds,
            weight,
        });
    }
    picked.sort_by(|a, b| a.start.total_cmp(&b.start));
    picked
}

fn segment_seconds(second_bits: &[f64], start: f64, end: f64) -> Vec<f64> {
    let from = start.floor().max(0.0) as usize;
    let to = (end.ceil().max(0.0) as usize).min(second_bits.len());
    second_bits
        .get(from..to)
        .unwrap_or_default()
        .iter()
        .copied()
        .filter(|b| positive(*b))
        .collect()
}

fn window_bits(second_bits: &[f64], start: f64, window_seconds: f64) -> f64 {
    let seconds = segment_seconds(second_bits, start, start + window_seconds);
    if seconds.is_empty() {
        0.0
    } else {
        mean(&seconds)
    }
}

fn clamp_start(start: f64, duration: f64, window_seconds: f64) -> f64 {
    yuvarla_uzak(start.clamp(0.0, (duration - window_seconds).max(0.0)), 3)
}

pub fn weighted_bppf(windows: &[SampleWindow], samples: &[Sample], width: i32, height: i32) -> f64 {
    let pixels = f64::from(width) * f64::from(height);
    if windows.len() != samples.len() || pixels <= 0.0 {
        return 0.0;
    }
    let (mut sum, mut weights) = (0.0, 0.0);
    for (window, sample) in windows.iter().zip(samples).filter(|(_, s)| s.usable()) {
        let weight = if window.weight > 0.0 {
            window.weight
        } else {
            1.0
        };
        sum += weight * (sample.bytes as f64 * 8.0 / (pixels * sample.frames as f64));
        weights += weight;
    }
    if weights > 0.0 { sum / weights } else { 0.0 }
}

pub fn plan_bias(windows: &[SampleWindow], second_bits: &[f64]) -> f64 {
    if windows.is_empty() || second_bits.len() < MIN_PROFILE_SECONDS {
        return 0.0;
    }
    let pool: Vec<f64> = second_bits
        .iter()
        .copied()
        .filter(|b| positive(*b))
        .collect();
    if pool.len() < MIN_PROFILE_SECONDS {
        return 0.0;
    }
    let (mut sum, mut weights) = (0.0, 0.0);
    for window in windows {
        let seconds = segment_seconds(second_bits, window.start, window.start + window.length);
        if seconds.is_empty() {
            continue;
        }
        let weight = if window.weight > 0.0 {
            window.weight
        } else {
            1.0
        };
        sum += weight * mean(&seconds);
        weights += weight;
    }
    if weights > 0.0 {
        sum / weights / mean(&pool)
    } else {
        0.0
    }
}

fn round(value: f64) -> f64 {
    yuvarla_uzak(value.max(0.0), 3)
}

fn sorted_unique(mut points: Vec<f64>) -> Vec<f64> {
    points.sort_by(f64::total_cmp);
    points.dedup();
    points
}

pub fn window_scan_points(duration: f64) -> Vec<f64> {
    let step = (WINDOW_SECONDS - SCAN_POINT_SECONDS) / (SCAN_POINTS_PER_WINDOW - 1) as f64;
    sorted_unique(
        windows(duration)
            .into_iter()
            .flat_map(|start| {
                (0..SCAN_POINTS_PER_WINDOW).map(move |i| round(start + step * i as f64))
            })
            .collect(),
    )
}

pub fn scan_points(duration: f64) -> Vec<f64> {
    let mut points = window_scan_points(duration);
    let extra = SCAN_POINT_COUNT.saturating_sub(points.len()).max(1);
    let usable = (duration - SCAN_POINT_SECONDS).max(0.0);
    points.extend((0..extra).map(|i| round(usable * (i as f64 + 0.5) / extra as f64)));
    sorted_unique(points)
}

pub fn scan_bias(points: &[f64], window_points: &[f64], samples: &[Sample], duration: f64) -> f64 {
    if points.len() != samples.len()
        || window_points.is_empty()
        || points.len() <= window_points.len()
        || duration <= 0.0
    {
        return 0.0;
    }
    let (mut inside, mut outside) = (Sample::default(), Sample::default());
    for (point, sample) in points.iter().zip(samples).filter(|(_, s)| s.usable()) {
        let sum = if window_points.contains(point) {
            &mut inside
        } else {
            &mut outside
        };
        sum.bytes += sample.bytes;
        sum.frames += sample.frames;
    }
    if !inside.usable() || !outside.usable() {
        return 0.0;
    }
    let window_mean = inside.bytes as f64 / inside.frames as f64;
    let spread_mean = outside.bytes as f64 / outside.frames as f64;
    let share = (windows(duration).len() as f64 * WINDOW_SECONDS / duration).clamp(0.0, 0.5);
    let file_mean = share * window_mean + (1.0 - share) * spread_mean;
    if file_mean > 0.0 {
        window_mean / file_mean
    } else {
        0.0
    }
}

pub fn packet_intervals(duration: f64) -> Vec<(f64, f64)> {
    if !duration.is_finite() || duration <= PACKET_FULL_READ_SECONDS {
        return Vec::new();
    }
    let mut spans: BTreeMap<i64, f64> = windows(duration)
        .into_iter()
        .map(|start| (start.floor() as i64, PACKET_WINDOW_INTERVAL_SECONDS))
        .collect();
    let extra = PACKET_INTERVAL_COUNT.saturating_sub(spans.len()).max(1);
    let usable = (duration - PACKET_INTERVAL_SECONDS).max(0.0);
    for i in 0..extra {
        let start = (usable * (i as f64 + 0.5) / extra as f64).floor() as i64;
        spans.entry(start).or_insert(PACKET_INTERVAL_SECONDS);
    }
    spans.into_iter().map(|(s, l)| (s as f64, l)).collect()
}

pub fn window_bias(packets: &[PacketSample], duration: f64, intervals: &[(f64, f64)]) -> f64 {
    let profile = second_profile(packets, duration);
    if profile.len() < MIN_PROFILE_SECONDS {
        return 0.0;
    }
    let mut covered = vec![intervals.is_empty(); profile.len()];
    for (start, length) in intervals {
        let from = start.ceil().max(0.0) as usize;
        let to = ((start + length).floor().max(0.0) as usize).min(profile.len());
        for slot in covered.iter_mut().take(to).skip(from) {
            *slot = true;
        }
    }
    let counts = |i: &usize| covered[*i] && profile[*i] > 0.0;
    let selected: BTreeSet<usize> = windows(duration)
        .into_iter()
        .flat_map(|start| {
            let to = ((start + WINDOW_SECONDS).floor() as usize).min(profile.len());
            start.floor() as usize..to
        })
        .filter(counts)
        .collect();
    let pool: Vec<f64> = (0..profile.len())
        .filter(counts)
        .map(|i| profile[i])
        .collect();
    if selected.is_empty() || pool.len() < MIN_PROFILE_SECONDS || selected.len() >= pool.len() {
        return 0.0;
    }
    let chosen: Vec<f64> = selected.into_iter().map(|i| profile[i]).collect();
    mean(&chosen) / mean(&pool)
}

pub fn second_profile(packets: &[PacketSample], duration: f64) -> Vec<f64> {
    let seconds = duration.floor().max(0.0) as usize;
    if seconds < MIN_PROFILE_SECONDS || packets.is_empty() {
        return Vec::new();
    }
    let mut buckets = vec![0.0; seconds];
    for packet in packets {
        if !packet.pts_seconds.is_finite() || packet.pts_seconds < 0.0 || packet.size <= 0 {
            continue;
        }
        if let Some(bucket) = buckets.get_mut(packet.pts_seconds as usize) {
            *bucket += packet.size as f64 * 8.0;
        }
    }
    while buckets.last().is_some_and(|b| *b <= 0.0) {
        buckets.pop();
    }
    if buckets.len() < MIN_PROFILE_SECONDS {
        buckets.clear();
    }
    buckets
}

pub fn parse_packets(csv: &str) -> Vec<PacketSample> {
    csv.lines()
        .filter_map(|line| {
            let (pts, rest) = line.trim().split_once(',')?;
            Some(PacketSample {
                pts_seconds: pts.trim().parse().ok()?,
                size: rest.trim().parse().ok()?,
            })
        })
        .collect()
}

pub(crate) fn number_after<'a>(
    text: &'a str,
    key: &str,
    accept: fn(char) -> bool,
) -> Option<&'a str> {
    let mut rest = text;
    while let Some(at) = rest.find(key) {
        rest = &rest[at + key.len()..];
        let value = rest.trim_start();
        let end = value.find(|c| !accept(c)).unwrap_or(value.len());
        if end > 0 {
            return Some(&value[..end]);
        }
    }
    None
}

pub(crate) fn digit(c: char) -> bool {
    c.is_ascii_digit()
}

pub(crate) fn digit_or_dot(c: char) -> bool {
    c.is_ascii_digit() || c == '.'
}

pub fn parse_vstats(vstats: &str, warmup_seconds: f64) -> Sample {
    let mut total = Sample::default();
    for line in vstats.split('\n') {
        let Some(size) = number_after(line, "f_size=", digit).and_then(|s| s.parse::<i64>().ok())
        else {
            continue;
        };
        let time = line
            .match_indices("time=")
            .filter(|(at, _)| {
                !line[..*at]
                    .chars()
                    .next_back()
                    .is_some_and(|c| c.is_alphanumeric() || c == '_')
            })
            .find_map(|(at, _)| number_after(&line[at..], "time=", digit_or_dot))
            .and_then(|t| t.parse::<f64>().ok());
        if time.is_none_or(|t| t < warmup_seconds) {
            continue;
        }
        total.bytes += size;
        total.frames += 1;
    }
    total
}

pub fn parse_frames(stderr: &str) -> i64 {
    stderr
        .match_indices("frame=")
        .filter_map(|(at, _)| {
            let value = stderr[at + 6..].trim_start();
            let end = value.find(|c| !digit(c)).unwrap_or(value.len());
            value[..end].parse().ok()
        })
        .last()
        .unwrap_or(0)
}

pub fn parse_mean_luma(stderr: &str) -> Option<f64> {
    const KEY: &str = "lavfi.signalstats.YAVG=";
    let values: Vec<f64> = stderr
        .match_indices(KEY)
        .filter_map(|(at, _)| {
            let value = &stderr[at + KEY.len()..];
            let whole = value.find(|c| !digit(c)).unwrap_or(value.len());
            if whole == 0 {
                return None;
            }
            let fraction = value[whole..]
                .strip_prefix('.')
                .map_or(0, |rest| rest.find(|c| !digit(c)).unwrap_or(rest.len()));
            let end = if fraction > 0 {
                whole + 1 + fraction
            } else {
                whole
            };
            value[..end].parse().ok()
        })
        .collect();
    mean_of(values.into_iter().map(Some))
}

pub fn mean_of(values: impl IntoIterator<Item = Option<f64>>) -> Option<f64> {
    let known: Vec<f64> = values
        .into_iter()
        .flatten()
        .filter(|v| v.is_finite())
        .collect();
    (!known.is_empty()).then(|| mean(&known))
}

fn seconds(value: f64) -> String {
    bicim(value, "0.###")
}

fn head(speed: SpeedMode, overwrite: bool, start: f64, length: f64, path: &str) -> Vec<String> {
    let mut a = words(&["-hide_banner", "-nostdin"]);
    if overwrite {
        a.push("-y".to_owned());
    }
    if speed == SpeedMode::Fast {
        a.extend(flag("-hwaccel", "auto"));
    }
    a.extend(flag("-ss", seconds(start)));
    a.extend(flag("-t", seconds(length)));
    a.extend(flag("-i", path));
    a.extend(words(&["-an", "-sn", "-dn"]));
    a
}

fn encode_to(preset: &str, target: &str) -> Vec<String> {
    words(&[
        "-c:v", "libx264", "-crf", "23", "-preset", preset, "-f", "matroska", target,
    ])
}

pub fn sample_args(
    path: &str,
    start: f64,
    length: f64,
    filter: Option<&str>,
    preset: &str,
    speed: SpeedMode,
    target: &str,
) -> Vec<String> {
    let mut a = head(speed, true, start, length, path);
    if let Some(filter) = filter {
        a.extend(flag("-vf", filter));
    }
    a.extend(encode_to(preset, target));
    a
}

pub fn split_args(
    path: &str,
    start: f64,
    half: (i32, i32),
    preset: &str,
    speed: SpeedMode,
    full_target: &str,
    half_target: &str,
) -> Vec<String> {
    let mut a = head(speed, true, start, WINDOW_SECONDS, path);
    a.extend(flag(
        "-filter_complex",
        format!(
            "[0:v]split=3[full][raw][lraw];[raw]scale={}:{}[small];[lraw]{LUMA_FILTER}[luma]",
            half.0, half.1
        ),
    ));
    a.extend(flag("-map", "[full]"));
    a.extend(encode_to(preset, full_target));
    a.extend(flag("-map", "[small]"));
    a.extend(encode_to(preset, half_target));
    a.extend(words(&["-map", "[luma]", "-f", "null", "-"]));
    a
}

pub fn luma_args(path: &str, start: f64, length: f64) -> Vec<String> {
    let mut a = head(SpeedMode::Quality, false, start, length, path);
    a.extend(words(&["-vf", LUMA_FILTER, "-f", "null", "-"]));
    a
}

pub fn scan_args(path: &str, start: f64, speed: SpeedMode, vstats: &str) -> Vec<String> {
    let mut a = words(&["-hide_banner", "-nostdin", "-v", "error", "-y"]);
    a.extend(flag("-vstats_file", vstats));
    if speed == SpeedMode::Fast {
        a.extend(flag("-hwaccel", "auto"));
    }
    a.extend(flag("-ss", seconds(start)));
    a.extend(flag("-t", seconds(SCAN_POINT_SECONDS)));
    a.extend(flag("-i", path));
    a.extend(words(&[
        "-an",
        "-sn",
        "-dn",
        "-vf",
        "scale=480:270",
        "-c:v",
        "libx264",
        "-crf",
        "23",
        "-preset",
        "ultrafast",
        "-f",
        "null",
        "-",
    ]));
    a
}

pub fn packet_args(path: &str, intervals: &[(f64, f64)]) -> Vec<String> {
    let mut a = words(&[
        "-v",
        "error",
        "-select_streams",
        "v:0",
        "-show_entries",
        "packet=pts_time,size",
        "-of",
        "csv=p=0",
    ]);
    if !intervals.is_empty() {
        let spans: Vec<String> = intervals
            .iter()
            .map(|(start, length)| format!("{}%+{}", seconds(*start), seconds(*length)))
            .collect();
        a.extend(flag("-read_intervals", spans.join(",")));
    }
    a.push(path.to_owned());
    a
}
