use super::{EditError, TICKS_PER_SECOND};
use crate::sayi::yuvarla;

#[derive(Debug, Clone, Copy)]
struct Rate {
    frame_ticks: i64,
    nominal: i64,
    drop: i64,
}

impl Rate {
    fn new(fps: f64) -> Option<Self> {
        if !(1.0..=240.0).contains(&fps) {
            return None;
        }
        let nominal = yuvarla(fps, 0);
        let second = TICKS_PER_SECOND as f64;
        let ntsc = is_ntsc(fps, nominal);
        let ticks = if ntsc {
            second * 1001.0 / (nominal * 1000.0)
        } else {
            second / fps
        };
        let nominal = nominal as i64;
        Some(Self {
            frame_ticks: yuvarla(ticks, 0) as i64,
            nominal,
            drop: if ntsc && matches!(nominal, 30 | 60) {
                nominal / 15
            } else {
                0
            },
        })
    }
}

pub(super) fn is_ntsc(fps: f64, nominal: f64) -> bool {
    (fps - nominal * 1000.0 / 1001.0).abs() < 0.01
}

pub fn is_drop_frame(fps: f64) -> Result<bool, EditError> {
    Ok(Rate::new(fps).ok_or(EditError::FrameRate)?.drop > 0)
}

pub fn format(time: i64, fps: f64) -> Result<String, EditError> {
    let rate = Rate::new(fps).ok_or(EditError::FrameRate)?;
    let frames = (time.unsigned_abs() / rate.frame_ticks as u64) as i64;
    let mut counted = frames;
    if rate.drop > 0 {
        let per_minute = rate.nominal * 60 - rate.drop;
        let per_ten_minutes = rate.nominal * 600 - 9 * rate.drop;
        counted += 9 * rate.drop * (frames / per_ten_minutes);
        let rest = frames % per_ten_minutes;
        if rest >= rate.drop {
            counted += rate.drop * ((rest - rate.drop) / per_minute);
        }
    }
    let seconds = counted / rate.nominal;
    Ok(format!(
        "{}{:02}:{:02}:{:02}{}{:02}",
        if time < 0 { "-" } else { "" },
        seconds / 3600,
        seconds / 60 % 60,
        seconds % 60,
        if rate.drop > 0 { ';' } else { ':' },
        counted % rate.nominal
    ))
}

pub fn parse(text: &str, fps: f64) -> Option<i64> {
    absolute(text.trim(), Rate::new(fps)?)
}

pub fn parse_from(text: &str, fps: f64, base: i64) -> Option<i64> {
    let rate = Rate::new(fps)?;
    let text = text.trim();
    let (sign, digits) = if let Some(digits) = text.strip_prefix('+') {
        (1, digits)
    } else if let Some(digits) = text.strip_prefix('-') {
        (-1, digits)
    } else {
        return absolute(text, rate);
    };
    base.checked_add(sign * number(digits.trim())? * rate.frame_ticks)
        .filter(|t| *t >= 0)
}

fn absolute(text: &str, rate: Rate) -> Option<i64> {
    let mut fields = if text.contains([':', ';', '.']) {
        text.split([':', ';', '.'])
            .map(number)
            .collect::<Option<Vec<_>>>()?
    } else {
        number(text)?;
        text.as_bytes()
            .rchunks(2)
            .rev()
            .map(|pair| pair.iter().fold(0, |n, b| n * 10 + i64::from(b - b'0')))
            .collect()
    };
    while fields.len() < 4 {
        fields.insert(0, 0);
    }
    let [hours, minutes, seconds, frame] = fields[..] else {
        return None;
    };
    if minutes >= 60 || seconds >= 60 || frame >= rate.nominal {
        return None;
    }
    let total_minutes = hours * 60 + minutes;
    let mut frames = (total_minutes * 60 + seconds) * rate.nominal + frame;
    if rate.drop > 0 {
        if seconds == 0 && minutes % 10 != 0 && frame < rate.drop {
            return None;
        }
        frames -= rate.drop * (total_minutes - total_minutes / 10);
    }
    frames.checked_mul(rate.frame_ticks)
}

fn number(digits: &str) -> Option<i64> {
    ((1..=9).contains(&digits.len()) && digits.bytes().all(|b| b.is_ascii_digit()))
        .then(|| digits.parse().ok())?
}
