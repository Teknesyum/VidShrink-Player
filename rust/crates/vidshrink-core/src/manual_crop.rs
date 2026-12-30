use serde::{Deserialize, Serialize};

use crate::engine::filters::CropRect;
use crate::sayi::yuvarla;

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CropFraction {
    pub left: f64,
    pub top: f64,
    pub right: f64,
    pub bottom: f64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ContentArea {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

impl ContentArea {
    pub fn fraction(&self, x: f64, y: f64) -> (f64, f64) {
        if self.width <= 0.0 || self.height <= 0.0 {
            return (0.0, 0.0);
        }
        (
            ((x - self.x) / self.width).clamp(0.0, 1.0),
            ((y - self.y) / self.height).clamp(0.0, 1.0),
        )
    }
}

impl CropFraction {
    pub const FULL: Self = Self {
        left: 0.0,
        top: 0.0,
        right: 1.0,
        bottom: 1.0,
    };

    pub fn width(&self) -> f64 {
        self.right - self.left
    }

    pub fn height(&self) -> f64 {
        self.bottom - self.top
    }

    pub fn from_points(a: (f64, f64), b: (f64, f64)) -> Self {
        Self {
            left: a.0.min(b.0).clamp(0.0, 1.0),
            top: a.1.min(b.1).clamp(0.0, 1.0),
            right: a.0.max(b.0).clamp(0.0, 1.0),
            bottom: a.1.max(b.1).clamp(0.0, 1.0),
        }
    }

    pub fn from_screen(a: (f64, f64), b: (f64, f64), area: &ContentArea) -> Self {
        Self::from_points(area.fraction(a.0, a.1), area.fraction(b.0, b.1))
    }

    pub fn moved(&self, dx: f64, dy: f64) -> Self {
        let (width, height) = (self.width(), self.height());
        let left = (self.left + dx).min(1.0 - width).max(0.0);
        let top = (self.top + dy).min(1.0 - height).max(0.0);
        Self {
            left,
            top,
            right: left + width,
            bottom: top + height,
        }
    }

    pub fn to_source(&self, width: i32, height: i32) -> Option<CropRect> {
        if width < 2 || height < 2 || *self == Self::FULL {
            return None;
        }
        let (x, w) = axis(self.left, self.right, width);
        let (y, h) = axis(self.top, self.bottom, height);
        (w != width || h != height).then_some(CropRect {
            width: w,
            height: h,
            x,
            y,
        })
    }
}

fn axis(start: f64, end: f64, length: i32) -> (i32, i32) {
    let at = |fraction: f64| yuvarla(fraction.clamp(0.0, 1.0) * f64::from(length), 0) as i32;
    let begin = even(at(start));
    let size = even(at(end) - begin).clamp(2, even(length));
    if begin + size > length {
        (even(length - size), size)
    } else {
        (begin, size)
    }
}

fn even(n: i32) -> i32 {
    n - (n & 1)
}
