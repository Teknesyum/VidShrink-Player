use crate::sayi::yuvarla_uzak;
use serde::{Deserialize, Serialize};
use thiserror::Error;

pub const TICKS_PER_SECOND: i64 = 1_000_000;

#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Default,
)]
pub struct EditTime(pub i64);

impl EditTime {
    pub fn from_seconds(seconds: f64) -> Self {
        if !seconds.is_finite() || seconds <= 0.0 {
            return Self(0);
        }
        Self(yuvarla_uzak(seconds * TICKS_PER_SECOND as f64, 0) as i64)
    }

    pub fn to_seconds(self) -> f64 {
        self.0 as f64 / TICKS_PER_SECOND as f64
    }

    pub fn format_tc(self) -> String {
        let total_ms = (self.0.max(0)) / 1000;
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
    pub source_path: String,
    pub label: String,
    pub source_start: EditTime,
    pub source_end: EditTime,
    pub speed: f64,
    pub reversed: bool,
    pub effects: ClipEffects,
}

impl EditClip {
    pub fn source_duration(&self) -> EditTime {
        EditTime((self.source_end.0 - self.source_start.0).max(0))
    }

    pub fn timeline_duration(&self) -> EditTime {
        let spd = self.speed.clamp(0.1, 16.0);
        EditTime(yuvarla_uzak(self.source_duration().0 as f64 / spd, 0) as i64)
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
    #[error("split point is outside clip bounds")]
    InvalidSplit,
    #[error("trim range would leave clip empty")]
    InvalidTrim,
    #[error("cannot delete the last remaining clip")]
    LastClip,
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
        tl.push_clip(source_path, label, EditTime(0), duration);
        tl.undo_stack.clear();
        tl
    }

    pub fn clips(&self) -> &[EditClip] {
        &self.clips
    }

    pub fn clips_mut(&mut self) -> &mut [EditClip] {
        &mut self.clips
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

    pub fn push_clip(
        &mut self,
        source_path: impl Into<String>,
        label: impl Into<String>,
        start: EditTime,
        end: EditTime,
    ) -> u64 {
        self.record_undo();
        let id = self.next_id;
        self.next_id += 1;
        self.clips.push(EditClip {
            id,
            source_path: source_path.into(),
            label: label.into(),
            source_start: start,
            source_end: end,
            speed: 1.0,
            reversed: false,
            effects: ClipEffects::default(),
        });
        id
    }

    pub fn split(&mut self, at: EditTime) -> Result<usize, TimelineError> {
        let Some((idx, offset)) = self.clip_at(at) else {
            return Err(TimelineError::InvalidSplit);
        };
        let min_len = 50_000; // 50 ms minimum clip slice
        let clip_len = self.clips[idx].timeline_duration().0;
        if offset.0 < min_len || clip_len - offset.0 < min_len {
            return Err(TimelineError::InvalidSplit);
        }

        self.record_undo();
        let spd = self.clips[idx].speed.clamp(0.1, 16.0);
        let src_offset = yuvarla_uzak(offset.0 as f64 * spd, 0) as i64;
        let orig = self.clips[idx].clone();
        let split_src = EditTime(
            (orig.source_start.0 + src_offset).clamp(orig.source_start.0, orig.source_end.0),
        );

        let mut left = orig.clone();
        left.source_end = split_src;

        let mut right = orig;
        right.id = self.next_id;
        self.next_id += 1;
        right.source_start = split_src;

        self.clips[idx] = left;
        self.clips.insert(idx + 1, right);
        Ok(idx + 1)
    }

    pub fn trim_head(
        &mut self,
        index: usize,
        delta_timeline: EditTime,
    ) -> Result<(), TimelineError> {
        let clip = self
            .clips
            .get(index)
            .ok_or(TimelineError::InvalidIndex(index))?;
        let spd = clip.speed.clamp(0.1, 16.0);
        let new_start = clip.source_start.0 + yuvarla_uzak(delta_timeline.0 as f64 * spd, 0) as i64;
        if new_start < 0 || clip.source_end.0 - new_start < 50_000 {
            return Err(TimelineError::InvalidTrim);
        }
        self.record_undo();
        self.clips[index].source_start = EditTime(new_start);
        Ok(())
    }

    pub fn trim_tail(
        &mut self,
        index: usize,
        delta_timeline: EditTime,
    ) -> Result<(), TimelineError> {
        let clip = self
            .clips
            .get(index)
            .ok_or(TimelineError::InvalidIndex(index))?;
        let spd = clip.speed.clamp(0.1, 16.0);
        let new_end = clip.source_end.0 + yuvarla_uzak(delta_timeline.0 as f64 * spd, 0) as i64;
        if new_end - clip.source_start.0 < 50_000 {
            return Err(TimelineError::InvalidTrim);
        }
        self.record_undo();
        self.clips[index].source_end = EditTime(new_end);
        Ok(())
    }

    pub fn move_clip(&mut self, from: usize, to: usize) -> Result<(), TimelineError> {
        if from >= self.clips.len() {
            return Err(TimelineError::InvalidIndex(from));
        }
        if to >= self.clips.len() {
            return Err(TimelineError::InvalidIndex(to));
        }
        if from == to {
            return Ok(());
        }
        self.record_undo();
        let item = self.clips.remove(from);
        self.clips.insert(to, item);
        Ok(())
    }

    pub fn delete(&mut self, index: usize) -> Result<(), TimelineError> {
        if index >= self.clips.len() {
            return Err(TimelineError::InvalidIndex(index));
        }
        if self.clips.len() <= 1 {
            return Err(TimelineError::LastClip);
        }
        self.record_undo();
        self.clips.remove(index);
        Ok(())
    }

    pub fn set_speed(&mut self, index: usize, speed: f64) -> Result<(), TimelineError> {
        if index >= self.clips.len() {
            return Err(TimelineError::InvalidIndex(index));
        }
        self.record_undo();
        self.clips[index].speed = speed.clamp(0.25, 8.0);
        Ok(())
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
            tl.trim_head(0, EditTime::from_seconds(1.0)),
            Err(TimelineError::InvalidTrim)
        );
        tl.trim_tail(0, EditTime(-200_000)).unwrap();
        assert_eq!(tl.duration(), EditTime::from_seconds(0.8));
    }
}
