mod edl;
pub(crate) mod fcpxml;
mod text;

use super::clip::normalize_label;
use super::export::{chapters, paths};
use super::{ClipSpeed, EditClip, EditError, EditTimeline};

const UNTITLED: &str = "VidShrink Player";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CutListFormat {
    Csv,
    Edl,
    YouTube,
    FcpXml,
    Cue,
}

impl CutListFormat {
    pub const ALL: [Self; 5] = [Self::Csv, Self::Edl, Self::YouTube, Self::FcpXml, Self::Cue];

    pub fn of(path: &str) -> Option<Self> {
        match paths::extension(path).to_ascii_lowercase().as_str() {
            ".csv" => Some(Self::Csv),
            ".edl" => Some(Self::Edl),
            ".txt" => Some(Self::YouTube),
            ".xml" => Some(Self::FcpXml),
            ".cue" => Some(Self::Cue),
            _ => None,
        }
    }

    pub fn can_write(self) -> bool {
        self != Self::Cue
    }

    pub fn can_read(self) -> bool {
        matches!(self, Self::Csv | Self::Edl | Self::Cue)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CutListEntry {
    pub start: i64,
    pub end: i64,
    pub label: Option<String>,
    pub speed: ClipSpeed,
    pub reversed: bool,
    pub source: usize,
}

impl CutListEntry {
    fn new(start: i64, end: i64, label: Option<String>) -> Self {
        Self {
            start,
            end,
            label,
            speed: ClipSpeed::NORMAL,
            reversed: false,
            source: 0,
        }
    }

    pub fn to_clip(&self) -> Result<EditClip, EditError> {
        let mut clip = EditClip::new(self.start, self.end, self.speed, self.reversed)?;
        clip.set_label(self.label.as_deref());
        clip.source = self.source;
        Ok(clip)
    }
}

#[derive(Debug, Clone)]
pub struct CutListContext<'a> {
    pub source_paths: &'a [String],
    pub fps: f64,
    pub width: i32,
    pub height: i32,
    pub has_audio: bool,
    pub chapter_title: &'a str,
    pub title: Option<&'a str>,
}

impl<'a> CutListContext<'a> {
    pub fn new(source_paths: &'a [String], fps: f64) -> Self {
        Self {
            source_paths,
            fps,
            width: 0,
            height: 0,
            has_audio: true,
            chapter_title: chapters::DEFAULT_TITLE,
            title: None,
        }
    }

    pub(crate) fn document_title(&self) -> &str {
        self.title.unwrap_or_else(|| {
            self.source_paths.first().map_or(UNTITLED, |path| {
                let name = paths::file_name(path);
                name.rfind('.').map_or(name, |dot| &name[..dot])
            })
        })
    }
}

pub fn entries(timeline: &EditTimeline) -> Vec<CutListEntry> {
    timeline
        .clips()
        .iter()
        .map(|c| CutListEntry {
            start: c.source_start(),
            end: c.source_end(),
            label: c.label().map(str::to_owned),
            speed: c.speed(),
            reversed: c.reversed(),
            source: c.source,
        })
        .collect()
}

pub fn write(
    format: CutListFormat,
    timeline: &EditTimeline,
    context: &CutListContext,
) -> Result<String, EditError> {
    match format {
        CutListFormat::Csv => Ok(text::write_csv(timeline)),
        CutListFormat::Edl => edl::write(timeline, context),
        CutListFormat::YouTube => text::write_youtube(timeline, context.chapter_title),
        CutListFormat::FcpXml => fcpxml::write(timeline, context),
        CutListFormat::Cue => Err(EditError::ReadOnlyFormat),
    }
}

pub fn read(
    format: CutListFormat,
    content: &str,
    fps: f64,
    source_duration: i64,
) -> Option<Vec<CutListEntry>> {
    let raw = match format {
        CutListFormat::Csv => text::read_csv(content),
        CutListFormat::Edl => edl::read(content, fps),
        CutListFormat::Cue => text::read_cue(content),
        CutListFormat::YouTube | CutListFormat::FcpXml => None,
    }?;
    let list: Vec<_> = raw
        .into_iter()
        .filter_map(|entry| {
            let start = entry.start.max(0);
            let end = entry.end.min(source_duration);
            (end > start).then(|| CutListEntry {
                start,
                end,
                label: normalize_label(entry.label.as_deref()),
                ..entry
            })
        })
        .collect();
    (!list.is_empty()).then_some(list)
}

fn lines(text: &str) -> Vec<String> {
    text.replace("\r\n", "\n")
        .split(['\n', '\r'])
        .map(str::to_owned)
        .collect()
}
