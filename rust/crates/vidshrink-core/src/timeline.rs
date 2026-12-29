use crate::sayi::yuvarla_uzak;
use serde::{Deserialize, Serialize};
use std::fmt;
use thiserror::Error;

pub const TICKS_PER_SECOND: i64 = 240_000;

const TICKS_PER_MS: i64 = TICKS_PER_SECOND / 1000;

#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Default,
)]
pub struct EditTime(pub i64);

impl EditTime {
    pub fn from_seconds(seconds: f64) -> Self {
        if !seconds.is_finite() {
            return Self(0);
        }
        Self(yuvarla_uzak(seconds * TICKS_PER_SECOND as f64, 0) as i64)
    }

    pub fn to_seconds(self) -> f64 {
        self.0 as f64 / TICKS_PER_SECOND as f64
    }

    pub fn format_tc(self) -> String {
        let total_ms = self.0.max(0) / TICKS_PER_MS;
        let ms = total_ms % 1000;
        let total_s = total_ms / 1000;
        let s = total_s % 60;
        let m = (total_s / 60) % 60;
        let h = total_s / 3600;
        if h > 0 {
            format!("{h:02}:{m:02}:{s:02}.{ms:03}")
        } else {
            format!("{m:02}:{s:02}.{ms:03}")
        }
    }
}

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
    type Error = TimelineError;

    fn try_from(value: i64) -> Result<Self, Self::Error> {
        Self::from_hundredths(value).ok_or(TimelineError::InvalidSpeed)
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

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ClipEffects {
    pub volume: f32,
    pub muted: bool,
    pub brightness: f32,
    pub contrast: f32,
    pub saturation: f32,
    pub temperature: f32,
    pub flip_h: bool,
    pub flip_v: bool,
    pub rotate_deg: i32,
    pub lut_path: Option<String>,
    pub lut_mix: f32,
}

impl Default for ClipEffects {
    fn default() -> Self {
        Self {
            volume: 1.0,
            muted: false,
            brightness: 0.0,
            contrast: 1.0,
            saturation: 1.0,
            temperature: 0.0,
            flip_h: false,
            flip_v: false,
            rotate_deg: 0,
            lut_path: None,
            lut_mix: 1.0,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EditClip {
    pub id: u64,
    pub source: usize,
    pub source_path: String,
    pub label: String,
    pub source_start: EditTime,
    pub source_end: EditTime,
    pub speed: ClipSpeed,
    pub reversed: bool,
    pub effects: ClipEffects,
}

impl EditClip {
    pub fn source_duration(&self) -> EditTime {
        EditTime((self.source_end.0 - self.source_start.0).max(0))
    }

    pub fn timeline_duration(&self) -> EditTime {
        EditTime(self.offset_after(self.source_duration().0))
    }

    pub fn contains(&self, source: EditTime) -> bool {
        source >= self.source_start && source < self.source_end
    }

    pub fn to_source(&self, offset: EditTime) -> Option<EditTime> {
        if offset.0 < 0 || offset >= self.timeline_duration() {
            return None;
        }
        let consumed = self.consumed(offset.0);
        Some(EditTime(if self.reversed {
            self.source_end.0 - 1 - consumed
        } else {
            self.source_start.0 + consumed
        }))
    }

    pub fn to_offset(&self, source: EditTime) -> Option<EditTime> {
        if !self.contains(source) {
            return None;
        }
        let consumed = if self.reversed {
            self.source_end.0 - 1 - source.0
        } else {
            source.0 - self.source_start.0
        };
        Some(EditTime(
            self.offset_after(consumed)
                .min(self.timeline_duration().0 - 1),
        ))
    }

    fn split_at(&self, offset: i64) -> Option<(Self, Self)> {
        let consumed = self.consumed(offset);
        if consumed <= 0 || consumed >= self.source_duration().0 {
            return None;
        }
        let (mut first, mut second) = (self.clone(), self.clone());
        if self.reversed {
            let cut = EditTime(self.source_end.0 - consumed);
            first.source_start = cut;
            second.source_end = cut;
        } else {
            let cut = EditTime(self.source_start.0 + consumed);
            first.source_end = cut;
            second.source_start = cut;
        }
        Some((first, second))
    }

    fn consumed(&self, offset: i64) -> i64 {
        offset * self.speed.0 / 100
    }

    fn offset_after(&self, consumed: i64) -> i64 {
        (consumed * 100 + self.speed.0 - 1) / self.speed.0
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EditMarker {
    pub at: EditTime,
    pub label: String,
}

#[derive(Debug, Error, PartialEq, Eq)]
pub enum TimelineError {
    #[error("clip index out of bounds: {0}")]
    InvalidIndex(usize),
    #[error("time is outside the timeline")]
    InvalidTime,
    #[error("nothing to split at this point")]
    InvalidSplit,
    #[error("clip edge is outside the source or the neighbouring clip")]
    InvalidTrim,
    #[error("speed must be between 0.01 and 100")]
    InvalidSpeed,
    #[error("source duration must be positive")]
    InvalidDuration,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct Snapshot {
    clips: Vec<EditClip>,
    markers: Vec<EditMarker>,
}

#[derive(Debug, Clone)]
pub struct EditTimeline {
    clips: Vec<EditClip>,
    markers: Vec<EditMarker>,
    sources: Vec<EditTime>,
    next_id: u64,
    undo_stack: Vec<Snapshot>,
    redo_stack: Vec<Snapshot>,
}

impl Default for EditTimeline {
    fn default() -> Self {
        Self::new()
    }
}

impl EditTimeline {
    pub fn new() -> Self {
        Self {
            clips: Vec::new(),
            markers: Vec::new(),
            sources: Vec::new(),
            next_id: 1,
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
        }
    }

    pub fn from_source(
        source_path: impl Into<String>,
        label: impl Into<String>,
        duration: EditTime,
    ) -> Self {
        let mut tl = Self::new();
        tl.append(source_path.into(), label.into(), duration);
        tl
    }

    pub fn clips(&self) -> &[EditClip] {
        &self.clips
    }

    pub fn source_duration(&self, source: usize) -> Option<EditTime> {
        self.sources.get(source).copied()
    }

    pub fn markers(&self) -> &[EditMarker] {
        &self.markers
    }

    pub fn can_undo(&self) -> bool {
        !self.undo_stack.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo_stack.is_empty()
    }

    pub fn duration(&self) -> EditTime {
        EditTime(self.clips.iter().map(|c| c.timeline_duration().0).sum())
    }

    pub fn clip_start(&self, index: usize) -> Option<EditTime> {
        if index >= self.clips.len() {
            return None;
        }
        Some(EditTime(
            self.clips[..index]
                .iter()
                .map(|c| c.timeline_duration().0)
                .sum(),
        ))
    }

    pub fn clip_at(&self, time: EditTime) -> Option<(usize, EditTime)> {
        let mut cursor = 0_i64;
        for (i, clip) in self.clips.iter().enumerate() {
            let len = clip.timeline_duration().0;
            if time.0 >= cursor && time.0 < cursor + len {
                return Some((i, EditTime(time.0 - cursor)));
            }
            cursor += len;
        }
        None
    }

    fn record_undo(&mut self) {
        self.undo_stack.push(Snapshot {
            clips: self.clips.clone(),
            markers: self.markers.clone(),
        });
        self.redo_stack.clear();
    }

    fn append(&mut self, source_path: String, label: String, duration: EditTime) -> usize {
        let id = self.take_id();
        let source = self.sources.len();
        self.sources.push(duration);
        self.clips.push(EditClip {
            id,
            source,
            source_path,
            label,
            source_start: EditTime(0),
            source_end: duration,
            speed: ClipSpeed::NORMAL,
            reversed: false,
            effects: ClipEffects::default(),
        });
        source
    }

    fn take_id(&mut self) -> u64 {
        let id = self.next_id;
        self.next_id += 1;
        id
    }

    fn clip(&self, index: usize) -> Result<&EditClip, TimelineError> {
        self.clips
            .get(index)
            .ok_or(TimelineError::InvalidIndex(index))
    }

    fn replace(&mut self, index: usize, after: EditClip) -> bool {
        if self.clips[index] == after {
            return false;
        }
        self.record_undo();
        self.clips[index] = after;
        true
    }

    pub fn add_source(
        &mut self,
        source_path: impl Into<String>,
        label: impl Into<String>,
        duration: EditTime,
    ) -> Result<usize, TimelineError> {
        if duration.0 <= 0 {
            return Err(TimelineError::InvalidDuration);
        }
        self.record_undo();
        Ok(self.append(source_path.into(), label.into(), duration))
    }

    pub fn to_source(&self, time: EditTime) -> Option<(usize, EditTime)> {
        let (index, offset) = self.clip_at(time)?;
        Some((index, self.clips[index].to_source(offset)?))
    }

    pub fn to_timeline(&self, source: usize, at: EditTime) -> Option<EditTime> {
        let mut start = 0;
        for clip in &self.clips {
            if clip.source == source
                && let Some(offset) = clip.to_offset(at)
            {
                return Some(EditTime(start + offset.0));
            }
            start += clip.timeline_duration().0;
        }
        None
    }

    pub fn split(&mut self, at: EditTime) -> Result<usize, TimelineError> {
        if at.0 < 0 || at > self.duration() {
            return Err(TimelineError::InvalidTime);
        }
        let (index, offset) = self.clip_at(at).ok_or(TimelineError::InvalidSplit)?;
        let (first, mut second) = self.clips[index]
            .split_at(offset.0)
            .ok_or(TimelineError::InvalidSplit)?;
        self.record_undo();
        second.id = self.take_id();
        self.clips[index] = first;
        self.clips.insert(index + 1, second);
        Ok(index + 1)
    }

    pub fn trim_edge_range(
        &self,
        index: usize,
        head: bool,
    ) -> Result<(EditTime, EditTime), TimelineError> {
        let clip = self.clip(index)?;
        let neighbor = if head {
            index.checked_sub(1)
        } else {
            Some(index + 1)
        };
        let other = neighbor
            .and_then(|i| self.clips.get(i))
            .filter(|other| other.source == clip.source);
        if head != clip.reversed {
            let min = match other {
                Some(o) if o.source_end <= clip.source_start => o.source_end,
                Some(o) if o.source_start < clip.source_end => clip.source_start,
                _ => EditTime(0),
            };
            return Ok((min, EditTime(clip.source_end.0 - 1)));
        }
        let limit = self
            .source_duration(clip.source)
            .unwrap_or(EditTime(i64::MAX));
        let max = match other {
            Some(o) if o.source_start >= clip.source_end => limit.min(o.source_start),
            Some(o) if o.source_end > clip.source_start => clip.source_end,
            _ => limit,
        };
        let min = EditTime(clip.source_start.0 + 1);
        Ok((min, max.max(min)))
    }

    pub fn trim_edge(
        &mut self,
        index: usize,
        head: bool,
        source_edge: EditTime,
    ) -> Result<bool, TimelineError> {
        let (min, max) = self.trim_edge_range(index, head)?;
        if source_edge < min || source_edge > max {
            return Err(TimelineError::InvalidTrim);
        }
        let mut after = self.clips[index].clone();
        if head != after.reversed {
            after.source_start = source_edge;
        } else {
            after.source_end = source_edge;
        }
        Ok(self.replace(index, after))
    }

    pub fn move_clip(&mut self, from: usize, to: usize) -> Result<bool, TimelineError> {
        self.clip(from)?;
        self.clip(to)?;
        if from == to {
            return Ok(false);
        }
        self.record_undo();
        let item = self.clips.remove(from);
        self.clips.insert(to, item);
        Ok(true)
    }

    pub fn delete(&mut self, index: usize) -> Result<(), TimelineError> {
        self.clip(index)?;
        self.record_undo();
        self.clips.remove(index);
        Ok(())
    }

    pub fn set_speed(&mut self, index: usize, speed: f64) -> Result<bool, TimelineError> {
        let mut after = self.clip(index)?.clone();
        after.speed = ClipSpeed::from_f64(speed.abs()).ok_or(TimelineError::InvalidSpeed)?;
        after.reversed = speed < 0.0;
        Ok(self.replace(index, after))
    }

    pub fn undo(&mut self) -> bool {
        let Some(prev) = self.undo_stack.pop() else {
            return false;
        };
        let curr = Snapshot {
            clips: std::mem::replace(&mut self.clips, prev.clips),
            markers: std::mem::replace(&mut self.markers, prev.markers),
        };
        self.redo_stack.push(curr);
        true
    }

    pub fn redo(&mut self) -> bool {
        let Some(next) = self.redo_stack.pop() else {
            return false;
        };
        let curr = Snapshot {
            clips: std::mem::replace(&mut self.clips, next.clips),
            markers: std::mem::replace(&mut self.markers, next.markers),
        };
        self.undo_stack.push(curr);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn split_move_delete_undo_redo() {
        let mut tl = EditTimeline::from_source("a.mp4", "Klip 1", EditTime::from_seconds(10.0));
        assert_eq!(tl.clips().len(), 1);
        assert_eq!(tl.duration(), EditTime::from_seconds(10.0));

        let right_idx = tl.split(EditTime::from_seconds(4.0)).unwrap();
        assert_eq!(right_idx, 1);
        assert_eq!(tl.clips().len(), 2);
        assert_eq!(
            tl.clips()[0].timeline_duration(),
            EditTime::from_seconds(4.0)
        );
        assert_eq!(
            tl.clips()[1].timeline_duration(),
            EditTime::from_seconds(6.0)
        );

        let first_id = tl.clips()[0].id;
        tl.move_clip(0, 1).unwrap();
        assert_eq!(tl.clips()[1].id, first_id);

        tl.delete(0).unwrap();
        assert_eq!(tl.clips().len(), 1);

        assert!(tl.undo());
        assert_eq!(tl.clips().len(), 2);
        assert!(tl.redo());
        assert_eq!(tl.clips().len(), 1);
    }

    #[test]
    fn trim_rejects_empty_clip() {
        let mut tl = EditTimeline::from_source("a.mp4", "Klip", EditTime::from_seconds(1.0));
        assert_eq!(
            tl.trim_edge(0, true, EditTime::from_seconds(1.0)),
            Err(TimelineError::InvalidTrim)
        );
        assert_eq!(
            tl.trim_edge(0, false, EditTime::from_seconds(0.8)),
            Ok(true)
        );
        assert_eq!(tl.duration(), EditTime::from_seconds(0.8));
    }

    #[test]
    fn timecode_reads_ticks() {
        assert_eq!(
            EditTime::from_seconds(3_723.456).format_tc(),
            "01:02:03.456"
        );
        assert_eq!(EditTime(239_999).format_tc(), "00:00.999");
    }

    #[test]
    fn empty_source_has_no_editable_point() {
        let mut tl = EditTimeline::from_source("", "Ana Klip", EditTime(0));
        assert_eq!(tl.split(EditTime(0)), Err(TimelineError::InvalidSplit));
        assert_eq!(tl.duration(), EditTime(0));
        assert_eq!(
            tl.add_source("", "", EditTime(0)),
            Err(TimelineError::InvalidDuration)
        );
        assert!(!tl.can_undo());
    }
}
