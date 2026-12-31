use std::path::Path;
use std::time::Duration;

use vidshrink_core::engine::calculator;
use vidshrink_core::engine::calibration;
use vidshrink_core::engine::complexity::ComplexityProfile;
use vidshrink_core::engine::options::PlanOptions;
use vidshrink_core::engine::plan::{EncodePlan, EncoderAvailability};
use vidshrink_core::engine::quality_search::{
    MAX_ROUNDS, SearchError, SearchOptions, SearchResult, SearchRound, TOLERANCE_POINTS,
    measured_search,
};
use vidshrink_core::engine::sampling::SampleWindow;
use vidshrink_core::engine::scenes::Scene;
use vidshrink_core::media::MediaInfo;

use crate::attempts::TempFile;
use crate::measure::MeasureError;
use crate::quality::Meter;
use crate::tools;

const SAMPLE_TIMEOUT: Duration = Duration::from_secs(120);

pub fn encode_args(
    info: &MediaInfo,
    plan: &EncodePlan,
    window: &SampleWindow,
    output: &str,
    threads: Option<i32>,
    availability: Option<&dyn EncoderAvailability>,
) -> Vec<String> {
    use vidshrink_core::engine::arguments as video;
    let thread_args = || {
        threads
            .into_iter()
            .flat_map(|n| ["-threads".into(), n.to_string()])
    };
    let mut args = ["-hide_banner", "-nostdin", "-y"]
        .map(str::to_owned)
        .to_vec();
    args.extend(thread_args());
    args.extend(calibration::trim_args(window));
    args.extend(["-i", &info.file_path, "-an", "-sn", "-dn"].map(str::to_owned));
    if let Some(filter) = calibration::filter(info, plan) {
        args.extend(["-vf".into(), filter]);
    }
    args.extend(["-c:v".into(), plan.codec.clone()]);
    match plan.crf {
        Some(crf) => args.extend(calibration::quality_args(&plan.codec, f64::from(crf))),
        None => args.extend(["-b:v".into(), format!("{}k", plan.video_bitrate_k)]),
    }
    args.extend(video::speed_args(&plan.codec, &plan.preset));
    let mut tuning = video::psychovisual_args(&plan.codec, availability);
    tuning.extend(plan.hdr_color_args.iter().cloned());
    args.extend(video::merge_encoder_params(&tuning));
    args.extend(thread_args());
    args.extend(["-pix_fmt", &plan.pixel_format, "-f", "matroska", output].map(str::to_owned));
    args
}

pub struct Sampler<'a> {
    pub info: &'a MediaInfo,
    pub options: &'a PlanOptions,
    pub profile: Option<&'a ComplexityProfile>,
    pub availability: Option<&'a dyn EncoderAvailability>,
    pub meter: &'a Meter<'a>,
    pub threads: Option<i32>,
}

impl Sampler<'_> {
    pub fn run(
        &self,
        requested_quality: f64,
        start_mb: f64,
        scenes: Option<&[Scene]>,
        progress: impl FnMut(SearchRound),
    ) -> Result<SearchResult, SearchError<MeasureError>> {
        let windows =
            calibration::windows(self.info.duration_seconds, self.options.speed_mode, scenes);
        let result = measured_search(
            SearchOptions {
                requested_quality,
                start_mb,
                floor_mb: calculator::quality_floor_target_mb(self.info),
                ceiling_mb: calculator::quality_ceiling_target_mb(self.info),
                max_rounds: MAX_ROUNDS,
                tolerance: TOLERANCE_POINTS,
            },
            |mb| self.sample(mb, &windows),
            |mb| {
                self.plan(mb)
                    .map_or(f64::NAN, |plan| plan.predicted_quality)
            },
            |quality| {
                calculator::target_mb_for_quality(
                    self.info,
                    self.options,
                    quality,
                    self.profile,
                    self.availability,
                )
                .map_or(f64::NAN, |result| result.target_mb)
            },
            progress,
            || self.meter.cancel.is_canceled(),
        );
        if self.meter.cancel.is_canceled() {
            Err(SearchError::Canceled)
        } else {
            result
        }
    }

    pub fn sample(
        &self,
        target_mb: f64,
        windows: &[SampleWindow],
    ) -> Result<Option<f64>, MeasureError> {
        if self.meter.cancel.is_canceled() {
            return Err(MeasureError::Canceled);
        }
        if windows.is_empty() || !self.meter.is_available() {
            return Ok(None);
        }
        let plan = self.plan(target_mb)?.plan;
        let mut scores = Vec::with_capacity(windows.len());
        for window in windows {
            if let Some(score) = self.measure_window(&plan, window) {
                scores.push((score, window.weight));
            }
            if self.meter.cancel.is_canceled() {
                return Err(MeasureError::Canceled);
            }
        }
        Ok(weighted_mean(&scores))
    }

    fn plan(
        &self,
        target_mb: f64,
    ) -> Result<calculator::PlanResult, vidshrink_core::engine::PlanError> {
        calculator::build(
            self.info,
            &self.options.with_target(target_mb),
            self.profile,
            self.availability,
        )
    }

    fn measure_window(&self, plan: &EncodePlan, window: &SampleWindow) -> Option<f64> {
        let output = TempFile::beside(&self.meter.scratch.join("search.mkv"));
        let args = encode_args(
            self.info,
            plan,
            window,
            &output.path().to_string_lossy(),
            self.threads,
            self.availability,
        );
        let run = tools::run(
            &self.meter.tools.ffmpeg,
            &args,
            Some(SAMPLE_TIMEOUT),
            self.meter.cancel,
        )
        .ok()?;
        if run.code != 0 {
            return None;
        }
        let score = self
            .meter
            .measure_window(
                Path::new(&self.info.file_path),
                output.path(),
                window.start,
                window.length,
                &[],
            )
            .ok()??;
        score
            .vmaf
            .filter(|_| score.comparable)
            .map(|score| score.mean)
    }
}

fn weighted_mean(scores: &[(f64, f64)]) -> Option<f64> {
    let mut sum = 0.0;
    let mut weight = 0.0;
    for &(value, window_weight) in scores {
        let used = if window_weight > 0.0 {
            window_weight
        } else {
            1.0
        };
        sum += value * used;
        weight += used;
    }
    (weight > 0.0).then_some(sum / weight)
}

#[cfg(test)]
mod tests {
    use super::weighted_mean;

    #[test]
    fn weights_and_missing_windows() {
        assert_eq!(weighted_mean(&[]), None);
        assert_eq!(
            weighted_mean(&[(70.0, 3.0), (90.0, 0.0), (80.0, -1.0)]),
            Some(76.0)
        );
    }
}
