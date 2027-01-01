use std::path::{Path, PathBuf};

use crate::text::pick;
use vidshrink_core::engine::watch::{DEFAULT_INTERVAL_TICKS, WatchEvent, WatchEventKind};

use crate::{Request, no_input, parse_options};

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
                .ok_or_else(|| say!("{arg} bir değer bekliyor", "{arg} needs a value"))
        };
        match arg.as_str() {
            "--cikti" | "--output" | "-o" => output = Some(PathBuf::from(value()?)),
            "--aralik" | "--interval" => {
                let v = value()?;
                interval_ticks = parse_interval(v).ok_or_else(|| {
                    say!(
                        "aralık pozitif bir saniye sayısı olmalı: {v}",
                        "the interval must be a positive number of seconds: {v}"
                    )
                })?;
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
                return Err(say!(
                    "izle bu seçeneği almaz: {arg}",
                    "watch does not take this option: {arg}"
                ));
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
        if error == no_input() {
            pick("izlenecek klasör verilmedi", "no folder to watch given").to_owned()
        } else {
            error
        }
    })?;
    shrink.json_line = true;
    Ok(WatchRequest {
        folder: shrink.input.clone(),
        output: output.ok_or(pick(
            "izle bir çıktı klasörü ister: --cikti KLASÖR",
            "watch needs an output folder: --output FOLDER",
        ))?,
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
    say!(
        "durum dosyası yazılamadı: {path}: {reason}. İzleme sürüyor.",
        "the state file could not be written: {path}: {reason}. Watching goes on."
    )
}

pub fn message(event: &WatchEvent) -> String {
    let file = name(&event.path);
    let detail = event.detail.as_deref().unwrap_or("-");
    match event.kind {
        WatchEventKind::Waiting => say!(
            "yazımın bitmesi bekleniyor: {file}",
            "waiting for the file to be written: {file}"
        ),
        WatchEventKind::Processing => say!("küçültülüyor: {file}", "shrinking: {file}"),
        WatchEventKind::Done => say!("bitti: {file} -> {}", "done: {file} -> {}", name(detail)),
        WatchEventKind::Failed => say!(
            "başarısız, not edildi: {file}: {detail}. Sonraki başlatmada bir kez daha denenir.",
            "failed, noted: {file}: {detail}. It is tried once more on the next start."
        ),
        WatchEventKind::Skipped => say!(
            "atlandı, bu izlemenin çıktısı: {file}",
            "skipped, an output of this watch: {file}"
        ),
        WatchEventKind::Changed => {
            say!(
                "dosya küçültülürken değişti; çıktı silindi, yeniden denenecek: {file}",
                "the file changed while it was shrunk; the output was deleted, it will be tried again: {file}"
            )
        }
        WatchEventKind::StateNotSaved => state_not_saved(&event.path, detail),
        WatchEventKind::Stopped => pick(
            "izleme durdu; durum dosyası kaydedildi",
            "watching stopped; the state file was saved",
        )
        .to_owned(),
        WatchEventKind::Collided => say!(
            "atlandı: {file} — {detail} ile ad çakışıyor (harf farkı). Birini yeniden adlandırın.",
            "skipped: {file} — its name collides with {detail} (letter case). Rename one of them."
        ),
    }
}
