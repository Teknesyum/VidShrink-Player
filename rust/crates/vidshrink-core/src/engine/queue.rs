use std::time::Duration;

use super::codec;
use crate::json::Json;
use crate::sayi::genel;

pub const DEFAULT_PARALLEL: usize = 1;
pub const PARALLEL_CEILING: usize = 4;
pub const HARDWARE_SLOTS: usize = 2;
pub const JOURNAL_VERSION: i32 = 1;
const DAY: Duration = Duration::from_secs(24 * 60 * 60);

pub fn max_parallel(cores: usize) -> usize {
    (cores / 2).clamp(1, PARALLEL_CEILING)
}

pub fn clamp_parallel(requested: usize, cores: usize) -> usize {
    requested.clamp(1, max_parallel(cores))
}

pub fn start_count(pending: usize, running: usize, limit: usize, paused: bool) -> usize {
    if paused {
        0
    } else {
        limit.max(1).saturating_sub(running).min(pending)
    }
}

pub fn drained(pending: usize, running: usize, paused: bool, finished: usize) -> bool {
    pending == 0 && running == 0 && !paused && finished > 0
}

pub fn needs_hardware_slot(encoder: &str) -> bool {
    !encoder.is_empty() && codec::is_hardware(encoder)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QueueStart {
    At,
    After,
}

fn hour_minute(text: &str, max_hour: u64) -> Option<Duration> {
    let (hour, minute) = text.split_once([':', '.'])?;
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    if !digits(hour) || !digits(minute) || minute.len() != 2 {
        return None;
    }
    let hour: u64 = hour.parse().ok().filter(|h| *h <= max_hour)?;
    let minute: u64 = minute.parse().ok().filter(|m| *m < 60)?;
    Some(Duration::from_secs((hour * 60 + minute) * 60))
}

pub fn start_delay(mode: QueueStart, text: &str, since_midnight: Duration) -> Option<Duration> {
    let text = text.trim();
    match mode {
        QueueStart::After => hour_minute(text, 9999)
            .or_else(|| {
                let minutes = text.bytes().all(|b| b.is_ascii_digit()).then_some(text)?;
                let minutes: i32 = minutes.parse().ok()?;
                Some(Duration::from_secs(minutes.unsigned_abs() as u64 * 60))
            })
            .filter(|d| !d.is_zero()),
        QueueStart::At => {
            let target = hour_minute(text, 23)?;
            Some(if target <= since_midnight {
                target + DAY - since_midnight
            } else {
                target - since_midnight
            })
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct JournalJob {
    pub path: String,
    pub target_mb: f64,
    pub ceiling: bool,
    pub options: Option<Json>,
}

pub fn write_journal(jobs: &[JournalJob]) -> String {
    let jobs = jobs
        .iter()
        .map(|job| {
            let mut row = vec![
                ("path".to_owned(), Json::Str(job.path.clone())),
                ("targetMb".to_owned(), Json::Num(genel(job.target_mb))),
                ("ceiling".to_owned(), Json::Bool(job.ceiling)),
            ];
            if let Some(options) = &job.options {
                row.push(("options".to_owned(), options.clone()));
            }
            Json::Obj(row)
        })
        .collect();
    Json::Obj(vec![
        ("version".to_owned(), Json::Num(JOURNAL_VERSION.to_string())),
        ("jobs".to_owned(), Json::Arr(jobs)),
    ])
    .to_indented()
}

pub fn read_journal(text: &str) -> Vec<JournalJob> {
    let Ok(root) = Json::parse(text) else {
        return Vec::new();
    };
    root.get("jobs")
        .and_then(Json::items)
        .unwrap_or_default()
        .iter()
        .filter_map(|row| {
            let path = row.get("path")?.as_str()?;
            let target_mb = row
                .get("targetMb")
                .and_then(Json::as_f64)
                .filter(|t| t.is_finite() && *t > 0.0)
                .unwrap_or(0.0);
            let ceiling = row.get("ceiling").and_then(Json::as_bool).unwrap_or(false);
            (!path.trim().is_empty() && (target_mb > 0.0 || ceiling)).then(|| JournalJob {
                path: path.to_owned(),
                target_mb,
                ceiling,
                options: row.get("options").filter(|o| **o != Json::Null).cloned(),
            })
        })
        .collect()
}
