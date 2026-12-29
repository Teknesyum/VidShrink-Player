use std::collections::BTreeSet;

use super::{ClipEffects, ClipSpeed, ClipTransition, EditError};

pub type Range = (i64, i64);

#[derive(Debug, Clone, PartialEq)]
pub struct EditClip {
    source_start: i64,
    source_end: i64,
    speed: ClipSpeed,
    reversed: bool,
    label: Option<String>,
    pub effects: ClipEffects,
    pub source: usize,
    pub group: Option<i32>,
    pub transition: Option<ClipTransition>,
    pub smooth: bool,
}

impl EditClip {
    pub fn new(
        source_start: i64,
        source_end: i64,
        speed: ClipSpeed,
        reversed: bool,
    ) -> Result<Self, EditError> {
        if source_start < 0 {
            return Err(EditError::ClipStart);
        }
        if source_end <= source_start {
            return Err(EditError::ClipEnd);
        }
        Ok(Self {
            source_start,
            source_end,
            speed,
            reversed,
            label: None,
            effects: ClipEffects::default(),
            source: 0,
            group: None,
            transition: None,
            smooth: false,
        })
    }

    pub fn source_start(&self) -> i64 {
        self.source_start
    }

    pub fn source_end(&self) -> i64 {
        self.source_end
    }

    pub fn speed(&self) -> ClipSpeed {
        self.speed
    }

    pub fn reversed(&self) -> bool {
        self.reversed
    }

    pub fn label(&self) -> Option<&str> {
        self.label.as_deref()
    }

    pub fn set_label(&mut self, label: Option<&str>) {
        self.label = normalize_label(label);
    }

    pub fn source_length(&self) -> i64 {
        self.source_end - self.source_start
    }

    pub fn timeline_length(&self) -> i64 {
        self.offset_after(self.source_length())
    }

    pub fn contains(&self, source: i64) -> bool {
        (self.source_start..self.source_end).contains(&source)
    }

    pub fn to_source(&self, offset: i64) -> Result<i64, EditError> {
        if !(0..self.timeline_length()).contains(&offset) {
            return Err(EditError::OutsideClip);
        }
        let consumed = self.consumed(offset);
        Ok(if self.reversed {
            self.source_end - 1 - consumed
        } else {
            self.source_start + consumed
        })
    }

    pub fn to_offset(&self, source: i64) -> Result<i64, EditError> {
        if !self.contains(source) {
            return Err(EditError::OutsideClip);
        }
        let consumed = if self.reversed {
            self.source_end - 1 - source
        } else {
            source - self.source_start
        };
        Ok(self.offset_after(consumed).min(self.timeline_length() - 1))
    }

    pub fn offsets_of(&self, start: i64, end: i64) -> Option<Range> {
        let from = start.max(self.source_start);
        let to = end.min(self.source_end);
        (to > from).then(|| self.offsets(from, to))
    }

    pub fn with_motion(&self, speed: ClipSpeed, reversed: bool) -> Self {
        let mut clip = Self {
            speed,
            reversed,
            effects: self
                .effects
                .scaled_keys(self.speed.to_f64() / speed.to_f64()),
            ..self.clone()
        };
        if reversed != self.reversed {
            clip.effects = clip.effects.mirrored_keys(clip.timeline_length());
        }
        clip
    }

    pub fn with_range(&self, source_start: i64, source_end: i64) -> Result<Self, EditError> {
        Self::new(source_start, source_end, self.speed, self.reversed)?;
        let mut clip = self.cut(source_start, source_end);
        let skipped = if self.reversed {
            self.source_end - source_end
        } else {
            source_start - self.source_start
        };
        let from = skipped * 100 / self.speed.hundredths();
        clip.effects = clip
            .effects
            .sliced_keys(from, from + clip.timeline_length());
        Ok(clip)
    }

    pub fn split_at(&self, offset: i64) -> Option<(Self, Self)> {
        let consumed = self.consumed(offset);
        if consumed <= 0 || consumed >= self.source_length() {
            return None;
        }
        let cut = self.offset_after(consumed);
        let (mut head, mut tail) = if self.reversed {
            let at = self.source_end - consumed;
            (
                self.cut(at, self.source_end),
                self.cut(self.source_start, at),
            )
        } else {
            let at = self.source_start + consumed;
            (
                self.cut(self.source_start, at),
                self.cut(at, self.source_end),
            )
        };
        head.effects.fade_out = 0;
        head.effects = head.effects.sliced_keys(0, cut);
        tail.effects.fade_in = 0;
        tail.effects = tail.effects.sliced_keys(cut, self.timeline_length());
        tail.transition = None;
        Some((head, tail))
    }

    pub fn without(&self, ranges: &[Range]) -> Vec<Self> {
        self.reshape(ranges, &[], ClipSpeed::NORMAL)
    }

    pub fn reshape(&self, cuts: &[Range], faster: &[Range], factor: ClipSpeed) -> Vec<Self> {
        let fast_speed = self.faster(factor);
        let points: BTreeSet<i64> = cuts
            .iter()
            .chain(faster)
            .flat_map(|(start, end)| [*start, *end])
            .filter(|p| *p > self.source_start && *p < self.source_end)
            .chain([self.source_start, self.source_end])
            .collect();
        let points: Vec<i64> = points.into_iter().collect();
        let mut kept: Vec<(i64, i64, bool)> = Vec::new();
        for pair in points.windows(2) {
            let (from, to) = (pair[0], pair[1]);
            if covers(cuts, from, to) {
                continue;
            }
            let fast = fast_speed != self.speed && covers(faster, from, to);
            match kept.last_mut() {
                Some(last) if last.1 == from && last.2 == fast => last.1 = to,
                _ => kept.push((from, to, fast)),
            }
        }
        if kept == [(self.source_start, self.source_end, false)] {
            return vec![self.clone()];
        }
        if self.reversed {
            kept.reverse();
        }
        let last = kept.len().saturating_sub(1);
        kept.iter()
            .enumerate()
            .map(|(i, &(start, end, fast))| {
                let mut piece = self.cut(start, end);
                if i > 0 {
                    piece.effects.fade_in = 0;
                    piece.transition = None;
                }
                if i < last {
                    piece.effects.fade_out = 0;
                }
                let (from, to) = self.offsets(start, end);
                piece.effects = piece.effects.sliced_keys(from, to);
                if fast {
                    piece.speed = fast_speed;
                    piece.effects = piece
                        .effects
                        .scaled_keys(self.speed.to_f64() / fast_speed.to_f64());
                }
                piece
            })
            .collect()
    }

    pub(crate) fn cut(&self, source_start: i64, source_end: i64) -> Self {
        Self {
            source_start,
            source_end,
            ..self.clone()
        }
    }

    pub(crate) fn with_speed(mut self, speed: ClipSpeed) -> Self {
        self.speed = speed;
        self
    }

    fn faster(&self, factor: ClipSpeed) -> ClipSpeed {
        let product = self.speed.hundredths() * factor.hundredths();
        let (whole, rest) = (product / 100, product % 100);
        let up = rest > 50 || (rest == 50 && whole % 2 == 1);
        ClipSpeed::from_hundredths((whole + i64::from(up)).clamp(1, 10_000)).unwrap_or(self.speed)
    }

    fn offsets(&self, from: i64, to: i64) -> Range {
        if self.reversed {
            (
                self.offset_after(self.source_end - to),
                self.offset_after(self.source_end - from),
            )
        } else {
            (
                self.offset_after(from - self.source_start),
                self.offset_after(to - self.source_start),
            )
        }
    }

    fn consumed(&self, offset: i64) -> i64 {
        offset * self.speed.hundredths() / 100
    }

    fn offset_after(&self, consumed: i64) -> i64 {
        let speed = self.speed.hundredths();
        (consumed * 100 + speed - 1) / speed
    }
}

pub(crate) fn normalize_label(label: Option<&str>) -> Option<String> {
    label
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .map(str::to_owned)
}

fn covers(ranges: &[Range], from: i64, to: i64) -> bool {
    ranges
        .iter()
        .any(|(start, end)| *start <= from && *end >= to)
}
