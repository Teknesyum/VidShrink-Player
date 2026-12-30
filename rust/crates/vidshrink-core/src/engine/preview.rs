use super::PlanError;
use super::arguments::{self, BuildContext};
use super::codec;
use super::complexity::ComplexityProfile;
use super::layout::bits_per_pixel;
use super::plan::{EncodeMode, EncodePlan};
use crate::media::MediaInfo;

pub const WINDOW_SECONDS: f64 = 5.0;

const MODELLED: [&str; 13] = [
    "libx264",
    "libx265",
    "libsvtav1",
    "libvpx-vp9",
    "h264_nvenc",
    "hevc_nvenc",
    "av1_nvenc",
    "h264_qsv",
    "hevc_qsv",
    "av1_qsv",
    "h264_amf",
    "hevc_amf",
    "av1_amf",
];

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum PreviewQuality {
    Exact(f64),
    Approximate(f64),
    Unsupported,
    Copy,
}

impl PreviewQuality {
    pub const fn crf(self) -> Option<f64> {
        match self {
            Self::Exact(crf) | Self::Approximate(crf) => Some(crf),
            Self::Unsupported | Self::Copy => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum PreviewError {
    #[error("parça başlangıcı negatif olamaz")]
    NegativeStart,
    #[error("parça süresi pozitif olmalı")]
    EmptyDuration,
    #[error("parça başlangıcı kaynağın süresini aşıyor")]
    PastEnd,
    #[error(transparent)]
    Plan(#[from] PlanError),
}

#[derive(Debug, Clone)]
pub struct PreviewSegment {
    pub start_seconds: f64,
    pub duration_seconds: f64,
    pub requested_seconds: f64,
    pub quality: PreviewQuality,
    pub dropped_second_pass: bool,
    pub plan: EncodePlan,
    pub arguments: Vec<String>,
}

#[derive(Clone, Copy)]
pub struct PreviewRequest<'a> {
    pub start_seconds: f64,
    pub duration_seconds: Option<f64>,
    pub complexity: Option<&'a ComplexityProfile>,
}

impl PreviewSegment {
    pub fn was_clamped(&self) -> bool {
        self.duration_seconds < self.requested_seconds - 1e-6
    }

    pub fn is_approximate(&self) -> bool {
        self.dropped_second_pass
            || !matches!(
                self.quality,
                PreviewQuality::Exact(_) | PreviewQuality::Copy
            )
    }
}

pub fn quality_for(
    info: &MediaInfo,
    plan: &EncodePlan,
    complexity: Option<&ComplexityProfile>,
) -> PreviewQuality {
    if plan.mode == EncodeMode::PassThrough {
        return PreviewQuality::Copy;
    }
    if !MODELLED.iter().any(|c| c.eq_ignore_ascii_case(&plan.codec)) {
        return PreviewQuality::Unsupported;
    }
    let (min, max) = codec::crf_range(&plan.codec);
    let (min, max) = (f64::from(min), f64::from(max));
    if let (EncodeMode::Crf, Some(crf)) = (plan.mode, plan.crf) {
        return PreviewQuality::Exact(f64::from(crf).clamp(min, max));
    }
    let estimated;
    let profile = match complexity {
        Some(profile) => profile,
        None => {
            estimated = ComplexityProfile::from_source_bitrate(info);
            &estimated
        }
    };
    let scale = if plan.width > 0 && info.width > 0 {
        f64::from(plan.width) / f64::from(info.width)
    } else {
        1.0
    };
    let source_fps = if info.fps > 0.0 { info.fps } else { plan.fps };
    let bppf = bits_per_pixel(
        f64::from(plan.video_bitrate_k),
        plan.width,
        plan.height,
        plan.fps,
    );
    let crf = profile.crf_for_bppf(&plan.codec, bppf, scale, plan.fps, source_fps);
    if crf.is_finite() {
        PreviewQuality::Approximate(crf.clamp(min, max))
    } else {
        PreviewQuality::Unsupported
    }
}

pub fn segment(
    info: &MediaInfo,
    plan: &EncodePlan,
    request: PreviewRequest<'_>,
    output: &str,
    context: BuildContext<'_>,
) -> Result<PreviewSegment, PreviewError> {
    let start = request.start_seconds;
    if start.is_nan() || start < 0.0 {
        return Err(PreviewError::NegativeStart);
    }
    let requested = request.duration_seconds.unwrap_or(WINDOW_SECONDS);
    if requested.is_nan() || requested <= 0.0 {
        return Err(PreviewError::EmptyDuration);
    }
    let mut duration = requested;
    if info.duration_seconds > 0.0 {
        let remaining = info.duration_seconds - start;
        if remaining <= 0.0 {
            return Err(PreviewError::PastEnd);
        }
        duration = requested.min(remaining);
    }
    let quality = quality_for(info, plan, request.complexity);
    let mut segment_plan = plan.clone();
    if let Some(crf) = quality.crf() {
        segment_plan.mode = EncodeMode::Crf;
        segment_plan.crf = Some(crf.round_ties_even() as i32);
    }
    let arguments =
        arguments::build_segment(info, &segment_plan, start, duration, output, context)?;
    Ok(PreviewSegment {
        start_seconds: start,
        duration_seconds: duration,
        requested_seconds: requested,
        quality,
        dropped_second_pass: plan.mode == EncodeMode::TwoPass
            && arguments::needs_two_passes(&plan.codec),
        plan: segment_plan,
        arguments,
    })
}
