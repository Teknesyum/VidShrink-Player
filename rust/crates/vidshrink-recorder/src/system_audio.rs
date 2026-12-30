use std::io;
use std::sync::Arc;
use std::sync::atomic::{AtomicI64, AtomicU8, Ordering};

use crate::audio::LOOPBACK_PIPE;

#[cfg(windows)]
mod windows_audio;

#[cfg(windows)]
pub(crate) use windows_audio::list_sessions;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SystemAudioState {
    Capturing,
    Switched,
    Unavailable,
}

pub(crate) struct Feed {
    state: Arc<AtomicU8>,
    anchor: Arc<AtomicI64>,
    #[cfg(windows)]
    _worker: windows_audio::Worker,
}

impl Feed {
    pub(crate) fn bind(arguments: &mut [String]) -> io::Result<Option<Self>> {
        let Some((argument, suffix)) = arguments.iter_mut().find_map(|arg| {
            let suffix = arg.strip_prefix(LOOPBACK_PIPE)?;
            if suffix.is_empty()
                || suffix
                    .strip_prefix("-app-")
                    .is_some_and(|name| !name.is_empty())
            {
                let suffix = suffix.to_owned();
                Some((arg, suffix))
            } else {
                None
            }
        }) else {
            return Ok(None);
        };

        #[cfg(windows)]
        {
            let state = Arc::new(AtomicU8::new(0));
            let anchor = Arc::new(AtomicI64::new(0));
            let (path, worker) = windows_audio::Worker::start(
                state.clone(),
                anchor.clone(),
                suffix.strip_prefix("-app-").map(str::to_owned),
            )?;
            *argument = path;
            Ok(Some(Self {
                state,
                anchor,
                _worker: worker,
            }))
        }
        #[cfg(not(windows))]
        {
            let _ = (argument, suffix);
            Err(io::Error::new(
                io::ErrorKind::Unsupported,
                "WASAPI loopback requires Windows",
            ))
        }
    }

    pub(crate) fn state(&self) -> SystemAudioState {
        match self.state.load(Ordering::Relaxed) {
            1 => SystemAudioState::Capturing,
            2 => SystemAudioState::Switched,
            _ => SystemAudioState::Unavailable,
        }
    }

    pub(crate) fn anchor(&self) -> impl FnMut(&str) + Send + 'static + use<> {
        let anchor = self.anchor.clone();
        move |line| {
            if let Some(micros) = capture_start(line) {
                let _ = anchor.compare_exchange(0, micros, Ordering::Relaxed, Ordering::Relaxed);
            }
        }
    }
}

fn capture_start(line: &str) -> Option<i64> {
    if !line.contains("Duration:") {
        return None;
    }
    let (_, start) = line.split_once("start: ")?;
    let value: f64 = start.split(',').next()?.trim().parse().ok()?;
    (value > 1e9 && value < 1e11).then_some((value * 1_000_000.0) as i64)
}

#[cfg(any(windows, test))]
fn timeline_step(due: u64, written: u64, captured: usize) -> (usize, usize) {
    use crate::audio::LOOPBACK_SAMPLE_RATE;
    let rate = LOOPBACK_SAMPLE_RATE as usize;
    let written_and_captured = written.saturating_add(captured as u64);
    let behind = due.saturating_sub(written_and_captured);
    let tolerance = if captured > 0 {
        rate * 30 / 1000
    } else {
        rate / 10
    };
    if behind > tolerance as u64 {
        (behind.min(rate as u64) as usize, 0)
    } else {
        let ahead = written_and_captured.saturating_sub(due);
        if ahead > (rate / 10) as u64 {
            (0, ahead.min(captured as u64) as usize)
        } else {
            (0, 0)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ffmpeg_anchor_and_audio_clock_tolerances() {
        assert_eq!(
            capture_start("  Duration: N/A, start: 1750000000.125, bitrate: N/A"),
            Some(1_750_000_000_125_000)
        );
        assert_eq!(
            capture_start("  Duration: N/A, start: 0.125, bitrate: N/A"),
            None
        );
        assert_eq!(timeline_step(4_800, 0, 0), (0, 0));
        assert_eq!(timeline_step(4_801, 0, 0), (4_801, 0));
        assert_eq!(timeline_step(2_100, 0, 480), (1_620, 0));
        assert_eq!(timeline_step(0, 4_800, 480), (0, 480));
        assert_eq!(timeline_step(100_000, 0, 0), (48_000, 0));
    }
}
