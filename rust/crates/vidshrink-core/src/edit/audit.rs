use crate::engine::ticks::Ticks;

use super::silence::SilenceScan;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum AuditKind {
    Silence,
    Black,
    Scene,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AuditEntry {
    pub kind: AuditKind,
    pub start: f64,
    pub end: Option<f64>,
}

pub fn build(scan: Option<&SilenceScan>, scene_cuts: &[f64]) -> Vec<AuditEntry> {
    let mut entries = Vec::new();
    if let Some(scan) = scan {
        for (kind, spans) in [
            (AuditKind::Silence, &scan.silence),
            (AuditKind::Black, &scan.black),
        ] {
            entries.extend(spans.iter().map(|s| AuditEntry {
                kind,
                start: s.start,
                end: Some(s.end),
            }));
        }
    }
    entries.extend(scene_cuts.iter().map(|t| AuditEntry {
        kind: AuditKind::Scene,
        start: *t,
        end: None,
    }));
    entries.sort_by(|a, b| a.start.total_cmp(&b.start).then(a.kind.cmp(&b.kind)));
    entries
}

pub fn line(entry: &AuditEntry, name: &dyn Fn(AuditKind) -> String) -> String {
    let clock = |seconds| Ticks::from_seconds(seconds).ffmpeg();
    let mut text = clock(entry.start);
    if let Some(end) = entry.end {
        text.push_str(" - ");
        text.push_str(&clock(end));
    }
    format!("{text}  {}", name(entry.kind))
}

pub fn text(entries: &[AuditEntry], name: &dyn Fn(AuditKind) -> String) -> String {
    entries
        .iter()
        .map(|entry| line(entry, name) + "\n")
        .collect()
}
