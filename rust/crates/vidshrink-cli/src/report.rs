use std::path::Path;
use std::time::Duration;

use serde_json::{Value, json};
use vidshrink_core::engine::calculator::{PlanResult, QualityTargetBound};
use vidshrink_core::engine::options::PlanOptions;
use vidshrink_core::engine::plan::FrameRateMode;
use vidshrink_core::media::MediaInfo;
use vidshrink_core::sayi::{bicim, yuvarla};
use vidshrink_ffmpeg::attempts::EncodeResult;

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
        QualityTargetBound::Matched => "tutuyor",
        QualityTargetBound::AboveSourceCeiling => "kaynak daha iyisine izin vermiyor",
        QualityTargetBound::BelowFloor => "bundan küçüğü yazılamıyor",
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
            format!(
                "Kaynak:    {}x{}, {} fps, {}, {} MB",
                self.info.width,
                self.info.height,
                bicim(self.info.fps, "0.###"),
                self.info.video_codec,
                bicim(self.info.file_size_mb(), "0.##")
            ),
            format!("Çıktı:     {}", self.output.display()),
        ];
        if let Some((quality, bound)) = self.quality {
            lines.push(format!(
                "Kalite:    {} istendi, {} MB türetildi ({})",
                bicim(quality, "0.#"),
                bicim(self.options.target_mb, "0.##"),
                bound_text(bound)
            ));
        }
        lines.push(format!(
            "Plan:      {} {}x{}, {} fps, {} kb/s, {}",
            plan.codec,
            plan.width,
            plan.height,
            bicim(plan.fps, "0.###"),
            plan.video_bitrate_k,
            plan.preset
        ));
        match (self.options.frame_rate, self.options.max_fps) {
            (FrameRateMode::Constant, _) => lines.push(format!(
                "Kare hızı: sabit, {} fps",
                bicim(plan.fps, "0.###")
            )),
            (_, Some(fps)) => lines.push(format!(
                "Kare hızı: en çok {} fps, değişken",
                bicim(fps, "0.###")
            )),
            _ => {}
        }
        lines.push(format!(
            "Tahmin:    {} MB ({}-{} MB)",
            bicim(estimate.expected_mb, "0.##"),
            bicim(estimate.low_mb, "0.##"),
            bicim(estimate.high_mb, "0.##")
        ));
        lines.push(format!(
            "Öngörü:    {} ({})",
            bicim(self.decided.predicted_quality, "0.#"),
            if estimate.measured {
                "ölçüldü"
            } else {
                "tahmin"
            }
        ));
        lines.push(format!("Komut:     {}", self.command_line));
        lines.join("\n") + "\n"
    }
}

pub fn with_result(mut plan: Value, result: &EncodeResult, elapsed: Duration) -> Value {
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
