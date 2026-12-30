pub mod ass;
pub mod audio;
pub mod audit;
pub mod auto_split;
pub mod clip;
pub mod color_match;
pub mod cut_list;
pub mod effects;
pub mod export;
pub mod filters;
pub mod frame;
pub mod grade;
pub mod keyframes;
pub mod layer;
pub mod look;
pub mod lut;
pub mod marker;
pub mod motion;
pub mod music;
pub mod peaks;
pub mod preview;
pub mod preview_clip;
pub mod project;
pub mod proxy;
pub mod ramp;
pub mod remux;
pub mod scene_split;
pub mod silence;
pub mod slideshow;
pub mod speed;
pub mod still;
pub mod strip;
pub mod subtitle;
pub mod text;
pub mod text_fonts;
pub mod thumbnail;
pub mod timecode;
pub mod timeline;
pub mod track;
pub mod transition;

use thiserror::Error;

pub use audio::{EditAudioClip, EditAudioKind};
pub use clip::EditClip;
pub use effects::ClipEffects;
pub use frame::EditFrame;
pub use keyframes::{CropKey, Ease, Keyframe, KeyframeTrack, TransformKey, VolumeKey};
pub use layer::VideoLayer;
pub use marker::EditMarker;
pub use music::EditMusic;
pub use speed::{ClipSpeed, TICKS_PER_SECOND};
pub use text::{TextKeyframe, TextLayer, TextMotion};
pub use timeline::{EditState, EditTimeline};
pub use track::{EditTrack, EditTrackState};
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
    #[error("index is outside the list")]
    Index,
    #[error("time is outside the timeline")]
    Time,
    #[error("range is empty or reversed")]
    Range,
    #[error("a speed-up factor must be at least 1")]
    Factor,
    #[error("the shortest piece must be positive")]
    MinPiece,
    #[error("the source list is empty")]
    NoSources,
    #[error("file path is empty")]
    Path,
    #[error("duration must be positive")]
    Duration,
    #[error("start must not be before the timeline")]
    Start,
    #[error("source range is outside the file")]
    SourceRange,
    #[error("level is outside the allowed range")]
    Level,
    #[error("duck depth must be between 3 and 30 dB")]
    DuckDepth,
    #[error("duck release must be between 50 and 3000 ms")]
    DuckRelease,
    #[error("layer scale must be between 0.05 and 1")]
    LayerScale,
    #[error("layer place must be between 0 and 1")]
    LayerPlace,
    #[error("text range is empty or reversed")]
    TextRange,
    #[error("font name is empty")]
    TextFont,
    #[error("text size must be between 1 and 50")]
    TextSize,
    #[error("text color must be 0xRRGGBB")]
    TextColor,
    #[error("text fades are negative or longer than the layer")]
    TextFade,
    #[error("text outline must be between 0 and 50")]
    TextOutline,
    #[error("text shadow must be between 0 and 50")]
    TextShadow,
    #[error("text motions are negative or longer than the layer")]
    TextMotion,
    #[error("text keyframes must be inside the layer, increasing and unique")]
    TextKeyframes,
    #[error("frame size must be positive")]
    FrameSize,
    #[error("the timeline has no clips")]
    EmptyTimeline,
    #[error("a clip points at a missing source")]
    MissingSource,
    #[error("the source has no audio")]
    NoAudio,
    #[error("the export step has no filter graph")]
    MissingGraph,
    #[error("every extra source needs its own stamp")]
    SourceStamps,
    #[error("every clip needs its own output and work folder")]
    TargetCount,
    #[error("frame rate must be between 1 and 240")]
    FrameRate,
    #[error("silence cut options are out of range")]
    SilenceOptions,
    #[error("split value is out of range")]
    SplitValue,
    #[error("color must be #RRGGBB")]
    Color,
    #[error("the clip has no transition")]
    NoTransition,
    #[error("this format cannot be written")]
    ReadOnlyFormat,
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

pub(crate) fn clamp_tenth(value: f64, min: f64, max: f64, fallback: f64) -> f64 {
    if value.is_finite() {
        crate::sayi::yuvarla(value, 1).clamp(min, max)
    } else {
        fallback
    }
}
