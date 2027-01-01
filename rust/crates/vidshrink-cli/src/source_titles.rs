use std::fmt::Write;

use crate::text::pick;
use serde_json::{Value, json};
use vidshrink_core::media::MediaInfo;
use vidshrink_core::sayi::{genel, yuvarla};
use vidshrink_core::titles::{self, TitleError, TitleRequest};

pub fn title_message(error: TitleError, title: TitleRequest) -> String {
    match error {
        TitleError::NoTitles => pick(
            "Kaynakta okunabilir başlık yok.",
            "The source has no readable title.",
        )
        .into(),
        TitleError::NoneInRange => pick(
            "--asgari-sure ve --azami-sure sonrası hiçbir başlık kalmadı; sınırı gevşetin.",
            "No title is left after --min-duration and --max-duration; loosen the limit.",
        )
        .into(),
        TitleError::Unknown => say!(
            "Başlık numarası geçersiz ya da kaynakta yok: {}",
            "The title number is invalid or not in the source: {}",
            title.number.unwrap_or_default()
        ),
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Options {
    pub scan: bool,
    pub json: bool,
    pub title: TitleRequest,
}

impl Options {
    pub(crate) fn parse<'a>(
        &mut self,
        flag: &str,
        value: &mut impl FnMut() -> Result<&'a String, String>,
    ) -> Result<bool, String> {
        match flag {
            "--tarama" | "--scan" => self.scan = true,
            "--json" => self.json = true,
            "--baslik" | "--title" => {
                let text = value()?;
                let number = text
                    .trim()
                    .parse::<i32>()
                    .ok()
                    .filter(|n| *n >= 1)
                    .ok_or_else(|| {
                        say!(
                            "Başlık numarası geçersiz ya da kaynakta yok: {text}",
                            "The title number is invalid or not in the source: {text}"
                        )
                    })?;
                if self.title.main_feature {
                    return Err(say!(
                        "--baslik ile --ana-icerik birlikte verilemez: {text}",
                        "--title and --main-feature cannot be combined: {text}"
                    ));
                }
                self.title.number = Some(number);
            }
            "--ana-icerik" | "--main-feature" => {
                if self.title.number.is_some() {
                    return Err(say!(
                        "--baslik ile --ana-icerik birlikte verilemez: {flag}",
                        "--title and --main-feature cannot be combined: {flag}"
                    ));
                }
                self.title.main_feature = true;
            }
            "--asgari-sure" | "--min-duration" | "--azami-sure" | "--max-duration" => {
                let text = value()?;
                let lower = matches!(flag, "--asgari-sure" | "--min-duration");
                let key = if lower {
                    pick(
                        "Asgari süre saniye cinsinden bir sayı olmalı",
                        "The minimum duration must be a number of seconds",
                    )
                } else {
                    pick(
                        "Azami süre sıfırdan büyük ve --asgari-sure değerinden küçük olmayan bir saniye sayısı olmalı",
                        "The maximum duration must be a number of seconds above zero and not below --min-duration",
                    )
                };
                let seconds = text
                    .trim()
                    .replace(',', ".")
                    .parse::<f64>()
                    .ok()
                    .filter(|n| (0.0..=86400.0).contains(n) && (lower || *n > 0.0))
                    .ok_or_else(|| format!("{key}: {text}"))?;
                if lower {
                    self.title.min_seconds = Some(seconds);
                } else {
                    self.title.max_seconds = Some(seconds);
                }
            }
            _ => return Ok(false),
        }
        Ok(true)
    }

    pub(crate) fn validate(self) -> Result<(), String> {
        if let Some((min, max)) = self.title.min_seconds.zip(self.title.max_seconds)
            && max < min
        {
            return Err(say!(
                "Azami süre sıfırdan büyük ve --asgari-sure değerinden küçük olmayan bir saniye sayısı olmalı: {}",
                "The maximum duration must be a number of seconds above zero and not below --min-duration: {}",
                genel(max)
            ));
        }
        if self.json && !self.scan {
            return Err(pick(
                "--json bu komutta --tarama gerektirir",
                "--json needs --scan in this command",
            )
            .into());
        }
        Ok(())
    }

    pub fn apply(self, info: MediaInfo) -> Result<MediaInfo, TitleError> {
        if info.titles.is_empty() && self.title == TitleRequest::default() {
            return Ok(info);
        }
        let title = titles::choose(&info.titles, &self.title)?.clone();
        Ok(titles::apply(info, &title))
    }

    pub fn inventory(self, info: &MediaInfo) -> String {
        let titles = titles::filter(&info.titles, self.title.min_seconds, self.title.max_seconds);
        if self.json {
            let entries: Vec<_> = titles.into_iter().map(|title| {
                let mut row = json!({"number": title.number, "durationSeconds": yuvarla(title.duration_seconds, 3),
                    "width": title.width, "height": title.height, "streams": title.stream_count, "chapters": title.chapter_count});
                if let Some(label) = title.label.as_ref().filter(|label| !label.is_empty()) {
                    row["label"] = Value::String(label.clone());
                }
                row
            }).collect();
            return serde_json::to_string_pretty(&json!({"command": "scan", "titles": entries}))
                .expect("inventory JSON");
        }
        let mut text = say!("Başlıklar: {}\n", "Titles: {}\n", titles.len());
        for title in titles {
            let duration = title.duration_seconds.max(0.0) as u64;
            let (h, m, s) = (duration / 3600, duration / 60 % 60, duration % 60);
            let _ = write!(
                text,
                "  {}  {h:02}:{m:02}:{s:02}  {}x{}  {} {}",
                title.number,
                title.width,
                title.height,
                title.stream_count,
                pick("akış", "streams")
            );
            if let Some(label) = title
                .label
                .as_ref()
                .filter(|label| !label.trim().is_empty())
            {
                let _ = write!(text, "  {label}");
            }
            text.push('\n');
        }
        text
    }
}
