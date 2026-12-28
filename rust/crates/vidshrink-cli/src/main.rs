use std::io::{IsTerminal, Write};
use std::path::{Path, PathBuf, absolute};
use std::process::ExitCode;

use vidshrink_cli::{
    CropMode, Request, USAGE, carried_output, exit, exit_code, parse, unique_output,
};
use vidshrink_core::engine::calculator;
use vidshrink_core::engine::crop;
use vidshrink_core::engine::plan::EncodeMode;
use vidshrink_core::engine::retry::megabytes;
use vidshrink_core::engine::streams::{OutputContainer, extension_of};
use vidshrink_core::sayi::bicim;
use vidshrink_ffmpeg::attempts::{EncodeError, EncodeJob};
use vidshrink_ffmpeg::capabilities::Capabilities;
use vidshrink_ffmpeg::command::EncodeProgress;
use vidshrink_ffmpeg::measure::{MeasureStage, Meter, scene_seconds};
use vidshrink_ffmpeg::probe_media;
use vidshrink_ffmpeg::runner::Runner;
use vidshrink_ffmpeg::tools::{Cancel, Tools};

const SPACE_MULTIPLIER: f64 = 3.0;
const SPACE_BUFFER_MB: f64 = 200.0;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args
        .iter()
        .any(|a| a == "--yardim" || a == "--help" || a == "-h")
    {
        print!("{USAGE}");
        return ExitCode::from(exit::IN_BAND);
    }
    let request = match parse(&args) {
        Ok(request) => request,
        Err(message) => {
            eprintln!("{message}\n\n{USAGE}");
            return ExitCode::from(exit::USAGE);
        }
    };
    let cancel = Cancel::default();
    let on_signal = cancel.clone();
    if let Err(error) = ctrlc::set_handler(move || on_signal.cancel()) {
        eprintln!("Ctrl+C dinlenemiyor: {error}");
    }
    let code = shrink(&request, &cancel).unwrap_or_else(|message| {
        if cancel.is_canceled() {
            eprintln!("iptal edildi");
            exit::CANCELED
        } else {
            eprintln!("hata: {message}");
            exit::ERROR
        }
    });
    ExitCode::from(code)
}

fn free_mb(output: &Path) -> Option<f64> {
    fs4::available_space(output.parent()?).ok().map(megabytes)
}

fn show(progress: &EncodeProgress) {
    let left = progress
        .remaining
        .map_or(String::new(), |r| format!(", kalan {} sn", r.as_secs()));
    eprint!(
        "\r\x1b[K{} %{}{left}",
        progress.stage,
        bicim(progress.fraction * 100.0, "0")
    );
    let _ = std::io::stderr().flush();
}

fn output_path(
    request: &Request,
    input: &Path,
    container: OutputContainer,
) -> std::io::Result<PathBuf> {
    match &request.output {
        Some(path) => Ok(carried_output(&absolute(path)?, container)),
        None => Ok(unique_output(input, extension_of(container), Path::exists)),
    }
}

fn shrink(request: &Request, cancel: &Cancel) -> Result<u8, String> {
    let tools = Tools::locate(None).map_err(|e| e.to_string())?;
    let input = absolute(&request.input).map_err(|e| e.to_string())?;
    let info = probe_media(&tools, &input, false, cancel).map_err(|e| e.to_string())?;
    let capabilities = Capabilities::load(&tools, cancel).map_err(|e| e.to_string())?;
    let mut options = request.plan_options();
    let meter = Meter {
        tools: &tools,
        capabilities: &capabilities,
        cancel,
    };
    if let Some(mode) = request.crop {
        let samples = meter.crop_samples(&info).map_err(|e| e.to_string())?;
        let decide = match mode {
            CropMode::Auto => crop::decide,
            CropMode::Conservative => crop::decide_conservative,
        };
        options.filters.crop = decide(&samples, info.width, info.height);
        match options.filters.crop {
            Some(rect) => println!("siyah kenar kırpılıyor: {rect}"),
            None => println!("kırpılacak siyah kenar bulunamadı"),
        }
    }
    let (profile, scene_seconds) = if request.measure {
        eprintln!("sahneler taranıyor");
        let scenes = meter.scenes(&info).map_err(|e| e.to_string())?;
        let profile = meter
            .profile(&info, &options, scenes.as_deref(), |stage| {
                eprintln!(
                    "{}",
                    match stage {
                        MeasureStage::Probing => "zorluk ölçülüyor",
                        MeasureStage::Calibrating => "kalite ayarlanıyor",
                    }
                );
            })
            .map_err(|e| e.to_string())?;
        (Some(profile), scenes.as_deref().map(scene_seconds))
    } else {
        (None, None)
    };
    let decided = calculator::build(&info, &options, profile.as_ref(), Some(&capabilities))
        .map_err(|e| e.to_string())?;
    let container = decided
        .plan
        .streams
        .as_ref()
        .map_or(OutputContainer::Mp4, |s| s.container);
    let output = output_path(request, &input, container).map_err(|e| e.to_string())?;
    let same = matches!(
        (input.canonicalize(), output.canonicalize()),
        (Ok(a), Ok(b)) if a == b
    );
    if same || input == output {
        eprintln!("çıktı, kaynak dosyanın kendisi olamaz");
        return Ok(exit::USAGE);
    }
    let needed = request.target_mb * SPACE_MULTIPLIER + SPACE_BUFFER_MB;
    if free_mb(&output).is_some_and(|free| free < needed) {
        return Err(format!(
            "diskte en az {} MB boş yer gerekiyor",
            bicim(needed, "0")
        ));
    }
    let plan = decided.plan;
    if plan.mode != EncodeMode::PassThrough {
        println!(
            "plan: {} {}x{} {} fps, {} kb/s",
            plan.codec,
            plan.width,
            plan.height,
            bicim(plan.fps, "0.###"),
            plan.video_bitrate_k
        );
    }
    let terminal = std::io::stderr().is_terminal();
    let mut report = |progress: &EncodeProgress| {
        if terminal {
            show(progress);
        }
    };
    let runner = Runner {
        tools: &tools,
        capabilities: &capabilities,
        cancel,
    };
    let job = EncodeJob {
        scene_seconds: scene_seconds.as_deref(),
        info: &info,
        output: &output,
        target_mb: request.target_mb,
        fill_policy: options.fill_policy,
    };
    let outcome = runner.encode(&job, plan, Some(&mut report), None);
    if terminal {
        eprint!("\r\x1b[K");
    }
    let result = match outcome {
        Ok(delivery) => delivery.result,
        Err(EncodeError::Canceled) => return Err("iptal edildi".into()),
        Err(error) => return Err(error.to_string()),
    };
    for attempt in &result.trace {
        println!(
            "deneme {}: {} MB hedeflendi, {} MB çıktı ({})",
            attempt.number,
            bicim(attempt.aim_mb, "0.##"),
            bicim(attempt.actual_mb, "0.##"),
            attempt.branch
        );
    }
    for option in &result.dropped_options {
        eprintln!("uyarı: {option}");
    }
    if let Some(error) = &result.error {
        eprintln!("hata: {error}");
    }
    if result.success {
        println!(
            "{} ({} MB, hedef {} MB)",
            result.output_path.display(),
            bicim(result.output_mb, "0.##"),
            bicim(request.target_mb, "0.##")
        );
    }
    Ok(exit_code(&result))
}
