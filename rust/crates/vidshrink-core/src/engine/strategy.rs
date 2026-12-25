use super::plan::{CodecPreference, Intent};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum CompressionRegime {
    Light,
    Balanced,
    Aggressive,
    Extreme,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum SpeedMode {
    #[default]
    Quality,
    Fast,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PenaltyWeights {
    pub scale: f64,
    pub fps: f64,
    pub low_fps_surcharge: bool,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RegimeFloors {
    pub min_scale: f64,
    pub min_height: i32,
    pub min_fps: f64,
}

impl CompressionRegime {
    pub fn of(source_mb: f64, target_mb: f64) -> Self {
        let ratio = if target_mb <= 0.0 {
            1.0
        } else {
            source_mb / target_mb
        };
        if ratio < 1.5 {
            Self::Light
        } else if ratio < 6.0 {
            Self::Balanced
        } else if ratio < 30.0 {
            Self::Aggressive
        } else {
            Self::Extreme
        }
    }

    pub fn is_heavy(self) -> bool {
        matches!(self, Self::Aggressive | Self::Extreme)
    }

    pub fn auto_preference(self) -> CodecPreference {
        if self.is_heavy() {
            CodecPreference::MaxCompression
        } else {
            CodecPreference::Compatible
        }
    }

    pub fn allows_resolution_drop(self) -> bool {
        self != Self::Light
    }

    pub fn allows_fps_drop(self) -> bool {
        self.is_heavy()
    }

    pub fn audio_budget_share(self) -> f64 {
        match self {
            Self::Light => 0.30,
            Self::Balanced => 0.25,
            Self::Aggressive => 0.18,
            Self::Extreme => 0.12,
        }
    }

    pub fn penalty_weights(self) -> PenaltyWeights {
        let (scale, fps, low_fps_surcharge) = match self {
            Self::Aggressive => (0.70, 0.70, true),
            Self::Extreme => (0.45, 0.35, false),
            _ => (1.0, 1.0, true),
        };
        PenaltyWeights {
            scale,
            fps,
            low_fps_surcharge,
        }
    }

    pub fn floors(self) -> RegimeFloors {
        let (min_scale, min_height, min_fps) = match self {
            Self::Aggressive => (0.20, 180, 10.0),
            Self::Extreme => (0.12, 120, 6.0),
            _ => (0.25, 240, 12.0),
        };
        RegimeFloors {
            min_scale,
            min_height,
            min_fps,
        }
    }
}

pub fn ratio(source_mb: f64, target_mb: f64) -> f64 {
    if target_mb <= 0.0 {
        1.0
    } else {
        source_mb / target_mb.max(0.001)
    }
}

pub fn transparency_offset(intent: Intent) -> f64 {
    match intent {
        Intent::Archive => -6.0,
        Intent::Sharing => -3.0,
        Intent::SocialMedia => 0.0,
    }
}
