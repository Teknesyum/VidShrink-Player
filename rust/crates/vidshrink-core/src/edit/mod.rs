pub mod clip;
pub mod color_match;
pub mod effects;
pub mod filters;
pub mod frame;
pub mod grade;
pub mod keyframes;
pub mod lut;
pub mod motion;
pub mod ramp;
pub mod transition;

use thiserror::Error;

pub use crate::timeline::{ClipSpeed, TICKS_PER_SECOND};
pub use clip::EditClip;
pub use effects::ClipEffects;
pub use frame::EditFrame;
pub use keyframes::{CropKey, Ease, Keyframe, KeyframeTrack, TransformKey, VolumeKey};
pub use transition::{ClipTransition, TransitionKind};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum EditError {
    #[error("clip start must not be negative")]
    ClipStart,
    #[error("clip end must be after its start")]
    ClipEnd,
    #[error("speed must be between 0.01 and 100")]
    Speed,
    #[error("time is outside the clip")]
    OutsideClip,
    #[error("transition must be between 0.1 and 5 seconds")]
    TransitionLength,
    #[error("a speed ramp needs at least two slices")]
    RampSlices,
}

pub fn seconds(ticks: i64) -> f64 {
    ticks as f64 / TICKS_PER_SECOND as f64
}

pub fn ticks(seconds: f64) -> i64 {
    crate::sayi::yuvarla_uzak(seconds * TICKS_PER_SECOND as f64, 0) as i64
}

pub(crate) fn number(value: f64) -> String {
    crate::sayi::bicim(value, "0.######")
}

pub(crate) fn wrapped(value: f64) -> String {
    let text = number(value);
    if value < 0.0 {
        format!("({text})")
    } else {
        text
    }
}

pub(crate) fn even(value: f64) -> i32 {
    crate::sayi::yuvarla_uzak(value / 2.0, 0) as i32 * 2
}

pub(crate) fn even_up(value: f64) -> i32 {
    ((value / 2.0 - 1e-9).ceil() as i32 * 2).max(2)
}
