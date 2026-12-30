use crate::{
    ffprobe::{ProbeError, probe_media},
    tools::{self, Cancel, ToolError, Tools},
};
use serde_json::Value;
use std::{
    fs::{self, OpenOptions},
    io::{self, BufRead, BufReader},
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
    time::{Instant, SystemTime, UNIX_EPOCH},
};
use thiserror::Error;
use vidshrink_core::{
    engine::{filters::filter_path, hdr::TONEMAP_FILTER, plan::EncodePriority, scenes::Scene},
    media::MediaInfo,
    sayi::{bicim, genel, yuvarla},
};

pub const FRAME_LOCK: &str = "settb=AVTB,setpts=N";
pub const THREADS: i32 = 2;
pub const FRAME_BUDGET: i32 = 600;
pub const VMAF_MODEL: &str = "vmaf_v0.6.1neg";
pub const SCENE_WINDOW_SECONDS: f64 = 2.0;
pub const MINIMUM_UNIT_SECONDS: f64 = 0.5;

#[derive(Debug, Error)]
pub enum QualityError {
    #[error(transparent)]
    Tool(#[from] ToolError),
    #[error(transparent)]
    Probe(#[from] ProbeError),
    #[error(transparent)]
    Io(#[from] io::Error),
    #[error("{0}")]
    Invalid(&'static str),
    #[error("{message}")]
    Failed {
        message: String,
        partial: Option<Box<QualityScore>>,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Metric {
    Vmaf,
    Ssim,
    Psnr,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Band {
    Transparent,
    Good,
    Visible,
    Poor,
}

#[derive(Debug, Clone, Copy)]
pub struct OutputQuality {
    pub metric: Metric,
    pub score: f64,
    pub subsample: i32,
}
impl OutputQuality {
    pub fn band(self) -> Band {
        band_of(self.metric, self.score)
    }
}

#[derive(Debug, Clone, Copy)]
pub struct TimestampAlignment {
    pub reference_offset_seconds: f64,
    pub test_offset_seconds: f64,
    pub frame_duration_seconds: f64,
}
impl TimestampAlignment {
    pub fn shift_seconds(self) -> f64 {
        self.reference_offset_seconds - self.test_offset_seconds
    }
    pub fn shift_frames(self) -> f64 {
        if self.frame_duration_seconds > 0.0 {
            self.shift_seconds() / self.frame_duration_seconds
        } else {
            0.0
        }
    }
    pub fn shifted(self) -> bool {
        self.shift_seconds().abs() > 1e-6
    }
    pub fn shift_milliseconds(self) -> f64 {
        self.shift_seconds() * 1000.0
    }
}

#[derive(Debug, Clone)]
pub struct QualityScore {
    pub vmaf: Option<VmafAggregate>,
    pub xpsnr: Option<f64>,
    pub ssim: Option<f64>,
    pub comparable: bool,
    pub message: Option<String>,
    pub color_normalization: Option<String>,
    pub tonemapped_reference: bool,
    pub alignment: TimestampAlignment,
}

#[derive(Debug, Clone, Copy)]
pub struct VmafAggregate {
    pub mean: f64,
    pub harmonic: f64,
    pub p10: f64,
    pub min: f64,
    pub worst_scene: f64,
    pub worst_scene_start_seconds: f64,
    pub worst_scene_unit_seconds: f64,
}

#[derive(Debug, Clone, Copy, Default)]
pub struct Window {
    pub reference_start_seconds: Option<f64>,
    pub test_start_seconds: Option<f64>,
    pub duration_seconds: Option<f64>,
}

#[derive(Debug, Clone, Copy)]
pub struct Comparison<'a> {
    pub reference_path: &'a str,
    pub test_path: &'a str,
    pub reference: &'a MediaInfo,
    pub test: &'a MediaInfo,
    pub window: Window,
    pub tonemap_reference: bool,
}

pub fn filter_graph(test: &str, reference: &str, comparison: &str) -> Result<String, QualityError> {
    for (chain, message) in [
        (test, "Test normalizasyonu boş olamaz."),
        (reference, "Referans normalizasyonu boş olamaz."),
        (comparison, "Karşılaştırma filtresi boş olamaz."),
    ] {
        if chain.trim().is_empty() {
            return Err(QualityError::Invalid(message));
        }
    }
    Ok(format!(
        "[0:v]{test},{FRAME_LOCK}[t];[1:v]{reference},{FRAME_LOCK}[r];[t][r]{comparison}"
    ))
}

pub fn pick(mut has_filter: impl FnMut(&str) -> bool) -> Option<Metric> {
    if !has_filter("zscale") {
        return None;
    }
    [
        ("libvmaf", Metric::Vmaf),
        ("ssim", Metric::Ssim),
        ("psnr", Metric::Psnr),
    ]
    .into_iter()
    .find_map(|(filter, metric)| has_filter(filter).then_some(metric))
}

pub fn subsample(duration_seconds: f64, fps: f64) -> i32 {
    let frames = duration_seconds * if fps > 0.0 { fps } else { 25.0 };
    if frames > f64::from(FRAME_BUDGET) {
        (frames / f64::from(FRAME_BUDGET)).ceil() as i32
    } else {
        1
    }
}

pub fn comparison_filter(metric: Metric, subsample: i32) -> String {
    match metric {
        Metric::Vmaf => format!(
            "libvmaf=model=version={VMAF_MODEL}:n_threads={THREADS}:n_subsample={}",
            subsample.max(1)
        ),
        Metric::Ssim => "ssim".into(),
        Metric::Psnr => "psnr".into(),
    }
}

pub fn output_arguments(
    test_path: &str,
    reference_path: &str,
    test_chain: &str,
    reference_chain: &str,
    metric: Metric,
    subsample: i32,
) -> Result<Vec<String>, QualityError> {
    let step = if metric != Metric::Vmaf && subsample > 1 {
        format!(",framestep={subsample}")
    } else {
        String::new()
    };
    let threads = THREADS.to_string();
    let graph = filter_graph(
        &format!("{test_chain}{step}"),
        &format!("{reference_chain}{step}"),
        &comparison_filter(metric, subsample),
    )?;
    Ok(strings([
        "-hide_banner",
        "-nostdin",
        "-threads",
        &threads,
        "-i",
        test_path,
        "-threads",
        &threads,
        "-i",
        reference_path,
        "-filter_threads",
        &threads,
        "-lavfi",
        &graph,
        "-an",
        "-sn",
        "-dn",
        "-f",
        "null",
        "-",
    ]))
}

fn strings<const N: usize>(values: [&str; N]) -> Vec<String> {
    values.into_iter().map(str::to_owned).collect()
}

fn metric_text(text: &str) -> Option<f64> {
    let text = text.trim_start();
    if text.starts_with("inf") {
        return Some(f64::INFINITY);
    }
    let length = text
        .bytes()
        .take_while(|b| b.is_ascii_digit() || *b == b'.')
        .count();
    text[..length].parse().ok()
}

pub fn parse_score(metric: Metric, stderr: &str) -> Option<f64> {
    let lower = stderr.to_ascii_lowercase();
    match metric {
        Metric::Vmaf => metric_text(lower.split_once("vmaf score:")?.1),
        Metric::Ssim | Metric::Psnr => {
            let (name, field) = if metric == Metric::Ssim {
                ("ssim", "all:")
            } else {
                ("psnr", "average:")
            };
            lower.lines().find_map(|line| {
                line.match_indices(name).find_map(|(index, _)| {
                    let rest = &line[index + name.len()..];
                    if !rest.starts_with(char::is_whitespace) {
                        return None;
                    }
                    metric_text(rest.rsplit_once(field)?.1)
                })
            })
        }
    }
}

pub fn parse_xpsnr(stderr: &str) -> Option<f64> {
    let lower = stderr.to_ascii_lowercase();
    lower.lines().find_map(|line| {
        for (index, _) in line.match_indices("xpsnr") {
            let Some(rest) = line[index + 5..].trim_start().strip_prefix("y:") else {
                continue;
            };
            let (y, rest) = rest.split_once("u:")?;
            let (u, v) = rest.split_once("v:")?;
            return Some((4.0 * metric_text(y)? + metric_text(u)? + metric_text(v)?) / 6.0);
        }
        None
    })
}

pub fn band_of(metric: Metric, score: f64) -> Band {
    let (transparent, good, visible) = match metric {
        Metric::Vmaf => (93.0, 85.0, 70.0),
        Metric::Ssim => (0.98, 0.95, 0.90),
        Metric::Psnr => (42.0, 37.0, 32.0),
    };
    if score >= transparent {
        Band::Transparent
    } else if score >= good {
        Band::Good
    } else if score >= visible {
        Band::Visible
    } else {
        Band::Poor
    }
}

pub fn progress_fraction(line: &str, duration: f64) -> Option<f64> {
    if duration <= 0.0 || duration.is_nan() {
        return None;
    }
    let raw = line
        .strip_prefix("out_time_us=")
        .or_else(|| line.strip_prefix("out_time_ms="))?
        .trim_end();
    if raw.is_empty() || !raw.bytes().all(|digit| digit.is_ascii_digit()) {
        return None;
    }
    let micros: i64 = raw.parse().ok()?;
    Some((micros as f64 / 1_000_000.0 / duration).clamp(0.0, 1.0))
}

pub fn output_log_line(output_path: &str, quality: Option<OutputQuality>) -> String {
    let name = output_path.rsplit(['/', '\\']).next().unwrap_or_default();
    let Some(quality) = quality else {
        return format!("kalite: {name} olculemedi");
    };
    let metric = format!("{:?}", quality.metric).to_ascii_uppercase();
    let band = format!("{:?}", quality.band()).to_ascii_lowercase();
    let score = bicim(
        quality.score,
        if quality.metric == Metric::Ssim {
            "0.0000"
        } else {
            "0.00"
        },
    );
    format!(
        "kalite: {name} {metric} {score} bant={band} alt-ornekleme={}",
        quality.subsample
    )
}

pub fn timestamp_arguments(path: &str) -> Vec<String> {
    strings([
        "-v",
        "error",
        "-show_entries",
        "stream=codec_type,start_time",
        "-of",
        "json",
        path,
    ])
}

pub fn timestamp_offset(json: &str) -> f64 {
    let Ok(root) = serde_json::from_str::<Value>(json) else {
        return 0.0;
    };
    let Some(streams) = root.get("streams").and_then(Value::as_array) else {
        return 0.0;
    };
    let mut earliest = f64::INFINITY;
    let mut video = None;
    for stream in streams {
        let Some(start) = stream["start_time"]
            .as_str()
            .and_then(|n| n.parse::<f64>().ok())
        else {
            continue;
        };
        if start < earliest {
            earliest = start;
        }
        if video.is_none()
            && stream["codec_type"]
                .as_str()
                .is_some_and(|s| s.eq_ignore_ascii_case("video"))
        {
            video = Some(start);
        }
    }
    video
        .filter(|_| earliest != f64::INFINITY)
        .map_or(0.0, |start| start - earliest)
}

pub fn timestamp_offset_seconds(
    tools: &Tools,
    path: &str,
    cancel: &Cancel,
) -> Result<f64, ToolError> {
    let output = tools::run(&tools.ffprobe, &timestamp_arguments(path), None, cancel)?;
    Ok(if output.code == 0 {
        timestamp_offset(&output.out())
    } else {
        0.0
    })
}

fn same(a: Option<&str>, b: Option<&str>) -> bool {
    match (a, b) {
        (Some(a), Some(b)) => a.eq_ignore_ascii_case(b),
        _ => a == b,
    }
}

fn assumption(untagged: &MediaInfo, tagged: &MediaInfo) -> Option<String> {
    if untagged.color_primaries.is_some()
        || untagged.color_transfer.is_some()
        || untagged.color_space.is_some()
    {
        return None;
    }
    let conflicting: Vec<_> = [
        ("ana renk", tagged.color_primaries.as_deref()),
        ("aktarım", tagged.color_transfer.as_deref()),
        ("matris", tagged.color_space.as_deref()),
    ]
    .into_iter()
    .filter_map(|(label, tag)| {
        let tag = tag?;
        (!tag.eq_ignore_ascii_case("bt709") && !tag.eq_ignore_ascii_case("unknown"))
            .then(|| format!("{label} {tag}"))
    })
    .collect();
    (!conflicting.is_empty()).then(|| format!(
        "Bir taraf etiketsiz, öteki taraf {} taşıyor; etiketsiz tarafın uzayı bt709 varsayılırsa iki taraf farklı uzaylardan normalize edilir. Ölçülemez.",
        conflicting.join(", ")))
}

pub fn color_incompatibility(reference: &MediaInfo, test: &MediaInfo) -> Option<String> {
    if reference.is_hdr != test.is_hdr {
        return Some(
            "Renk uzayı uyuşmuyor; HDR ve SDR/tonemap edilmiş görüntü karşılaştırılamaz.".into(),
        );
    }
    if !reference.is_hdr {
        return assumption(reference, test).or_else(|| assumption(test, reference));
    }
    (!same(
        reference.color_transfer.as_deref(),
        test.color_transfer.as_deref(),
    ) || !same(
        reference.color_primaries.as_deref(),
        test.color_primaries.as_deref(),
    ))
    .then(|| {
        "Renk uzayı uyuşmuyor; HDR aktarım işlevleri veya ana renkleri farklı, karşılaştırılamaz."
            .to_owned()
    })
}

fn range(tag: Option<&str>, hdr: bool) -> &str {
    match tag {
        Some("pc" | "jpeg" | "full") => "full",
        Some("tv" | "mpeg" | "limited") => "limited",
        _ if hdr => "full",
        _ => "limited",
    }
}

pub fn color_filter(input: &MediaInfo, reference: &MediaInfo, width: i32, height: i32) -> String {
    let hdr = reference.is_hdr;
    let (dm, dt, dp) = if hdr {
        ("bt2020nc", "smpte2084", "bt2020")
    } else {
        ("bt709", "bt709", "bt709")
    };
    let im = input.color_space.as_deref().unwrap_or(dm);
    let it = input.color_transfer.as_deref().unwrap_or(dt);
    let ip = input.color_primaries.as_deref().unwrap_or(dp);
    let ir = range(input.color_range.as_deref(), hdr);
    let (m, t, p, r, format) = if hdr {
        (
            reference.color_space.as_deref().unwrap_or(dm),
            reference.color_transfer.as_deref().unwrap_or(dt),
            reference.color_primaries.as_deref().unwrap_or(dp),
            range(reference.color_range.as_deref(), true),
            "yuv420p10le",
        )
    } else {
        (dm, dt, dp, "limited", "yuv420p")
    };
    format!(
        "zscale=w={width}:h={height}:min={im}:tin={it}:pin={ip}:rin={ir}:m={m}:t={t}:p={p}:r={r},format={format}"
    )
}

fn add_input(args: &mut Vec<String>, path: &str, start: Option<f64>, duration: Option<f64>) {
    if let Some(start) = start {
        args.extend(["-ss".into(), genel(start)]);
    }
    if let Some(duration) = duration {
        args.extend(["-t".into(), genel(duration)]);
    }
    args.extend(strings(["-i", path]));
}

impl Comparison<'_> {
    pub fn filter_arguments(self, filter: &str) -> Result<Vec<String>, QualityError> {
        let Self {
            reference_path,
            test_path,
            reference,
            test,
            window,
            tonemap_reference,
        } = self;
        let mut args = strings(["-hide_banner", "-nostdin"]);
        add_input(
            &mut args,
            test_path,
            window.test_start_seconds,
            window.duration_seconds,
        );
        add_input(
            &mut args,
            reference_path,
            window.reference_start_seconds,
            window.duration_seconds,
        );
        let test = color_filter(test, reference, reference.width, reference.height);
        let normal = color_filter(reference, reference, reference.width, reference.height);
        let reference = if tonemap_reference {
            format!("{TONEMAP_FILTER},{normal}")
        } else {
            normal
        };
        args.extend(strings([
            "-lavfi",
            &filter_graph(&test, &reference, filter)?,
            "-f",
            "null",
            "-",
        ]));
        Ok(args)
    }
}

pub fn read_vmaf_scores(json: &str) -> Result<Vec<f64>, QualityError> {
    let malformed = || QualityError::Invalid("libvmaf gunlugu okunamadi.");
    let root: Value = serde_json::from_str(json).map_err(|_| malformed())?;
    let mut result = Vec::new();
    for frame in root["frames"].as_array().ok_or_else(malformed)? {
        let metrics = frame["metrics"].as_object().ok_or_else(malformed)?;
        if let Some(value) = metrics.get("vmaf").or_else(|| metrics.get("vmaf_neg")) {
            result.push(value.as_f64().ok_or_else(malformed)?);
        }
    }
    if result.is_empty() {
        return Err(QualityError::Invalid(
            "libvmaf gunlugu kare puani icermiyor. Olcum basarisiz.",
        ));
    }
    Ok(result)
}

pub fn aggregate_vmaf(
    scores: &[f64],
    frame_rate: f64,
    offset: f64,
    scenes: &[Scene],
) -> Result<Option<VmafAggregate>, QualityError> {
    if scores.is_empty() {
        return Ok(None);
    }
    if scores.iter().any(|value| !value.is_finite()) {
        return Err(QualityError::Invalid("VMAF kare puanı sonlu olmalı."));
    }
    let n = scores.len();
    let fps = if frame_rate > 0.0 { frame_rate } else { 25.0 };
    let mut sorted = scores.to_vec();
    sorted.sort_by(f64::total_cmp);
    let rank = 10.0 / 100.0 * (n - 1) as f64;
    let lower = rank.floor() as usize;
    let upper = rank.ceil() as usize;
    let p10 = if lower == upper {
        sorted[lower]
    } else {
        sorted[lower] + (sorted[upper] - sorted[lower]) * (rank - lower as f64)
    };
    let (worst_scene, start, length) = worst_unit(scores, fps, offset, scenes);
    Ok(Some(VmafAggregate {
        mean: scores.iter().sum::<f64>() / n as f64,
        harmonic: n as f64 / scores.iter().map(|score| 1.0 / score.max(1.0)).sum::<f64>(),
        p10,
        min: sorted[0],
        worst_scene,
        worst_scene_start_seconds: offset + start as f64 / fps,
        worst_scene_unit_seconds: length as f64 / fps,
    }))
}

fn worst_unit(scores: &[f64], fps: f64, offset: f64, scenes: &[Scene]) -> (f64, usize, usize) {
    let n = scores.len();
    let end_seconds = offset + n as f64 / fps;
    let mut bounds = vec![0];
    for scene in scenes {
        if scene.end <= offset || scene.end >= end_seconds {
            continue;
        }
        let i = yuvarla((scene.end - offset) * fps, 0) as usize;
        if i > bounds[bounds.len() - 1] && i < n {
            bounds.push(i);
        }
    }
    if bounds.len() == 1 {
        let step = (yuvarla(fps * SCENE_WINDOW_SECONDS, 0) as usize).max(1);
        bounds.extend((step..n).step_by(step));
    }
    let min_frames = (yuvarla(fps * MINIMUM_UNIT_SECONDS, 0) as usize).max(1);
    let mut merged = vec![0];
    for i in bounds.into_iter().skip(1) {
        if i - merged[merged.len() - 1] >= min_frames {
            merged.push(i);
        }
    }
    while merged.len() > 1 && n - merged[merged.len() - 1] < min_frames {
        merged.pop();
    }
    merged.push(n);
    let mut best = (f64::INFINITY, 0, n);
    for b in merged.windows(2) {
        let start = b[0];
        let len = b[1] - start;
        let average = scores[start..b[1]].iter().sum::<f64>() / len as f64;
        if average < best.0 {
            best = (average, start, len);
        }
    }
    best
}

fn failure(message: impl Into<String>) -> QualityError {
    QualityError::Failed {
        message: message.into(),
        partial: None,
    }
}

fn checked_output(output: tools::Captured) -> Result<String, QualityError> {
    let stderr = output.err();
    if output.code != 0 {
        return Err(failure(format!(
            "ffmpeg failed ({}): {stderr}",
            output.code
        )));
    }
    Ok(stderr)
}

pub fn measure_output(
    tools: &Tools,
    reference: &Path,
    test: &Path,
    metric: Option<Metric>,
    cancel: &Cancel,
    mut progress: impl FnMut(f64) + Send + 'static,
) -> Result<Option<OutputQuality>, QualityError> {
    let Some(metric) = metric else {
        return Ok(None);
    };
    let reference_info = probe_media(tools, reference, false, cancel)?;
    let test_info = probe_media(tools, test, false, cancel)?;
    if color_incompatibility(&reference_info, &test_info).is_some() {
        return Ok(None);
    }
    let duration = reference_info.duration_seconds;
    let subsample = subsample(duration, reference_info.fps);
    let mut args = strings(["-progress", "pipe:1", "-nostats"]);
    let color = |info| {
        color_filter(
            info,
            &reference_info,
            reference_info.width,
            reference_info.height,
        )
    };
    args.extend(output_arguments(
        &test.to_string_lossy(),
        &reference.to_string_lossy(),
        &color(&test_info),
        &color(&reference_info),
        metric,
        subsample,
    )?);

    let (code, (), stderr) = tools::run_with(
        &tools.ffmpeg,
        &args,
        EncodePriority::Normal,
        None,
        cancel,
        move |stdout| {
            let mut reader = BufReader::new(stdout);
            let mut line = Vec::new();
            while let Ok(1..) = reader.read_until(b'\n', &mut line) {
                if let Some(value) = progress_fraction(&String::from_utf8_lossy(&line), duration) {
                    progress(value);
                }
                line.clear();
            }
        },
    )?;
    if cancel.is_canceled() {
        return Err(ToolError::Canceled.into());
    }
    let stderr = String::from_utf8_lossy(&stderr);
    if code != 0 {
        let tail: String = stderr
            .chars()
            .rev()
            .take(400)
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
            .collect();
        return Err(failure(format!("ffmpeg ({code}): {tail}")));
    }
    let score =
        parse_score(metric, &stderr).ok_or_else(|| failure("Kalite ölçümü puan üretmedi."))?;
    Ok(Some(OutputQuality {
        metric,
        score,
        subsample,
    }))
}

pub fn measure_reference_decode_cost(
    tools: &Tools,
    path: &Path,
    start: f64,
    duration: f64,
    normalize: bool,
    cancel: &Cancel,
) -> Result<u128, QualityError> {
    let info = probe_media(tools, path, false, cancel)?;
    let mut args = strings(["-hide_banner", "-nostdin"]);
    add_input(
        &mut args,
        &path.to_string_lossy(),
        Some(start),
        Some(duration),
    );
    if normalize {
        args.extend([
            "-vf".into(),
            color_filter(&info, &info, info.width, info.height),
        ]);
    }
    args.extend(strings(["-an", "-sn", "-dn", "-f", "null", "-"]));
    let started = Instant::now();
    checked_output(tools::run(&tools.ffmpeg, &args, None, cancel)?)?;
    Ok(started.elapsed().as_millis())
}

pub struct Meter<'a> {
    pub tools: &'a Tools,
    pub scratch: &'a Path,
    pub cancel: &'a Cancel,
    pub has_filter: &'a dyn Fn(&str) -> bool,
}

fn describe(i: &MediaInfo) -> String {
    format!(
        "{}/{}/{}/{}",
        i.color_primaries.as_deref().unwrap_or("etiketsiz"),
        i.color_transfer.as_deref().unwrap_or("etiketsiz"),
        i.color_space.as_deref().unwrap_or("etiketsiz"),
        i.color_range.as_deref().unwrap_or("etiketsiz")
    )
}

impl Meter<'_> {
    pub fn measure(
        &self,
        reference: &Path,
        test: &Path,
        window: Window,
        tonemap_reference: bool,
        scenes: &[Scene],
    ) -> Result<QualityScore, QualityError> {
        let reference_info = probe_media(self.tools, reference, false, self.cancel)?;
        let test_info = probe_media(self.tools, test, false, self.cancel)?;
        let fps = if test_info.fps > 0.0 {
            test_info.fps
        } else {
            reference_info.fps
        };
        let reference_path = reference.to_string_lossy();
        let test_path = test.to_string_lossy();
        let alignment = TimestampAlignment {
            reference_offset_seconds: timestamp_offset_seconds(
                self.tools,
                &reference_path,
                self.cancel,
            )?,
            test_offset_seconds: timestamp_offset_seconds(self.tools, &test_path, self.cancel)?,
            frame_duration_seconds: if fps > 0.0 { 1.0 / fps } else { 0.0 },
        };
        let mut measured = reference_info.clone();
        if tonemap_reference {
            measured.is_hdr = false;
            measured.pixel_format = Some("yuv420p".into());
            measured.bit_depth = 8;
            measured.color_primaries = Some("bt709".into());
            measured.color_transfer = Some("bt709".into());
            measured.color_space = Some("bt709".into());
            measured.color_range = Some("tv".into());
        }
        let message = color_incompatibility(&measured, &test_info);
        let mut result = QualityScore {
            vmaf: None,
            xpsnr: None,
            ssim: None,
            comparable: message.is_none(),
            message,
            color_normalization: None,
            tonemapped_reference: false,
            alignment,
        };
        if !result.comparable {
            return Ok(result);
        }
        result.color_normalization = Some(if tonemap_reference {
            format!(
                "HDR referans {TONEMAP_FILTER} ile bt709 limited'a tonemap edildi; test aynı uzaya normalize edildi."
            )
        } else if reference_info.is_hdr {
            format!(
                "HDR: {} ve {} ortak {}/{} uzayına normalize edildi.",
                describe(&test_info),
                describe(&reference_info),
                reference_info
                    .color_primaries
                    .as_deref()
                    .unwrap_or_default(),
                reference_info.color_transfer.as_deref().unwrap_or_default()
            )
        } else {
            format!(
                "SDR: {} ve {} bt709 limited uzayına normalize edildi; etiketsiz yuv420p SDR için bt709 limited varsayıldı.",
                describe(&test_info),
                describe(&reference_info)
            )
        });
        result.tonemapped_reference = tonemap_reference;
        let comparison = Comparison {
            reference_path: &reference_path,
            test_path: &test_path,
            reference: &measured,
            test: &test_info,
            window,
            tonemap_reference,
        };
        let run = |filter: &str| -> Result<String, QualityError> {
            if !(self.has_filter)("zscale") {
                return Err(QualityError::Invalid(
                    "Quality measurement requires the zscale filter for explicit color normalization.",
                ));
            }
            checked_output(tools::run(
                &self.tools.ffmpeg,
                &comparison.filter_arguments(filter)?,
                None,
                self.cancel,
            )?)
        };
        let mut vmaf_failure = None;
        if (self.has_filter)("libvmaf") {
            let log = VmafLog::reserve(self.scratch)?;
            let filter = format!(
                "libvmaf=model=version={VMAF_MODEL}:log_fmt=json:log_path='{}'",
                filter_path(&log.0.to_string_lossy())
            );
            run(&filter)?;
            if self.cancel.is_canceled() {
                return Err(ToolError::Canceled.into());
            }
            let scores = fs::read_to_string(&log.0)
                .map_err(|error| {
                    failure(format!(
                        "libvmaf gunlugu okunamadi: {}. {error}",
                        log.0.display()
                    ))
                })
                .and_then(|text| read_vmaf_scores(&text));
            match scores {
                Ok(scores) => {
                    result.vmaf = aggregate_vmaf(
                        &scores,
                        fps,
                        window.reference_start_seconds.unwrap_or(0.0),
                        scenes,
                    )?;
                }
                Err(error) => vmaf_failure = Some(error.to_string()),
            }
        }
        if (self.has_filter)("xpsnr") {
            result.xpsnr = parse_xpsnr(&run("xpsnr")?);
        }
        if (self.has_filter)("ssim") {
            let stderr = run("ssim")?;
            let line = stderr.to_ascii_lowercase();
            result.ssim = line
                .split_once("all:")
                .and_then(|(_, rest)| metric_text(rest))
                .filter(|v| v.is_finite());
        }
        if let Some(message) = vmaf_failure {
            result.comparable = false;
            result.message = Some(message.clone());
            return Err(QualityError::Failed {
                message,
                partial: Some(Box::new(result)),
            });
        }
        Ok(result)
    }
}

#[derive(Debug, Clone)]
pub struct WindowQualityMeasurement {
    pub start_seconds: f64,
    pub vmaf: Option<VmafAggregate>,
    pub comparable: bool,
    pub elapsed_ms: u128,
    pub message: Option<String>,
}

impl QualityScore {
    pub fn to_window(
        &self,
        start_seconds: f64,
        elapsed_ms: u128,
    ) -> Option<WindowQualityMeasurement> {
        let vmaf = self.vmaf.filter(|_| self.comparable)?;
        Some(WindowQualityMeasurement {
            start_seconds,
            vmaf: Some(vmaf),
            comparable: true,
            elapsed_ms,
            message: self.message.clone(),
        })
    }
}

impl Meter<'_> {
    pub fn is_available(&self) -> bool {
        (self.has_filter)("libvmaf") && (self.has_filter)("zscale")
    }

    pub fn measure_window(
        &self,
        reference: &Path,
        sample: &Path,
        reference_start_seconds: f64,
        duration_seconds: f64,
        scenes: &[Scene],
    ) -> Result<Option<WindowQualityMeasurement>, QualityError> {
        if !self.is_available() {
            return Ok(None);
        }
        let started = Instant::now();
        let window = Window {
            reference_start_seconds: Some(reference_start_seconds),
            test_start_seconds: Some(0.0),
            duration_seconds: Some(duration_seconds),
        };
        match self.measure(reference, sample, window, false, scenes) {
            Ok(score) => {
                Ok(score.to_window(reference_start_seconds, started.elapsed().as_millis()))
            }
            Err(QualityError::Failed {
                message,
                partial: Some(_),
            }) => Ok(Some(WindowQualityMeasurement {
                start_seconds: reference_start_seconds,
                vmaf: None,
                comparable: false,
                elapsed_ms: started.elapsed().as_millis(),
                message: Some(message),
            })),
            Err(error) if self.cancel.is_canceled() => Err(error),
            Err(_) => Ok(None),
        }
    }
}

struct VmafLog(PathBuf);

impl VmafLog {
    fn reserve(scratch: &Path) -> io::Result<Self> {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let scratch = scratch.canonicalize()?;
        #[cfg(windows)]
        let scratch = {
            let path = scratch.to_string_lossy();
            path.strip_prefix(r"\\?\UNC\")
                .map(|name| PathBuf::from(format!(r"\\{name}")))
                .or_else(|| path.strip_prefix(r"\\?\").map(PathBuf::from))
                .unwrap_or(scratch)
        };
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        for _ in 0..16 {
            let id = NEXT.fetch_add(1, Ordering::Relaxed);
            let path = scratch.join(format!(
                "vidshrink_vmaf_{now:x}{:x}{id:x}.json",
                std::process::id()
            ));
            match OpenOptions::new().write(true).create_new(true).open(&path) {
                Ok(_) => return Ok(Self(path)),
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
                Err(error) => return Err(error),
            }
        }
        Err(io::ErrorKind::AlreadyExists.into())
    }
}

impl Drop for VmafLog {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}
