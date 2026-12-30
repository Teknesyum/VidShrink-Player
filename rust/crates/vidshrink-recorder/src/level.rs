use std::io::{self, Read};
use std::process::Child;
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};

use vidshrink_core::engine::plan::EncodePriority;
use vidshrink_ffmpeg::tools::{self, Tools};

use crate::audio::{self, AudioCaptureDevice};
use crate::system_audio::Feed;

pub const WINDOW_SAMPLES: usize = 200;
pub const WINDOW_SECONDS: f64 = 0.025;
pub const SETTLED_FRACTION: f64 = 0.0005;
const FLOOR: f64 = -60.0;

pub fn db(peak: i32) -> f64 {
    if peak <= 0 {
        f64::NEG_INFINITY
    } else {
        20.0 * (peak.min(32768) as f64 / 32768.0).log10()
    }
}

pub fn fraction(db: f64) -> f64 {
    if db.is_nan() || db <= -50.0 {
        0.0
    } else if db >= 0.0 {
        1.0
    } else {
        (db - FLOOR) / -FLOOR
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Hold {
    pub db: f64,
    pub held_seconds: f64,
}

impl Default for Hold {
    fn default() -> Self {
        Self {
            db: FLOOR,
            held_seconds: 0.0,
        }
    }
}

fn nonnegative(elapsed: f64) -> f64 {
    if elapsed < 0.0 { 0.0 } else { elapsed }
}

impl Hold {
    pub fn advance(self, measured: f64, elapsed: f64) -> Self {
        let measured = if measured.is_nan() {
            FLOOR
        } else {
            measured.clamp(FLOOR, 0.0)
        };
        if measured >= self.db {
            return Self {
                db: measured,
                held_seconds: 0.0,
            };
        }
        let elapsed = nonnegative(elapsed);
        let held_seconds = self.held_seconds + elapsed;
        let db = if held_seconds <= 0.5 {
            self.db
        } else if elapsed.is_nan() || self.db.is_nan() {
            f64::NAN
        } else {
            measured.max(self.db - 30.0 * elapsed)
        };
        Self { db, held_seconds }
    }
}

pub fn smooth(shown: f64, target: f64, elapsed: f64) -> f64 {
    let tau = if target >= shown { 0.02 } else { 0.09 };
    let next = target + (shown - target) * (-nonnegative(elapsed) / tau).exp();
    if (next - target).abs() < SETTLED_FRACTION / 4.0 {
        target
    } else {
        next
    }
}

#[derive(Default)]
pub struct Window {
    pending: Option<u8>,
    peak: i32,
    count: usize,
}

impl Window {
    pub fn add(&mut self, bytes: &[u8], mut emit: impl FnMut(f64)) {
        for &high in bytes {
            let Some(low) = self.pending.take() else {
                self.pending = Some(high);
                continue;
            };
            self.peak = self
                .peak
                .max(i32::from(i16::from_le_bytes([low, high])).abs());
            self.count += 1;
            if self.count == WINDOW_SAMPLES {
                emit(db(self.peak));
                self.count = 0;
                self.peak = 0;
            }
        }
    }
}

pub fn arguments(input: &[String]) -> Vec<String> {
    let mut args = crate::args([
        "-hide_banner",
        "-nostdin",
        "-loglevel",
        "error",
        "-threads",
        "1",
    ]);
    for (i, arg) in input.iter().enumerate() {
        args.push(arg.clone());
        if i > 0 && input[i - 1] == "-f" && arg == "dshow" {
            args.extend(crate::args(["-audio_buffer_size", "25"]));
        }
    }
    args.extend(crate::args([
        "-vn", "-sn", "-dn", "-ac", "1", "-ar", "8000", "-threads", "1", "-f", "s16le", "pipe:1",
    ]));
    args
}

#[derive(Debug, PartialEq)]
pub enum LevelEvent {
    Level { measured: f64, hold: Hold },
    Ended,
}

pub struct LevelSource {
    child: Child,
    feed: Option<Feed>,
    pump: Option<JoinHandle<()>>,
    events: Arc<Mutex<Pending>>,
}

#[derive(Default)]
struct Pending {
    level: Option<(f64, Hold)>,
    ended: bool,
}

impl LevelSource {
    pub fn open(tools: &Tools, device: &AudioCaptureDevice) -> io::Result<Self> {
        if !cfg!(windows) {
            return Err(io::ErrorKind::Unsupported.into());
        }
        let input = audio::input_arguments(device)
            .map_err(|err| io::Error::new(io::ErrorKind::InvalidInput, err))?;
        Self::start(tools, &input)
    }

    fn start(tools: &Tools, input: &[String]) -> io::Result<Self> {
        let mut args = arguments(input);
        let feed = Feed::bind(&mut args)?;
        let mut child = tools::spawn(&tools.ffmpeg, &args, EncodePriority::BelowNormal)?;
        let mut stdout = child.stdout.take().expect("spawn pipes stdout");
        let mut stderr = child.stderr.take().expect("spawn pipes stderr");
        let drain = thread::spawn(move || {
            let _ = io::copy(&mut stderr, &mut io::sink());
        });
        let events = Arc::new(Mutex::new(Pending::default()));
        let latest = events.clone();
        let pump = thread::spawn(move || {
            let mut window = Window::default();
            let mut bytes = [0; WINDOW_SAMPLES * 2];
            let mut hold = Hold::default();
            while let Ok(n @ 1..) = stdout.read(&mut bytes) {
                window.add(&bytes[..n], |measured| {
                    hold = hold.advance(measured, WINDOW_SECONDS);
                    latest.lock().unwrap().level = Some((measured, hold));
                });
            }
            let _ = drain.join();
            latest.lock().unwrap().ended = true;
        });
        Ok(Self {
            child,
            feed,
            pump: Some(pump),
            events,
        })
    }

    pub fn poll(&mut self) -> Option<LevelEvent> {
        let mut events = self.events.lock().unwrap();
        if let Some((measured, hold)) = events.level.take() {
            Some(LevelEvent::Level { measured, hold })
        } else if std::mem::take(&mut events.ended) {
            Some(LevelEvent::Ended)
        } else {
            None
        }
    }
}

impl Drop for LevelSource {
    fn drop(&mut self) {
        drop(self.feed.take());
        tools::stop(&mut self.child);
        if let Some(pump) = self.pump.take() {
            let _ = pump.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn synthetic_pcm_source() {
        let Ok(tools) = Tools::locate(None) else {
            eprintln!("SKIPPED: ffmpeg and ffprobe unavailable");
            return;
        };
        let mut source = LevelSource::start(
            &tools,
            &crate::args(["-f", "lavfi", "-i", "sine=f=440:r=8000:d=0.15"]),
        )
        .unwrap();
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        let mut saw_level = false;
        while std::time::Instant::now() < deadline {
            match source.poll() {
                Some(LevelEvent::Level { measured, hold }) => {
                    assert!((-19.0..-17.0).contains(&measured), "{measured}");
                    assert!((-19.0..-17.0).contains(&hold.db), "{hold:?}");
                    saw_level = true;
                }
                Some(LevelEvent::Ended) => {
                    assert!(saw_level);
                    return;
                }
                None => thread::sleep(std::time::Duration::from_millis(10)),
            }
        }
        panic!("level source did not finish");
    }
}
