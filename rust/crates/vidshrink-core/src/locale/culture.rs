use std::sync::LazyLock;

use serde::Deserialize;

use super::FALLBACK;
use crate::sayi::bicim;

const NO_BREAK_SPACE: char = '\u{a0}';
const BYTE_UNITS: [&str; 5] = ["B", "KiB", "MiB", "GiB", "TiB"];
const BUDDHIST_OFFSET: i64 = 543;

static CULTURES: LazyLock<Vec<Culture>> = LazyLock::new(|| {
    include_str!("cultures.jsonl")
        .lines()
        .map(|line| serde_json::from_str(line).expect("cultures.jsonl satırı okunmalı"))
        .collect()
});

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
enum Calendar {
    Gregorian,
    Persian,
    ThaiBuddhist,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Culture {
    language: String,
    decimal: String,
    group: String,
    group_sizes: Vec<usize>,
    negative: String,
    percent: String,
    percent_pattern: u8,
    calendar: Calendar,
    months: [String; 12],
    days: [String; 7],
    halves: [String; 2],
    short_date: String,
    short_time: String,
    date_separator: String,
    time_separator: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LocalTime {
    pub year: i64,
    pub month: u32,
    pub day: u32,
    pub hour: u32,
    pub minute: u32,
}

pub fn culture(language: &str) -> &'static Culture {
    let find = |code: &str| {
        CULTURES
            .iter()
            .find(|c| c.language.eq_ignore_ascii_case(code))
    };
    find(language)
        .or_else(|| find(FALLBACK))
        .expect("cultures.jsonl en satırını taşımalı")
}

impl Culture {
    pub fn number(&self, x: f64, pattern: &str) -> String {
        self.localise(&bicim(x, pattern))
    }

    pub fn grouped(&self, x: f64) -> String {
        self.signed(&format!("{x:.0}"), |digits| self.group_digits(digits))
    }

    pub fn percent(&self, ratio: f64) -> String {
        let digits = format!("{ratio:.2}").replace('.', "");
        self.signed(&digits, |digits| {
            let digits = digits.trim_start_matches('0');
            let digits = if digits.is_empty() { "0" } else { digits };
            self.percent_shape(&self.group_digits(digits), ' ')
        })
    }

    pub fn percent_precise(&self, ratio: f64) -> String {
        self.percent_shape(&self.number(ratio * 100.0, "0.#"), NO_BREAK_SPACE)
    }

    pub fn bytes(&self, bytes: i64) -> String {
        if bytes <= 0 {
            return "0 B".to_owned();
        }
        let mut value = bytes as f64;
        let mut step = 0;
        while value >= 1024.0 && step < BYTE_UNITS.len() - 1 {
            value /= 1024.0;
            step += 1;
        }
        let pattern = if step == 0 { "0" } else { "0.##" };
        format!("{} {}", self.number(value, pattern), BYTE_UNITS[step])
    }

    pub fn stamp(&self, at: LocalTime) -> String {
        self.date(at, "d MMMM HH:mm")
    }

    pub fn weekday_time(&self, at: LocalTime) -> String {
        self.date(at, "ddd HH:mm")
    }

    pub fn short(&self, at: LocalTime) -> String {
        format!(
            "{} {}",
            self.date(at, &self.short_date),
            self.date(at, &self.short_time)
        )
    }

    fn localise(&self, plain: &str) -> String {
        self.signed(plain, |digits| digits.replace('.', &self.decimal))
    }

    fn signed(&self, plain: &str, shape: impl Fn(&str) -> String) -> String {
        match plain.strip_prefix('-') {
            Some(digits) => format!("{}{}", self.negative, shape(digits)),
            None => shape(plain),
        }
    }

    fn percent_shape(&self, number: &str, space: char) -> String {
        let sign = &self.percent;
        match self.percent_pattern {
            0 => format!("{number}{space}{sign}"),
            2 => format!("{sign}{number}"),
            _ => format!("{number}{sign}"),
        }
    }

    fn group_digits(&self, digits: &str) -> String {
        let mut parts = Vec::new();
        let mut rest = digits;
        let mut sizes = self.group_sizes.iter();
        let mut size = 3;
        loop {
            size = sizes.next().copied().unwrap_or(size);
            if rest.len() <= size {
                break;
            }
            let (head, tail) = rest.split_at(rest.len() - size);
            parts.push(tail);
            rest = head;
        }
        parts.push(rest);
        parts.reverse();
        parts.join(&self.group)
    }

    fn date(&self, at: LocalTime, pattern: &str) -> String {
        let (year, month, day) = self.calendar_date(at);
        let mut out = String::new();
        let mut rest = pattern;
        while let Some(c) = rest.chars().next() {
            if let Some(quoted) = rest.strip_prefix('\'') {
                let (text, after) = quoted.split_once('\'').unwrap_or((quoted, ""));
                out.push_str(text);
                rest = after;
                continue;
            }
            let after = rest.trim_start_matches(c);
            let count = (rest.len() - after.len()) / c.len_utf8();
            let number = |n: i64| format!("{n:0>count$}");
            match (c, count) {
                ('d', 3) => out.push_str(&self.days[weekday(at)]),
                ('d', _) => out.push_str(&number(day.into())),
                ('M', 4) => out.push_str(&self.months[month as usize - 1]),
                ('M', _) => out.push_str(&number(month.into())),
                ('y', _) => out.push_str(&number(year)),
                ('H', _) => out.push_str(&number(at.hour.into())),
                ('h', _) => out.push_str(&number(((at.hour + 11) % 12 + 1).into())),
                ('m', _) => out.push_str(&number(at.minute.into())),
                ('t', _) => out.push_str(&self.halves[usize::from(at.hour >= 12)]),
                ('/', _) => out.push_str(&self.date_separator),
                (':', _) => out.push_str(&self.time_separator),
                _ => out.push_str(&rest[..rest.len() - after.len()]),
            }
            rest = after;
        }
        out
    }

    fn calendar_date(&self, at: LocalTime) -> (i64, u32, u32) {
        match self.calendar {
            Calendar::Gregorian => (at.year, at.month, at.day),
            Calendar::ThaiBuddhist => (at.year + BUDDHIST_OFFSET, at.month, at.day),
            Calendar::Persian => persian(day_number(at.year, at.month, at.day)),
        }
    }
}

fn day_number(year: i64, month: u32, day: u32) -> i64 {
    let shifted = (i64::from(month) + 9) % 12;
    let year = year - shifted / 10;
    365 * year + year.div_euclid(4) - year.div_euclid(100)
        + year.div_euclid(400)
        + (shifted * 306 + 5) / 10
        + i64::from(day)
        - 1
}

fn weekday(at: LocalTime) -> usize {
    (day_number(at.year, at.month, at.day) + 3).rem_euclid(7) as usize
}

fn persian_new_year(year: i64) -> i64 {
    let leaps = (8 * year + 21).div_euclid(33);
    day_number(622, 3, 21) + 365 * (year - 1) + leaps
}

fn persian(day: i64) -> (i64, u32, u32) {
    let mut year = (day - day_number(622, 3, 21)).div_euclid(366) + 1;
    while persian_new_year(year + 1) <= day {
        year += 1;
    }
    let of_year = (day - persian_new_year(year)) as u32;
    let (month, day) = if of_year < 186 {
        (of_year / 31, of_year % 31)
    } else {
        ((of_year - 186) / 30 + 6, (of_year - 186) % 30)
    };
    (year, month + 1, day + 1)
}
