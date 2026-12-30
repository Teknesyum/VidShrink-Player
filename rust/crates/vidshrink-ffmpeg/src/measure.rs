use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use vidshrink_core::engine::PlanError;
use vidshrink_core::engine::calculator;
use vidshrink_core::engine::calibration;
use vidshrink_core::engine::codec;
use vidshrink_core::engine::complexity::{
    ComplexityProfile, PROBE_PRESET, PROBE_SCALE, Probe, SAMPLE_MOTION_FPS_RATIO, WindowBiasSource,
};
use vidshrink_core::engine::crop;
use vidshrink_core::engine::filters::CropRect;
use vidshrink_core::engine::options::{PlanOptions, modulus};
use vidshrink_core::engine::plan::EncodePlan;
use vidshrink_core::engine::sampling::{self, Sample, SampleWindow, SamplingPlan};
use vidshrink_core::engine::scenes::{self, Scene};
use vidshrink_core::engine::strategy::SpeedMode;
use vidshrink_core::media::MediaInfo;
use vidshrink_core::sayi::{bicim, yuvarla};

use crate::attempts::unique_id;
use crate::capabilities::Capabilities;
use crate::leftovers::claim;
use crate::tools::{Cancel, Captured, ToolError, Tools, run};

const FAST_PRESET: &str = "veryfast";
const MIN_MOTION_FPS: f64 = 10.0;
const MIN_HALF_SIDE: i32 = 64;
const SCAN_CONCURRENCY: usize = 8;
const SOFTWARE_CONCURRENCY: usize = 4;
const HARDWARE_CONCURRENCY: usize = 2;
const CALIBRATION_ROUNDS: usize = 2;
const SAMPLE_TIMEOUT: Duration = Duration::from_secs(90);
const PACKET_TIMEOUT: Duration = Duration::from_secs(120);

#[derive(Debug, thiserror::Error)]
pub enum MeasureError {
    #[error("canceled")]
    Canceled,
    #[error(transparent)]
    Plan(#[from] PlanError),
}

type Measured<T> = Result<T, MeasureError>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MeasureStage {
    Probing,
    Calibrating,
}

pub struct Meter<'a> {
    pub tools: &'a Tools,
    pub capabilities: &'a Capabilities,
    pub cancel: &'a Cancel,
}

struct TempPath(PathBuf);

impl TempPath {
    fn new(kind: &str, extension: &str) -> Self {
        claim();
        let name = format!("vidshrink_{kind}_{}.{extension}", unique_id());
        Self(env::temp_dir().join(name))
    }

    fn text(&self) -> String {
        self.0.to_string_lossy().into_owned()
    }

    fn size(&self) -> i64 {
        fs::metadata(&self.0).map_or(0, |m| m.len() as i64)
    }
}

impl Drop for TempPath {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

#[derive(Default, Clone, Copy)]
struct WindowSample {
    full: Sample,
    half: Sample,
    mean_luma: Option<f64>,
}

fn parallel<T: Send>(
    count: usize,
    limit: usize,
    work: impl Fn(usize) -> Measured<T> + Sync,
) -> Measured<Vec<T>> {
    let next = AtomicUsize::new(0);
    let mut done = thread::scope(|scope| {
        let workers: Vec<_> = (0..limit.min(count))
            .map(|_| {
                scope.spawn(|| {
                    let mut mine = Vec::new();
                    loop {
                        let index = next.fetch_add(1, Ordering::Relaxed);
                        if index >= count {
                            return mine;
                        }
                        mine.push((index, work(index)));
                    }
                })
            })
            .collect();
        workers
            .into_iter()
            .flat_map(|w| {
                w.join()
                    .unwrap_or_else(|panic| std::panic::resume_unwind(panic))
            })
            .collect::<Vec<_>>()
    });
    done.sort_by_key(|(index, _)| *index);
    done.into_iter().map(|(_, value)| value).collect()
}

fn motion_bppf(full: f64, motion: Sample, base: Sample) -> f64 {
    if full <= 0.0 || !motion.usable() || !base.usable() {
        return 0.0;
    }
    let ratio =
        (motion.bytes as f64 / motion.frames as f64) / (base.bytes as f64 / base.frames as f64);
    if ratio.is_finite() && ratio > 0.0 {
        full * ratio
    } else {
        0.0
    }
}

impl Meter<'_> {
    fn succeed(
        &self,
        program: &Path,
        args: &[String],
        timeout: Option<Duration>,
    ) -> Measured<Option<Captured>> {
        match run(program, args, timeout, self.cancel) {
            Ok(captured) => Ok((captured.code == 0).then_some(captured)),
            Err(ToolError::Canceled) => Err(MeasureError::Canceled),
            Err(_) => Ok(None),
        }
    }

    fn ffmpeg(&self, args: &[String]) -> Measured<Option<Captured>> {
        self.succeed(&self.tools.ffmpeg, args, Some(SAMPLE_TIMEOUT))
    }

    fn sample(
        &self,
        info: &MediaInfo,
        start: f64,
        filter: Option<&str>,
        preset: &str,
        speed: SpeedMode,
    ) -> Measured<Sample> {
        let target = TempPath::new("probe", "mkv");
        let args = sampling::sample_args(
            &info.file_path,
            start,
            sampling::WINDOW_SECONDS,
            filter,
            preset,
            speed,
            &target.text(),
        );
        let Some(done) = self.ffmpeg(&args)? else {
            return Ok(Sample::default());
        };
        let bytes = target.size();
        Ok(if bytes > 0 {
            Sample {
                bytes,
                frames: sampling::parse_frames(&done.err()),
            }
        } else {
            Sample::default()
        })
    }

    fn split(
        &self,
        info: &MediaInfo,
        start: f64,
        half: (i32, i32),
        preset: &str,
        speed: SpeedMode,
    ) -> Measured<Option<WindowSample>> {
        let full_file = TempPath::new("probe", "mkv");
        let half_file = TempPath::new("probe", "mkv");
        let args = sampling::split_args(
            &info.file_path,
            start,
            half,
            preset,
            speed,
            &full_file.text(),
            &half_file.text(),
        );
        let Some(done) = self.ffmpeg(&args)? else {
            return Ok(None);
        };
        let text = done.err();
        let frames = sampling::parse_frames(&text);
        let sized = |file: &TempPath| Sample {
            bytes: file.size(),
            frames,
        };
        let (full, half) = (sized(&full_file), sized(&half_file));
        Ok((full.usable() && half.usable()).then(|| WindowSample {
            full,
            half,
            mean_luma: sampling::parse_mean_luma(&text),
        }))
    }

    fn window(
        &self,
        info: &MediaInfo,
        start: f64,
        half: Option<(i32, i32)>,
        preset: &str,
        speed: SpeedMode,
    ) -> Measured<WindowSample> {
        if let Some(size) = half
            && let Some(split) = self.split(info, start, size, preset, speed)?
        {
            return Ok(split);
        }
        let full = self.sample(info, start, None, preset, speed)?;
        let half = match half {
            Some((w, h)) => {
                let filter = format!("scale={w}:{h}");
                self.sample(info, start, Some(&filter), preset, speed)?
            }
            None => Sample::default(),
        };
        Ok(WindowSample {
            full,
            half,
            mean_luma: None,
        })
    }

    fn mean_luma(&self, info: &MediaInfo, start: f64) -> Measured<Option<f64>> {
        let args = sampling::luma_args(&info.file_path, start, sampling::WINDOW_SECONDS);
        let done = self.ffmpeg(&args)?;
        Ok(done.and_then(|d| sampling::parse_mean_luma(&d.err())))
    }

    fn scan_bias(&self, info: &MediaInfo, speed: SpeedMode) -> Measured<f64> {
        let points = sampling::scan_points(info.duration_seconds);
        let window_points = sampling::window_scan_points(info.duration_seconds);
        if points.len() <= window_points.len() {
            return Ok(0.0);
        }
        let samples = parallel(points.len(), SCAN_CONCURRENCY, |i| {
            let stats = TempPath::new("scan", "txt");
            let args = sampling::scan_args(&info.file_path, points[i], speed, &stats.text());
            if self.ffmpeg(&args)?.is_none() {
                return Ok(Sample::default());
            }
            Ok(
                fs::read_to_string(&stats.0).map_or(Sample::default(), |text| {
                    sampling::parse_vstats(&text, sampling::SCAN_WARMUP_SECONDS)
                }),
            )
        })?;
        Ok(sampling::scan_bias(
            &points,
            &window_points,
            &samples,
            info.duration_seconds,
        ))
    }

    fn packet_bias(&self, info: &MediaInfo) -> Measured<f64> {
        let intervals = sampling::packet_intervals(info.duration_seconds);
        let args = sampling::packet_args(&info.file_path, &intervals);
        let done = self.succeed(&self.tools.ffprobe, &args, Some(PACKET_TIMEOUT))?;
        Ok(done.map_or(0.0, |d| {
            let packets = sampling::parse_packets(&d.out());
            sampling::window_bias(&packets, info.duration_seconds, &intervals)
        }))
    }

    fn bias(&self, info: &MediaInfo, speed: SpeedMode) -> Measured<(f64, WindowBiasSource)> {
        let scan = self.scan_bias(info, speed)?;
        if ComplexityProfile::is_trusted_bias(scan) {
            return Ok((scan, WindowBiasSource::Scan));
        }
        let packets = self.packet_bias(info)?;
        Ok(if ComplexityProfile::is_trusted_bias(packets) {
            (packets, WindowBiasSource::Packets)
        } else {
            (0.0, WindowBiasSource::None)
        })
    }

    pub fn complexity(&self, info: &MediaInfo, speed: SpeedMode) -> Measured<ComplexityProfile> {
        let halved = |side: i32| modulus(yuvarla(f64::from(side) * PROBE_SCALE, 0) as i32, 0);
        let (half_width, half_height) = (halved(info.width), halved(info.height));
        let half = (half_width >= MIN_HALF_SIDE && half_height >= MIN_HALF_SIDE)
            .then_some((half_width, half_height));
        let preset = if speed == SpeedMode::Fast {
            FAST_PRESET
        } else {
            PROBE_PRESET
        };
        let windows = sampling::plan_windows(
            SamplingPlan::Fixed,
            info.duration_seconds,
            None,
            &[],
            0,
            sampling::WINDOW_SECONDS,
        );
        let middle = windows.len() / 2;
        let with_motion = !windows.is_empty() && info.fps >= MIN_MOTION_FPS;
        let count = windows.len() + usize::from(with_motion);
        let mut samples = parallel(count, count, |i| match windows.get(i) {
            Some(window) => self.window(info, window.start, half, preset, speed),
            None => {
                let filter = format!("fps={}", bicim(info.fps * SAMPLE_MOTION_FPS_RATIO, "0.###"));
                let start = windows[middle].start;
                let full = self.sample(info, start, Some(&filter), preset, speed)?;
                Ok(WindowSample {
                    full,
                    ..WindowSample::default()
                })
            }
        })?;
        let motion = if with_motion {
            samples.pop().unwrap_or_default().full
        } else {
            Sample::default()
        };

        let fulls: Vec<Sample> = samples.iter().map(|s| s.full).collect();
        let halves: Vec<Sample> = samples
            .iter()
            .map(|s| {
                if s.full.frames > 0 {
                    s.half
                } else {
                    Sample::default()
                }
            })
            .collect();
        let full_bppf = sampling::weighted_bppf(&windows, &fulls, info.width, info.height);
        if full_bppf <= 0.0 {
            return Ok(ComplexityProfile::from_source_bitrate(info));
        }
        let half_bppf = sampling::weighted_bppf(&windows, &halves, half_width, half_height);
        let measured = || windows.iter().zip(&fulls).filter(|(_, s)| s.frames > 0);
        let (window_bias, bias_source) = self.bias(info, speed)?;
        let lumas = windows
            .iter()
            .zip(&samples)
            .map(|(window, sample)| match sample.mean_luma {
                Some(luma) => Ok(Some(luma)),
                None => self.mean_luma(info, window.start),
            })
            .collect::<Measured<Vec<_>>>()?;
        let mut profile = ComplexityProfile::from_probe(Probe {
            full_scale_bppf: full_bppf,
            half_scale_bppf: half_bppf,
            half_fps_bppf: motion_bppf(full_bppf, motion, fulls[middle]),
            sampled_seconds: measured().map(|(w, _)| w.length).sum(),
            sampled_frames: measured().map(|(_, s)| s.frames).sum(),
            window_bias,
            bias_source,
        });
        profile.mean_luma = sampling::mean_of(lumas);
        Ok(profile)
    }

    pub fn scenes(&self, info: &MediaInfo) -> Measured<Option<Vec<Scene>>> {
        if !info.duration_seconds.is_finite() || info.duration_seconds <= 0.0 {
            return Ok(None);
        }
        let stats = TempPath::new("scene", "txt");
        let args = scenes::scan_args(&info.file_path, &stats.text());
        let Some(done) = self.succeed(&self.tools.ffmpeg, &args, None)? else {
            return Ok(None);
        };
        let Ok(text) = fs::read_to_string(&stats.0) else {
            return Ok(None);
        };
        let frames = scenes::parse_frame_stats(&text);
        if frames.is_empty() {
            return Ok(None);
        }
        let scores = scenes::parse_scores(&done.err());
        Ok(scenes::build_map(info.duration_seconds, &scores, &frames))
    }

    pub fn crop_samples(&self, info: &MediaInfo) -> Measured<Vec<CropRect>> {
        let mut found = Vec::new();
        for second in crop::sample_times(info.duration_seconds) {
            let args = crop::sample_args(&info.file_path, second);
            if let Some(done) = self.succeed(&self.tools.ffmpeg, &args, None)? {
                found.extend(crop::parse_last(&done.err()));
            }
        }
        Ok(found)
    }

    fn quality_sample(
        &self,
        info: &MediaInfo,
        draft: &EncodePlan,
        window: &SampleWindow,
        crf: f64,
        speed: SpeedMode,
    ) -> Measured<Sample> {
        let args =
            calibration::sample_args(info, draft, window, crf, speed, Some(self.capabilities));
        Ok(self.ffmpeg(&args)?.map_or(Sample::default(), |done| {
            let text = done.err();
            Sample {
                bytes: calibration::parse_video_bytes(&text),
                frames: sampling::parse_frames(&text),
            }
        }))
    }

    pub fn calibrate(
        &self,
        info: &MediaInfo,
        draft: &EncodePlan,
        profile: &ComplexityProfile,
        speed: SpeedMode,
        scenes: Option<&[Scene]>,
    ) -> Measured<ComplexityProfile> {
        let Some(plan) = calibration::prepare(info, draft, profile, speed, scenes) else {
            return Ok(profile.without_calibration());
        };
        self.capabilities.warm_psychovisual(&draft.codec);
        let limit = if codec::is_hardware(&draft.codec) {
            HARDWARE_CONCURRENCY
        } else {
            SOFTWARE_CONCURRENCY
        };
        let started = Instant::now();
        let samples = parallel(plan.windows.len() * 2, limit, |i| {
            let crf = if i % 2 == 0 {
                plan.low_crf
            } else {
                plan.high_crf
            };
            self.quality_sample(info, draft, &plan.windows[i / 2], crf, speed)
        })?;
        let elapsed = self.cancel.active_since(started).as_secs_f64();
        let pairs: Vec<_> = samples
            .as_chunks::<2>()
            .0
            .iter()
            .map(|p| (p[0], p[1]))
            .collect();
        Ok(calibration::apply(
            info, draft, profile, &plan, &pairs, elapsed,
        ))
    }

    pub fn profile(
        &self,
        info: &MediaInfo,
        options: &PlanOptions,
        scenes: Option<&[Scene]>,
        mut on_stage: impl FnMut(MeasureStage),
    ) -> Measured<ComplexityProfile> {
        on_stage(MeasureStage::Probing);
        let speed = options.speed_mode;
        let build = |profile: &ComplexityProfile| {
            calculator::build(info, options, Some(profile), Some(self.capabilities))
                .map(|decided| decided.plan)
        };
        let mut profile = self.complexity(info, speed)?;
        let mut draft = build(&profile)?;
        on_stage(MeasureStage::Calibrating);
        let mut current = profile.clone();
        for _ in 0..CALIBRATION_ROUNDS {
            current = self.calibrate(info, &draft, &profile, speed, scenes)?;
            if !current.calibrated() {
                break;
            }
            let settled = build(&current)?;
            let scale = if info.height > 0 {
                f64::from(settled.height) / f64::from(info.height)
            } else {
                1.0
            };
            if current.applies_to(&settled.codec, scale, settled.fps) {
                break;
            }
            draft = settled;
            profile = current.without_calibration();
        }
        Ok(current)
    }
}

pub fn scene_seconds(scenes: &[Scene]) -> Vec<f64> {
    scenes.iter().map(|s| s.end - s.start).collect()
}

#[cfg(test)]
mod tests {
    use super::{MeasureError, parallel};

    #[test]
    fn paralel_sonuclar_sirasini_korur() {
        let kareler = parallel(20, 4, |i| Ok(i * i)).unwrap();
        assert_eq!(kareler, (0..20).map(|i| i * i).collect::<Vec<_>>());
        assert!(parallel(0, 4, Ok).unwrap().is_empty());
    }

    #[test]
    fn paralel_iptali_iletir() {
        let sonuc = parallel(5, 2, |i| {
            if i == 3 {
                Err(MeasureError::Canceled)
            } else {
                Ok(i)
            }
        });
        assert!(matches!(sonuc, Err(MeasureError::Canceled)));
    }
}
