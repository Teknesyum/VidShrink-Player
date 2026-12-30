use std::fmt;

const TICKS_PER_SECOND: i64 = 10_000_000;
const TICKS_PER_MINUTE: i64 = 60 * TICKS_PER_SECOND;
const TICKS_PER_DAY: i64 = 1440 * TICKS_PER_MINUTE;
const MAX_OFFSET_MINUTES: i32 = 14 * 60;
pub const UNIX_EPOCH_TICKS: i64 = 719_162 * TICKS_PER_DAY;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Moment {
    utc_ticks: i64,
    offset_minutes: i32,
}

impl Moment {
    pub const fn new(utc_ticks: i64, offset_minutes: i32) -> Self {
        Self {
            utc_ticks,
            offset_minutes,
        }
    }

    pub const fn utc_ticks(self) -> i64 {
        self.utc_ticks
    }

    pub fn parse(text: &str) -> Option<Self> {
        let text = text.trim();
        let (date, rest) = text.split_once('T')?;
        let (time, offset_minutes) = split_offset(rest)?;
        let [year, month, day] = numbers(date, '-', [4, 2, 2])?;
        let (clock, fraction) = time.split_once('.').unwrap_or((time, "0"));
        let [hour, minute, second] = numbers(clock, ':', [2, 2, 2])?;
        if year < 1
            || !(1..=12).contains(&month)
            || !(1..=days_in_month(year, month)).contains(&day)
            || hour > 23
            || minute > 59
            || second > 59
            || !(1..=7).contains(&fraction.len())
        {
            return None;
        }
        let fraction = digits(fraction)? * 10_i64.pow(7 - fraction.len() as u32);
        let seconds = hour * 3600 + minute * 60 + second;
        let local =
            days_before(year, month, day) * TICKS_PER_DAY + seconds * TICKS_PER_SECOND + fraction;
        let utc_ticks = local - i64::from(offset_minutes) * TICKS_PER_MINUTE;
        (utc_ticks >= 0).then_some(Self {
            utc_ticks,
            offset_minutes,
        })
    }

    pub fn hour_minute(self) -> String {
        let minutes = self.local_ticks().rem_euclid(TICKS_PER_DAY) / TICKS_PER_MINUTE;
        format!("{:02}:{:02}", minutes / 60, minutes % 60)
    }

    pub fn utc_text(self) -> String {
        let text = Self::new(self.utc_ticks, 0).to_string();
        let shown = text.trim_end_matches("+00:00").trim_end_matches('0');
        let (whole, fraction) = shown.split_once('.').unwrap_or((shown, ""));
        if fraction.is_empty() {
            format!("{whole}Z")
        } else {
            format!("{whole}.{fraction}Z")
        }
    }

    pub fn compact_text(self) -> String {
        let text = self.to_string();
        let digits: String = text.chars().filter(char::is_ascii_digit).take(14).collect();
        format!("{}-{}", &digits[..8], &digits[8..])
    }

    fn local_ticks(self) -> i64 {
        self.utc_ticks + i64::from(self.offset_minutes) * TICKS_PER_MINUTE
    }
}

impl fmt::Display for Moment {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let local = self.local_ticks();
        let (year, month, day) = date_of(local.div_euclid(TICKS_PER_DAY));
        let ticks = local.rem_euclid(TICKS_PER_DAY);
        let seconds = ticks / TICKS_PER_SECOND;
        let sign = if self.offset_minutes < 0 { '-' } else { '+' };
        let offset = self.offset_minutes.abs();
        write!(
            f,
            "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}.{:07}{sign}{:02}:{:02}",
            seconds / 3600,
            seconds / 60 % 60,
            seconds % 60,
            ticks % TICKS_PER_SECOND,
            offset / 60,
            offset % 60
        )
    }
}

fn digits(text: &str) -> Option<i64> {
    text.bytes()
        .all(|b| b.is_ascii_digit())
        .then(|| text.parse().ok())?
}

fn numbers<const N: usize>(text: &str, separator: char, widths: [usize; N]) -> Option<[i64; N]> {
    let mut parts = text.split(separator);
    let mut out = [0; N];
    for (slot, width) in out.iter_mut().zip(widths) {
        *slot = digits(parts.next().filter(|p| p.len() == width)?)?;
    }
    parts.next().is_none().then_some(out)
}

fn split_offset(text: &str) -> Option<(&str, i32)> {
    if let Some(time) = text.strip_suffix('Z') {
        return Some((time, 0));
    }
    let Some(at) = text.find(['+', '-']) else {
        return Some((text, 0));
    };
    let [hours, minutes] = numbers(&text[at + 1..], ':', [2, 2])?;
    let total = i32::try_from(hours * 60 + minutes).ok()?;
    if minutes > 59 || total > MAX_OFFSET_MINUTES {
        return None;
    }
    let sign = if text.as_bytes()[at] == b'-' { -1 } else { 1 };
    Some((&text[..at], sign * total))
}

fn is_leap(year: i64) -> bool {
    year % 4 == 0 && (year % 100 != 0 || year % 400 == 0)
}

fn days_in_month(year: i64, month: i64) -> i64 {
    match month {
        2 if is_leap(year) => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

fn days_before_year(year: i64) -> i64 {
    let past = year - 1;
    past * 365 + past / 4 - past / 100 + past / 400
}

fn days_before(year: i64, month: i64, day: i64) -> i64 {
    days_before_year(year) + (1..month).map(|m| days_in_month(year, m)).sum::<i64>() + day - 1
}

fn date_of(days: i64) -> (i64, i64, i64) {
    let mut year = days / 366 + 1;
    while days_before_year(year + 1) <= days {
        year += 1;
    }
    let mut left = days - days_before_year(year);
    let mut month = 1;
    while left >= days_in_month(year, month) {
        left -= days_in_month(year, month);
        month += 1;
    }
    (year, month, left + 1)
}
