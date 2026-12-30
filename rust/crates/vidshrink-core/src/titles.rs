use serde::{Deserialize, Serialize};

use crate::media::MediaInfo;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SourceTitle {
    pub number: i32,
    pub duration_seconds: f64,
    pub width: i32,
    pub height: i32,
    pub stream_count: i32,
    pub chapter_count: i32,
    pub label: Option<String>,
    #[serde(default)]
    pub stream_indexes: Vec<i32>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum TitleError {
    #[error("error.no-titles")]
    NoTitles,
    #[error("error.no-titles-after-min")]
    NoneInRange,
    #[error("error.bad-title")]
    Unknown,
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct TitleRequest {
    pub number: Option<i32>,
    pub main_feature: bool,
    pub min_seconds: Option<f64>,
    pub max_seconds: Option<f64>,
}

pub fn filter(
    titles: &[SourceTitle],
    min_seconds: Option<f64>,
    max_seconds: Option<f64>,
) -> Vec<&SourceTitle> {
    let min = min_seconds.filter(|s| *s > 0.0);
    let max = max_seconds.filter(|s| *s > 0.0);
    titles
        .iter()
        .filter(|t| {
            min.is_none_or(|m| t.duration_seconds >= m)
                && max.is_none_or(|m| t.duration_seconds <= m)
        })
        .collect()
}

pub fn main_feature<'a>(
    titles: impl IntoIterator<Item = &'a SourceTitle>,
) -> Option<&'a SourceTitle> {
    titles.into_iter().min_by(|a, b| {
        b.duration_seconds
            .total_cmp(&a.duration_seconds)
            .then(a.number.cmp(&b.number))
    })
}

pub fn choose<'a>(
    titles: &'a [SourceTitle],
    request: &TitleRequest,
) -> Result<&'a SourceTitle, TitleError> {
    if titles.is_empty() {
        return Err(TitleError::NoTitles);
    }
    let left = filter(titles, request.min_seconds, request.max_seconds);
    let first = *left.first().ok_or(TitleError::NoneInRange)?;
    if let Some(number) = request.number {
        return left
            .into_iter()
            .find(|t| t.number == number)
            .ok_or(TitleError::Unknown);
    }
    if request.main_feature {
        return Ok(main_feature(left).unwrap_or(first));
    }
    Ok(first)
}

pub fn apply(info: MediaInfo, title: &SourceTitle) -> MediaInfo {
    let streams: Vec<_> = info
        .streams
        .iter()
        .filter(|s| title.stream_indexes.contains(&s.index))
        .cloned()
        .collect();
    if streams.is_empty() {
        return info;
    }
    let or = |own: i32, whole: i32| if own > 0 { own } else { whole };
    MediaInfo {
        streams,
        duration_seconds: if title.duration_seconds > 0.0 {
            title.duration_seconds
        } else {
            info.duration_seconds
        },
        width: or(title.width, info.width),
        height: or(title.height, info.height),
        ..info
    }
}
