use serde::{Deserialize, Serialize};

use crate::sayi::yuvarla_uzak;

pub const PER_SECOND: i64 = 10_000_000;

#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default, Serialize, Deserialize,
)]
#[serde(transparent)]
pub struct Ticks(pub i64);

impl Ticks {
    pub const ZERO: Self = Self(0);

    pub fn from_seconds(seconds: f64) -> Self {
        Self((seconds * PER_SECOND as f64) as i64)
    }

    pub fn seconds(self) -> f64 {
        self.0 as f64 / PER_SECOND as f64
    }

    pub fn rounded_millis(self) -> i64 {
        yuvarla_uzak(self.0 as f64 / 10_000.0, 0) as i64
    }

    pub fn ffmpeg(self) -> String {
        let millis = self.0.max(0) / 10_000;
        format!(
            "{:02}:{:02}:{:02}.{:03}",
            millis / 3_600_000 % 24,
            millis / 60_000 % 60,
            millis / 1000 % 60,
            millis % 1000
        )
    }
}

impl std::ops::Sub for Ticks {
    type Output = Self;

    fn sub(self, other: Self) -> Self {
        Self(self.0 - other.0)
    }
}
