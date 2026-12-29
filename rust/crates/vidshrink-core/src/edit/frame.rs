use std::fmt;

use super::even;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct EditFrame {
    pub num: i32,
    pub den: i32,
}

impl EditFrame {
    pub const MAX_RATIO: f64 = 4.0;
    pub const SOURCE: Self = Self { num: 0, den: 0 };

    pub fn is_source(&self) -> bool {
        self.num <= 0 || self.den <= 0
    }

    pub fn normalized(self) -> Self {
        if !self.is_source() && (1.0 / Self::MAX_RATIO..=Self::MAX_RATIO).contains(&self.ratio()) {
            self
        } else {
            Self::SOURCE
        }
    }

    pub fn size(&self, width: i32, height: i32) -> (i32, i32) {
        let side = (width.min(height) / 2 * 2).max(2);
        let ratio = self.ratio();
        if ratio >= 1.0 {
            (even(f64::from(side) * ratio).max(2), side)
        } else {
            (side, even(f64::from(side) / ratio).max(2))
        }
    }

    fn ratio(&self) -> f64 {
        f64::from(self.num) / f64::from(self.den)
    }
}

impl fmt::Display for EditFrame {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.is_source() {
            f.write_str("source")
        } else {
            write!(f, "{}:{}", self.num, self.den)
        }
    }
}
