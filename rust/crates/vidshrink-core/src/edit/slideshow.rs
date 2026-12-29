use std::collections::HashSet;

use crate::media::ImageSequence;
use crate::metin::upper;
use crate::sayi::yuvarla;

use super::{ClipTransition, export::paths::file_name, still};

pub const DEFAULT_SECONDS: f64 = 3.0;

#[derive(Debug, Clone, PartialEq, Default)]
pub struct SlidePlan {
    pub seconds: Vec<f64>,
    pub transition_seconds: f64,
}

pub fn fit_seconds(music_seconds: f64, count: usize) -> f64 {
    if count < 1 || !music_seconds.is_finite() || music_seconds <= 0.0 {
        DEFAULT_SECONDS
    } else {
        still::clamp_seconds(music_seconds / count as f64)
    }
}

pub fn order(paths: &[String], path_key: &dyn Fn(&str) -> String) -> Vec<String> {
    let units = |text: &str| text.encode_utf16().collect::<Vec<_>>();
    let mut seen = HashSet::new();
    let mut kept: Vec<String> = paths
        .iter()
        .filter(|path| ImageSequence::is_image(path) && seen.insert(path_key(path)))
        .cloned()
        .collect();
    kept.sort_by_cached_key(|path| (units(&upper(file_name(path))), units(path)));
    kept
}

pub fn plan(count: usize, slide_seconds: f64, transition_seconds: f64, fps: f64) -> SlidePlan {
    if count < 1 {
        return SlidePlan::default();
    }
    let rate = if fps.is_finite() && fps > 0.0 {
        fps
    } else {
        still::FALLBACK_FPS
    };
    let slide = (yuvarla(still::clamp_seconds(slide_seconds) * rate, 0) as i64).max(1);
    let mut cross = 0;
    if count > 1 && transition_seconds.is_finite() && transition_seconds > 0.0 {
        let wanted = transition_seconds
            .min(ClipTransition::MAX_SECONDS)
            .min(slide as f64 / rate / 2.0);
        cross = (wanted * rate).floor() as i64;
        if (cross as f64 / rate) < ClipTransition::MIN_SECONDS {
            cross = 0;
        }
    }
    let half = cross / 2;
    let frames = |i: usize| match i {
        _ if count == 1 => slide,
        0 => slide + cross - half,
        _ if i == count - 1 => slide + half,
        _ => slide + cross,
    };
    SlidePlan {
        seconds: (0..count).map(|i| frames(i) as f64 / rate).collect(),
        transition_seconds: cross as f64 / rate,
    }
}
