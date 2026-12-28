use super::codec::args;
use super::sampling::{digit, digit_or_dot};
use crate::sayi::yuvarla;

pub const MIN_SCENE_SECONDS: f64 = 1.0;
pub const CANDIDATE_FLOOR: &str = "0.012";

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SceneScore {
    pub time: f64,
    pub score: f64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ProbeFrame {
    pub time: f64,
    pub size: i64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Scene {
    pub start: f64,
    pub end: f64,
    pub bits: i64,
    pub complexity: f64,
}

impl Scene {
    pub fn bits_per_second(&self) -> f64 {
        let length = self.end - self.start;
        if length > 0.0 {
            self.bits as f64 / length
        } else {
            0.0
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ThresholdRule {
    pub floor: f64,
    pub ceiling: f64,
    pub offset: f64,
    pub slope: f64,
    pub neighbourhood_seconds: f64,
    pub percentile: f64,
}

impl ThresholdRule {
    pub const MEASURED: Self = Self {
        floor: 0.05,
        ceiling: 0.15,
        offset: 0.08,
        slope: 2.09,
        neighbourhood_seconds: 40.0,
        percentile: 0.90,
    };

    pub fn at(&self, agitation: f64) -> f64 {
        (self.offset + self.slope * agitation).clamp(self.floor, self.ceiling)
    }
}

fn upper_bound(ordered: &[SceneScore], time: f64) -> usize {
    ordered.partition_point(|s| s.time <= time)
}

fn agitation(
    ordered: &[SceneScore],
    time: f64,
    duration: f64,
    frame_rate: f64,
    rule: &ThresholdRule,
) -> f64 {
    let width = rule.neighbourhood_seconds;
    let low = upper_bound(ordered, time - width);
    let high = upper_bound(ordered, time + width);
    let span = (time + width).min(duration) - (time - width).max(0.0);
    if span <= 0.0 {
        return 0.0;
    }
    let count = (yuvarla(span * frame_rate, 0) as i64).max(1);
    let index = (rule.percentile * count as f64) as i64;
    let present = (high - low) as i64;
    let zeros = (count - present).max(0);
    if index < zeros || present == 0 {
        return 0.0;
    }
    let mut values: Vec<f64> = ordered[low..high].iter().map(|s| s.score).collect();
    values.sort_by(f64::total_cmp);
    values[(index - zeros).min(present - 1) as usize]
}

pub fn derived_cut_times(
    candidates: &[SceneScore],
    duration: f64,
    frame_rate: f64,
    rule: &ThresholdRule,
) -> Vec<f64> {
    let mut ordered = candidates.to_vec();
    ordered.sort_by(|a, b| a.time.total_cmp(&b.time));
    let mut cuts = Vec::new();
    let mut last = 0.0;
    for candidate in &ordered {
        let threshold = rule.at(agitation(
            &ordered,
            candidate.time,
            duration,
            frame_rate,
            rule,
        ));
        if candidate.score < threshold
            || candidate.time - last < MIN_SCENE_SECONDS
            || duration - candidate.time < MIN_SCENE_SECONDS
        {
            continue;
        }
        cuts.push(candidate.time);
        last = candidate.time;
    }
    cuts
}

pub fn build_map(
    duration: f64,
    candidates: &[SceneScore],
    frames: &[ProbeFrame],
) -> Option<Vec<Scene>> {
    if !duration.is_finite() || duration <= 0.0 || frames.is_empty() {
        return None;
    }
    let frame_rate = frames.len() as f64 / duration;
    let mut bounds = vec![0.0];
    bounds.extend(derived_cut_times(
        candidates,
        duration,
        frame_rate,
        &ThresholdRule::MEASURED,
    ));
    bounds.push(duration);

    let mut bits = vec![0i64; bounds.len() - 1];
    for frame in frames {
        if frame.time < 0.0 || frame.time >= duration {
            continue;
        }
        let inner = &bounds[1..bounds.len() - 1];
        bits[inner.partition_point(|b| *b <= frame.time)] += frame.size * 8;
    }
    let mean = bits.iter().sum::<i64>() as f64 / duration;
    Some(
        bits.iter()
            .zip(bounds.windows(2))
            .map(|(bits, edge)| Scene {
                start: edge[0],
                end: edge[1],
                bits: *bits,
                complexity: if mean > 0.0 {
                    *bits as f64 / (edge[1] - edge[0]) / mean
                } else {
                    0.0
                },
            })
            .collect(),
    )
}

fn token<'a>(line: &'a str, key: &str) -> Option<&'a str> {
    let at = line.find(key)?;
    line[at + key.len()..].split_whitespace().next()
}

fn number(text: &str) -> Option<f64> {
    if !text
        .chars()
        .all(|c| digit_or_dot(c) || matches!(c, '+' | '-' | 'e' | 'E'))
    {
        return None;
    }
    text.parse().ok()
}

pub fn parse_scores(log: &str) -> Vec<SceneScore> {
    let mut scores = Vec::new();
    let mut time = None;
    for line in log.lines() {
        if line.contains("pts_time:") {
            time = token(line, "pts_time:").and_then(number);
            continue;
        }
        if let Some(text) = token(line, "lavfi.scene_score=")
            && let Some(at) = time.take()
            && let Some(score) = number(text)
        {
            scores.push(SceneScore { time: at, score });
        }
    }
    scores
}

pub fn parse_frame_stats(vstats: &str) -> Vec<ProbeFrame> {
    vstats
        .lines()
        .filter_map(|line| {
            if token(line, "out=")? != "1" {
                return None;
            }
            let size = token(line, "f_size=")?;
            if !size.chars().all(digit) {
                return None;
            }
            Some(ProbeFrame {
                size: size.parse().ok()?,
                time: number(token(line, "time=")?)?,
            })
        })
        .collect()
}

pub fn scan_args(path: &str, vstats: &str) -> Vec<String> {
    let graph = format!(
        "[0:v]split=2[a][b];[a]select='gte(scene,{CANDIDATE_FLOOR})',metadata=print[sc];[b]scale=640:-2[enc]"
    );
    args(&[
        "-hide_banner",
        "-loglevel",
        "info",
        "-nostats",
        "-i",
        path,
        "-filter_complex",
        &graph,
        "-map",
        "[sc]",
        "-f",
        "null",
        "-",
        "-map",
        "[enc]",
        "-an",
        "-c:v",
        "libx264",
        "-preset",
        "ultrafast",
        "-crf",
        "23",
        "-vstats_file",
        vstats,
        "-f",
        "null",
        "-",
    ])
}
