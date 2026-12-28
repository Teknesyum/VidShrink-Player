use std::path::Path;

use vidshrink_core::engine::calculator;
use vidshrink_core::engine::complexity::ComplexityProfile;
use vidshrink_core::engine::crop;
use vidshrink_core::engine::options::PlanOptions;
use vidshrink_core::sayi::bicim;
use vidshrink_ffmpeg::capabilities::Capabilities;
use vidshrink_ffmpeg::measure::Meter;
use vidshrink_ffmpeg::probe_media;
use vidshrink_ffmpeg::tools::{Cancel, Tools};

fn s(x: f64) -> String {
    bicim(x, "0.######")
}

fn yaz(ad: &str, p: &ComplexityProfile) {
    println!(
        "{ad} bppf={} ayrinti={} hareket={} sn={} kare={} seviye={} yarilama={} sapma={} parlaklik={} kalibre={}",
        s(p.reference_bppf),
        s(p.detail_exponent),
        s(p.motion_exponent),
        s(p.sampled_seconds),
        p.sampled_frames,
        s(p.level_factor),
        s(p.halving_step),
        s(p.window_bias),
        s(p.mean_luma.unwrap_or(-1.0)),
        if p.calibrated() { "True" } else { "False" }
    );
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [dosya, hedef] = args.as_slice() else {
        return Err("kullanım: olc <video> <hedef-mb>".into());
    };
    let tools = Tools::locate(None)?;
    let cancel = Cancel::default();
    let capabilities = Capabilities::load(&tools, &cancel)?;
    let meter = Meter {
        tools: &tools,
        capabilities: &capabilities,
        cancel: &cancel,
    };
    let info = probe_media(&tools, Path::new(dosya), false, &cancel)?;
    let options = PlanOptions {
        target_mb: hedef.parse()?,
        ..PlanOptions::default()
    };
    let scenes = meter.scenes(&info)?;
    for x in scenes.iter().flatten() {
        println!("sahne {} {} {}", s(x.start), s(x.end), s(x.complexity));
    }
    let kirpma = crop::decide(&meter.crop_samples(&info)?, info.width, info.height);
    println!(
        "kirpma {}",
        kirpma.map_or("yok".to_owned(), |r| r.to_string())
    );
    yaz("yoklama", &meter.complexity(&info, options.speed_mode)?);
    let profile = meter.profile(&info, &options, scenes.as_deref(), |_| {})?;
    yaz("profil", &profile);
    let plan = calculator::build(&info, &options, Some(&profile), Some(&capabilities))?.plan;
    println!(
        "plan {} {}x{}@{} {:?} {}k crf={}",
        plan.codec,
        plan.width,
        plan.height,
        s(plan.fps),
        plan.mode,
        plan.video_bitrate_k,
        plan.crf.map_or(String::new(), |c| c.to_string())
    );
    Ok(())
}
