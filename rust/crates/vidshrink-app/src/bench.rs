use std::path::PathBuf;
use std::time::{Duration, Instant};
use vidshrink_mpv::{HardwareDecoding, PlaybackStats};

#[derive(Debug, Clone)]
pub struct BenchConfig {
    pub video_path: PathBuf,
    pub out_path: PathBuf,
    pub seconds: u64,
    pub hwdec: HardwareDecoding,
    pub native_size: bool,
}

impl BenchConfig {
    pub fn from_args(args: &[String]) -> Option<Self> {
        let mut idx = args.iter().position(|a| a == "--bench-gate")?;
        idx += 1;
        let video_path = PathBuf::from(args.get(idx)?);
        let mut out_path = PathBuf::from("bench-gate.json");
        let mut seconds = 60u64;
        let mut hwdec = HardwareDecoding::No;
        let mut native_size = false;

        let mut i = idx + 1;
        while i < args.len() {
            match args[i].as_str() {
                "--out" => {
                    if let Some(v) = args.get(i + 1) {
                        out_path = PathBuf::from(v);
                        i += 1;
                    }
                }
                "--seconds" => {
                    if let Some(v) = args.get(i + 1)
                        && let Ok(parsed) = v.parse::<u64>()
                    {
                        seconds = parsed.max(5);
                        i += 1;
                    }
                }
                "--hwdec" => {
                    if let Some(v) = args.get(i + 1) {
                        hwdec = match v.as_str() {
                            "auto-copy" => HardwareDecoding::AutoCopy,
                            _ => HardwareDecoding::No,
                        };
                        i += 1;
                    }
                }
                "--native-size" => {
                    native_size = true;
                }
                _ => {}
            }
            i += 1;
        }

        Some(Self {
            video_path,
            out_path,
            seconds,
            hwdec,
            native_size,
        })
    }
}

#[derive(Default)]
struct TimingSeries {
    samples_ms: Vec<f64>,
}

impl TimingSeries {
    fn push_ms(&mut self, ms: f64) {
        self.samples_ms.push(ms);
    }

    fn summary_json(&self) -> String {
        let mut sorted = self.samples_ms.clone();
        sorted.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        let p50 = percentile(&sorted, 0.50);
        let p95 = percentile(&sorted, 0.95);
        let p99 = percentile(&sorted, 0.99);
        let max = sorted.last().copied().unwrap_or(0.0);
        format!(
            "{{ \"count\": {}, \"p50_ms\": {p50:.3}, \"p95_ms\": {p95:.3}, \"p99_ms\": {p99:.3}, \"max_ms\": {max:.3} }}",
            sorted.len()
        )
    }
}

pub struct BenchRecorder {
    pub config: BenchConfig,
    pub started_at: Option<Instant>,
    last_mem_sample: Instant,
    frame_dts: TimingSeries,
    frame_take: TimingSeries,
    image_wrap: TimingSeries,
    drop_image: TimingSeries,
    render_fn: TimingSeries,
    mem_samples: Vec<(f64, f64)>,
    vo_dropped_at_t10: Option<i64>,
    pub probe_15_done: bool,
    pub probe_30_done: bool,
    pub probe_45_done: bool,
    pub probe_events: Vec<String>,
    pub finished: bool,
    pub start_frames: u64,
    pub start_overwritten: u64,
    pub start_ui_frames_uploaded: u64,
    pub start_ui_redraws_uploaded: u64,
    pub start_vo_dropped: i64,
    pub start_dec_dropped: i64,
}

impl BenchRecorder {
    pub fn new(config: BenchConfig) -> Self {
        Self {
            config,
            started_at: None,
            last_mem_sample: Instant::now(),
            frame_dts: TimingSeries::default(),
            frame_take: TimingSeries::default(),
            image_wrap: TimingSeries::default(),
            drop_image: TimingSeries::default(),
            render_fn: TimingSeries::default(),
            mem_samples: Vec::with_capacity(256),
            vo_dropped_at_t10: None,
            probe_15_done: false,
            probe_30_done: false,
            probe_45_done: false,
            probe_events: Vec::new(),
            finished: false,
            start_frames: 0,
            start_overwritten: 0,
            start_ui_frames_uploaded: 0,
            start_ui_redraws_uploaded: 0,
            start_vo_dropped: 0,
            start_dec_dropped: 0,
        }
    }

    pub fn mark_started(
        &mut self,
        stats: &PlaybackStats,
        ui_frames_uploaded: u64,
        ui_redraws_uploaded: u64,
    ) {
        if self.started_at.is_none() {
            let now = Instant::now();
            self.started_at = Some(now);
            self.last_mem_sample = now;
            self.start_frames = stats.frames_rendered;
            self.start_overwritten = stats.frames_overwritten;
            self.start_ui_frames_uploaded = ui_frames_uploaded;
            self.start_ui_redraws_uploaded = ui_redraws_uploaded;
            self.start_vo_dropped = stats.vo_dropped_frames;
            self.start_dec_dropped = stats.decoder_dropped_frames;
            self.mem_samples.push((0.0, process_working_set_mb()));
        }
    }

    pub fn elapsed_secs(&self) -> f64 {
        self.started_at
            .map(|t| t.elapsed().as_secs_f64())
            .unwrap_or(0.0)
    }

    pub fn record_stage_timings(
        &mut self,
        take_ms: Option<f64>,
        wrap_ms: Option<f64>,
        drop_ms: Option<f64>,
        render_ms: f64,
    ) {
        if self.started_at.is_none() || self.finished {
            return;
        }
        if let Some(v) = take_ms {
            self.frame_take.push_ms(v);
        }
        if let Some(v) = wrap_ms {
            self.image_wrap.push_ms(v);
        }
        if let Some(v) = drop_ms {
            self.drop_image.push_ms(v);
        }
        self.render_fn.push_ms(render_ms);
    }

    pub fn record_frame(&mut self, dt_secs: f64) {
        let Some(started) = self.started_at else {
            return;
        };
        if self.finished {
            return;
        }
        self.frame_dts.push_ms(dt_secs * 1000.0);
        if self.last_mem_sample.elapsed() >= Duration::from_millis(500) {
            self.last_mem_sample = Instant::now();
            self.mem_samples
                .push((started.elapsed().as_secs_f64(), process_working_set_mb()));
        }
    }

    pub fn needs_t10_vo_dropped(&self) -> bool {
        self.started_at.is_some_and(|t| {
            self.vo_dropped_at_t10.is_none() && t.elapsed() >= Duration::from_secs(10)
        })
    }

    pub fn record_t10_vo_dropped(&mut self, vo_dropped_total: i64) {
        if self.vo_dropped_at_t10.is_none() {
            self.vo_dropped_at_t10 = Some(vo_dropped_total);
        }
    }

    pub fn should_finish(&self) -> bool {
        self.started_at
            .is_some_and(|t| t.elapsed() >= Duration::from_secs(self.config.seconds))
    }

    pub fn write_report(
        &mut self,
        stats: &PlaybackStats,
        ui_frames_uploaded: u64,
        ui_redraws_uploaded: u64,
    ) {
        self.finished = true;
        let elapsed = self.elapsed_secs();
        let mem_t10 = sample_at(&self.mem_samples, 10.0);
        let mem_end = self.mem_samples.last().map(|s| s.1).unwrap_or(0.0);
        let mem_peak = self.mem_samples.iter().map(|s| s.1).fold(0.0_f64, f64::max);
        let mem_delta = mem_end - mem_t10;

        let frames_rendered = stats.frames_rendered.saturating_sub(self.start_frames);
        let overwritten_frames = stats
            .frames_overwritten
            .saturating_sub(self.start_overwritten);
        let ui_uploaded_delta = ui_frames_uploaded.saturating_sub(self.start_ui_frames_uploaded);
        let ui_redraws_delta = ui_redraws_uploaded.saturating_sub(self.start_ui_redraws_uploaded);
        let vo_dropped = (stats.vo_dropped_frames - self.start_vo_dropped).max(0);
        let vo_dropped_startup_0_to_10 = self
            .vo_dropped_at_t10
            .map(|v| (v - self.start_vo_dropped).max(0))
            .unwrap_or(0);
        let vo_dropped_t10_to_end = self
            .vo_dropped_at_t10
            .map(|v| (stats.vo_dropped_frames - v).max(0))
            .unwrap_or(vo_dropped);
        let dec_dropped = (stats.decoder_dropped_frames - self.start_dec_dropped).max(0);
        let total_expected = (frames_rendered + vo_dropped as u64 + dec_dropped as u64).max(1);
        let mpv_drop_pct = ((vo_dropped + dec_dropped) as f64 / total_expected as f64) * 100.0;
        let undelivered_pct = undelivered_percent(frames_rendered, ui_uploaded_delta);

        let av_offset_str = if stats.av_offset_seconds.is_finite() {
            format!("{:.4}", stats.av_offset_seconds)
        } else {
            "null".to_string()
        };

        let probes_json: Vec<String> = self
            .probe_events
            .iter()
            .map(|p| format!("\"{}\"", escape_json(p)))
            .collect();

        let json = format!(
            "{{\n  \"video\": \"{}\",\n  \"seconds\": {:.2},\n  \"hwdec_requested\": \"{}\",\n  \"hwdec_current\": \"{}\",\n  \"native_size\": {},\n  \"video_width\": {},\n  \"video_height\": {},\n  \"render_width\": {},\n  \"render_height\": {},\n  \"frames_rendered\": {},\n  \"ui_frames_uploaded\": {},\n  \"ui_redraws_uploaded\": {},\n  \"overwritten_frames\": {},\n  \"undelivered_percent\": {:.4},\n  \"vo_dropped_frames\": {},\n  \"vo_dropped_startup_0_to_10\": {},\n  \"vo_dropped_t10_to_end\": {},\n  \"decoder_dropped_frames\": {},\n  \"vo_delayed_frames\": {},\n  \"mpv_drop_percent\": {:.4},\n  \"mpv_render_avg_ms\": {:.3},\n  \"mpv_render_max_ms\": {:.3},\n  \"mpv_alpha_avg_ms\": {:.3},\n  \"mpv_alpha_max_ms\": {:.3},\n  \"estimated_vf_fps\": {:.2},\n  \"video_bitrate_bps\": {:.0},\n  \"av_offset_seconds\": {},\n  \"alpha_all_opaque\": {},\n  \"memory_t10_mb\": {:.2},\n  \"memory_end_mb\": {:.2},\n  \"memory_delta_mb\": {:.2},\n  \"memory_peak_mb\": {:.2},\n  \"frame_dt\": {},\n  \"frame_take\": {},\n  \"image_wrap\": {},\n  \"drop_image\": {},\n  \"render_fn\": {},\n  \"ui_probes\": [{}],\n  \"last_error\": {}\n}}\n",
            escape_json(&self.config.video_path.display().to_string()),
            elapsed,
            self.config.hwdec.as_mpv_value(),
            escape_json(&stats.hwdec_current),
            self.config.native_size,
            stats.video_width,
            stats.video_height,
            stats.render_width,
            stats.render_height,
            frames_rendered,
            ui_uploaded_delta,
            ui_redraws_delta,
            overwritten_frames,
            undelivered_pct,
            vo_dropped,
            vo_dropped_startup_0_to_10,
            vo_dropped_t10_to_end,
            dec_dropped,
            stats.vo_delayed_frames,
            mpv_drop_pct,
            stats.mpv_render_avg_ms,
            stats.mpv_render_max_ms,
            stats.mpv_alpha_avg_ms,
            stats.mpv_alpha_max_ms,
            stats.estimated_vf_fps,
            stats.video_bitrate_bps,
            av_offset_str,
            stats.alpha_all_opaque,
            mem_t10,
            mem_end,
            mem_delta,
            mem_peak,
            self.frame_dts.summary_json(),
            self.frame_take.summary_json(),
            self.image_wrap.summary_json(),
            self.drop_image.summary_json(),
            self.render_fn.summary_json(),
            probes_json.join(", "),
            stats
                .last_error
                .as_deref()
                .map(|e| format!("\"{}\"", escape_json(e)))
                .unwrap_or_else(|| "null".to_string()),
        );

        if let Some(parent) = self.config.out_path.parent()
            && !parent.as_os_str().is_empty()
        {
            let _ = std::fs::create_dir_all(parent);
        }
        if let Err(err) = std::fs::write(&self.config.out_path, json) {
            eprintln!("bench-gate rapor yazılamadı: {err}");
        }
    }
}

fn sample_at(samples: &[(f64, f64)], target_sec: f64) -> f64 {
    samples
        .iter()
        .find(|(t, _)| *t >= target_sec)
        .or_else(|| samples.first())
        .map(|(_, m)| *m)
        .unwrap_or(0.0)
}

fn percentile(sorted: &[f64], p: f64) -> f64 {
    if sorted.is_empty() {
        return 0.0;
    }
    let idx = ((sorted.len() - 1) as f64 * p).round() as usize;
    sorted[idx.min(sorted.len() - 1)]
}

pub fn undelivered_percent(frames_rendered: u64, ui_uploaded_new: u64) -> f64 {
    (1.0 - (ui_uploaded_new as f64 / frames_rendered.max(1) as f64)) * 100.0
}

fn escape_json(s: &str) -> String {
    s.replace('\\', "\\\\")
        .replace('"', "\\\"")
        .replace('\n', "\\n")
        .replace('\r', "")
}

#[cfg(target_os = "windows")]
pub fn process_working_set_mb() -> f64 {
    #[repr(C)]
    #[derive(Default)]
    struct ProcessMemoryCounters {
        cb: u32,
        page_fault_count: u32,
        peak_working_set_size: usize,
        working_set_size: usize,
        quota_peak_paged_pool_usage: usize,
        quota_paged_pool_usage: usize,
        quota_peak_non_paged_pool_usage: usize,
        quota_non_paged_pool_usage: usize,
        pagefile_usage: usize,
        peak_pagefile_usage: usize,
    }
    unsafe extern "system" {
        fn GetCurrentProcess() -> *mut core::ffi::c_void;
        fn K32GetProcessMemoryInfo(
            process: *mut core::ffi::c_void,
            ppsmem_counters: *mut ProcessMemoryCounters,
            cb: u32,
        ) -> i32;
    }
    let mut counters = ProcessMemoryCounters {
        cb: core::mem::size_of::<ProcessMemoryCounters>() as u32,
        ..Default::default()
    };
    let ok = unsafe { K32GetProcessMemoryInfo(GetCurrentProcess(), &mut counters, counters.cb) };
    if ok != 0 {
        counters.working_set_size as f64 / (1024.0 * 1024.0)
    } else {
        0.0
    }
}

#[cfg(not(target_os = "windows"))]
pub fn process_working_set_mb() -> f64 {
    0.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn undelivered_percent_is_not_clamped_at_zero() {
        assert!((undelivered_percent(100, 100) - 0.0).abs() < 1e-9);
        assert!((undelivered_percent(100, 99) - 1.0).abs() < 1e-9);
        assert!(undelivered_percent(100, 102) < 0.0);
    }
}
