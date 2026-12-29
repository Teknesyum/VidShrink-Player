use std::fs;
use std::io;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use vidshrink_core::engine::codec::HostPlatform;
use vidshrink_core::update::moment::UNIX_EPOCH_TICKS;
use vidshrink_core::update::{Health, Moment, Settings};

use crate::files::{read_text, write_text};

pub const APP_VERSION_MARKER: &str = ".update-version";

pub fn now() -> Moment {
    let ticks = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| (d.as_nanos() / 100) as i64);
    Moment::new(UNIX_EPOCH_TICKS + ticks, 0)
}

pub fn load_settings(path: &Path) -> Settings {
    let platform = HostPlatform::current();
    read_text(path).map_or_else(
        |_| Settings::defaults(platform),
        |text| Settings::read(&text, platform),
    )
}

pub fn save_settings(path: &Path, settings: &Settings) -> io::Result<()> {
    let existing = match read_text(path) {
        Ok(text) => text,
        Err(e)
            if matches!(
                e.kind(),
                io::ErrorKind::NotFound | io::ErrorKind::InvalidData
            ) =>
        {
            String::new()
        }
        Err(e) => return Err(e),
    };
    write_text(path, &settings.merge_into(&existing))
}

pub fn load_health(path: &Path) -> Health {
    read_text(path).map_or_else(|_| Health::default(), |text| Health::read(&text))
}

pub fn record_success(path: &Path, now: Moment) -> io::Result<Health> {
    let health = Health::succeeded(now);
    write_text(path, &health.to_json())?;
    Ok(health)
}

pub fn record_failure(path: &Path, now: Moment, reason: &str) -> io::Result<Health> {
    let health = load_health(path).failed(now, reason);
    write_text(path, &health.to_json())?;
    Ok(health)
}

pub fn read_marker(path: &Path) -> io::Result<Option<String>> {
    match read_text(path) {
        Ok(text) => Ok(Some(text.trim().to_owned())),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}

pub fn write_marker(path: &Path, version: &str) -> io::Result<()> {
    fs::write(path, version)
}
