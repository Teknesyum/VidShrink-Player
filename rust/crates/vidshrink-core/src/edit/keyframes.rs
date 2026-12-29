use std::collections::BTreeMap;
use std::ops::Deref;

use super::{seconds, wrapped};
use crate::sayi::yuvarla_uzak;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Ease {
    #[default]
    Linear,
    In,
    Out,
    InOut,
}

impl Ease {
    pub const ALL: [Self; 4] = [Self::Linear, Self::In, Self::Out, Self::InOut];

    pub fn key(self) -> &'static str {
        match self {
            Self::Linear => "linear",
            Self::In => "in",
            Self::Out => "out",
            Self::InOut => "in-out",
        }
    }

    pub fn from_key(key: &str) -> Self {
        Self::ALL
            .into_iter()
            .find(|e| e.key() == key)
            .unwrap_or_default()
    }

    pub fn mirrored(self) -> Self {
        match self {
            Self::In => Self::Out,
            Self::Out => Self::In,
            other => other,
        }
    }

    pub fn shape(self, progress: f64) -> f64 {
        let p = progress.clamp(0.0, 1.0);
        match self {
            Self::Linear => p,
            Self::In => p * p,
            Self::Out => p * (2.0 - p),
            Self::InOut => p * p * (3.0 - 2.0 * p),
        }
    }

    fn expression(self, p: &str) -> String {
        match self {
            Self::Linear => p.to_owned(),
            Self::In => format!("{p}*{p}"),
            Self::Out => format!("{p}*(2-{p})"),
            Self::InOut => format!("{p}*{p}*(3-2*{p})"),
        }
    }
}

pub trait Keyframe: Copy + PartialEq {
    fn offset(&self) -> i64;
    fn ease(&self) -> Ease;
    fn at(self, offset: i64) -> Self;
    fn with_ease(self, ease: Ease) -> Self;
    fn blend(from: Self, to: Self, amount: f64, offset: i64) -> Self;
}

macro_rules! keyframe {
    ($name:ident { $($field:ident),+ }) => {
        #[derive(Debug, Clone, Copy, PartialEq)]
        pub struct $name {
            pub offset: i64,
            $(pub $field: f64,)+
            pub ease: Ease,
        }

        impl Keyframe for $name {
            fn offset(&self) -> i64 {
                self.offset
            }

            fn ease(&self) -> Ease {
                self.ease
            }

            fn at(self, offset: i64) -> Self {
                Self { offset, ..self }
            }

            fn with_ease(self, ease: Ease) -> Self {
                Self { ease, ..self }
            }

            fn blend(from: Self, to: Self, amount: f64, offset: i64) -> Self {
                Self {
                    offset,
                    $($field: from.$field + (to.$field - from.$field) * amount,)+
                    ease: from.ease,
                }
            }
        }
    };
}

keyframe!(VolumeKey { db });
keyframe!(CropKey {
    left,
    top,
    right,
    bottom
});
keyframe!(TransformKey {
    scale,
    offset_x,
    offset_y,
    angle
});

#[derive(Debug, Clone, PartialEq)]
pub struct KeyframeTrack<T>(Vec<T>);

impl<T> Default for KeyframeTrack<T> {
    fn default() -> Self {
        Self(Vec::new())
    }
}

impl<T> Deref for KeyframeTrack<T> {
    type Target = [T];

    fn deref(&self) -> &[T] {
        &self.0
    }
}

impl<T: Keyframe> FromIterator<T> for KeyframeTrack<T> {
    fn from_iter<I: IntoIterator<Item = T>>(keys: I) -> Self {
        let by_offset: BTreeMap<i64, T> = keys
            .into_iter()
            .map(|k| {
                let offset = k.offset().max(0);
                (offset, k.at(offset))
            })
            .collect();
        Self(by_offset.into_values().collect())
    }
}

impl<T: Keyframe> KeyframeTrack<T> {
    pub fn with(&self, key: T) -> Self {
        self.0.iter().copied().chain([key]).collect()
    }

    pub fn map(&self, change: impl Fn(T) -> T) -> Self {
        self.0.iter().copied().map(change).collect()
    }

    pub fn value_at(&self, offset: i64) -> Option<T> {
        let (first, last) = (self.0.first()?, self.0.last()?);
        if offset <= first.offset() {
            return Some(first.at(offset));
        }
        for pair in self.0.windows(2) {
            let (a, b) = (pair[0], pair[1]);
            if offset < b.offset() {
                let progress = (offset - a.offset()) as f64 / (b.offset() - a.offset()) as f64;
                return Some(T::blend(a, b, a.ease().shape(progress), offset));
            }
        }
        Some(last.at(offset))
    }

    pub fn slice(&self, from: i64, to: i64) -> Self {
        let (Some(first), Some(last)) = (self.value_at(from), self.value_at(to)) else {
            return self.clone();
        };
        if to <= from {
            return self.clone();
        }
        let inner = self
            .0
            .iter()
            .filter(|k| k.offset() > from && k.offset() < to)
            .map(|k| k.at(k.offset() - from));
        [first.at(0)]
            .into_iter()
            .chain(inner)
            .chain([last.at(to - from)])
            .collect()
    }

    pub fn scaled(&self, factor: f64) -> Self {
        if factor == 1.0 {
            return self.clone();
        }
        self.map(|k| k.at(yuvarla_uzak(k.offset() as f64 * factor, 0) as i64))
    }

    pub fn mirrored(&self, length: i64) -> Self {
        let count = self.0.len();
        (0..count)
            .map(|i| {
                let ease = self.0[(i + count - 1) % count].ease().mirrored();
                self.0[i]
                    .at((length - self.0[i].offset()).max(0))
                    .with_ease(ease)
            })
            .collect()
    }

    pub fn expression(&self, pick: impl Fn(&T) -> f64, time: &str) -> String {
        let Some(last) = self.0.last() else {
            return wrapped(0.0);
        };
        let t = format!("({time})");
        let mut text = String::new();
        for pair in self.0.windows(2) {
            let (a, b) = (&pair[0], &pair[1]);
            let start = wrapped(seconds(a.offset()));
            let length = wrapped(seconds(b.offset() - a.offset()));
            let value = pick(a);
            let delta = pick(b) - value;
            let mut segment = wrapped(value);
            if delta != 0.0 {
                let p = format!("clip(({t}-{start})/{length},0,1)");
                segment += &format!("+{}*({})", wrapped(delta), a.ease().expression(&p));
            }
            let end = wrapped(seconds(b.offset()));
            text += &format!("if(lt({t},{end}),{segment},");
        }
        text += &wrapped(pick(last));
        text + &")".repeat(self.0.len() - 1)
    }
}
