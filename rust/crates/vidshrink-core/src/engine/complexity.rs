use serde::{Deserialize, Serialize};

use super::codec;
use super::plan::{EncodeMode, EncodePlan};
use crate::media::MediaInfo;
use crate::sayi::{us, yuvarla_uzak};

pub const PROBE_CRF: f64 = 23.0;
pub const PROBE_PRESET: &str = "medium";
pub const PROBE_SCALE: f64 = 0.5;
const SOURCE_SLACK_FACTOR: f64 = 0.82;
const DEFAULT_DETAIL_EXPONENT: f64 = 0.55;
const LOW_SCALE_DAMPING: f64 = 0.3;
const DETAIL_EXPONENT_MIN: f64 = -0.2;
const DETAIL_EXPONENT_MAX: f64 = 1.4;
pub const DEFAULT_MOTION_EXPONENT: f64 = 0.871;
const MOTION_EXPONENT_MIN: f64 = 0.0;
const MOTION_EXPONENT_MAX: f64 = 1.4;
pub const FLOOR_COMPLEXITY_ANCHOR: f64 = 0.1264;
const FLOOR_ADAPT_EXPONENT: f64 = 0.5;
const FLOOR_ADAPT_MIN: f64 = 0.6;
const FLOOR_ADAPT_MAX: f64 = 1.6;
const HALVING_STEP_MIN: f64 = 3.0;
const HALVING_STEP_MAX: f64 = 12.0;
const LEVEL_FACTOR_MIN: f64 = 0.1;
const LEVEL_FACTOR_MAX: f64 = 10.0;
pub const WINDOW_BIAS_MIN: f64 = 0.5;
pub const WINDOW_BIAS_MAX: f64 = 2.0;
pub const SAMPLE_WINDOW_SECONDS: f64 = 2.0;
pub const SAMPLE_MOTION_FPS_RATIO: f64 = 0.5;
pub const SAMPLE_CONTAINER_FIXED_BYTES: f64 = 764.3;
pub const SAMPLE_CONTAINER_BYTES_PER_FRAME: f64 = 6.545;
pub const REFERENCE_VMAF_NEG_MIN: f64 = 1.0;
pub const REFERENCE_VMAF_NEG_MAX: f64 = 100.0;
const QUALITY_SLOPE_MIN_SPREAD_HALVINGS: f64 = 0.25;
const QUALITY_SLOPE_MIN: f64 = 1.5;
const QUALITY_SLOPE_MAX: f64 = 15.0;
const SPEED_BAND: f64 = 0.30;
const CALIBRATED_BAND: f64 = 0.05;
const PACKET_BIAS_BAND: f64 = 0.08;
const MEASURED_BAND: f64 = 0.14;
const ESTIMATED_BAND: f64 = 0.32;
const SCALE_TOLERANCE: f64 = 0.005;
const FPS_TOLERANCE: f64 = 0.01;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CalibrationSignature {
    pub codec: String,
    pub width: i32,
    pub height: i32,
    pub fps: f64,
    pub scale: f64,
}

impl CalibrationSignature {
    pub fn matches(&self, codec: &str, scale: f64, fps: f64) -> bool {
        self.codec.eq_ignore_ascii_case(codec)
            && (self.scale - scale).abs() <= SCALE_TOLERANCE
            && (self.fps - fps).abs() <= FPS_TOLERANCE
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EncodeSpeed {
    pub codec: String,
    pub preset: String,
    pub width: i32,
    pub height: i32,
    pub frames_per_second: f64,
    pub frames: i64,
    pub seconds: f64,
}

impl EncodeSpeed {
    pub fn matches(&self, plan: &EncodePlan) -> bool {
        self.codec.eq_ignore_ascii_case(&plan.codec)
            && self.preset.eq_ignore_ascii_case(&plan.preset)
            && self.width == plan.width
            && self.height == plan.height
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TimeEstimate {
    pub expected_seconds: f64,
    pub low_seconds: f64,
    pub high_seconds: f64,
    pub stream_copy: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum WindowBiasSource {
    None,
    Packets,
    Scan,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct QualitySample {
    pub bppf: f64,
    pub vmaf_neg: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct QualityAnchor {
    pub bppf: f64,
    pub vmaf_neg: f64,
    pub points: usize,
    pub spread_halvings: f64,
    pub per_halving: Option<f64>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct QualityLevel {
    pub at_reference: f64,
    pub per_halving: f64,
    pub measured: bool,
    pub slope_measured: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SizeEstimate {
    pub expected_mb: f64,
    pub low_mb: f64,
    pub high_mb: f64,
    pub measured: bool,
    pub enforced: bool,
}

#[derive(Debug, Clone, Copy)]
pub struct Probe {
    pub full_scale_bppf: f64,
    pub half_scale_bppf: f64,
    pub half_fps_bppf: f64,
    pub sampled_seconds: f64,
    pub sampled_frames: i64,
    pub window_bias: f64,
    pub bias_source: WindowBiasSource,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ComplexityProfile {
    pub reference_bppf: f64,
    pub measured: bool,
    pub detail_exponent: f64,
    pub motion_exponent: f64,
    pub motion_measured: bool,
    pub sampled_seconds: f64,
    pub sampled_frames: i64,
    pub level_factor: f64,
    pub halving_step: f64,
    pub calibration: Option<CalibrationSignature>,
    pub speed: Option<EncodeSpeed>,
    pub window_bias: f64,
    pub bias_source: WindowBiasSource,
    pub quality_anchor: Option<QualityAnchor>,
    pub sample_container_bias_removed: bool,
    pub mean_luma: Option<f64>,
}

fn is_usable(value: f64) -> bool {
    value.is_finite() && value > 0.0
}

impl ComplexityProfile {
    pub fn new(reference_bppf: f64, measured: bool) -> Self {
        Self {
            reference_bppf,
            measured,
            detail_exponent: DEFAULT_DETAIL_EXPONENT,
            motion_exponent: DEFAULT_MOTION_EXPONENT,
            motion_measured: false,
            sampled_seconds: 0.0,
            sampled_frames: 0,
            level_factor: 1.0,
            halving_step: 0.0,
            calibration: None,
            speed: None,
            window_bias: 1.0,
            bias_source: WindowBiasSource::None,
            quality_anchor: None,
            sample_container_bias_removed: false,
            mean_luma: None,
        }
    }

    pub fn from_source_bitrate(info: &MediaInfo) -> Self {
        let video_bps = ((info.total_bitrate_bps - info.audio_bitrate_bps) as f64).max(1.0);
        let source_bppf =
            video_bps / (f64::from(info.width) * f64::from(info.height) * info.fps).max(1.0);
        let x264 =
            source_bppf / codec::source_bitrate_need(&info.video_codec) * SOURCE_SLACK_FACTOR;
        Self {
            window_bias: 0.0,
            ..Self::new(x264.clamp(0.004, 1.5), false)
        }
    }

    pub fn from_probe(probe: Probe) -> Self {
        let full = probe.full_scale_bppf;
        let detail_exponent = if full > 0.0 && probe.half_scale_bppf > 0.0 {
            ((probe.half_scale_bppf / full).ln() / PROBE_SCALE.ln())
                .clamp(DETAIL_EXPONENT_MIN, DETAIL_EXPONENT_MAX)
        } else {
            DEFAULT_DETAIL_EXPONENT
        };
        let motion_measured = full > 0.0 && probe.half_fps_bppf > 0.0;
        let motion_exponent = if motion_measured {
            (probe.half_fps_bppf / full)
                .log2()
                .clamp(MOTION_EXPONENT_MIN, MOTION_EXPONENT_MAX)
        } else {
            DEFAULT_MOTION_EXPONENT
        };
        let bias = if Self::is_trusted_bias(probe.window_bias) {
            probe.window_bias
        } else {
            0.0
        };
        let corrected = if bias > 0.0 { full / bias } else { full };
        Self {
            detail_exponent,
            motion_exponent,
            motion_measured,
            sampled_seconds: probe.sampled_seconds,
            sampled_frames: probe.sampled_frames,
            window_bias: bias,
            bias_source: if bias > 0.0 {
                probe.bias_source
            } else {
                WindowBiasSource::None
            },
            ..Self::new(corrected.clamp(0.002, 2.0), true)
        }
    }

    pub fn is_trusted_bias(bias: f64) -> bool {
        (WINDOW_BIAS_MIN..=WINDOW_BIAS_MAX).contains(&bias)
    }

    pub fn calibrated(&self) -> bool {
        self.calibration.is_some() && self.level_factor > 0.0 && self.halving_step > 0.0
    }

    pub fn window_bias_known(&self) -> bool {
        is_usable(self.window_bias)
    }

    fn window_domain_factor(&self) -> f64 {
        if self.window_bias_known() {
            self.window_bias
        } else {
            1.0
        }
    }

    fn band(&self, calibrated: bool) -> f64 {
        if calibrated && self.window_bias_known() {
            match self.bias_source {
                WindowBiasSource::Scan => CALIBRATED_BAND,
                WindowBiasSource::Packets => PACKET_BIAS_BAND,
                WindowBiasSource::None => MEASURED_BAND,
            }
        } else if self.measured {
            MEASURED_BAND
        } else {
            ESTIMATED_BAND
        }
    }

    pub fn estimate_band(&self) -> f64 {
        self.band(self.calibrated())
    }

    pub fn estimate_band_for(&self, codec: &str, scale: f64, fps: f64) -> f64 {
        self.band(self.applies_to(codec, scale, fps))
    }

    pub fn without_sample_container_bias(&self, width: i32, height: i32) -> Self {
        if self.sample_container_bias_removed || !self.measured || width <= 0 || height <= 0 {
            return self.clone();
        }
        let windows = yuvarla_uzak(self.sampled_seconds / SAMPLE_WINDOW_SECONDS, 0) as i32;
        if windows <= 0 || self.sampled_frames <= 0 {
            return self.clone();
        }
        let frames_per_window = self.sampled_frames as f64 / f64::from(windows);
        if frames_per_window < 1.0 {
            return self.clone();
        }
        let pixels = f64::from(width) * f64::from(height);
        let bytes_per_frame = self.probe_bppf() * pixels / 8.0;
        let clean_full = bytes_per_frame
            - (SAMPLE_CONTAINER_FIXED_BYTES / frames_per_window + SAMPLE_CONTAINER_BYTES_PER_FRAME);
        if clean_full <= 0.0 {
            return self.clone();
        }
        let mut motion = self.motion_exponent;
        if self.motion_measured {
            let motion_frames = frames_per_window * SAMPLE_MOTION_FPS_RATIO;
            let clean_motion = bytes_per_frame * us(2f64, self.motion_exponent)
                - (SAMPLE_CONTAINER_FIXED_BYTES / motion_frames + SAMPLE_CONTAINER_BYTES_PER_FRAME);
            if clean_motion > 0.0 {
                motion = (clean_motion / clean_full)
                    .log2()
                    .clamp(MOTION_EXPONENT_MIN, MOTION_EXPONENT_MAX);
            }
        }
        let clean_bppf = clean_full * 8.0 / pixels;
        let reference = if self.window_bias_known() {
            clean_bppf / self.window_bias
        } else {
            clean_bppf
        };
        Self {
            reference_bppf: reference.clamp(0.002, 2.0),
            motion_exponent: motion,
            sample_container_bias_removed: true,
            ..self.clone()
        }
    }

    pub fn probe_bppf(&self) -> f64 {
        self.reference_bppf * self.window_domain_factor()
    }

    pub fn level(&self) -> QualityLevel {
        let Some(anchor) = self.quality_anchor else {
            return QualityLevel {
                at_reference: codec::PRIOR_QUALITY_AT_REFERENCE,
                per_halving: codec::PRIOR_QUALITY_PER_HALVING,
                measured: false,
                slope_measured: false,
            };
        };
        let per_halving = anchor
            .per_halving
            .unwrap_or(codec::PRIOR_QUALITY_PER_HALVING);
        let offset = (anchor.bppf.max(1e-9) / self.reference_bppf.max(1e-9)).log2();
        QualityLevel {
            at_reference: (anchor.vmaf_neg - per_halving * offset)
                .clamp(REFERENCE_VMAF_NEG_MIN, REFERENCE_VMAF_NEG_MAX),
            per_halving,
            measured: true,
            slope_measured: anchor.per_halving.is_some_and(|p| p > 0.0),
        }
    }

    pub fn with_probe_quality(&self, vmaf_neg_per_window: &[f64]) -> Self {
        let bppf = self.probe_bppf();
        let samples: Vec<_> = vmaf_neg_per_window
            .iter()
            .map(|&vmaf_neg| QualitySample { bppf, vmaf_neg })
            .collect();
        self.with_measured_quality(&samples)
    }

    pub fn with_measured_quality(&self, samples: &[QualitySample]) -> Self {
        let usable: Vec<_> = samples
            .iter()
            .filter(|s| {
                is_usable(s.bppf) && is_usable(s.vmaf_neg) && s.vmaf_neg <= REFERENCE_VMAF_NEG_MAX
            })
            .collect();
        if usable.is_empty() {
            return Self {
                quality_anchor: None,
                ..self.clone()
            };
        }
        let n = usable.len() as f64;
        let logs: Vec<f64> = usable.iter().map(|s| s.bppf.log2()).collect();
        let mean_log = logs.iter().sum::<f64>() / n;
        let mean_vmaf = usable.iter().map(|s| s.vmaf_neg).sum::<f64>() / n;
        let max = logs.iter().copied().fold(f64::NEG_INFINITY, f64::max);
        let min = logs.iter().copied().fold(f64::INFINITY, f64::min);
        let spread = max - min;
        let mut slope = None;
        if spread >= QUALITY_SLOPE_MIN_SPREAD_HALVINGS {
            let sxx: f64 = logs.iter().map(|l| (l - mean_log) * (l - mean_log)).sum();
            let sxy: f64 = logs
                .iter()
                .zip(&usable)
                .map(|(l, s)| (l - mean_log) * (s.vmaf_neg - mean_vmaf))
                .sum();
            if sxx > 0.0 {
                slope =
                    Some(sxy / sxx).filter(|f| (QUALITY_SLOPE_MIN..=QUALITY_SLOPE_MAX).contains(f));
            }
        }
        Self {
            quality_anchor: Some(QualityAnchor {
                bppf: us(2f64, mean_log),
                vmaf_neg: mean_vmaf,
                points: usable.len(),
                spread_halvings: spread,
                per_halving: slope,
            }),
            ..self.clone()
        }
    }

    pub fn scale_factor(&self, scale: f64) -> f64 {
        let s = scale.clamp(0.05, 1.0);
        if s >= PROBE_SCALE {
            return us(s, self.detail_exponent);
        }
        us(PROBE_SCALE, self.detail_exponent)
            * us(s / PROBE_SCALE, self.detail_exponent * LOW_SCALE_DAMPING)
    }

    pub fn required_bppf(&self, codec: &str, scale: f64, fps: f64, source_fps: f64) -> f64 {
        self.reference_bppf
            * codec::relative_bitrate_need(codec)
            * self.scale_factor(scale)
            * self.temporal_factor(fps, source_fps)
    }

    pub fn temporal_factor(&self, fps: f64, source_fps: f64) -> f64 {
        us((fps / source_fps.max(0.1)).max(0.05), -self.motion_exponent)
    }

    pub fn floor_bppf(&self, codec: &str, fps: f64, source_fps: f64) -> f64 {
        codec::floor_bppf(codec) * self.floor_adaptation() * self.temporal_factor(fps, source_fps)
    }

    pub fn floor_adaptation(&self) -> f64 {
        if self.measured && self.reference_bppf > 0.0 {
            us(
                self.reference_bppf / FLOOR_COMPLEXITY_ANCHOR,
                FLOOR_ADAPT_EXPONENT,
            )
            .clamp(FLOOR_ADAPT_MIN, FLOOR_ADAPT_MAX)
        } else {
            1.0
        }
    }

    fn reference_and_step(&self, codec: &str, scale: f64, fps: f64, source_fps: f64) -> (f64, f64) {
        let required = self.required_bppf(codec, scale, fps, source_fps);
        if self.applies_to(codec, scale, fps) {
            (required * self.level_factor, self.halving_step)
        } else {
            (required, codec::crf_halving_step(codec))
        }
    }

    pub fn bppf_at_crf(&self, codec: &str, crf: f64, scale: f64, fps: f64, source_fps: f64) -> f64 {
        let (reference, step) = self.reference_and_step(codec, scale, fps, source_fps);
        reference * us(2f64, (codec::reference_crf(codec) - crf) / step)
    }

    pub fn crf_for_bppf(
        &self,
        codec: &str,
        bppf: f64,
        scale: f64,
        fps: f64,
        source_fps: f64,
    ) -> f64 {
        let (reference, step) = self.reference_and_step(codec, scale, fps, source_fps);
        codec::reference_crf(codec) - step * (bppf.max(1e-6) / reference.max(1e-6)).log2()
    }

    pub fn applies_to(&self, codec: &str, scale: f64, fps: f64) -> bool {
        self.calibrated()
            && self
                .calibration
                .as_ref()
                .is_some_and(|c| c.matches(codec, scale, fps))
    }

    pub fn crf_step_size_effect(&self, codec: &str, scale: f64, fps: f64) -> f64 {
        let step = if self.applies_to(codec, scale, fps) {
            self.halving_step
        } else {
            codec::crf_halving_step(codec)
        };
        us(2f64, 1.0 / step.max(HALVING_STEP_MIN)) - 1.0
    }

    pub fn calibrate(
        &self,
        signature: CalibrationSignature,
        (low_crf, low_bppf): (f64, f64),
        (high_crf, high_bppf): (f64, f64),
        source_fps: f64,
    ) -> Self {
        self.try_calibrate(
            signature,
            (low_crf, low_bppf),
            (high_crf, high_bppf),
            source_fps,
        )
        .unwrap_or_else(|| self.without_calibration())
    }

    fn try_calibrate(
        &self,
        signature: CalibrationSignature,
        (low_crf, low_bppf): (f64, f64),
        (high_crf, high_bppf): (f64, f64),
        source_fps: f64,
    ) -> Option<Self> {
        if !is_usable(low_bppf)
            || !is_usable(high_bppf)
            || !low_crf.is_finite()
            || !high_crf.is_finite()
        {
            return None;
        }
        let gap = high_crf - low_crf;
        if gap <= 0.5 || low_bppf <= high_bppf {
            return None;
        }
        let decades = (low_bppf / high_bppf).log2();
        if !decades.is_finite() || decades <= 1e-6 {
            return None;
        }
        let step = (gap / decades).clamp(HALVING_STEP_MIN, HALVING_STEP_MAX);
        let modelled =
            self.required_bppf(&signature.codec, signature.scale, signature.fps, source_fps)
                * self.window_domain_factor()
                * us(
                    2f64,
                    (codec::reference_crf(&signature.codec) - low_crf) / step,
                );
        if !is_usable(modelled) || !is_usable(low_bppf / modelled) {
            return None;
        }
        Some(Self {
            level_factor: (low_bppf / modelled).clamp(LEVEL_FACTOR_MIN, LEVEL_FACTOR_MAX),
            halving_step: step,
            calibration: Some(signature),
            ..self.clone()
        })
    }

    pub fn without_calibration(&self) -> Self {
        let mut p = self.clone();
        if p.calibration.take().is_some() {
            p.level_factor = 1.0;
            p.halving_step = 0.0;
        }
        p
    }

    pub fn estimate_time(&self, plan: &EncodePlan, duration_seconds: f64) -> Option<TimeEstimate> {
        if plan.mode == EncodeMode::PassThrough {
            return Some(TimeEstimate {
                expected_seconds: 0.0,
                low_seconds: 0.0,
                high_seconds: 0.0,
                stream_copy: true,
            });
        }
        let speed = self.speed.as_ref().filter(|s| s.matches(plan))?;
        if speed.frames_per_second <= 0.0 || duration_seconds <= 0.0 || plan.fps <= 0.0 {
            return None;
        }
        let one_pass = duration_seconds * plan.fps / speed.frames_per_second;
        if !is_usable(one_pass) {
            return None;
        }
        let max_share = if plan.mode == EncodeMode::TwoPass {
            1.0
        } else {
            0.0
        };
        Some(TimeEstimate {
            expected_seconds: one_pass * (1.0 + max_share / 2.0),
            low_seconds: one_pass * (1.0 - SPEED_BAND),
            high_seconds: one_pass * (1.0 + max_share) * (1.0 + SPEED_BAND),
            stream_copy: false,
        })
    }
}
