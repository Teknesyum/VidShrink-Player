use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

use crate::text;
use crate::text::pick;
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
fn conflict() -> String {
    pick("--yak, --yak-srt ve --yak-ass'tan yalnız biri, bir kez verilebilir; görüntüye tek altyazı yakılır.", "only one of --yak, --yak-srt and --yak-ass can be given, once; a single subtitle is burned into the picture.").to_owned()
}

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
    say!(
        "altyazı dosyası yok ya da .srt/.ass/.ssa/.vtt değil: {}",
        "the subtitle file is missing or is not .srt/.ass/.ssa/.vtt: {}",
        path.display()
    )
}

fn bad_audio(path: &Path) -> String {
    say!(
        "ses dosyası yok ya da .aac/.ac3/.eac3/.flac/.m4a/.mka/.mp3/.ogg/.opus/.wav/.wma değil: {}",
        "the audio file is missing or is not .aac/.ac3/.eac3/.flac/.m4a/.mka/.mp3/.ogg/.opus/.wav/.wma: {}",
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
                    return Err(conflict());
                }
                let srt = matches!(arg, "--yak-srt" | "--srt-burn");
                let fits = match extension(&path).as_str() {
                    "srt" => srt,
                    "ass" | "ssa" => !srt,
                    _ => false,
                };
                if !fits {
                    return Err(say!(
                        "yakılacak altyazı dosyası --yak-srt için .srt, --yak-ass için .ass ya da .ssa olmalı: {}",
                        "the subtitle to burn must be .srt for --yak-srt, .ass or .ssa for --yak-ass: {}",
                        path.display()
                    ));
                }
                self.burn_file = Some(path);
            }
            "--yak-yazi-tipi" | "--burn-font" => {
                let v = value()?;
                if !is_burn_font_name(v) {
                    return Err(say!(
                        "yazı tipi adında yalnız harf, rakam, boşluk ve - _ . olabilir: {v}",
                        "a font name may hold only letters, digits, spaces and - _ . : {v}"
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
                            say!(
                                "yakılan altyazının boyutu 6 ile 200 arasında tam sayı olmalı: {v}",
                                "the burned subtitle size must be a whole number from 6 to 200: {v}"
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
            return Err(conflict());
        }
        if self.replace_audio && self.audio.is_none() {
            return Err(pick(
                "--ses-degistir için --ses-dosyasi ile bir ses dosyası verin.",
                "--replace-audio needs an audio file: add --audio-file.",
            )
            .into());
        }
        if self.scan && burns {
            return Err(pick("--altyazi-tara yakılacak altyazıyı kendi seçer; --yak, --yak-srt ya da --yak-ass ile birlikte verilemez.", "--subtitle-scan picks the subtitle itself; it cannot be combined with --burn, --yak-srt or --yak-ass.").into());
        }
        let styled = self.font.is_some() || self.size.is_some() || self.boxed;
        if styled && !burns && !self.scan {
            return Err(pick("--yak-yazi-tipi, --yak-boyut ve --yak-kutu yakılan altyazının biçimidir; --yak, --yak-srt, --yak-ass ya da --altyazi-tara da verin.", "--burn-font, --burn-size and --burn-box style the burned subtitle; add --burn, --yak-srt, --yak-ass or --subtitle-scan.").into());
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
        let bytes = std::fs::read(path).map_err(|_| {
            say!(
                "yakılacak altyazı dosyası bulunamadı: {}",
                "the subtitle file to burn was not found: {}",
                path.display()
            )
        })?;
        let copy = Utf8Copy::make(path, &bytes)?;
        filters.burn_file = Some(copy.as_ref().map_or_else(|| full(path), |c| full(&c.path)));
        Ok(copy)
    }
}

fn no_such_burn(number: &str) -> String {
    say!(
        "{number} numarada yakılacak altyazı yok. Numara 1'den sayılır; metin ve resim altyazı (PGS, VOBSUB, DVB) yakılır.",
        "there is no subtitle to burn at number {number}. Numbers start at 1; text and picture subtitles (PGS, VOBSUB, DVB) can be burned."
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
        say!(
            "{}: dosya UTF-8 değil, {} olarak okundu. Harfler yanlış çıkarsa dosyayı UTF-8 olarak kaydedin.",
            "{}: the file is not UTF-8, it was read as {}. If letters come out wrong, save the file as UTF-8.",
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
            SubtitleCharset::Unknown => Err(say!(
                "altyazı dosyasının karakter kodlaması anlaşılamadı; dosyayı UTF-8 olarak kaydedip yeniden deneyin: {}",
                "the character encoding of the subtitle file could not be determined; save it as UTF-8 and try again: {}",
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
                std::fs::write(&copy.path, text).map_err(|e| {
                    say!(
                        "{} yazılamadı: {e}",
                        "{} could not be written: {e}",
                        copy.path.display()
                    )
                })?;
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
            say!("{number}. altyazı zorunlu bayrağı taşıyor; görüntüye yakılıyor.", "subtitle {number} carries the forced flag; it is burned into the picture.")
        }
        ForeignAudioOutcome::Sparse => say!("{number}. altyazıda {} paket var, aynı dildeki en dolu izde {}; görüntüye yakılıyor.", "subtitle {number} has {} packets, the fullest track in the same language has {}; it is burned into the picture.",
            pick.packets, pick.fullest_packets
        ),
        ForeignAudioOutcome::NoSubtitles => {
            text::pick("kaynakta yakılabilir altyazı yok; hiçbir şey yakılmıyor.", "the source has no subtitle that can be burned; nothing is burned.").into()
        }
        ForeignAudioOutcome::NotMeasured => text::pick("altyazı paketleri sayılamadı; iz seçilmedi.", "the subtitle packets could not be counted; no track was chosen.").into(),
        ForeignAudioOutcome::NoCandidate => {
            text::pick("aynı dilde dolu bir izin yanında seyrek iz yok; iz seçilmedi.", "there is no sparse track next to a full one in the same language; no track was chosen.").into()
        }
        ForeignAudioOutcome::Ambiguous => {
            text::pick("birden çok iz yabancı ses izine benziyor; iz seçilmedi. --yak N ile seçin.", "more than one track looks like a foreign-audio track; none was chosen. Pick one with --burn N.").into()
        }
    };
    say!("altyazı taraması: {text}", "subtitle scan: {text}")
}
