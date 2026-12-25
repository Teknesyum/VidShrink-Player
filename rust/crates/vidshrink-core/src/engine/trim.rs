use super::PlanError;
use crate::media::MediaInfo;
use crate::sayi::{bicim, yuvarla};
use serde::{Deserialize, Serialize};

pub const SEEK_LEAD_SECONDS: f64 = 10.0;

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TrimWindow {
    pub start_seconds: f64,
    pub end_seconds: f64,
}

impl TrimWindow {
    pub fn duration_seconds(&self) -> f64 {
        (self.end_seconds - self.start_seconds).max(0.0)
    }

    pub fn lead_seconds(&self) -> f64 {
        (self.start_seconds - self.start_seconds.min(SEEK_LEAD_SECONDS)).max(0.0)
    }

    pub fn remainder_seconds(&self) -> f64 {
        self.start_seconds - self.lead_seconds()
    }

    pub fn of(
        start: Option<f64>,
        end: Option<f64>,
        source_duration: f64,
    ) -> Result<Option<Self>, PlanError> {
        if start.is_none() && end.is_none() {
            return Ok(None);
        }
        if end.is_none() && source_duration <= 0.0 {
            return Err(PlanError::OpenTrimWithoutDuration);
        }
        let baslangic = start.unwrap_or(0.0).max(0.0);
        let mut son = end.unwrap_or(source_duration);
        if source_duration > 0.0 {
            son = son.min(source_duration);
        }
        if son <= baslangic {
            return Err(PlanError::EmptyTrim {
                start: bicim(baslangic, "0.###"),
                end: bicim(son, "0.###"),
            });
        }
        if start.is_none() && (son - source_duration).abs() < 0.001 {
            return Ok(None);
        }
        Ok(Some(Self {
            start_seconds: baslangic,
            end_seconds: son,
        }))
    }

    pub fn apply(&self, info: &MediaInfo) -> MediaInfo {
        let mut sonuc = info.clone();
        if info.duration_seconds <= 0.0 {
            return sonuc;
        }
        let kept = self.duration_seconds().min(info.duration_seconds);
        if kept <= 0.0 {
            return sonuc;
        }
        let share = kept / info.duration_seconds;
        sonuc.duration_seconds = kept;
        sonuc.file_size_bytes = (yuvarla(info.file_size_bytes as f64 * share, 0) as i64).max(1);
        sonuc
    }
}
