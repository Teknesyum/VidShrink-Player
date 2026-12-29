use super::{EditError, TICKS_PER_SECOND, scene_split::MIN_PIECE_TICKS, seconds, ticks};
use crate::media::MEGABAYT;

pub const MAX_PARTS: i64 = 1000;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum AutoSplit {
    Count(f64),
    Duration(f64),
    Size { megabytes: f64, source_bytes: i64 },
}

impl AutoSplit {
    pub fn boundaries(self, duration: i64) -> Result<Vec<i64>, EditError> {
        let (Self::Count(value)
        | Self::Duration(value)
        | Self::Size {
            megabytes: value, ..
        }) = self;
        if duration <= 0 {
            return Err(EditError::Duration);
        }
        if !value.is_finite() || value <= 0.0 {
            return Err(EditError::SplitValue);
        }
        match self {
            Self::Count(count) => by_count(duration, count),
            Self::Duration(length) if length * TICKS_PER_SECOND as f64 >= i64::MAX as f64 => {
                Err(EditError::MinPiece)
            }
            Self::Duration(length) => by_step(duration, ticks(length)),
            Self::Size {
                megabytes,
                source_bytes,
            } => by_step(duration, size_step(duration, megabytes, source_bytes)?),
        }
    }
}

fn by_count(duration: i64, value: f64) -> Result<Vec<i64>, EditError> {
    if value != value.floor() || value > MAX_PARTS as f64 {
        return Err(EditError::SplitValue);
    }
    let count = value as i64;
    Ok((1..count).map(|i| duration * i / count).collect())
}

fn size_step(duration: i64, megabytes: f64, source_bytes: i64) -> Result<i64, EditError> {
    if source_bytes <= 0 {
        return Err(EditError::SplitValue);
    }
    let bytes_per_second = source_bytes as f64 / seconds(duration);
    let length = megabytes * MEGABAYT / bytes_per_second;
    if !length.is_finite() || length * TICKS_PER_SECOND as f64 > (i64::MAX / 2) as f64 {
        return Ok(duration);
    }
    Ok(ticks(length))
}

fn by_step(duration: i64, step: i64) -> Result<Vec<i64>, EditError> {
    if step < MIN_PIECE_TICKS {
        return Err(EditError::MinPiece);
    }
    let parts = (duration - 1) / step + 1;
    if parts > MAX_PARTS {
        return Err(EditError::SplitValue);
    }
    Ok((1..parts).map(|i| i * step).collect())
}
