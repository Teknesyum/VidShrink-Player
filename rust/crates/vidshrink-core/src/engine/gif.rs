use super::conversion::ConversionPlan;
use crate::media::MediaInfo;
use crate::sayi::yuvarla;

pub const MAX_FPS: i32 = 50;

const LADDER: [(f64, f64, i32); 8] = [
    (f64::INFINITY, 1.0, 256),
    (15.0, 1.0, 128),
    (12.0, 0.85, 128),
    (10.0, 0.7, 64),
    (10.0, 0.55, 64),
    (8.0, 0.45, 32),
    (6.0, 0.35, 32),
    (5.0, 0.25, 16),
];

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GifStep {
    pub fps: f64,
    pub width: i32,
    pub height: i32,
    pub colors: i32,
}

impl GifStep {
    pub fn weight(&self) -> f64 {
        self.fps * f64::from(self.width) * f64::from(self.height) * f64::from(self.colors).log2()
    }

    pub fn plan(&self, plan: &ConversionPlan) -> ConversionPlan {
        ConversionPlan {
            fps: Some(self.fps),
            width: Some(self.width),
            height: Some(self.height),
            gif_colors: Some(self.colors.min(plan.gif_colors.unwrap_or(self.colors))),
            ..plan.clone()
        }
    }
}

pub fn ladder(fps: f64, width: i32, height: i32) -> Vec<GifStep> {
    let mut steps: Vec<GifStep> = Vec::new();
    for (i, (cap, scale, colors)) in LADDER.into_iter().enumerate() {
        let side = |v: i32| {
            if i == 0 {
                v
            } else {
                even(f64::from(v) * scale)
            }
        };
        let step = GifStep {
            fps: fps.min(cap),
            width: side(width),
            height: side(height),
            colors,
        };
        if steps
            .last()
            .is_none_or(|last| step.weight() < last.weight())
        {
            steps.push(step);
        }
    }
    steps
}

pub fn ladder_for(info: &MediaInfo, plan: &ConversionPlan) -> Vec<GifStep> {
    let fps = plan.fps.unwrap_or(info.fps).min(f64::from(MAX_FPS));
    let fps = if fps <= 0.0 { 10.0 } else { fps };
    let (width, height) = match (plan.width, plan.height) {
        (Some(w), Some(h)) => (w, h),
        (None, Some(h)) if info.height > 0 => {
            let half =
                f64::from(info.display_width()) * f64::from(h) / f64::from(info.height) / 2.0;
            (yuvarla(half, 0) as i32 * 2, h)
        }
        _ => (info.display_width(), info.height),
    };
    ladder(fps, width, height)
}

pub fn next_step(
    steps: &[GifStep],
    current: usize,
    measured_bytes: i64,
    target_bytes: i64,
) -> usize {
    let from = steps[current].weight();
    (current + 1..steps.len())
        .find(|i| measured_bytes as f64 * steps[*i].weight() / from <= target_bytes as f64)
        .unwrap_or(steps.len() - 1)
}

pub fn target_for(info: &MediaInfo, container: &str, target_mb: f64) -> Option<i64> {
    (info.is_gif_source() && container == "gif" && target_mb > 0.0)
        .then(|| (target_mb * 1_000_000.0).floor() as i64)
}

fn even(value: f64) -> i32 {
    (yuvarla(value / 2.0, 0) as i32 * 2).max(16)
}
