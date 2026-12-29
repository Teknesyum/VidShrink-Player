use crate::sayi::us;

const APPROACH: f64 = 0.08;
const MINIMUM_STEP: f64 = 0.2;
const CREEP: f64 = 0.006;
const FRAME_MILLISECONDS: f64 = 16.0;
const BURST_FRAMES: f64 = 24.0;
const BURST_APPROACH: f64 = 0.2;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InstallState {
    Running,
    Done,
    Failed,
}

#[derive(Debug, Clone)]
pub struct Progress {
    percent: f64,
    ceiling: f64,
    bar: f64,
    burst_used: f64,
    state: InstallState,
    history: Vec<String>,
}

impl Default for Progress {
    fn default() -> Self {
        Self {
            percent: 0.0,
            ceiling: 0.0,
            bar: 0.0,
            burst_used: 0.0,
            state: InstallState::Running,
            history: Vec::new(),
        }
    }
}

fn clamp(value: f64) -> f64 {
    if value.is_nan() {
        0.0
    } else {
        value.clamp(0.0, 100.0)
    }
}

impl Progress {
    pub fn percent(&self) -> f64 {
        self.percent
    }

    pub fn ceiling(&self) -> f64 {
        self.ceiling
    }

    pub fn bar(&self) -> f64 {
        self.bar
    }

    pub fn state(&self) -> InstallState {
        self.state
    }

    pub fn history(&self) -> &[String] {
        &self.history
    }

    pub fn step(&mut self, percent: f64, ceiling: f64, sentence: &str) {
        self.percent = self.percent.max(clamp(percent));
        self.ceiling = self.percent.max(clamp(ceiling));
        self.history.push(sentence.to_owned());
    }

    pub fn advance(&mut self, milliseconds: f64) {
        let frames = (milliseconds / FRAME_MILLISECONDS).clamp(0.0, 1.0 / APPROACH);
        let burst = frames.min((BURST_FRAMES - self.burst_used).max(0.0));
        self.burst_used += burst;
        if burst > 0.0 {
            self.shift(burst, BURST_APPROACH, APPROACH);
        }
        if frames - burst > 0.0 {
            self.shift(frames - burst, APPROACH, CREEP);
        }
    }

    fn shift(&mut self, frames: f64, approach: f64, creep: f64) {
        if self.bar < self.percent {
            let step = ((self.percent - self.bar) * (1.0 - us(1.0 - approach, frames)))
                .max(MINIMUM_STEP * frames);
            self.bar = self.percent.min(self.bar + step);
        } else if self.bar < self.ceiling {
            let step = (self.ceiling - self.bar) * (1.0 - us(1.0 - creep, frames));
            self.bar = self.ceiling.min(self.bar + step);
        }
    }

    pub fn finish(&mut self, succeeded: bool, sentence: &str) {
        self.state = if succeeded {
            InstallState::Done
        } else {
            InstallState::Failed
        };
        if succeeded {
            self.percent = 100.0;
            self.bar = 100.0;
        }
        self.ceiling = self.percent;
        self.history.push(sentence.to_owned());
    }
}
