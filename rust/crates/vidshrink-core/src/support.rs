use std::fmt::Write;

use crate::diagnostics::reduce_paths;
use crate::update::{Health, Moment};

pub const REPOSITORY_URL: &str = "https://github.com/Teknesyum/VidShrink-Player";
pub const PRIVACY_URL: &str = "https://github.com/Teknesyum/VidShrink-Player#privacy";
pub const LICENSE_URL: &str =
    "https://github.com/Teknesyum/VidShrink-Player/blob/main/THIRD-PARTY-NOTICES.md";
pub const SYSTEM_FILE: &str = "sistem.txt";

fn tag(version: &str) -> &str {
    let version = version.trim().split('+').next().unwrap_or("");
    version.strip_prefix(['v', 'V']).unwrap_or(version)
}

pub fn release_notes(version: &str) -> String {
    format!("{REPOSITORY_URL}/releases/tag/v{}", tag(version))
}

fn escaped(text: &str) -> String {
    let mut result = String::new();
    for b in text.bytes() {
        if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) {
            result.push(char::from(b));
        } else {
            let _ = write!(result, "%{b:02X}");
        }
    }
    result
}

pub fn issue_url(version: &str, os: &str, log_path: &str) -> String {
    format!(
        "{REPOSITORY_URL}/issues/new?template=bug_report.yml&version={}&os={}&log-path={}",
        escaped(tag(version)),
        escaped(&reduce_paths(os)),
        escaped(&safe_log_path(log_path))
    )
}

pub fn hide_home(path: &str, home: &str, windows: bool) -> String {
    let home = home.trim_end_matches(['\\', '/']);
    if home.is_empty() {
        return path.to_owned();
    }
    let Some(prefix) = path.get(..home.len()) else {
        return path.to_owned();
    };
    let same = if windows {
        prefix.eq_ignore_ascii_case(home) || prefix.to_uppercase() == home.to_uppercase()
    } else {
        prefix == home
    };
    let suffix = &path[home.len()..];
    if same && (suffix.is_empty() || suffix.starts_with(['/', '\\'])) {
        format!("~{suffix}")
    } else {
        path.to_owned()
    }
}

fn safe_log_path(path: &str) -> String {
    if path == "~" || ((path.starts_with("~/") || path.starts_with("~\\")) && !path.contains('\n'))
    {
        path.to_owned()
    } else if path.contains(['\\', '/']) {
        path.trim_end_matches(['\\', '/'])
            .rsplit(['\\', '/'])
            .next()
            .unwrap_or("")
            .to_owned()
    } else {
        path.to_owned()
    }
}

pub fn clock_text(time: Moment) -> String {
    let iso = time.to_string();
    let (date, time) = iso.split_once('T').unwrap_or((&iso, ""));
    let clock = time.split('.').next().unwrap_or("");
    let offset = time.get(time.len().saturating_sub(6)..).unwrap_or("");
    format!("{date} {clock} {offset}")
}

pub struct SystemInfo<'a> {
    pub version: &'a str,
    pub os: &'a str,
    pub rid: &'a str,
    pub runtime: &'a str,
    pub culture: &'a str,
    pub log_path: &'a str,
    pub health: &'a Health,
}

pub fn system_info(info: &SystemInfo<'_>) -> String {
    let health = info.health;
    let clock = |time: Option<Moment>| time.map_or_else(|| "-".into(), clock_text);
    let mut text = format!(
        "vidshrink: {}\nos: {}\nrid: {}\ndotnet: {}\nculture: {}\nlog: {}\nupdate-last-success: {}\nupdate-failures: {}\n",
        tag(info.version),
        reduce_paths(info.os),
        reduce_paths(info.rid),
        reduce_paths(info.runtime),
        reduce_paths(info.culture),
        safe_log_path(info.log_path),
        clock(health.last_success),
        health.failures
    );
    if health.failures > 0 {
        let _ = writeln!(
            text,
            "update-failing-since: {}",
            clock(health.failing_since)
        );
        let _ = writeln!(
            text,
            "update-last-error: {}",
            reduce_paths(&health.last_error)
        );
    }
    text
}

pub fn package_name(time: Moment) -> String {
    let date = time.compact_text();
    format!("vidshrink-tani-{}.zip", &date[..date.len() - 2])
}
