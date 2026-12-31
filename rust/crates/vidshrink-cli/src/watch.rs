use std::path::{Path, PathBuf};

use vidshrink_core::engine::watch::{DEFAULT_INTERVAL_TICKS, WatchEvent, WatchEventKind};

use crate::{NO_INPUT, Request, parse_options};

const LONGEST_INTERVAL: f64 = 86_400.0;
const TICKS_PER_SECOND: f64 = 10_000_000.0;

#[derive(Debug, Clone, PartialEq)]
pub struct WatchRequest {
    pub folder: PathBuf,
    pub output: PathBuf,
    pub interval_ticks: i64,
    pub once: bool,
    pub shrink: Request,
}

fn parse_interval(text: &str) -> Option<i64> {
    let seconds: f64 = text.trim().replace(',', ".").parse().ok()?;
    let valid = seconds > 0.0 && seconds <= LONGEST_INTERVAL;
    valid.then_some((seconds * TICKS_PER_SECOND) as i64)
}

pub fn parse(args: &[String]) -> Result<WatchRequest, String> {
    let mut rest = Vec::new();
    let (mut output, mut once) = (None, false);
    let mut interval_ticks = DEFAULT_INTERVAL_TICKS;
    let mut args = args.iter();
    while let Some(arg) = args.next() {
        let mut value = || {
            args.next()
                .ok_or_else(|| format!("{arg} bir değer bekliyor"))
        };
        match arg.as_str() {
            "--cikti" | "--output" | "-o" => output = Some(PathBuf::from(value()?)),
            "--aralik" | "--interval" => {
                let v = value()?;
                interval_ticks = parse_interval(v)
                    .ok_or_else(|| format!("aralık pozitif bir saniye sayısı olmalı: {v}"))?;
            }
            "--bir-kez" | "--once" => once = true,
            "--kirp"
            | "--crop"
            | "--kirpma-kipi"
            | "--crop-mode"
            | "--tarama"
            | "--scan"
            | "--baslik"
            | "--title"
            | "--ana-icerik"
            | "--main-feature"
            | "--asgari-sure"
            | "--min-duration"
            | "--azami-sure"
            | "--max-duration"
            | "--crf"
            | "--on-ayar"
            | "--preset"
            | "--modul"
            | "--modulus"
            | "--kes"
            | "--cut"
            | "--bolum"
            | "--chapters"
            | "--suzgec"
            | "--filters"
            | "--ses-kodek"
            | "--audio-codec"
            | "--ses-temizle"
            | "--denoise"
            | "--ses-normal"
            | "--loudnorm"
            | "--ses-kazanc"
            | "--gain"
            | "--ses-hizi"
            | "--arate"
            | "--ses-drc"
            | "--drc"
            | "--meta-yok"
            | "--no-metadata"
            | "--altyazi-dil"
            | "--subtitle-lang"
            | "--ilk-altyazi"
            | "--first-subtitle"
            | "--sabit-kare"
            | "--cfr"
            | "--tavan-kare"
            | "--pfr"
            | "--kare-hizi"
            | "--fps"
            | "--altyazi"
            | "--subtitle"
            | "--yan-altyazi"
            | "--sidecar-subtitles"
            | "--ses-dosyasi"
            | "--audio-file"
            | "--ses-degistir"
            | "--replace-audio"
            | "--yak"
            | "--burn"
            | "--yak-srt"
            | "--srt-burn"
            | "--yak-ass"
            | "--ssa-burn"
            | "--yak-yazi-tipi"
            | "--burn-font"
            | "--yak-boyut"
            | "--burn-size"
            | "--yak-kutu"
            | "--burn-box"
            | "--altyazi-tara"
            | "--subtitle-scan" => {
                return Err(format!("izle bu seçeneği almaz: {arg}"));
            }
            "--hedef" | "--target" | "--kodek" | "--codec" | "--kalite" | "--quality"
            | "--oncelik" | "--priority" | "--is-parcacigi" | "--threads" | "--profil"
            | "--profile" | "--profil-dosyasi" | "--preset-file" => {
                rest.push(arg.clone());
                rest.push(value()?.clone());
            }
            _ => rest.push(arg.clone()),
        }
    }
    let mut shrink = parse_options(&rest).map_err(|error| {
        if error == NO_INPUT {
            "izlenecek klasör verilmedi".to_owned()
        } else {
            error
        }
    })?;
    shrink.json_line = true;
    Ok(WatchRequest {
        folder: shrink.input.clone(),
        output: output.ok_or("izle bir çıktı klasörü ister: --cikti KLASÖR")?,
        interval_ticks,
        once,
        shrink,
    })
}

fn name(path: &str) -> String {
    Path::new(path)
        .file_name()
        .map_or_else(|| path.to_owned(), |n| n.to_string_lossy().into_owned())
}

pub fn state_not_saved(path: &str, reason: &str) -> String {
    format!("durum dosyası yazılamadı: {path}: {reason}. İzleme sürüyor.")
}

pub fn message(event: &WatchEvent) -> String {
    let file = name(&event.path);
    let detail = event.detail.as_deref().unwrap_or("-");
    match event.kind {
        WatchEventKind::Waiting => format!("yazımın bitmesi bekleniyor: {file}"),
        WatchEventKind::Processing => format!("küçültülüyor: {file}"),
        WatchEventKind::Done => format!("bitti: {file} -> {}", name(detail)),
        WatchEventKind::Failed => format!(
            "başarısız, not edildi: {file}: {detail}. Sonraki başlatmada bir kez daha denenir."
        ),
        WatchEventKind::Skipped => format!("atlandı, bu izlemenin çıktısı: {file}"),
        WatchEventKind::Changed => {
            format!("dosya küçültülürken değişti; çıktı silindi, yeniden denenecek: {file}")
        }
        WatchEventKind::StateNotSaved => state_not_saved(&event.path, detail),
        WatchEventKind::Stopped => "izleme durdu; durum dosyası kaydedildi".to_owned(),
        WatchEventKind::Collided => format!(
            "atlandı: {file} — {detail} ile ad çakışıyor (harf farkı). Birini yeniden adlandırın."
        ),
    }
}
