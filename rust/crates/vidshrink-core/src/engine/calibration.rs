use super::arguments::{self, flag};
use super::codec::{self, args};
use super::complexity::{CalibrationSignature, ComplexityProfile, EncodeSpeed};
use super::plan::{EncodePlan, EncoderAvailability};
use super::sampling::{self, Sample, SampleWindow, SamplingPlan, digit_or_dot};
use super::scenes::Scene;
use super::strategy::SpeedMode;
use crate::media::MediaInfo;
use crate::sayi::{bicim, yuvarla};

const CRF_GAP: f64 = 4.0;
const FAST_WINDOWS: usize = 2;

#[derive(Debug, Clone, PartialEq)]
pub struct Calibration {
    pub low_crf: f64,
    pub high_crf: f64,
    pub windows: Vec<SampleWindow>,
}

pub fn quality_args(codec: &str, quality: f64) -> Vec<String> {
    let c = codec.to_ascii_lowercase();
    let exact = bicim(quality, "0.#");
    let whole = bicim(yuvarla(quality, 0), "0");
    if c.contains("nvenc") {
        args(&["-rc", "vbr", "-multipass", "fullres", "-cq", &exact])
    } else if c == "h264_qsv" {
        args(&["-global_quality", &whole, "-look_ahead", "1"])
    } else if c.contains("qsv") {
        args(&["-global_quality", &whole])
    } else if c.contains("amf") {
        args(&[
            "-rc", "cqp", "-qp_i", &whole, "-qp_p", &whole, "-qp_b", &whole,
        ])
    } else if codec::is_vp9(&c)
        && let Ok(vp9) = codec::quality_args(&c, quality)
    {
        vp9
    } else {
        args(&["-crf", &exact])
    }
}

fn second_bits(scenes: &[Scene], duration: f64) -> Option<Vec<f64>> {
    if !duration.is_finite() || duration < 1.0 {
        return None;
    }
    let seconds = duration.floor() as usize;
    let mut bits = vec![0.0; seconds];
    let mut filled = false;
    for scene in scenes {
        let rate = scene.bits_per_second();
        if !rate.is_finite() || rate <= 0.0 {
            continue;
        }
        let first = scene.start.floor().max(0.0) as usize;
        let last = (scene.end.min(duration).ceil().max(0.0) as usize).min(seconds);
        for slot in bits.iter_mut().take(last).skip(first) {
            *slot = rate;
            filled = true;
        }
    }
    filled.then_some(bits)
}

fn signalless(duration: f64, speed: SpeedMode) -> Vec<SampleWindow> {
    let length = sampling::WINDOW_SECONDS;
    let planned = sampling::plan_windows(SamplingPlan::Fixed, duration, None, &[], 0, length);
    if speed != SpeedMode::Fast || planned.len() <= FAST_WINDOWS {
        return planned;
    }
    let usable = (duration - length).max(0.0);
    (0..FAST_WINDOWS)
        .map(|i| SampleWindow {
            start: usable * (i as f64 + 0.5) / FAST_WINDOWS as f64,
            length,
            weight: 1.0,
        })
        .collect()
}

pub fn windows(duration: f64, speed: SpeedMode, scenes: Option<&[Scene]>) -> Vec<SampleWindow> {
    let length = sampling::WINDOW_SECONDS;
    let Some((scenes, bits)) = scenes.and_then(|s| Some((s, second_bits(s, duration)?))) else {
        return signalless(duration, speed);
    };
    let mut count = sampling::plan_window_count(duration, sampling::heterogeneity(&bits), length);
    if speed == SpeedMode::Fast {
        count = count.min(FAST_WINDOWS);
    }
    let cuts: Vec<f64> = scenes
        .iter()
        .skip(1)
        .map(|s| s.start)
        .filter(|cut| *cut > 0.0 && *cut < duration)
        .collect();
    let planned = sampling::plan_windows(
        SamplingPlan::Scene,
        duration,
        Some(&bits),
        &cuts,
        count,
        length,
    );
    if planned.is_empty() {
        signalless(duration, speed)
    } else {
        planned
    }
}

fn scale_of(info: &MediaInfo, draft: &EncodePlan) -> f64 {
    if info.height > 0 {
        f64::from(draft.height) / f64::from(info.height)
    } else {
        1.0
    }
}

fn anchor_crf(info: &MediaInfo, draft: &EncodePlan, profile: &ComplexityProfile) -> f64 {
    if let Some(crf) = draft.crf {
        return f64::from(crf);
    }
    if draft.video_bitrate_k > 0 {
        let pixels = f64::from(draft.width) * f64::from(draft.height) * draft.fps;
        let bppf = f64::from(draft.video_bitrate_k) * 1000.0 / pixels;
        let crf = profile.crf_for_bppf(
            &draft.codec,
            bppf,
            scale_of(info, draft),
            draft.fps,
            info.fps,
        );
        if crf.is_finite() {
            return crf;
        }
    }
    codec::reference_crf(&draft.codec)
}

pub fn prepare(
    info: &MediaInfo,
    draft: &EncodePlan,
    profile: &ComplexityProfile,
    speed: SpeedMode,
    scenes: Option<&[Scene]>,
) -> Option<Calibration> {
    if draft.width < 16
        || draft.height < 16
        || draft.fps.is_nan()
        || draft.fps <= 0.0
        || !codec::has_quality_scale(&draft.codec)
    {
        return None;
    }
    let (min, max) = codec::crf_range(&draft.codec);
    let (min, max) = (f64::from(min), f64::from(max));
    let anchor = anchor_crf(info, draft, profile).clamp(min, max);
    let (low_crf, high_crf) = if anchor + CRF_GAP <= max {
        (anchor, anchor + CRF_GAP)
    } else {
        ((anchor - CRF_GAP).max(min), anchor)
    };
    (high_crf - low_crf >= 1.0).then(|| Calibration {
        low_crf,
        high_crf,
        windows: windows(info.duration_seconds, speed, scenes),
    })
}

pub fn apply(
    info: &MediaInfo,
    draft: &EncodePlan,
    profile: &ComplexityProfile,
    plan: &Calibration,
    samples: &[(Sample, Sample)],
    elapsed_seconds: f64,
) -> ComplexityProfile {
    let frames: i64 = samples
        .iter()
        .flat_map(|(low, high)| [low.frames, high.frames])
        .filter(|f| *f > 0)
        .sum();
    let speed = (frames > 0 && elapsed_seconds > 0.0).then(|| EncodeSpeed {
        codec: draft.codec.clone(),
        preset: draft.preset.clone(),
        width: draft.width,
        height: draft.height,
        frames_per_second: frames as f64 / elapsed_seconds,
        frames,
        seconds: elapsed_seconds,
    });
    let mut low = Sample::default();
    let mut high = Sample::default();
    for (l, h) in samples {
        if l.usable() && h.usable() {
            low.bytes += l.bytes;
            low.frames += l.frames;
            high.bytes += h.bytes;
            high.frames += h.frames;
        }
    }
    let mut result = if low.usable() && high.usable() {
        let pixels = f64::from(draft.width) * f64::from(draft.height);
        let bppf = |s: Sample| s.bytes as f64 * 8.0 / (pixels * s.frames as f64);
        profile.calibrate(
            CalibrationSignature {
                codec: draft.codec.clone(),
                width: draft.width,
                height: draft.height,
                fps: draft.fps,
                scale: scale_of(info, draft),
            },
            (plan.low_crf, bppf(low)),
            (plan.high_crf, bppf(high)),
            info.fps,
        )
    } else {
        profile.without_calibration()
    };
    result.speed = speed;
    result
}

pub fn filter(info: &MediaInfo, draft: &EncodePlan) -> Option<String> {
    let mut parts = Vec::new();
    if let Some(hdr) = draft
        .hdr_video_filter
        .as_ref()
        .filter(|f| !f.trim().is_empty())
    {
        parts.push(hdr.clone());
    }
    if draft.width != info.width || draft.height != info.height {
        parts.push(format!("scale={}:{}", draft.width, draft.height));
    }
    if draft.fps > 0.0 && draft.fps < info.fps - 0.01 {
        parts.push(format!("fps={}", bicim(draft.fps, "0.###")));
    }
    (!parts.is_empty()).then(|| parts.join(","))
}

pub fn trim_args(window: &SampleWindow) -> Vec<String> {
    let mut a = Vec::from(flag("-ss", bicim(window.start, "0.###")));
    a.extend(flag("-t", bicim(window.length, "0.###")));
    a
}

pub fn sample_args(
    info: &MediaInfo,
    draft: &EncodePlan,
    window: &SampleWindow,
    crf: f64,
    speed: SpeedMode,
    availability: Option<&dyn EncoderAvailability>,
) -> Vec<String> {
    let mut a = args(&["-hide_banner", "-nostdin"]);
    if speed == SpeedMode::Fast && arguments::benefits_from_hardware_decode(&info.video_codec) {
        a.extend(flag("-hwaccel", "auto"));
    }
    a.extend(trim_args(window));
    a.extend(flag("-i", info.file_path.as_str()));
    a.extend(args(&["-an", "-sn", "-dn"]));
    if let Some(filter) = filter(info, draft) {
        a.extend(flag("-vf", filter));
    }
    a.extend(flag("-c:v", draft.codec.as_str()));
    a.extend(quality_args(&draft.codec, crf));
    a.extend(arguments::speed_args(&draft.codec, &draft.preset));
    let mut tuning = arguments::psychovisual_args(&draft.codec, availability);
    tuning.extend(draft.hdr_color_args.iter().cloned());
    a.extend(arguments::merge_encoder_params(&tuning));
    a.extend(flag("-pix_fmt", draft.pixel_format.as_str()));
    a.extend(args(&["-f", "null", "-"]));
    a
}

fn video_size(text: &str) -> Option<i64> {
    let text = text.trim_start();
    let end = text.find(|c| !digit_or_dot(c)).unwrap_or(text.len());
    let (number, unit) = text.split_at(end);
    if number.is_empty() {
        return None;
    }
    let unit = unit.trim_start();
    let (power, rest) = match unit.chars().next()?.to_ascii_lowercase() {
        'k' => (1, &unit[1..]),
        'm' => (2, &unit[1..]),
        'g' => (3, &unit[1..]),
        _ => (0, unit),
    };
    if !rest.strip_prefix('i').unwrap_or(rest).starts_with('B') {
        return None;
    }
    let value: f64 = number.parse().unwrap_or(0.0);
    Some((value * 1024f64.powi(power)) as i64)
}

pub fn parse_video_bytes(stderr: &str) -> i64 {
    stderr
        .rmatch_indices("video:")
        .find_map(|(at, key)| video_size(&stderr[at + key.len()..]))
        .unwrap_or(0)
}
