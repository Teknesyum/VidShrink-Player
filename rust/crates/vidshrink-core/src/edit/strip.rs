use std::collections::{BTreeMap, BTreeSet};

use super::{EditTimeline, ticks};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StripTile {
    pub time: i64,
    pub source_time: i64,
    pub source: usize,
}

pub type SourceKeyframes = BTreeMap<usize, Vec<i64>>;

pub fn source_ticks(seconds: &[f64]) -> Vec<i64> {
    let sorted: BTreeSet<i64> = seconds
        .iter()
        .filter(|s| s.is_finite() && **s >= 0.0)
        .map(|s| ticks(*s))
        .collect();
    sorted.into_iter().collect()
}

fn lower_bound(sorted: &[i64], value: i64) -> usize {
    sorted.partition_point(|t| *t < value)
}

pub fn keyframes(
    timeline: &EditTimeline,
    source: &[i64],
    view_start: i64,
    view_end: i64,
    source_index: usize,
) -> Vec<i64> {
    let mut result = Vec::new();
    if source.is_empty() || view_end < view_start {
        return result;
    }
    let mut start = 0;
    for clip in timeline.clips() {
        let length = clip.timeline_length();
        let end = start + length;
        if start > view_end {
            break;
        }
        if end > view_start && clip.source == source_index {
            let at = |time: i64| clip.to_source((time - start).clamp(0, length - 1));
            if let (Ok(near), Ok(far)) = (at(view_start), at(view_end)) {
                let slack = (clip.speed().hundredths() + 99) / 100 + 1;
                let low = clip.source_start().max(near.min(far) - slack);
                let high = (clip.source_end() - 1).min(near.max(far) + slack);
                let first = result.len();
                result.extend(
                    source[lower_bound(source, low)..]
                        .iter()
                        .take_while(|t| **t <= high)
                        .filter_map(|t| clip.to_offset(*t).ok())
                        .map(|offset| start + offset)
                        .filter(|time| (view_start..=view_end).contains(time)),
                );
                if clip.reversed() {
                    result[first..].reverse();
                }
            }
        }
        start = end;
    }
    result
}

pub fn thin(times: &[i64], pixels_per_tick: f64, min_spacing: f64) -> Vec<i64> {
    let usable = pixels_per_tick > 0.0 && min_spacing > 0.0;
    let mut kept: Vec<i64> = Vec::with_capacity(times.len());
    for time in times {
        match kept.last() {
            Some(last) if usable && ((time - last) as f64 * pixels_per_tick) < min_spacing => {}
            _ => kept.push(*time),
        }
    }
    kept
}

pub fn tile_step(pixels_per_tick: f64, tile_width: f64) -> i64 {
    let step = tile_width / pixels_per_tick;
    if pixels_per_tick > 0.0 && tile_width > 0.0 && step.is_finite() {
        (step.ceil() as i64).max(1)
    } else {
        0
    }
}

pub fn tiles(timeline: &EditTimeline, view_start: i64, view_end: i64, step: i64) -> Vec<StripTile> {
    let duration = timeline.duration();
    if step <= 0 || duration <= 0 || view_end <= view_start {
        return Vec::new();
    }
    let clips = timeline.clips();
    let end = view_end.min(duration);
    let first = view_start.max(0) / step * step;
    let mut start = 0;
    let mut clip = 0;
    let mut tiles = Vec::new();
    for time in std::iter::successors(Some(first), |t| t.checked_add(step)).take_while(|t| *t < end)
    {
        while clip < clips.len() && time >= start + clips[clip].timeline_length() {
            start += clips[clip].timeline_length();
            clip += 1;
        }
        let Some(current) = clips.get(clip) else {
            break;
        };
        if let Ok(source_time) = current.to_source(time - start) {
            tiles.push(StripTile {
                time,
                source_time,
                source: current.source,
            });
        }
    }
    tiles
}

pub fn all_keyframes(timeline: &EditTimeline, sources: &SourceKeyframes) -> Vec<i64> {
    let times: BTreeSet<i64> = sources
        .iter()
        .flat_map(|(index, ticks)| keyframes(timeline, ticks, 0, timeline.duration(), *index))
        .collect();
    times.into_iter().collect()
}

pub fn neighbor_keyframe(
    times: &[i64],
    playhead: i64,
    forward: bool,
    tolerance: i64,
) -> Option<i64> {
    let at = if forward {
        lower_bound(times, playhead + tolerance + 1)
    } else {
        lower_bound(times, playhead - tolerance).checked_sub(1)?
    };
    times.get(at).copied()
}

pub fn on_keyframe(
    timeline: &EditTimeline,
    sources: &SourceKeyframes,
    playhead: i64,
    tolerance: i64,
) -> bool {
    sources.iter().any(|(index, ticks)| {
        !keyframes(
            timeline,
            ticks,
            playhead - tolerance,
            playhead + tolerance,
            *index,
        )
        .is_empty()
    })
}
