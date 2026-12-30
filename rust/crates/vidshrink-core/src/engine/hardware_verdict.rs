use serde::Serialize;

use super::{codec, plan::EncoderProbeState};

pub const PROBE_BUDGET_MS: i64 = 1500;

#[derive(Debug, Clone)]
pub struct EncoderProbeResult {
    pub codec: String,
    pub succeeded: bool,
    pub elapsed_ms: i64,
    pub measured: bool,
}

impl EncoderProbeResult {
    pub fn missing(codec: impl Into<String>) -> Self {
        Self {
            codec: codec.into(),
            succeeded: false,
            elapsed_ms: 0,
            measured: true,
        }
    }

    pub fn unmeasured(codec: impl Into<String>, elapsed_ms: i64) -> Self {
        Self {
            codec: codec.into(),
            succeeded: false,
            elapsed_ms,
            measured: false,
        }
    }

    pub fn state(&self) -> EncoderProbeState {
        if !self.measured {
            EncoderProbeState::Unmeasured
        } else if self.succeeded {
            EncoderProbeState::Working
        } else {
            EncoderProbeState::NotWorking
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum Reason {
    NotProbed,
    ProbeFailed,
    ProbeSlow,
    NoHardwareEncoder,
    BitrateFloorTooHigh,
    Usable,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HardwareVerdict {
    pub enable_fast_mode: bool,
    pub reason: Reason,
    pub codec: String,
    pub elapsed_ms: i64,
    pub requested_bitrate_k: i32,
    pub usable_bitrate_k: i32,
    pub measured: bool,
}

impl HardwareVerdict {
    pub fn not_probed() -> Self {
        Self {
            enable_fast_mode: false,
            reason: Reason::NotProbed,
            codec: String::new(),
            elapsed_ms: 0,
            requested_bitrate_k: 0,
            usable_bitrate_k: 0,
            measured: false,
        }
    }

    pub fn decide(
        probe: &EncoderProbeResult,
        requested_bitrate_k: i32,
        width: i32,
        height: i32,
        fps: f64,
    ) -> Self {
        let (reason, usable_bitrate_k, measured) = if !codec::is_hardware(&probe.codec) {
            (Reason::NoHardwareEncoder, 0, true)
        } else if !probe.succeeded {
            (Reason::ProbeFailed, 0, probe.measured)
        } else {
            let usable = codec::usable_bitrate_k(&probe.codec, width, height, fps);
            let reason = if probe.elapsed_ms > PROBE_BUDGET_MS {
                Reason::ProbeSlow
            } else if requested_bitrate_k <= 0 || requested_bitrate_k < usable {
                Reason::BitrateFloorTooHigh
            } else {
                Reason::Usable
            };
            (reason, usable, true)
        };
        Self {
            enable_fast_mode: reason == Reason::Usable,
            reason,
            codec: probe.codec.clone(),
            elapsed_ms: probe.elapsed_ms,
            requested_bitrate_k,
            usable_bitrate_k,
            measured,
        }
    }

    pub fn headroom_ratio(&self) -> f64 {
        if self.usable_bitrate_k <= 0 {
            0.0
        } else {
            f64::from(self.requested_bitrate_k) / f64::from(self.usable_bitrate_k)
        }
    }

    pub fn apply_to(&self, fast_gpu: &mut Option<bool>) -> bool {
        if self.reason == Reason::NotProbed || fast_gpu.is_some() {
            return false;
        }
        *fast_gpu = Some(self.enable_fast_mode);
        true
    }
}

pub fn reprobe_requested(value: Option<&str>) -> bool {
    value.is_some_and(|value| !value.trim().is_empty() && value != "0")
}
