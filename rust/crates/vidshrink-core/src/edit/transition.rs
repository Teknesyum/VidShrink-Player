use super::{EditError, ticks};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TransitionKind {
    Dissolve,
    Wipe,
    Slide,
    Iris,
}

impl TransitionKind {
    pub const ALL: [Self; 4] = [Self::Dissolve, Self::Wipe, Self::Slide, Self::Iris];

    pub fn xfade_name(self) -> &'static str {
        match self {
            Self::Dissolve => "fade",
            Self::Wipe => "wipeleft",
            Self::Slide => "slideleft",
            Self::Iris => "circleopen",
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            Self::Dissolve => "dissolve",
            Self::Wipe => "wipe",
            Self::Slide => "slide",
            Self::Iris => "iris",
        }
    }

    pub fn from_key(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|k| k.key() == key)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ClipTransition {
    kind: TransitionKind,
    duration: i64,
}

impl ClipTransition {
    pub const MIN_SECONDS: f64 = 0.1;
    pub const MAX_SECONDS: f64 = 5.0;
    pub const DEFAULT_SECONDS: f64 = 1.0;

    pub fn new(kind: TransitionKind, duration: i64) -> Result<Self, EditError> {
        if (ticks(Self::MIN_SECONDS)..=ticks(Self::MAX_SECONDS)).contains(&duration) {
            Ok(Self { kind, duration })
        } else {
            Err(EditError::TransitionLength)
        }
    }

    pub fn kind(&self) -> TransitionKind {
        self.kind
    }

    pub fn duration(&self) -> i64 {
        self.duration
    }
}
