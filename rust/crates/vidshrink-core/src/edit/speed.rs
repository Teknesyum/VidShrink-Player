use serde::{Deserialize, Serialize};
use std::fmt;

use super::EditError;

pub const TICKS_PER_SECOND: i64 = 240_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(try_from = "i64", into = "i64")]
pub struct ClipSpeed(i64);

impl ClipSpeed {
    pub const NORMAL: Self = Self(100);
    pub const MIN: Self = Self(1);
    pub const MAX: Self = Self(10_000);
    pub const IDLE: Self = Self(400);

    pub fn from_hundredths(value: i64) -> Option<Self> {
        (Self::MIN.0..=Self::MAX.0)
            .contains(&value)
            .then_some(Self(value))
    }

    pub fn from_f64(value: f64) -> Option<Self> {
        if !value.is_finite() || value <= 0.0 {
            return None;
        }
        let text = format!("{value:.14e}");
        let (mantissa, exponent) = text.split_once('e')?;
        let digits: i64 = mantissa.replace('.', "").parse().ok()?;
        let shift = 12 - exponent.parse::<i64>().ok()?;
        let divisor = 10_i64.checked_pow(u32::try_from(shift).ok()?)?;
        Self::from_hundredths((digits + divisor / 2) / divisor)
    }

    pub fn hundredths(self) -> i64 {
        self.0
    }

    pub fn to_f64(self) -> f64 {
        self.0 as f64 / 100.0
    }
}

impl Default for ClipSpeed {
    fn default() -> Self {
        Self::NORMAL
    }
}

impl TryFrom<i64> for ClipSpeed {
    type Error = EditError;

    fn try_from(value: i64) -> Result<Self, Self::Error> {
        Self::from_hundredths(value).ok_or(EditError::Factor)
    }
}

impl From<ClipSpeed> for i64 {
    fn from(value: ClipSpeed) -> Self {
        value.0
    }
}

impl fmt::Display for ClipSpeed {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(&self.to_f64(), f)
    }
}
