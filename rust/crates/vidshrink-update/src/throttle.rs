use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::{Duration, Instant};

pub struct Throttle {
    bytes_per_second: u64,
    active: Box<dyn Fn() -> bool + Send + Sync>,
    window: Option<(Instant, u64)>,
}

impl Throttle {
    pub fn new(bytes_per_second: u64, active: impl Fn() -> bool + Send + Sync + 'static) -> Self {
        Self {
            bytes_per_second: bytes_per_second.max(1),
            active: Box::new(active),
            window: None,
        }
    }

    pub fn account(&mut self, now: Instant, bytes: u64) -> Duration {
        if !(self.active)() {
            self.window = None;
            return Duration::ZERO;
        }
        let (start, sent) = self.window.get_or_insert((now, 0));
        *sent += bytes;
        let allowed = Duration::from_secs_f64(*sent as f64 / self.bytes_per_second as f64);
        allowed.saturating_sub(now.saturating_duration_since(*start))
    }

    pub(crate) fn pace(&mut self, bytes: u64, cancel: &AtomicBool) {
        let until = Instant::now() + self.account(Instant::now(), bytes);
        while !cancel.load(Ordering::Relaxed) {
            let left = until.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return;
            }
            thread::sleep(left.min(Duration::from_millis(100)));
        }
    }
}
