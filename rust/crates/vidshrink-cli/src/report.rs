use std::path::Path;
use std::time::Duration;

use crate::text::{number, pick};
use serde_json::{Value, json};
use vidshrink_core::engine::calculator::{PlanResult, QualityTargetBound};
use vidshrink_core::engine::filters::TransposeMode;
use vidshrink_core::engine::options::PlanOptions;
use vidshrink_core::engine::plan::FrameRateMode;
use vidshrink_core::engine::plan::{EncodeMode, EncodePlan};
use vidshrink_core::media::MediaInfo;
use vidshrink_core::sayi::yuvarla;
use vidshrink_ffmpeg::attempts::EncodeResult;
use vidshrink_ffmpeg::quality::{QualityScore, Window};

use crate::exit_code;

pub struct PlanReport<'a> {
    pub command: &'a str,
    pub info: &'a MediaInfo,
    pub options: &'a PlanOptions,
    pub decided: &'a PlanResult,
    pub output: &'a Path,
    pub measured: bool,
    pub quality: Option<(f64, QualityTargetBound)>,
    pub arguments: &'a [String],
    pub command_line: &'a str,
}

fn bound_text(bound: QualityTargetBound) -> &'static str {
    match bound {
        QualityTargetBound::Matched => pick("tutuyor", "met"),
        QualityTargetBound::AboveSourceCeiling => pick(
            "kaynak daha iyisine izin vermiyor",
            "the source allows no better",
        ),
        QualityTargetBound::BelowFloor => {
            pick("bundan küçüğü yazılamıyor", "it cannot be written smaller")
        }
    }
}

impl PlanReport<'_> {
    pub fn json(&self) -> Value {
        let (plan, estimate) = (&self.decided.plan, &self.decided.estimate);
        json!({
            "command": self.command,
            "input": self.info.file_path,
            "output": self.output.to_string_lossy(),
            "measured": self.measured,
            "targetMb": self.options.target_mb,
            "requestedQuality": self.quality.map(|q| q.0),
            "qualityBound": self.quality.map(|q| format!("{:?}", q.1)),
            "source": {
                "sizeMb": yuvarla(self.info.file_size_mb(), 3),
                "durationSeconds": self.info.duration_seconds,
                "width": self.info.width,
                "height": self.info.height,
                "fps": self.info.fps,
                "videoCodec": self.info.video_codec,
            },
            "plan": {
                "codec": plan.codec,
                "mode": format!("{:?}", plan.mode),
                "videoBitrateK": plan.video_bitrate_k,
                "crf": plan.crf,
                "width": plan.width,
                "height": plan.height,
                "fps": plan.fps,
                "preset": plan.preset,
                "audioCodec": plan.audio_codec,
                "audioBitrateK": plan.audio_bitrate_k,
                "reasonCodes": plan
                    .reason_codes
                    .iter()
                    .map(|r| format!("{:?}", r.code))
                    .collect::<Vec<_>>(),
            },
            "estimate": {
                "expectedMb": yuvarla(estimate.expected_mb, 3),
                "lowMb": yuvarla(estimate.low_mb, 3),
                "highMb": yuvarla(estimate.high_mb, 3),
                "predictedQuality": yuvarla(self.decided.predicted_quality, 2),
                "basis": if estimate.measured { "measured" } else { "estimated" },
            },
            "arguments": self.arguments,
            "commandLine": self.command_line,
        })
    }

    pub fn text(&self) -> String {
        let (plan, estimate) = (&self.decided.plan, &self.decided.estimate);
        let mut lines = vec![
            say!(
                "Kaynak:    {}x{}, {} fps, {}, {} MB",
                "Source:    {}x{}, {} fps, {}, {} MB",
                self.info.width,
                self.info.height,
                number(self.info.fps, "0.###"),
                self.info.video_codec,
                number(self.info.file_size_mb(), "0.##")
            ),
            say!("Çıktı:     {}", "Output:    {}", self.output.display()),
        ];
        if let Some((quality, bound)) = self.quality {
            lines.push(say!(
                "Kalite:    {} istendi, {} MB türetildi ({})",
                "Requested: quality {}, {} MB derived ({})",
                number(quality, "0.#"),
                number(self.options.target_mb, "0.##"),
                bound_text(bound)
            ));
        }
        lines.push(format!(
            "Plan:      {} {}x{}, {} fps, {} kb/s, {}",
            plan.codec,
            plan.width,
            plan.height,
            number(plan.fps, "0.###"),
            plan.video_bitrate_k,
            plan.preset
        ));
        match (self.options.frame_rate, self.options.max_fps) {
            (FrameRateMode::Constant, _) => lines.push(say!(
                "Kare hızı: sabit, {} fps",
                "Frame rate: constant, {} fps",
                number(plan.fps, "0.###")
            )),
            (_, Some(fps)) => lines.push(say!(
                "Kare hızı: en çok {} fps, değişken",
                "Frame rate: at most {} fps, variable",
                number(fps, "0.###")
            )),
            _ => {}
        }
        lines.push(say!(
            "Tahmin:    {} MB ({}-{} MB)",
            "Size:      {} MB ({}-{} MB)",
            number(estimate.expected_mb, "0.##"),
            number(estimate.low_mb, "0.##"),
            number(estimate.high_mb, "0.##")
        ));
        lines.push(say!(
            "Öngörü:    {} ({})",
            "Quality:   {} ({})",
            number(self.decided.predicted_quality, "0.#"),
            if estimate.measured {
                pick("ölçüldü", "measured")
            } else {
                pick("tahmin", "estimated")
            }
        ));
        lines.push(say!("Komut:     {}", "Command:   {}", self.command_line));
        lines.join("\n") + "\n"
    }
}

pub fn vmaf_window(
    info: &MediaInfo,
    options: &PlanOptions,
    used: &EncodePlan,
) -> Result<Window, &'static str> {
    let filters = &options.filters;
    if filters.crop.is_some() || options.detected_crop.is_some() || filters.pad.is_some() {
        return Err(pick(
            "görüntü kırpıldı ya da kenar eklendi",
            "the picture was cropped or padded",
        ));
    }
    if filters.transpose != TransposeMode::default() {
        return Err(pick("görüntü döndürüldü", "the picture was rotated"));
    }
    let copied = used.mode == EncodeMode::PassThrough;
    if !copied && (filters.detelecine || (used.fps - info.fps).abs() > 0.01) {
        return Err(pick("kare hızı değişti", "the frame rate changed"));
    }
    match options.trim {
        Some(_) if copied => Err(pick(
            "kesit yeniden kodlanmadan kopyalandı",
            "the range was copied without encoding",
        )),
        Some(trim) => Ok(Window {
            reference_start_seconds: Some(trim.start_seconds),
            test_start_seconds: None,
            duration_seconds: Some(trim.end_seconds - trim.start_seconds),
        }),
        None => Ok(Window::default()),
    }
}

pub fn vmaf_text(score: Option<&QualityScore>) -> String {
    let Some(vmaf) = score.and_then(|s| s.vmaf.as_ref()) else {
        return pick("VMAF:      ölçülmedi", "VMAF:      not measured").into();
    };
    let mut text = format!("VMAF:      {}", number(vmaf.mean, "0.0"));
    if let Some(alignment) = score.map(|s| s.alignment).filter(|a| a.shifted()) {
        text += &say!(
            "\nHizalama: kaynak ve çıktı zaman damgaları {} ms ({} kare) ayrık; kareler sırasına göre eşlendi.",
            "\nAlignment: source and output timestamps are {} ms ({} frames) apart; frames were paired in order.",
            number(alignment.shift_milliseconds(), "0.###"),
            number(alignment.shift_frames(), "0.###")
        );
    }
    text
}

pub fn with_result(
    mut plan: Value,
    result: &EncodeResult,
    elapsed: Duration,
    score: Option<&QualityScore>,
) -> Value {
    let alignment = score.map(|s| s.alignment).filter(|a| a.shifted());
    plan["result"] = json!({
        "exitCode": exit_code(result),
        "success": result.success,
        "output": result.output_path.to_string_lossy(),
        "outputMb": yuvarla(result.output_mb, 3),
        "elapsedSeconds": yuvarla(elapsed.as_secs_f64(), 1),
        "attempts": result.attempts,
        "underBand": result.under_band,
        "ceilingExceeded": result.ceiling_exceeded,
        "overTarget": result.over_target,
        "error": result.error,
        "vmaf": score.and_then(|s| s.vmaf.as_ref()).map(|v| yuvarla(v.mean, 2)),
        "alignment": alignment.map(|a| json!({
            "shiftMs": yuvarla(a.shift_milliseconds(), 3),
            "shiftFrames": yuvarla(a.shift_frames(), 3),
        })),
        "trace": result.trace.iter().map(|a| json!({
            "label": format!("deneme {}", a.number),
            "number": a.number,
            "branch": a.branch,
            "aimMb": yuvarla(a.aim_mb, 3),
            "actualMb": yuvarla(a.actual_mb, 3),
            "videoBitrateK": a.video_bitrate_k,
            "mode": format!("{:?}", a.mode),
            "seconds": yuvarla(a.seconds, 1),
        })).collect::<Vec<_>>(),
        "droppedOptions": result.dropped_options,
    });
    plan
}
