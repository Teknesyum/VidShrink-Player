use std::path::PathBuf;
use std::time::Duration;

use crate::text::{number, pick};
use serde_json::json;
use vidshrink_core::edit::export::{ExportMode, ExportPlan};
use vidshrink_core::edit::project::EditProjectJob;
use vidshrink_core::sayi::yuvarla;

use crate::exit;

pub(crate) const MODES: [&str; 6] = ["hizli", "akilli", "tam", "fast", "smart", "full"];

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct EditRequest {
    pub input: PathBuf,
    pub output: Option<PathBuf>,
    pub mode: Option<ExportMode>,
    pub drop_metadata: bool,
    pub json: bool,
}

pub fn parse_mode(text: &str) -> Option<ExportMode> {
    let text = text.trim().to_lowercase();
    let index = MODES.iter().position(|m| *m == text)?;
    Some(ExportMode::ALL[index % 3])
}

pub fn mode_name(mode: ExportMode) -> &'static str {
    MODES[mode as usize]
}

pub fn parse(args: &[String]) -> Result<EditRequest, String> {
    let mut args = args.iter();
    let mut request = EditRequest::default();
    let mut input = None;
    while let Some(arg) = args.next() {
        let mut value = || {
            args.next()
                .ok_or_else(|| say!("{arg} bir değer bekliyor", "{arg} needs a value"))
        };
        match arg.as_str() {
            "--cikti" | "--output" | "-o" => request.output = Some(value()?.into()),
            "--kip" | "--mode" => {
                let v = value()?;
                let mode = parse_mode(v).ok_or_else(|| {
                    say!(
                        "bilinmeyen kip: {v}; hizli, akilli ya da tam verin",
                        "unknown mode: {v}; use fast, smart or full"
                    )
                })?;
                request.mode = Some(mode);
            }
            "--meta-yok" | "--no-metadata" => request.drop_metadata = true,
            "--json" => request.json = true,
            other if other.starts_with('-') && other.len() > 1 => {
                return Err(say!(
                    "bilinmeyen seçenek: {other}",
                    "unknown option: {other}"
                ));
            }
            other if input.is_some() => {
                return Err(say!("fazladan girdi: {other}", "unexpected input: {other}"));
            }
            other => input = Some(PathBuf::from(other)),
        }
    }
    request.input = input.ok_or(pick(
        "düzenleyici projesi verilmedi",
        "no editor project given",
    ))?;
    Ok(request)
}

pub fn clock(seconds: f64) -> String {
    let whole = seconds.clamp(0.0, 1e15) as u64;
    let (hours, minutes, rest) = (whole / 3600, whole / 60 % 60, whole % 60);
    if hours > 0 {
        format!("{hours:02}:{minutes:02}:{rest:02}")
    } else {
        format!("{minutes:02}:{rest:02}")
    }
}

pub fn elapsed_text(elapsed: Duration) -> String {
    let seconds = elapsed.as_secs_f64();
    if seconds < 60.0 {
        number(seconds, "0.0") + " s"
    } else {
        clock(seconds)
    }
}

pub fn result_json(
    project: &str,
    job: &EditProjectJob,
    plan: &ExportPlan,
    output_mb: Option<f64>,
    success: bool,
    elapsed: Duration,
) -> String {
    let code = if success { exit::IN_BAND } else { exit::ERROR };
    let result = json!({
        "command": "teslim",
        "project": project,
        "output": plan.output_path,
        "sources": job.sources,
        "clips": job.timeline.clips().len(),
        "requestedMode": plan.requested.name(),
        "effectiveMode": plan.effective.name(),
        "result": {
            "exitCode": code,
            "success": success,
            "outputMb": output_mb.map(|mb| yuvarla(mb, 3)),
            "elapsedSeconds": yuvarla(elapsed.as_secs_f64(), 1),
        },
    });
    format!("{result:#}")
}
