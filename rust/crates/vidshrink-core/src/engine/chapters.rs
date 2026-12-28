use serde::{Deserialize, Serialize};

use super::conversion::ConversionPlan;
use super::ticks::{PER_SECOND, Ticks};
use crate::media::MediaInfo;

pub const MIN_GAP: Ticks = Ticks(PER_SECOND);
pub const SHIFTED_START_SECONDS: f64 = 0.001;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChapterEntry {
    pub start: Ticks,
    pub title: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OutputChapter {
    pub start: Ticks,
    pub end: Ticks,
    pub title: String,
}

pub fn carries(container: &str) -> bool {
    matches!(container, "mp4" | "mkv" | "mov")
}

pub fn metadata_path(output_path: &str) -> String {
    format!("{output_path}.bolumler.ffmeta")
}

pub fn for_output(
    entries: &[ChapterEntry],
    duration: Ticks,
    start: Option<Ticks>,
    end: Option<Ticks>,
) -> Vec<OutputChapter> {
    let from = start.unwrap_or_default();
    let length = end.filter(|e| *e < duration).unwrap_or(duration) - from;
    if length <= Ticks::ZERO {
        return Vec::new();
    }
    let mut ordered: Vec<_> = entries.iter().collect();
    ordered.sort_by_key(|c| c.start);
    let mut starts: Vec<(Ticks, &str)> = Vec::new();
    for (i, entry) in ordered.iter().enumerate() {
        if ordered.get(i + 1).is_some_and(|next| next.start <= from) {
            continue;
        }
        let at = (entry.start - from).max(Ticks::ZERO);
        if at > length - MIN_GAP {
            break;
        }
        if starts.last().is_some_and(|last| at - last.0 < MIN_GAP) {
            continue;
        }
        starts.push((at, entry.title.trim()));
    }
    starts
        .iter()
        .enumerate()
        .map(|(i, (at, title))| OutputChapter {
            start: *at,
            end: starts.get(i + 1).map_or(length, |next| next.0),
            title: (*title).to_owned(),
        })
        .collect()
}

pub fn writes(info: &MediaInfo, plan: &ConversionPlan) -> bool {
    carries(&plan.container) && entries(info, plan).is_some()
}

fn entries(info: &MediaInfo, plan: &ConversionPlan) -> Option<Vec<ChapterEntry>> {
    if plan.chapters.is_some() {
        return plan.chapters.clone();
    }
    (info.start_seconds.abs() > SHIFTED_START_SECONDS && !info.chapters.is_empty()).then(|| {
        info.chapters
            .iter()
            .map(|c| ChapterEntry {
                start: Ticks::from_seconds(c.start_seconds),
                title: c.title.clone().unwrap_or_default(),
            })
            .collect()
    })
}

pub fn metadata(info: &MediaInfo, plan: &ConversionPlan) -> Option<String> {
    if !carries(&plan.container) {
        return None;
    }
    let chapters = for_output(
        &entries(info, plan)?,
        Ticks::from_seconds(info.duration_seconds),
        plan.start,
        plan.end,
    );
    (!chapters.is_empty()).then(|| metadata_text(&chapters))
}

pub fn metadata_text(chapters: &[OutputChapter]) -> String {
    let mut text = String::from(";FFMETADATA1\n");
    for chapter in chapters {
        text.push_str(&format!(
            "[CHAPTER]\nTIMEBASE=1/1000\nSTART={}\nEND={}\ntitle={}\n",
            chapter.start.rounded_millis(),
            chapter.end.rounded_millis(),
            escape(&chapter.title)
        ));
    }
    text
}

fn escape(title: &str) -> String {
    let mut text = String::with_capacity(title.len());
    for c in title.chars().filter(|c| *c != '\r') {
        if matches!(c, '=' | ';' | '#' | '\\' | '\n') {
            text.push('\\');
        }
        text.push(c);
    }
    text
}
