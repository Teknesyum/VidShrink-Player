use std::io;
use std::path::{Path, absolute};
use std::time::Duration;

use vidshrink_core::media::MEGABAYT;

const EXTRA_MB: f64 = 200.0;
const TARGET_MULTIPLIER: f64 = 3.0;

pub const PAUSE_BELOW_BYTES: u64 = (EXTRA_MB * MEGABAYT) as u64;
pub const RECORDER_LOW_BELOW_BYTES: u64 = (1000.0 * MEGABAYT) as u64;
pub const RECORDER_CHECK_INTERVAL: Duration = Duration::from_secs(10);

pub fn free_bytes(path: &Path) -> io::Result<u64> {
    let full = absolute(path)?;
    let folder = full
        .ancestors()
        .find(|p| p.is_dir())
        .ok_or(io::ErrorKind::NotFound)?;
    fs4::available_space(folder)
}

pub fn required_bytes(target_mb: f64) -> u64 {
    ((target_mb * TARGET_MULTIPLIER + EXTRA_MB) * MEGABAYT) as u64
}

pub fn has_enough_space(free: u64, target_mb: f64) -> bool {
    free >= required_bytes(target_mb)
}

pub fn should_pause(free: u64) -> bool {
    free < PAUSE_BELOW_BYTES
}

pub fn is_low_for_recording(free: u64) -> bool {
    free < RECORDER_LOW_BELOW_BYTES
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gereken_alan_hedefin_uc_kati_ve_iki_yuz() {
        for (target, free_mb, expected) in [
            (100.0, 500, true),
            (100.0, 499, false),
            (0.0, 200, true),
            (0.0, 199, false),
        ] {
            assert_eq!(has_enough_space(free_mb * 1_000_000, target), expected);
        }
        assert_eq!(required_bytes(100.0), 500_000_000);
        assert!(should_pause(199_999_999) && !should_pause(200_000_000));
        assert!(is_low_for_recording(999_999_999) && !is_low_for_recording(1_000_000_000));
    }

    #[test]
    fn olmayan_dosyanin_surucusu_okunur() {
        let missing = std::env::temp_dir().join("yok").join("daha-yok.mp4");
        assert!(free_bytes(&missing).unwrap() > 0);
    }
}
