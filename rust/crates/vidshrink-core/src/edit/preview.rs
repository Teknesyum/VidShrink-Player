use std::collections::BTreeMap;

use super::{ClipSpeed, EditClip, EditError, EditFrame, EditTimeline, TICKS_PER_SECOND, ticks};

pub const SCHEME: &str = "edl://";
pub const HEADER: &str = "# mpv EDL v0";

#[derive(Debug, Clone, PartialEq)]
pub struct EdlPart {
    pub clip: EditClip,
    pub timeline_start: i64,
    pub edl_start: i64,
    pub head: i64,
    pub tail: i64,
    pub blend: Option<String>,
    pub ratio: i64,
}

impl EdlPart {
    fn rendered(
        length: i64,
        timeline_start: i64,
        edl_start: i64,
        path: &str,
        ratio: i64,
    ) -> Result<Self, EditError> {
        Ok(Self {
            clip: EditClip::new(0, length, ClipSpeed::NORMAL, false)?,
            timeline_start,
            edl_start,
            head: 0,
            tail: 0,
            blend: Some(path.to_owned()),
            ratio,
        })
    }

    pub fn is_blend(&self) -> bool {
        self.blend.is_some()
    }

    pub fn head_consumed(&self) -> i64 {
        self.consumed(self.head)
    }

    pub fn tail_consumed(&self) -> i64 {
        if self.tail == 0 {
            self.clip.source_length()
        } else {
            self.consumed(self.clip.timeline_length() - self.tail)
        }
    }

    pub fn edl_length(&self) -> i64 {
        if self.is_blend() {
            self.clip.source_length()
        } else {
            self.tail_consumed() - self.head_consumed()
        }
    }

    pub fn edl_end(&self) -> i64 {
        self.edl_start + self.edl_length()
    }

    pub fn timeline_length(&self) -> i64 {
        if self.is_blend() {
            self.ratio * self.clip.timeline_length()
        } else {
            self.clip.timeline_length() - self.head - self.tail
        }
    }

    pub fn timeline_end(&self) -> i64 {
        self.timeline_start + self.timeline_length()
    }

    pub fn source_from(&self) -> i64 {
        if self.is_blend() {
            0
        } else if self.clip.reversed() {
            self.clip.source_end() - self.tail_consumed()
        } else {
            self.clip.source_start() + self.head_consumed()
        }
    }

    pub fn contains(&self, edl_time: i64) -> bool {
        (self.edl_start..self.edl_end()).contains(&edl_time)
    }

    fn consumed(&self, offset: i64) -> i64 {
        offset * self.clip.speed().hundredths() / 100
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EdlPatch {
    pub clip: usize,
    pub from: i64,
    pub to: i64,
    pub path: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct EdlPreview {
    sources: Vec<String>,
    frame: EditFrame,
    parts: Vec<EdlPart>,
    timeline_duration: i64,
    edl_duration: i64,
}

impl EdlPreview {
    pub fn new(
        sources: Vec<String>,
        timeline: &EditTimeline,
        blends: &BTreeMap<usize, String>,
        patches: &[EdlPatch],
    ) -> Result<Self, EditError> {
        let clips = timeline.clips();
        if sources.is_empty() {
            return Err(EditError::NoSources);
        }
        if sources.iter().any(String::is_empty) {
            return Err(EditError::Path);
        }
        if clips.is_empty() {
            return Err(EditError::EmptyTimeline);
        }
        if clips.iter().any(|c| c.source >= sources.len()) {
            return Err(EditError::MissingSource);
        }

        let blend_at = |index: usize| -> Result<Option<(&str, i64)>, EditError> {
            let Some(path) = blends.get(&index).filter(|p| !p.is_empty()) else {
                return Ok(None);
            };
            if index >= clips.len() {
                return Ok(None);
            }
            let length = timeline.transition_length(index)?;
            Ok((length > 0).then_some((path.as_str(), length)))
        };

        let mut row = Row::default();
        let mut start = 0;
        for (index, clip) in clips.iter().enumerate() {
            let length = clip.timeline_length();
            let tail = blend_at(index + 1)?.map_or(0, |(_, l)| l);
            let mut cursor = 0;
            if let Some((path, head)) = blend_at(index)? {
                row.push(EdlPart::rendered(head, start - head, row.end, path, 2)?);
                cursor = head;
            }
            for patch in patches_of(patches, index, cursor, length - tail) {
                row.plain(clip, start, cursor, patch.from);
                row.push(EdlPart::rendered(
                    patch.to - patch.from,
                    start + patch.from,
                    row.end,
                    &patch.path,
                    1,
                )?);
                cursor = patch.to;
            }
            row.plain(clip, start, cursor, length - tail);
            start += length;
        }

        Ok(Self {
            sources,
            frame: timeline.frame(),
            parts: row.parts,
            timeline_duration: start,
            edl_duration: row.end,
        })
    }

    pub fn sources(&self) -> &[String] {
        &self.sources
    }

    pub fn frame(&self) -> EditFrame {
        self.frame
    }

    pub fn parts(&self) -> &[EdlPart] {
        &self.parts
    }

    pub fn has_blends(&self) -> bool {
        self.parts.iter().any(EdlPart::is_blend)
    }

    pub fn timeline_duration(&self) -> i64 {
        self.timeline_duration
    }

    pub fn edl_duration(&self) -> i64 {
        self.edl_duration
    }

    pub fn uri(&self) -> String {
        let entries: Vec<String> = self.parts.iter().map(|p| self.entry(p)).collect();
        format!("{SCHEME}{}", entries.join(";"))
    }

    pub fn document(&self) -> String {
        let mut text = format!("{HEADER}\n");
        for part in &self.parts {
            text.push_str(&self.entry(part));
            text.push('\n');
        }
        text
    }

    pub fn part_at_edl(&self, edl_time: i64) -> Result<usize, EditError> {
        if !(0..=self.edl_duration).contains(&edl_time) {
            return Err(EditError::Time);
        }
        self.found(self.parts.iter().position(|p| p.contains(edl_time)))
    }

    pub fn part_at_seconds(&self, seconds: f64) -> Result<usize, EditError> {
        let time = if seconds.is_finite() {
            ticks(seconds)
        } else {
            0
        };
        self.part_at_edl(time.clamp(0, self.edl_duration))
    }

    pub fn part_at_timeline(&self, time: i64) -> Result<usize, EditError> {
        if !(0..=self.timeline_duration).contains(&time) {
            return Err(EditError::Time);
        }
        self.found(self.parts.iter().position(|p| time < p.timeline_end()))
    }

    pub fn to_edl(&self, time: i64) -> Result<i64, EditError> {
        if time == self.timeline_duration {
            return Ok(self.edl_duration);
        }
        let part = &self.parts[self.part_at_timeline(time)?];
        let offset = (time - part.timeline_start).clamp(0, part.timeline_length() - 1);
        if part.is_blend() {
            return Ok(part.edl_start + offset / part.ratio);
        }
        let source = part.clip.to_source(part.head + offset)?;
        Ok(
            (part.edl_start + source - part.source_from())
                .clamp(part.edl_start, part.edl_end() - 1),
        )
    }

    pub fn to_timeline(&self, edl_time: i64) -> Result<i64, EditError> {
        if edl_time == self.edl_duration {
            return Ok(self.timeline_duration);
        }
        let part = &self.parts[self.part_at_edl(edl_time)?];
        let within = (edl_time - part.edl_start).clamp(0, part.edl_length() - 1);
        if part.is_blend() {
            return Ok(part.timeline_start + part.ratio * within);
        }
        let offset = part.clip.to_offset(part.source_from() + within)?;
        Ok(part.timeline_start + (offset - part.head).clamp(0, part.timeline_length() - 1))
    }

    fn found(&self, index: Option<usize>) -> Result<usize, EditError> {
        index
            .or_else(|| self.parts.len().checked_sub(1))
            .ok_or(EditError::Time)
    }

    fn entry(&self, part: &EdlPart) -> String {
        let path = part
            .blend
            .as_deref()
            .unwrap_or(&self.sources[part.clip.source]);
        format!(
            "{},{},{}",
            escape(path),
            exact_seconds(part.source_from()),
            exact_seconds(part.edl_length())
        )
    }
}

#[derive(Default)]
struct Row {
    parts: Vec<EdlPart>,
    end: i64,
}

impl Row {
    fn push(&mut self, part: EdlPart) {
        self.end = part.edl_end();
        self.parts.push(part);
    }

    fn plain(&mut self, clip: &EditClip, start: i64, from: i64, to: i64) {
        let part = EdlPart {
            clip: clip.clone(),
            timeline_start: start + from,
            edl_start: self.end,
            head: from,
            tail: clip.timeline_length() - to,
            blend: None,
            ratio: 2,
        };
        if part.timeline_length() > 0 && part.edl_length() > 0 {
            self.push(part);
        }
    }
}

fn patches_of(patches: &[EdlPatch], clip: usize, from: i64, to: i64) -> Vec<&EdlPatch> {
    let mut found: Vec<&EdlPatch> = patches
        .iter()
        .filter(|p| p.clip == clip && !p.path.is_empty())
        .collect();
    found.sort_by_key(|p| p.from);
    let mut cursor = from;
    found.retain(|p| {
        let fits = p.from >= cursor && p.to <= to && p.to > p.from;
        if fits {
            cursor = p.to;
        }
        fits
    });
    found
}

pub fn escape(value: &str) -> String {
    format!("%{}%{value}", value.len())
}

pub fn exact_seconds(ticks: i64) -> String {
    const DIGITS: i128 = 1_000_000_000;
    let unit = i128::from(TICKS_PER_SECOND);
    let scaled = (i128::from(ticks).abs() * DIGITS + unit / 2) / unit;
    let sign = if ticks < 0 { "-" } else { "" };
    let text = format!("{sign}{}.{:09}", scaled / DIGITS, scaled % DIGITS);
    text.trim_end_matches('0').trim_end_matches('.').to_owned()
}
