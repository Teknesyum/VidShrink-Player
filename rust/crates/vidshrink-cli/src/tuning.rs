use crate::text::pick;
use vidshrink_core::engine::arguments::is_known_preset;
use vidshrink_core::engine::filters::{self, VideoFilterOptions};
use vidshrink_core::engine::options::PlanOptions;
use vidshrink_core::engine::plan::{AudioCodecChoice, EncodePriority, FrameRateMode};
use vidshrink_core::engine::streams::SAMPLE_RATES;
use vidshrink_core::engine::trim::TrimWindow;
use vidshrink_core::media::MediaInfo;

use crate::convert::{Moment, parse_range};

type Range = (Moment, Option<Moment>);

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Tuning {
    pub quality: Option<f64>,
    pub crf: Option<f64>,
    pub preset: Option<String>,
    pub modulus: Option<i32>,
    pub cut: Option<Range>,
    pub chapters: Option<(usize, usize)>,
    pub filters: VideoFilterOptions,
    pub audio_codec: Option<AudioCodecChoice>,
    pub denoise: bool,
    pub loudnorm: bool,
    pub gain_db: Option<f64>,
    pub sample_rate: Option<i32>,
    pub drc: Option<f64>,
    pub drop_metadata: bool,
    pub subtitle_languages: Vec<String>,
    pub first_subtitle: bool,
    pub constant_rate: bool,
    pub peak_rate: bool,
    pub fps: Option<f64>,
    pub priority: EncodePriority,
    pub threads: Option<i32>,
}

fn number(text: &str, min: f64, max: f64) -> Option<f64> {
    let value: f64 = text.trim().replace(',', ".").parse().ok()?;
    (min..=max).contains(&value).then_some(value)
}

fn chapters(text: &str) -> Option<(usize, usize)> {
    let one = |t: &str| t.trim().parse::<usize>().ok().filter(|n| *n >= 1);
    let (from, to) = match text.split_once('-') {
        Some((a, b)) => (one(a)?, one(b)?),
        None => (one(text)?, one(text)?),
    };
    (to >= from).then_some((from, to))
}

fn sample_rate(text: &str) -> Option<Option<i32>> {
    if text.trim().eq_ignore_ascii_case("auto") || text.trim().eq_ignore_ascii_case("otomatik") {
        return Some(None);
    }
    let value = number(text, 1.0, 1_000_000.0)?;
    let hz = if value < 1000.0 {
        value * 1000.0
    } else {
        value
    };
    SAMPLE_RATES
        .into_iter()
        .find(|rate| (f64::from(*rate) - hz).abs() < 0.5)
        .map(Some)
}

fn languages(text: &str) -> Option<Vec<String>> {
    text.split(',')
        .map(|part| {
            let code = part.trim().to_ascii_lowercase();
            ((2..=3).contains(&code.len()) && code.bytes().all(|b| b.is_ascii_lowercase()))
                .then_some(code)
        })
        .collect()
}

impl Tuning {
    pub fn parse<'a>(
        &mut self,
        arg: &str,
        value: &mut impl FnMut() -> Result<&'a String, String>,
    ) -> Result<bool, String> {
        match arg {
            "--kalite" | "--quality" => {
                let v = value()?;
                self.quality = Some(number(v, 1.0, 100.0).ok_or_else(|| {
                    say!(
                        "kalite 1 ile 100 arasında bir sayı olmalı: {v}",
                        "quality must be a number from 1 to 100: {v}"
                    )
                })?);
            }
            "--crf" => {
                let v = value()?;
                self.crf = Some(number(v, 0.0, 63.0).ok_or_else(|| {
                    say!(
                        "CRF 0 ile 63 arasında bir sayı olmalı: {v}",
                        "CRF must be a number from 0 to 63: {v}"
                    )
                })?);
            }
            "--on-ayar" | "--preset" => {
                let v = value()?.trim().to_ascii_lowercase();
                if !is_known_preset(&v) {
                    return Err(say!(
                        "bilinmeyen ön ayar: {v}. Seçilen kodeğe ait bir ön ayar adı yazın.",
                        "unknown preset: {v}. Give a preset name that belongs to the chosen codec."
                    ));
                }
                self.preset = Some(v);
            }
            "--modul" | "--modulus" => {
                let v = value()?;
                self.modulus = Some(
                    v.trim()
                        .parse()
                        .ok()
                        .filter(|n| [2, 4, 8, 16].contains(n))
                        .ok_or_else(|| {
                            say!(
                                "ölçek çarpanı 2, 4, 8 ya da 16 olmalı: {v}",
                                "the modulus must be 2, 4, 8 or 16: {v}"
                            )
                        })?,
                );
            }
            "--kes" | "--cut" => {
                let v = value()?;
                self.cut = Some(parse_range(v).ok_or_else(|| {
                    say!(
                        "kesit değil: {v}. Örnekler: 10-40, 0:10-0:40, 90-.",
                        "not a range: {v}. Examples: 10-40, 0:10-0:40, 90-."
                    )
                })?);
            }
            "--bolum" | "--chapters" => {
                let v = value()?;
                self.chapters = Some(chapters(v).ok_or_else(|| bad_chapter(v))?);
            }
            "--suzgec" | "--filters" => {
                self.filters = filters::parse_options(value()?).map_err(|item| {
                    say!(
                        "tanınmayan süzgeç seçeneği: {item}",
                        "unknown filter option: {item}"
                    )
                })?;
            }
            "--ses-kodek" | "--audio-codec" => {
                let v = value()?;
                self.audio_codec = Some(match v.trim().to_ascii_lowercase().as_str() {
                    "aac" => AudioCodecChoice::Aac,
                    "ac3" => AudioCodecChoice::Ac3,
                    "eac3" => AudioCodecChoice::Eac3,
                    "flac" => AudioCodecChoice::Flac,
                    _ => {
                        return Err(say!(
                            "tanınmayan ses kodeği: {v}. aac, ac3, eac3 ya da flac verin.",
                            "unknown audio codec: {v}. Use aac, ac3, eac3 or flac."
                        ));
                    }
                });
            }
            "--ses-temizle" | "--denoise" => self.denoise = true,
            "--ses-normal" | "--loudnorm" => self.loudnorm = true,
            "--ses-kazanc" | "--gain" => {
                let v = value()?;
                self.gain_db = Some(number(v, -20.0, 20.0).ok_or_else(|| {
                    say!(
                        "kazanç -20 ile 20 dB arasında bir sayı olmalı: {v}",
                        "the gain must be a number from -20 to 20 dB: {v}"
                    )
                })?);
            }
            "--ses-hizi" | "--arate" => {
                let v = value()?;
                self.sample_rate = sample_rate(v).ok_or_else(|| {
                    say!("örnekleme hızı 8, 11.025, 12, 16, 22.05, 24, 32, 44.1, 48 (kHz) ya da auto olmalı: {v}", "the sample rate must be 8, 11.025, 12, 16, 22.05, 24, 32, 44.1, 48 (kHz) or auto: {v}"
                    )
                })?;
            }
            "--ses-drc" | "--drc" => {
                let v = value()?;
                self.drc = Some(number(v, 0.0, 4.0).ok_or_else(|| {
                    say!(
                        "DRC ölçeği 0 ile 4 arasında bir sayı olmalı: {v}",
                        "the DRC scale must be a number from 0 to 4: {v}"
                    )
                })?);
            }
            "--meta-yok" | "--no-metadata" => self.drop_metadata = true,
            "--altyazi-dil" | "--subtitle-lang" => {
                let v = value()?;
                self.subtitle_languages = languages(v).ok_or_else(|| {
                    say!(
                        "altyazı dili iki ya da üç harfli kodlardan oluşmalı: {v}",
                        "subtitle languages must be two or three letter codes: {v}"
                    )
                })?;
            }
            "--ilk-altyazi" | "--first-subtitle" => self.first_subtitle = true,
            "--sabit-kare" | "--cfr" => self.constant_rate = true,
            "--tavan-kare" | "--pfr" => self.peak_rate = true,
            "--kare-hizi" | "--fps" => {
                let v = value()?;
                self.fps = Some(number(v, 1.0, 240.0).ok_or_else(|| {
                    say!(
                        "kare hızı 1 ile 240 arasında bir sayı olmalı: {v}",
                        "the frame rate must be a number from 1 to 240: {v}"
                    )
                })?);
            }
            "--oncelik" | "--priority" => {
                let v = value()?;
                self.priority = match v.trim().to_ascii_lowercase().as_str() {
                    "normal" => EncodePriority::Normal,
                    "normalin-alti" | "below-normal" => EncodePriority::BelowNormal,
                    "dusuk" | "low" => EncodePriority::Low,
                    _ => {
                        return Err(say!(
                            "öncelik normal, normalin-alti ya da dusuk olmalı: {v}",
                            "the priority must be normal, below-normal or low: {v}"
                        ));
                    }
                };
            }
            "--is-parcacigi" | "--threads" => {
                let v = value()?;
                self.threads = Some(
                    v.trim()
                        .parse()
                        .ok()
                        .filter(|n| (1..=64).contains(n))
                        .ok_or_else(|| {
                            say!(
                                "iş parçacığı sayısı 1 ile 64 arasında bir tam sayı olmalı: {v}",
                                "the thread count must be a whole number from 1 to 64: {v}"
                            )
                        })?,
                );
            }
            _ => return Ok(false),
        }
        Ok(true)
    }

    pub fn validate(&self) -> Result<(), String> {
        if self.cut.is_some() && self.chapters.is_some() {
            return Err(pick(
                "--kes ile --bolum birlikte verilemez; ikisi de kesit penceresi kurar.",
                "--cut and --chapters cannot be combined; both set the range.",
            )
            .into());
        }
        if self.constant_rate && self.peak_rate {
            return Err(pick("--sabit-kare ile --tavan-kare birlikte verilemez; biri sabit, öbürü değişken kare hızı yazar.", "--cfr and --pfr cannot be combined; one writes a constant frame rate, the other a variable one.").into());
        }
        if self.peak_rate && self.fps.is_none() {
            return Err(pick(
                "--tavan-kare bir tavan ister: --kare-hizi N ekleyin.",
                "--pfr needs a ceiling: add --fps N.",
            )
            .into());
        }
        Ok(())
    }

    pub fn apply(&self, options: PlanOptions) -> PlanOptions {
        PlanOptions {
            locked_crf: self.crf,
            locked_preset: self.preset.clone(),
            scale_modulus: self.modulus.unwrap_or(options.scale_modulus),
            filters: self.filters.clone(),
            audio_codec: self.audio_codec.unwrap_or(options.audio_codec),
            audio_denoise: self.denoise,
            audio_loudnorm: self.loudnorm,
            audio_gain_db: self.gain_db,
            audio_sample_rate: self.sample_rate,
            audio_drc_scale: self.drc,
            drop_metadata: self.drop_metadata,
            subtitle_languages: self.subtitle_languages.clone(),
            first_subtitle_only: self.first_subtitle,
            frame_rate: if self.constant_rate {
                FrameRateMode::Constant
            } else if self.fps.is_some() {
                FrameRateMode::Peak
            } else {
                FrameRateMode::Auto
            },
            max_fps: self.fps,
            priority: self.priority,
            encoder_threads: self.threads,
            ..options
        }
    }

    pub fn trim(&self, info: &MediaInfo) -> Result<Option<TrimWindow>, String> {
        let (start, end) = if let Some((from, to)) = self.chapters {
            if info.chapters.is_empty() {
                return Err(pick(
                    "kaynakta bölüm işareti yok",
                    "the source has no chapter marks",
                )
                .into());
            }
            let (Some(first), Some(last)) =
                (info.chapters.get(from - 1), info.chapters.get(to - 1))
            else {
                return Err(bad_chapter(&if from == to {
                    from.to_string()
                } else {
                    format!("{from}-{to}")
                }));
            };
            (Some(first.start_seconds), Some(last.end_seconds))
        } else if let Some((start, end)) = self.cut {
            let seconds = |moment| match moment {
                Moment::Seconds(s) => Ok(s),
                Moment::Frame(f) if info.fps.is_finite() && info.fps > 0.0 => {
                    Ok(f64::from(f) / info.fps)
                }
                Moment::Frame(_) => Err(pick(
                    "kaynağın kare hızı bilinmiyor, kesit saniyeyle verilmeli",
                    "the source frame rate is unknown; give the range in seconds",
                )),
            };
            let start = seconds(start)?;
            let end = end.map(seconds).transpose()?;
            if end.is_some_and(|end| end <= start) {
                return Err(pick(
                    "kesitin sonu başından önce",
                    "the range ends before it starts",
                )
                .into());
            }
            (Some(start), end)
        } else {
            return Ok(None);
        };
        TrimWindow::of(start, end, info.duration_seconds).map_err(|e| e.to_string())
    }
}

fn bad_chapter(text: &str) -> String {
    say!(
        "bölüm numarası geçersiz ya da kaynakta yok: {text}",
        "the chapter number is invalid or not in the source: {text}"
    )
}
