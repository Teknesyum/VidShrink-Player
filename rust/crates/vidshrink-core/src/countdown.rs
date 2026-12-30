use std::time::{Duration, Instant};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PausableCountdown {
    remaining: Duration,
    resumed_at: Option<Instant>,
}

impl PausableCountdown {
    pub const fn new(duration: Duration) -> Self {
        Self {
            remaining: duration,
            resumed_at: None,
        }
    }

    pub const fn paused(&self) -> bool {
        self.resumed_at.is_none()
    }

    pub fn remaining(&self, now: Instant) -> Duration {
        self.resumed_at.map_or(self.remaining, |start| {
            self.remaining
                .saturating_sub(now.saturating_duration_since(start))
        })
    }

    pub fn elapsed(&self, now: Instant) -> bool {
        self.remaining(now).is_zero()
    }

    pub fn resume(&mut self, now: Instant) {
        self.resumed_at.get_or_insert(now);
    }

    pub fn pause(&mut self, now: Instant) {
        self.remaining = self.remaining(now);
        self.resumed_at = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn duraklatinca_kalan_sure_saklanir() {
        let t = Instant::now();
        let sn = Duration::from_secs;
        let mut sayac = PausableCountdown::new(sn(10));
        assert!(sayac.paused());
        assert_eq!(sayac.remaining(t + sn(30)), sn(10));
        sayac.resume(t);
        sayac.resume(t + sn(3));
        assert_eq!(sayac.remaining(t + sn(4)), sn(6));
        sayac.pause(t + sn(4));
        sayac.pause(t + sn(9));
        assert_eq!(sayac.remaining(t + sn(50)), sn(6));
        sayac.resume(t + sn(50));
        assert!(!sayac.elapsed(t + sn(55)));
        assert!(sayac.elapsed(t + sn(56)));
        assert_eq!(sayac.remaining(t + sn(90)), Duration::ZERO);
    }
}
