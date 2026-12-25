use super::calculator::{BUDGET_FILL_AIM, DEAD_YIELD, raw_encoder_yield, video_budget_k};
use super::codec::{EncoderVendor, vendor};
use super::layout::{non_video_mb, runnable_video_bitrate_k, video_kbit_for};
use super::plan::{EncodeMode, EncodePlan, ReasonCode, ReasonNote};
use super::streams::{StreamPlan, TrackAction};
use crate::sayi::yuvarla;

pub const BUDGET_FILL_FLOOR: f64 = 0.97;
pub const BUDGET_FILL_EXTRA_ATTEMPTS: u32 = 1;
pub const FLOOR_REQUEST_DROP: f64 = 0.80;
pub const FLOOR_BYTES_HELD: f64 = 0.95;
pub const FLOOR_BYTES_RISE: f64 = 1.01;
pub const FLOOR_LAYOUT_AIM: f64 = 0.9;
pub const FLOOR_AUDIO_K: i32 = 24;
pub const FLOOR_EXTRA_ATTEMPTS: u32 = 1;
pub const CEILING_GUARD_AIM: f64 = 0.90;
pub const CEILING_GUARD_BELOW_TRIED: f64 = 0.95;
pub const CEILING_GUARD_OVER_SAMPLES: usize = 2;
pub const CEILING_GUARD_VBV_SECONDS: f64 = 1.0;
pub const TRIM_OFFER_PERCENT: f64 = 3.0;
pub const OUTPUT_CHECK_RATIO: f64 = 0.05;
pub const OUTPUT_CHECK_MIN_SECONDS: f64 = 1.0;

const MEGABYTE: f64 = 1_000_000.0;

pub fn megabytes(bytes: u64) -> f64 {
    bytes as f64 / MEGABYTE
}

pub fn ceiling_bytes(mb: f64) -> u64 {
    (mb * MEGABYTE).floor() as u64
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SizeSample {
    pub video_bitrate_k: i32,
    pub actual_mb: f64,
    pub over_ceiling: bool,
}

fn retry_note(mb: f64, target_mb: f64, audio_mb: f64, factor: f64) -> ReasonNote {
    ReasonNote {
        mb,
        target_mb,
        audio_mb,
        factor,
        ..ReasonNote::new(ReasonCode::RetryScaled)
    }
}

fn two_pass_at(plan: &EncodePlan, video_bitrate_k: i32, note: ReasonNote) -> EncodePlan {
    EncodePlan {
        mode: EncodeMode::TwoPass,
        crf: None,
        video_bitrate_k,
        reason_codes: vec![note],
        ..plan.clone()
    }
}

fn runnable_k(plan: &EncodePlan) -> i32 {
    runnable_video_bitrate_k(plan.width, plan.height, plan.fps)
}

fn steers_by_bitrate(plan: &EncodePlan) -> bool {
    plan.mode == EncodeMode::TwoPass && plan.video_bitrate_k > 0
}

pub fn at_encoder_floor(earlier: &SizeSample, later: &SizeSample) -> bool {
    earlier.over_ceiling
        && later.over_ceiling
        && f64::from(later.video_bitrate_k)
            <= f64::from(earlier.video_bitrate_k) * FLOOR_REQUEST_DROP
        && later.actual_mb >= earlier.actual_mb * FLOOR_BYTES_HELD
        && later.actual_mb <= earlier.actual_mb * FLOOR_BYTES_RISE
}

pub fn floor_reference(earlier: &[SizeSample], later: &SizeSample) -> Option<SizeSample> {
    earlier.iter().find(|s| at_encoder_floor(s, later)).copied()
}

pub fn yield_is_dead(raw_yield: Option<f64>) -> bool {
    raw_yield.is_some_and(|y| y < DEAD_YIELD)
}

pub fn fill_is_saturated(delivered_mb: f64, target_mb: f64) -> bool {
    target_mb > 0.0 && delivered_mb < target_mb * DEAD_YIELD
}

fn even(value: f64) -> i32 {
    (yuvarla(value / 2.0, 0) as i32 * 2).max(2)
}

fn halve_encoded_audio(streams: &StreamPlan) -> StreamPlan {
    let mut halved = streams.clone();
    let mut freed_k = 0;
    for track in &mut halved.audio {
        if track.action != TrackAction::Copy && track.bitrate_k > FLOOR_AUDIO_K {
            let lowered = (track.bitrate_k / 2).max(FLOOR_AUDIO_K);
            freed_k += track.bitrate_k - lowered;
            track.bitrate_k = lowered;
        }
    }
    halved.side_k = (streams.side_k - f64::from(freed_k)).max(0.0);
    halved
}

pub fn step_layout_down(
    plan: &EncodePlan,
    later: &SizeSample,
    target_mb: f64,
) -> Option<EncodePlan> {
    let scale = (FLOOR_LAYOUT_AIM * target_mb / later.actual_mb.max(1e-6)).sqrt();
    if let Some(min_height) = plan
        .layout_step_min_height
        .filter(|h| scale < 1.0 && plan.height > *h)
    {
        let height = even(f64::from(plan.height) * scale).max(min_height);
        let width = even(f64::from(plan.width) * f64::from(height) / f64::from(plan.height));
        if height < plan.height {
            let floor_k = runnable_video_bitrate_k(width, height, plan.fps);
            let note = ReasonNote {
                width,
                height,
                ..retry_note(later.actual_mb, target_mb, 0.0, scale)
            };
            let video_k = plan.video_bitrate_k.min(floor_k.max(later.video_bitrate_k));
            return Some(EncodePlan {
                width,
                height,
                ..two_pass_at(plan, video_k, note)
            });
        }
    }
    let encodes_audio = plan.audio_codec.as_deref().is_some_and(|c| c != "copy");
    if !encodes_audio || plan.audio_bitrate_k <= FLOOR_AUDIO_K {
        return None;
    }
    let audio_k = (plan.audio_bitrate_k / 2).max(FLOOR_AUDIO_K);
    let factor = f64::from(audio_k) / f64::from(plan.audio_bitrate_k);
    Some(EncodePlan {
        audio_bitrate_k: audio_k,
        streams: plan.streams.as_ref().map(halve_encoded_audio),
        reason_codes: vec![retry_note(later.actual_mb, target_mb, 0.0, factor)],
        ..plan.clone()
    })
}

pub fn under_band_bitrate_k(current_k: i32, over_ceiling_k: Option<i32>, budget_k: i32) -> i32 {
    match over_ceiling_k {
        Some(high) if high > current_k => {
            yuvarla((f64::from(current_k) * f64::from(high)).sqrt(), 0) as i32
        }
        _ => current_k.max((current_k * 2).min(budget_k)),
    }
}

pub fn step_dead_yield(
    plan: &EncodePlan,
    actual_mb: f64,
    target_mb: f64,
    duration: f64,
    samples: &[SizeSample],
) -> Option<EncodePlan> {
    let over_k = samples
        .iter()
        .filter(|s| s.over_ceiling && s.video_bitrate_k > plan.video_bitrate_k)
        .map(|s| s.video_bitrate_k)
        .min();
    let budget_k = video_budget_k(target_mb, plan.non_video_k().ceil() as i32, duration);
    let next_k = under_band_bitrate_k(plan.video_bitrate_k, over_k, budget_k);
    let factor = f64::from(next_k) / f64::from(plan.video_bitrate_k.max(1));
    (next_k > plan.video_bitrate_k)
        .then(|| two_pass_at(plan, next_k, retry_note(actual_mb, target_mb, 0.0, factor)))
}

pub fn budget_fill_wants(
    delivered_mb: f64,
    target_mb: f64,
    attempts_used: u32,
    attempt_limit: u32,
    already_used: bool,
) -> bool {
    !already_used
        && target_mb > 0.0
        && delivered_mb > 0.0
        && delivered_mb < BUDGET_FILL_FLOOR * target_mb
        && attempts_used < attempt_limit + BUDGET_FILL_EXTRA_ATTEMPTS
}

pub fn budget_fill_keeps(previous_mb: f64, top_up_mb: f64, target_mb: f64) -> bool {
    top_up_mb <= target_mb && top_up_mb > previous_mb
}

pub fn budget_fill_aim(codec: &str) -> Option<f64> {
    matches!(
        vendor(codec),
        EncoderVendor::Software | EncoderVendor::Nvenc
    )
    .then_some(BUDGET_FILL_AIM)
}

fn leaves_room(delivered_mb: f64, target_mb: f64, duration: f64) -> bool {
    target_mb > 0.0
        && duration > 0.0
        && delivered_mb > 0.0
        && delivered_mb < BUDGET_FILL_FLOOR * target_mb
}

pub fn budget_fill(
    delivered: &EncodePlan,
    delivered_mb: f64,
    samples: &[SizeSample],
    target_mb: f64,
    duration: f64,
) -> Option<EncodePlan> {
    let aim = budget_fill_aim(&delivered.codec)?;
    if !leaves_room(delivered_mb, target_mb, duration) {
        return None;
    }
    let audio_mb = non_video_mb(delivered.non_video_k(), duration);
    let delivered_video_mb = delivered_mb - audio_mb;
    let aim_mb = aim * target_mb;
    let aim_video_mb = aim_mb - audio_mb;
    if delivered_video_mb <= 0.001 || aim_video_mb <= delivered_video_mb {
        return None;
    }
    let two_pass = steers_by_bitrate(delivered);
    let base_k = if two_pass {
        f64::from(delivered.video_bitrate_k)
    } else {
        video_kbit_for(delivered_video_mb, duration)
    };
    let mut ask_k = base_k * aim_video_mb / delivered_video_mb;
    let over = samples.iter().filter(|s| {
        two_pass
            && s.over_ceiling
            && s.video_bitrate_k > delivered.video_bitrate_k
            && s.actual_mb > delivered_mb
    });
    for s in over {
        let over_k = f64::from(s.video_bitrate_k);
        let between =
            base_k + (over_k - base_k) * (aim_mb - delivered_mb) / (s.actual_mb - delivered_mb);
        ask_k = ask_k.min(between).min(over_k - 1.0);
    }
    let k = ask_k.floor() as i32;
    if f64::from(k) <= base_k || k < runnable_k(delivered) {
        return None;
    }
    let factor = f64::from(k) / base_k.max(1.0);
    Some(two_pass_at(
        delivered,
        k,
        retry_note(delivered_mb, target_mb, audio_mb, factor),
    ))
}

pub fn budget_fill_bracket(
    delivered: &EncodePlan,
    delivered_mb: f64,
    over: &EncodePlan,
    over_mb: f64,
    target_mb: f64,
    duration: f64,
) -> Option<EncodePlan> {
    let aim = budget_fill_aim(&over.codec)?;
    if !leaves_room(delivered_mb, target_mb, duration)
        || over_mb <= target_mb
        || !steers_by_bitrate(over)
    {
        return None;
    }
    let audio_mb = non_video_mb(delivered.non_video_k(), duration);
    let low_k = if steers_by_bitrate(delivered) {
        f64::from(delivered.video_bitrate_k)
    } else {
        video_kbit_for(delivered_mb - audio_mb, duration)
    };
    let high_k = f64::from(over.video_bitrate_k);
    if high_k <= low_k {
        return None;
    }
    let between =
        low_k + (high_k - low_k) * (aim * target_mb - delivered_mb) / (over_mb - delivered_mb);
    let k = between.min(high_k - 1.0).floor() as i32;
    if f64::from(k) <= low_k || k < runnable_k(delivered) {
        return None;
    }
    let factor = f64::from(k) / high_k.max(1.0);
    Some(two_pass_at(
        over,
        k,
        retry_note(over_mb, target_mb, audio_mb, factor),
    ))
}

pub fn ceiling_guard(
    last: &EncodePlan,
    samples: &[SizeSample],
    ceiling_mb: f64,
    duration: f64,
) -> Option<EncodePlan> {
    let over: Vec<_> = samples.iter().filter(|s| s.over_ceiling).collect();
    if over.len() < CEILING_GUARD_OVER_SAMPLES || ceiling_mb <= 0.0 || duration <= 0.0 {
        return None;
    }
    let caps_peak = last.codec.eq_ignore_ascii_case("libx264");
    let mut probe = last.clone();
    probe.mode = EncodeMode::TwoPass;
    let mut worst_yield: f64 = 1.0;
    for s in &over {
        probe.video_bitrate_k = s.video_bitrate_k;
        worst_yield =
            worst_yield.max(raw_encoder_yield(&probe, s.actual_mb, duration).unwrap_or(1.0));
    }
    let window = duration
        + if caps_peak {
            CEILING_GUARD_VBV_SECONDS
        } else {
            0.0
        };
    let budget_k = video_budget_k(
        CEILING_GUARD_AIM * ceiling_mb,
        last.non_video_k().ceil() as i32,
        window,
    );
    let min_tried_k = samples.iter().map(|s| s.video_bitrate_k).min()?;
    let k = (f64::from(budget_k) / worst_yield)
        .min(CEILING_GUARD_BELOW_TRIED * f64::from(min_tried_k))
        .floor() as i32;
    if k < runnable_k(last) {
        return None;
    }
    let factor = f64::from(k) / f64::from(last.video_bitrate_k.max(1));
    let note = retry_note(over.last()?.actual_mb, ceiling_mb, 0.0, factor);
    Some(EncodePlan {
        bitrate_bias: 1.0,
        peak_equals_rate: caps_peak,
        ..two_pass_at(last, k, note)
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrimSide {
    End,
    Start,
    Both,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MediaPacket {
    pub is_video: bool,
    pub pts: f64,
    pub size: u64,
    pub keyframe: bool,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TrimPlan {
    pub side: TrimSide,
    pub start_seconds: f64,
    pub end_seconds: f64,
    pub duration_seconds: f64,
    pub kept_bytes: u64,
}

impl TrimPlan {
    pub fn kept_seconds(&self) -> f64 {
        (self.end_seconds - self.start_seconds).max(0.0)
    }

    pub fn removed_seconds(&self) -> f64 {
        (self.duration_seconds - self.kept_seconds()).max(0.0)
    }

    pub fn removed_from_start(&self) -> f64 {
        self.start_seconds.max(0.0)
    }

    pub fn removed_from_end(&self) -> f64 {
        (self.duration_seconds - self.end_seconds).max(0.0)
    }
}

pub fn trim_offered(plan: &EncodePlan, actual_mb: f64, target_mb: f64) -> bool {
    plan.trim.is_none()
        && target_mb > 0.0
        && actual_mb > target_mb
        && yuvarla((actual_mb - target_mb) / target_mb * 100.0, 6) <= TRIM_OFFER_PERCENT
}

pub fn plan_trim(
    packets: &[MediaPacket],
    file_bytes: u64,
    target_bytes: u64,
    duration: f64,
    side: TrimSide,
    extra_bytes: u64,
) -> Option<TrimPlan> {
    if target_bytes == 0 || duration <= 0.0 {
        return None;
    }
    let mut ordered: Vec<_> = packets.iter().filter(|p| p.pts.is_finite()).collect();
    ordered.sort_by(|a, b| a.pts.total_cmp(&b.pts));
    let origin = ordered.first()?.pts;
    let mut prefix = vec![0u64];
    for p in &ordered {
        prefix.push(prefix[prefix.len() - 1] + p.size);
    }
    let count = ordered.len();
    let overhead = file_bytes.saturating_sub(prefix[count]);
    let budget = target_bytes
        .checked_sub(overhead)?
        .checked_sub(extra_bytes)
        .filter(|b| *b > 0)?;
    let has_video = ordered.iter().any(|p| p.is_video);
    let starts: Vec<usize> = (0..count)
        .filter(|i| !has_video || ordered[*i].is_video && ordered[*i].keyframe)
        .collect();
    if starts.is_empty() {
        return None;
    }
    let relative = |index: usize| {
        ordered
            .get(index)
            .map_or(duration, |p| duration.min(p.pts - origin))
    };
    let last_end = |from: usize| {
        (from..=count)
            .rev()
            .find(|end| prefix[*end] - prefix[from] <= budget)
            .unwrap_or(from)
    };
    let make = |from: usize, end: usize| TrimPlan {
        side,
        start_seconds: relative(from),
        end_seconds: relative(end),
        duration_seconds: duration,
        kept_bytes: prefix[end] - prefix[from] + overhead,
    };
    match side {
        TrimSide::End => Some(last_end(0)).filter(|e| *e > 0).map(|e| make(0, e)),
        TrimSide::Start => starts
            .into_iter()
            .find(|from| prefix[count] - prefix[*from] <= budget)
            .map(|from| make(from, count)),
        TrimSide::Both => {
            let mut best: Option<(f64, TrimPlan)> = None;
            for from in starts {
                let end = last_end(from);
                if end <= from {
                    break;
                }
                let plan = make(from, end);
                let gap = (plan.removed_from_start() - plan.removed_from_end()).abs();
                if best.is_none_or(|(smallest, _)| gap < smallest) {
                    best = Some((gap, plan));
                }
                if plan.removed_from_start() >= plan.removed_from_end() {
                    break;
                }
            }
            best.map(|(_, plan)| plan)
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct OutputFault {
    pub expected_seconds: f64,
    pub read_seconds: Option<f64>,
}

pub fn check_output(expected_seconds: f64, read_seconds: Option<f64>) -> Option<OutputFault> {
    let read = read_seconds.filter(|s| *s > 0.0);
    let fault = OutputFault {
        expected_seconds,
        read_seconds: read,
    };
    let Some(read) = read else {
        return Some(fault);
    };
    let slack = OUTPUT_CHECK_MIN_SECONDS.max(expected_seconds * OUTPUT_CHECK_RATIO);
    (expected_seconds > 0.0 && read < expected_seconds - slack).then_some(fault)
}
