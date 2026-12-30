use serde::{Deserialize, Serialize};

use crate::TICKS_PER_SECOND;

pub const TICKS_PER_MINUTE: i64 = 60 * TICKS_PER_SECOND;
pub const TICKS_PER_DAY: i64 = 1440 * TICKS_PER_MINUTE;
pub const LATE_LIMIT_TICKS: i64 = TICKS_PER_MINUTE;
const MAX_DATE_TICKS: i64 = 3_155_378_975_999_999_999;

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
pub enum Repeat {
    #[default]
    Off,
    Once,
    Daily,
    Weekly,
}

pub const CHOICES: [Repeat; 4] = [Repeat::Off, Repeat::Once, Repeat::Daily, Repeat::Weekly];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
pub enum Weekday {
    Sunday,
    Monday,
    Tuesday,
    Wednesday,
    Thursday,
    Friday,
    Saturday,
}

fn valid(ticks: i64) -> Option<i64> {
    (0..=MAX_DATE_TICKS).contains(&ticks).then_some(ticks)
}

pub fn first(now: i64, time: i64, repeat: Repeat, day: Weekday) -> Option<i64> {
    let now = valid(now)?;
    let days = now / TICKS_PER_DAY;
    let candidate = valid((days * TICKS_PER_DAY).checked_add(time)?)?;
    if repeat == Repeat::Weekly {
        let today = (days + 1) % 7;
        let wait = (day as i64 - today + 7) % 7;
        let candidate = valid(candidate + wait * TICKS_PER_DAY)?;
        return valid(if candidate <= now {
            candidate + 7 * TICKS_PER_DAY
        } else {
            candidate
        });
    }
    valid(if candidate <= now {
        candidate + TICKS_PER_DAY
    } else {
        candidate
    })
}

pub fn upcoming(anchor: i64, repeat: Repeat, now: i64) -> Option<i64> {
    let (anchor, now) = (valid(anchor)?, valid(now)?);
    match repeat {
        Repeat::Off => None,
        _ if anchor > now => Some(anchor),
        Repeat::Once => None,
        Repeat::Daily | Repeat::Weekly => {
            let period = period(repeat)?;
            valid(anchor + ((now - anchor) / period + 1) * period)
        }
    }
}

pub fn latest(anchor: i64, repeat: Repeat, now: i64) -> Option<i64> {
    let (anchor, now) = (valid(anchor)?, valid(now)?);
    if repeat == Repeat::Off || anchor > now {
        return None;
    }
    Some(match period(repeat) {
        Some(period) => anchor + ((now - anchor) / period) * period,
        None => anchor,
    })
}

pub fn parse_time(text: &str) -> Option<i64> {
    fn number(s: &str) -> Option<i64> {
        let s = s.trim_end_matches('\0');
        if s.is_empty() || !s.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        s.parse().ok()
    }
    let (hours, minutes) = text.trim().split_once(':')?;
    if minutes.encode_utf16().count() != 2 {
        return None;
    }
    let (hours, minutes) = (number(hours)?, number(minutes)?);
    (hours < 24 && minutes < 60).then(|| (hours * 60 + minutes) * TICKS_PER_MINUTE)
}

fn period(repeat: Repeat) -> Option<i64> {
    match repeat {
        Repeat::Daily => Some(TICKS_PER_DAY),
        Repeat::Weekly => Some(7 * TICKS_PER_DAY),
        _ => None,
    }
}
