use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

use vidshrink_core::engine::filters::{
    BURN_FONT_SIZE_MAX, BURN_FONT_SIZE_MIN, VideoFilterOptions, is_burn_font_name, validate,
};
use vidshrink_core::engine::streams::{ExternalAudio, ExternalSubtitle, language_tag};
use vidshrink_core::media::MediaInfo;
use vidshrink_core::subtitles::charset::{SubtitleCharset, ansi_code_page};
use vidshrink_core::subtitles::foreign_audio::{ForeignAudioOutcome, ForeignAudioPick};

const AUDIO_EXTENSIONS: [&str; 11] = [
    "aac", "ac3", "eac3", "flac", "m4a", "mka", "mp3", "ogg", "opus", "wav", "wma",
];
const CONFLICT: &str = "--yak, --yak-srt ve --yak-ass'tan yalnız biri, bir kez verilebilir; görüntüye tek altyazı yakılır.";

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct External {
    pub subtitles: Vec<PathBuf>,
    pub sidecars: bool,
    pub audio: Option<PathBuf>,
    pub replace_audio: bool,
    pub burn: Option<i32>,
    pub burn_file: Option<PathBuf>,
    pub font: Option<String>,
    pub size: Option<i32>,
    pub boxed: bool,
    pub scan: bool,
}

fn extension(path: &Path) -> String {
    path.extension()
        .map(|e| e.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default()
}

fn subtitle_codec(path: &Path) -> Option<&'static str> {
    match extension(path).as_str() {
        "srt" => Some("subrip"),
        "ass" | "ssa" => Some("ass"),
        "vtt" => Some("webvtt"),
        _ => None,
    }
}

fn is_audio(path: &Path) -> bool {
    AUDIO_EXTENSIONS.contains(&extension(path).as_str())
}

fn language_of(path: &Path) -> Option<String> {
    let stem = path.file_stem()?.to_string_lossy().into_owned();
    let (head, tag) = stem.rsplit_once('.')?;
    if head.is_empty() {
        return None;
    }
    language_tag(tag).map(str::to_owned)
}

fn full(path: &Path) -> String {
    std::path::absolute(path)
        .unwrap_or_else(|_| path.to_path_buf())
        .to_string_lossy()
        .into_owned()
}

fn bad_subtitle(path: &Path) -> String {
    format!(
        "altyazı dosyası yok ya da .srt/.ass/.ssa/.vtt değil: {}",
        path.display()
    )
}

fn bad_audio(path: &Path) -> String {
    format!(
        "ses dosyası yok ya da .aac/.ac3/.eac3/.flac/.m4a/.mka/.mp3/.ogg/.opus/.wav/.wma değil: {}",
        path.display()
    )
}

pub fn subtitle_file(path: &Path) -> Option<ExternalSubtitle> {
    let codec = subtitle_codec(path)?;
    let data = std::fs::metadata(path).ok().filter(|m| m.is_file())?;
    Some(ExternalSubtitle {
        path: full(path),
        codec: codec.into(),
        language: language_of(path),
        bytes: i64::try_from(data.len()).unwrap_or(i64::MAX),
    })
}

pub fn sidecars(input: &Path) -> Vec<ExternalSubtitle> {
    let (Some(folder), Some(stem)) = (input.parent(), input.file_stem()) else {
        return Vec::new();
    };
    let stem = stem.to_string_lossy().to_lowercase();
    let mut found: Vec<PathBuf> = std::fs::read_dir(folder)
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| {
            path.file_stem().is_some_and(|name| {
                let name = name.to_string_lossy().to_lowercase();
                name == stem || name.starts_with(&format!("{stem}."))
            })
        })
        .collect();
    found.sort();
    found
        .iter()
        .filter_map(|path| subtitle_file(path))
        .collect()
}

impl External {
    pub fn parse<'a>(
        &mut self,
        arg: &str,
        value: &mut impl FnMut() -> Result<&'a String, String>,
    ) -> Result<bool, String> {
        match arg {
            "--altyazi" | "--subtitle" => {
                let path = PathBuf::from(value()?);
                if subtitle_codec(&path).is_none() {
                    return Err(bad_subtitle(&path));
                }
                self.subtitles.push(path);
            }
            "--yan-altyazi" | "--sidecar-subtitles" => self.sidecars = true,
            "--ses-dosyasi" | "--audio-file" => {
                let path = PathBuf::from(value()?);
                if !is_audio(&path) {
                    return Err(bad_audio(&path));
                }
                self.audio = Some(path);
            }
            "--ses-degistir" | "--replace-audio" => self.replace_audio = true,
            "--yak" | "--burn" => {
                let v = value()?;
                self.burn = Some(
                    v.trim()
                        .parse()
                        .ok()
                        .filter(|n| *n >= 1)
                        .ok_or_else(|| no_such_burn(v))?,
                );
            }
            "--yak-srt" | "--srt-burn" | "--yak-ass" | "--ssa-burn" => {
                let path = PathBuf::from(value()?);
                if self.burn_file.is_some() {
                    return Err(CONFLICT.into());
                }
                let srt = matches!(arg, "--yak-srt" | "--srt-burn");
                let fits = match extension(&path).as_str() {
                    "srt" => srt,
                    "ass" | "ssa" => !srt,
                    _ => false,
                };
                if !fits {
                    return Err(format!(
                        "yakılacak altyazı dosyası --yak-srt için .srt, --yak-ass için .ass ya da .ssa olmalı: {}",
                        path.display()
                    ));
                }
                self.burn_file = Some(path);
            }
            "--yak-yazi-tipi" | "--burn-font" => {
                let v = value()?;
                if !is_burn_font_name(v) {
                    return Err(format!(
                        "yazı tipi adında yalnız harf, rakam, boşluk ve - _ . olabilir: {v}"
                    ));
                }
                self.font = Some(v.clone());
            }
            "--yak-boyut" | "--burn-size" => {
                let v = value()?;
                self.size = Some(
                    v.trim()
                        .parse()
                        .ok()
                        .filter(|n| (BURN_FONT_SIZE_MIN..=BURN_FONT_SIZE_MAX).contains(n))
                        .ok_or_else(|| {
                            format!(
                                "yakılan altyazının boyutu 6 ile 200 arasında tam sayı olmalı: {v}"
                            )
                        })?,
                );
            }
            "--yak-kutu" | "--burn-box" => self.boxed = true,
            "--altyazi-tara" | "--subtitle-scan" => self.scan = true,
            _ => return Ok(false),
        }
        Ok(true)
    }

    pub fn check(&self) -> Result<(), String> {
        let burns = self.burn.is_some() || self.burn_file.is_some();
        if self.burn.is_some() && self.burn_file.is_some() {
            return Err(CONFLICT.into());
        }
        if self.replace_audio && self.audio.is_none() {
            return Err("--ses-degistir için --ses-dosyasi ile bir ses dosyası verin.".into());
        }
        if self.scan && burns {
            return Err("--altyazi-tara yakılacak altyazıyı kendi seçer; --yak, --yak-srt ya da --yak-ass ile birlikte verilemez.".into());
        }
        let styled = self.font.is_some() || self.size.is_some() || self.boxed;
        if styled && !burns && !self.scan {
            return Err("--yak-yazi-tipi, --yak-boyut ve --yak-kutu yakılan altyazının biçimidir; --yak, --yak-srt, --yak-ass ya da --altyazi-tara da verin.".into());
        }
        Ok(())
    }

    pub fn subtitle_files(&self, input: &Path) -> Result<Vec<ExternalSubtitle>, String> {
        let mut list = self
            .subtitles
            .iter()
            .map(|path| subtitle_file(path).ok_or_else(|| bad_subtitle(path)))
            .collect::<Result<Vec<_>, _>>()?;
        if self.sidecars {
            for side in sidecars(input) {
                let known =
                    |s: &ExternalSubtitle| s.path.to_lowercase() == side.path.to_lowercase();
                if !list.iter().any(known) {
                    list.push(side);
                }
            }
        }
        Ok(list)
    }

    pub fn readable_subtitles(
        &self,
        input: &Path,
    ) -> Result<(Vec<ExternalSubtitle>, Vec<Utf8Copy>), String> {
        let mut list = self.subtitle_files(input)?;
        let mut copies = Vec::new();
        for file in &mut list {
            let source = PathBuf::from(&file.path);
            let bytes = std::fs::read(&source).map_err(|_| bad_subtitle(&source))?;
            if let Some(copy) = Utf8Copy::make(&source, &bytes)? {
                file.path = full(&copy.path);
                copies.push(copy);
            }
        }
        Ok((list, copies))
    }

    pub fn audio_file(&self) -> Result<Option<ExternalAudio>, String> {
        let Some(path) = &self.audio else {
            return Ok(None);
        };
        if !path.is_file() {
            return Err(bad_audio(path));
        }
        Ok(Some(ExternalAudio {
            path: full(path),
            language: language_of(path),
            replace: self.replace_audio,
        }))
    }

    pub fn burn_filters(
        &self,
        info: &MediaInfo,
        filters: &mut VideoFilterOptions,
    ) -> Result<Option<Utf8Copy>, String> {
        if let Some(number) = self.burn {
            let asked = VideoFilterOptions {
                burn_subtitle: Some(number - 1),
                ..VideoFilterOptions::default()
            };
            if !validate(info, &asked).is_empty() {
                return Err(no_such_burn(&number.to_string()));
            }
            filters.burn_subtitle = Some(number - 1);
        }
        filters.burn_font.clone_from(&self.font);
        filters.burn_font_size = self.size;
        filters.burn_box = self.boxed;
        let Some(path) = &self.burn_file else {
            return Ok(None);
        };
        let bytes = std::fs::read(path)
            .map_err(|_| format!("yakılacak altyazı dosyası bulunamadı: {}", path.display()))?;
        let copy = Utf8Copy::make(path, &bytes)?;
        filters.burn_file = Some(copy.as_ref().map_or_else(|| full(path), |c| full(&c.path)));
        Ok(copy)
    }
}

fn no_such_burn(number: &str) -> String {
    format!(
        "{number} numarada yakılacak altyazı yok. Numara 1'den sayılır; metin ve resim altyazı (PGS, VOBSUB, DVB) yakılır."
    )
}

pub fn subtitle_locale(candidates: [String; 3]) -> String {
    candidates
        .into_iter()
        .find(|v| !v.is_empty())
        .filter(|v| !matches!(v.split('.').next(), Some("C" | "POSIX")))
        .unwrap_or_else(|| "tr".into())
}

#[derive(Debug)]
pub struct Utf8Copy {
    source: PathBuf,
    path: PathBuf,
    encoding: String,
}

impl Utf8Copy {
    pub fn note(&self) -> String {
        format!(
            "{}: dosya UTF-8 değil, {} olarak okundu. Harfler yanlış çıkarsa dosyayı UTF-8 olarak kaydedin.",
            self.source.display(),
            self.encoding
        )
    }

    fn make(source: &Path, bytes: &[u8]) -> Result<Option<Self>, String> {
        let locale = subtitle_locale(
            ["LC_ALL", "LC_CTYPE", "LANG"].map(|name| std::env::var(name).unwrap_or_default()),
        );
        match SubtitleCharset::read(bytes, ansi_code_page(&locale)) {
            SubtitleCharset::Utf8 => Ok(None),
            SubtitleCharset::Unknown => Err(format!(
                "altyazı dosyasının karakter kodlaması anlaşılamadı; dosyayı UTF-8 olarak kaydedip yeniden deneyin: {}",
                source.display()
            )),
            SubtitleCharset::Converted { name, text } => {
                static NEXT: AtomicU32 = AtomicU32::new(0);
                let path = std::env::temp_dir().join(format!(
                    "vidshrink_altyazi_{}_{}.{}",
                    std::process::id(),
                    NEXT.fetch_add(1, Ordering::Relaxed),
                    extension(source)
                ));
                let copy = Self {
                    source: source.to_path_buf(),
                    path,
                    encoding: name.into_owned(),
                };
                std::fs::write(&copy.path, text)
                    .map_err(|e| format!("{} yazılamadı: {e}", copy.path.display()))?;
                Ok(Some(copy))
            }
        }
    }
}

impl Drop for Utf8Copy {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.path);
    }
}

pub fn scan_message(pick: &ForeignAudioPick) -> String {
    let number = pick.number.unwrap_or_default();
    let text = match pick.outcome {
        ForeignAudioOutcome::Flagged => {
            format!("{number}. altyazı zorunlu bayrağı taşıyor; görüntüye yakılıyor.")
        }
        ForeignAudioOutcome::Sparse => format!(
            "{number}. altyazıda {} paket var, aynı dildeki en dolu izde {}; görüntüye yakılıyor.",
            pick.packets, pick.fullest_packets
        ),
        ForeignAudioOutcome::NoSubtitles => {
            "kaynakta yakılabilir altyazı yok; hiçbir şey yakılmıyor.".into()
        }
        ForeignAudioOutcome::NotMeasured => "altyazı paketleri sayılamadı; iz seçilmedi.".into(),
        ForeignAudioOutcome::NoCandidate => {
            "aynı dilde dolu bir izin yanında seyrek iz yok; iz seçilmedi.".into()
        }
        ForeignAudioOutcome::Ambiguous => {
            "birden çok iz yabancı ses izine benziyor; iz seçilmedi. --yak N ile seçin.".into()
        }
    };
    format!("altyazı taraması: {text}")
}
