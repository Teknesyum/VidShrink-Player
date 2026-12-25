use super::codec;
use super::complexity::ComplexityProfile;
use super::options::{PlanOptions, modulus};
use super::strategy::{CompressionRegime, PenaltyWeights, RegimeFloors};
use crate::media::{MEGABAYT_KBIT, MediaInfo};
use crate::sayi::{us, yuvarla};

pub const CONTAINER_OVERHEAD: f64 = 0.995;
pub const CALIBRATED_SHAPE_HYSTERESIS: f64 = 0.25;
pub const MIN_VIDEO_BITRATE_K: i32 = 48;
pub const RUNNABLE_BITS_PER_MACROBLOCK: f64 = 0.05;
pub const RUNNABLE_VIDEO_BITRATE_OFFSET_K: i32 = 4;
const SCALE_STEP: f64 = 0.02;
const LOW_FPS_SURCHARGE: f64 = 12.0;
const LOW_FPS_THRESHOLD: f64 = 20.0;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Layout {
    pub width: i32,
    pub height: i32,
    pub fps: f64,
    pub scale: f64,
    pub score: f64,
    pub bppf: f64,
    pub meets_floor: bool,
    pub deliverable: bool,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LayoutScoreParts {
    pub required: f64,
    pub provided: f64,
    pub rate: f64,
    pub scale_penalty: f64,
    pub fps_penalty: f64,
    pub hysteresis: f64,
    pub score: f64,
}

pub fn bits_per_pixel(video_k: f64, width: i32, height: i32, fps: f64) -> f64 {
    video_k * 1000.0 / (f64::from(width) * f64::from(height) * fps).max(1.0)
}

pub fn video_bitrate_k(bppf: f64, width: i32, height: i32, fps: f64) -> f64 {
    bppf * (f64::from(width) * f64::from(height) * fps).max(1.0) / 1000.0
}

pub fn size_mb(video_k: f64, audio_k: f64, duration_seconds: f64) -> f64 {
    (video_k + audio_k) * duration_seconds / MEGABAYT_KBIT / CONTAINER_OVERHEAD
}

pub fn non_video_mb(non_video_k: f64, duration_seconds: f64) -> f64 {
    size_mb(0.0, non_video_k, duration_seconds)
}

pub fn video_kbit_for(video_mb: f64, duration_seconds: f64) -> f64 {
    if duration_seconds <= 0.0 {
        0.0
    } else {
        video_mb * MEGABAYT_KBIT * CONTAINER_OVERHEAD / duration_seconds
    }
}

pub fn layout_clears_floor(
    complexity: &ComplexityProfile,
    codec: &str,
    video_k: f64,
    (width, height): (i32, i32),
    fps: f64,
    source_fps: f64,
) -> bool {
    video_k >= f64::from(codec::usable_bitrate_k(codec, width, height, fps))
        && bits_per_pixel(video_k, width, height, fps)
            >= complexity.floor_bppf(codec, fps, source_fps)
}

pub fn effective_floors(options: &PlanOptions, regime: CompressionRegime) -> RegimeFloors {
    let floors = regime.floors();
    RegimeFloors {
        min_height: options
            .min_resolution_height
            .map_or(floors.min_height, |h| floors.min_height.max(h)),
        min_fps: options
            .min_fps
            .map_or(floors.min_fps, |f| floors.min_fps.max(f)),
        ..floors
    }
}

pub fn dimensions(info: &MediaInfo, scale: f64, module: i32) -> (i32, i32) {
    let width = info.display_width();
    if scale >= 0.985 {
        return (modulus(width, module), modulus(info.height, module));
    }
    (
        modulus(yuvarla(f64::from(width) * scale, 0) as i32, module),
        modulus(yuvarla(f64::from(info.height) * scale, 0) as i32, module),
    )
}

fn source_fps(info: &MediaInfo) -> f64 {
    if info.fps <= 0.0 { 30.0 } else { info.fps }
}

fn layout_scales(info: &MediaInfo, options: &PlanOptions, regime: CompressionRegime) -> Vec<f64> {
    if let Some(fixed) = options.fixed_resolution.filter(|f| *f > 0) {
        let short_side = info.width.min(info.height);
        return vec![if short_side <= 0 {
            1.0
        } else {
            (f64::from(fixed) / f64::from(short_side)).min(1.0)
        }];
    }
    scale_candidates(options, regime)
}

pub fn scale_candidates(options: &PlanOptions, regime: CompressionRegime) -> Vec<f64> {
    if !options.allow_resolution_drop {
        return vec![1.0];
    }
    let floors = effective_floors(options, regime);
    let mut scales = Vec::new();
    let mut scale = 1.0;
    while scale >= floors.min_scale - 1e-9 {
        scales.push(yuvarla(scale, 4));
        scale -= SCALE_STEP;
    }
    scales
}

pub fn fps_candidates(
    info: &MediaInfo,
    options: &PlanOptions,
    regime: CompressionRegime,
) -> Vec<f64> {
    let floors = effective_floors(options, regime);
    let source = source_fps(info);
    let mut sonuc = vec![source];
    if !options.allow_fps_drop {
        return sonuc;
    }
    let mut seen = vec![yuvarla(source, 3)];
    let candidates = [
        source / 1.5,
        source / 2.0,
        source / 2.5,
        source / 3.0,
        source / 4.0,
        source / 5.0,
        source / 6.0,
        30.0,
        25.0,
        24.0,
        20.0,
        15.0,
        12.0,
        10.0,
        8.0,
        6.0,
    ];
    for candidate in candidates {
        if candidate >= source - 0.01 || candidate < floors.min_fps {
            continue;
        }
        let key = yuvarla(candidate, 3);
        if seen.contains(&key) {
            continue;
        }
        seen.push(key);
        sonuc.push(candidate);
    }
    sonuc
}

fn usable_dimensions(
    info: &MediaInfo,
    options: &PlanOptions,
    floors: &RegimeFloors,
    scale: f64,
) -> Option<(i32, i32)> {
    let (width, height) = dimensions(info, scale, options.scale_modulus);
    let below_floor =
        options.fixed_resolution.is_none() && height < floors.min_height && height < info.height;
    (!below_floor && width >= 2 && height >= 2).then_some((width, height))
}

fn scale_penalty(scale: f64, weights: &PenaltyWeights) -> f64 {
    if scale >= 0.999 {
        return 0.0;
    }
    codec::SCALE_PENALTY_SCALE
        * us(1.0 / scale.max(0.05) - 1.0, codec::SCALE_PENALTY_EXPONENT)
        * weights.scale
}

fn fps_penalty(fps: f64, source_fps: f64, weights: &PenaltyWeights) -> f64 {
    if fps >= source_fps - 0.01 {
        return 0.0;
    }
    let mut penalty = codec::FPS_PENALTY_PER_HALVING * (source_fps / fps.max(1.0)).log2();
    if weights.low_fps_surcharge && fps < LOW_FPS_THRESHOLD {
        penalty += LOW_FPS_SURCHARGE * (LOW_FPS_THRESHOLD - fps) / 8.0;
    }
    penalty * weights.fps
}

struct Shape<'a> {
    codec: &'a str,
    scale: f64,
    fps: f64,
    source_fps: f64,
}

fn decompose(
    complexity: &ComplexityProfile,
    shape: &Shape,
    required: f64,
    provided: f64,
    regime: CompressionRegime,
) -> LayoutScoreParts {
    let Shape {
        codec,
        scale,
        fps,
        source_fps,
    } = *shape;
    let weights = regime.penalty_weights();
    let level = complexity.level();
    let on_source_grid = !codec::is_hardware(codec);
    let rate_required = if on_source_grid {
        required / complexity.scale_factor(scale).max(1e-9)
    } else {
        required
    };
    let rate_provided = if on_source_grid {
        provided * scale * scale
    } else {
        provided
    };
    let rate = (level.at_reference
        - level.per_halving * (rate_required.max(1e-9) / rate_provided.max(1e-9)).log2())
    .min(codec::quality_limit(codec));
    let source_floor_ratio = provided * scale * scale * fps
        / source_fps.max(1e-9)
        / codec::hardware_floor_bppf(source_fps);
    let layout_weight = codec::layout_penalty_weight(codec, source_floor_ratio);
    let scale_penalty = scale_penalty(scale, &weights) * layout_weight;
    let fps_penalty = fps_penalty(fps, source_fps, &weights) * layout_weight;
    LayoutScoreParts {
        required,
        provided,
        rate,
        scale_penalty,
        fps_penalty,
        hysteresis: 0.0,
        score: rate - scale_penalty - fps_penalty,
    }
}

pub struct LayoutQuery<'a> {
    pub codec: &'a str,
    pub video_k: f64,
    pub width: i32,
    pub height: i32,
    pub fps: f64,
    pub source_fps: f64,
    pub source_height: i32,
}

pub fn score_layout(
    complexity: &ComplexityProfile,
    query: &LayoutQuery,
    regime: CompressionRegime,
) -> LayoutScoreParts {
    let LayoutQuery {
        codec,
        fps,
        source_fps,
        ..
    } = *query;
    let scale = f64::from(query.height) / f64::from(query.source_height.max(1));
    let required = complexity.required_bppf(codec, scale, fps, source_fps);
    let provided = bits_per_pixel(query.video_k, query.width, query.height, fps);
    let shape = Shape {
        codec,
        scale,
        fps,
        source_fps,
    };
    let parts = decompose(complexity, &shape, required, provided, regime);
    let hysteresis = if complexity.applies_to(codec, scale, fps) {
        CALIBRATED_SHAPE_HYSTERESIS
    } else {
        0.0
    };
    LayoutScoreParts {
        hysteresis,
        score: parts.score + hysteresis,
        ..parts
    }
}

pub fn runnable_video_bitrate_k(width: i32, height: i32, fps: f64) -> i32 {
    let macroblocks =
        (f64::from(width.max(1)) / 16.0).ceil() * (f64::from(height.max(1)) / 16.0).ceil();
    (macroblocks * fps.max(1.0) * RUNNABLE_BITS_PER_MACROBLOCK / 1000.0).ceil() as i32
        + RUNNABLE_VIDEO_BITRATE_OFFSET_K
}

pub fn source_fps_runnable_k(
    info: &MediaInfo,
    options: &PlanOptions,
    codec: &str,
    regime: CompressionRegime,
) -> i32 {
    let floors = effective_floors(options, regime);
    let fps = source_fps(info);
    layout_scales(info, options, regime)
        .into_iter()
        .filter_map(|scale| usable_dimensions(info, options, &floors, scale))
        .map(|(w, h)| {
            runnable_video_bitrate_k(w, h, fps).max(codec::usable_bitrate_k(codec, w, h, fps))
        })
        .min()
        .unwrap_or(i32::MAX)
}

pub fn source_fps_runs(
    info: &MediaInfo,
    options: &PlanOptions,
    codec: &str,
    video_k: f64,
    regime: CompressionRegime,
) -> bool {
    video_k >= f64::from(source_fps_runnable_k(info, options, codec, regime))
}

pub fn search(
    info: &MediaInfo,
    options: &PlanOptions,
    complexity: &ComplexityProfile,
    codec: &str,
    video_k: f64,
    regime: CompressionRegime,
) -> (Layout, bool) {
    let mut best: Option<Layout> = None;
    let mut densest: Option<Layout> = None;
    let mut source_fps_viable = false;
    let floors = effective_floors(options, regime);
    let source = source_fps(info);
    let source_runs = source_fps_runs(info, options, codec, video_k, regime);
    let scales = layout_scales(info, options, regime);
    for fps in fps_candidates(info, options, regime) {
        if source_runs && fps < source - 0.01 {
            continue;
        }
        for &candidate in &scales {
            let Some((width, height)) = usable_dimensions(info, options, &floors, candidate) else {
                continue;
            };
            let scale = f64::from(height) / f64::from(info.height.max(1));
            let required = complexity.required_bppf(codec, scale, fps, info.fps);
            let provided = bits_per_pixel(video_k, width, height, fps);
            let shape = Shape {
                codec,
                scale,
                fps,
                source_fps: info.fps,
            };
            let mut score = decompose(complexity, &shape, required, provided, regime).score;
            if complexity.applies_to(codec, scale, fps) {
                score += CALIBRATED_SHAPE_HYSTERESIS;
            }
            let layout = Layout {
                width,
                height,
                fps,
                scale,
                score,
                bppf: provided,
                meets_floor: true,
                deliverable: true,
            };
            if layout_clears_floor(complexity, codec, video_k, (width, height), fps, info.fps) {
                if fps >= info.fps - 0.01 {
                    source_fps_viable = true;
                }
                if best.is_none_or(|b| score > b.score) {
                    best = Some(layout);
                }
            } else if densest.is_none_or(|d| provided > d.bppf) {
                densest = Some(Layout {
                    meets_floor: false,
                    deliverable: video_k
                        >= f64::from(codec::usable_bitrate_k(codec, width, height, fps)),
                    ..layout
                });
            }
        }
    }
    if let Some(best) = best {
        return (best, source_fps_viable);
    }
    if let Some(densest) = densest {
        return (densest, false);
    }
    let (width, height) = dimensions(info, 1.0, options.scale_modulus);
    (
        Layout {
            width,
            height,
            fps: info.fps,
            scale: 1.0,
            score: 0.0,
            bppf: 0.0,
            meets_floor: true,
            deliverable: true,
        },
        true,
    )
}

pub struct CeilingBudget {
    pub ceiling_crf: f64,
    pub audio_k: f64,
    pub cap_mb: f64,
    pub video_k: f64,
}

pub fn recover_at_ceiling(
    info: &MediaInfo,
    options: &PlanOptions,
    complexity: &ComplexityProfile,
    codec: &str,
    fallback: Layout,
    budget: &CeilingBudget,
    regime: CompressionRegime,
) -> Layout {
    let mut best: Option<Layout> = None;
    let floors = effective_floors(options, regime);
    let scales = layout_scales(info, options, regime);
    for fps in fps_candidates(info, options, regime) {
        for &candidate in &scales {
            if candidate < fallback.scale - 1e-6 || fps < fallback.fps - 0.01 {
                continue;
            }
            let Some((width, height)) = usable_dimensions(info, options, &floors, candidate) else {
                continue;
            };
            let scale = f64::from(height) / f64::from(info.height.max(1));
            let bppf = complexity.bppf_at_crf(codec, budget.ceiling_crf, scale, fps, info.fps);
            let video_k = video_bitrate_k(bppf, width, height, fps);
            if size_mb(video_k, budget.audio_k, info.duration_seconds) >= budget.cap_mb
                || budget.video_k < f64::from(codec::usable_bitrate_k(codec, width, height, fps))
            {
                continue;
            }
            let required = complexity.required_bppf(codec, scale, fps, info.fps);
            let shape = Shape {
                codec,
                scale,
                fps,
                source_fps: info.fps,
            };
            let score = decompose(complexity, &shape, required, bppf, regime).score;
            if best.is_none_or(|b| score > b.score) {
                best = Some(Layout {
                    width,
                    height,
                    fps,
                    scale,
                    score,
                    bppf,
                    meets_floor: true,
                    deliverable: true,
                });
            }
        }
    }
    best.unwrap_or(fallback)
}

pub fn measured_quality_stop_crf(
    complexity: &ComplexityProfile,
    codec: &str,
    best: &Layout,
    info: &MediaInfo,
) -> Option<f64> {
    let anchor = complexity.quality_anchor.as_ref()?;
    let level = complexity.level();
    if level.per_halving <= 0.0 {
        return None;
    }
    let required = complexity.required_bppf(codec, best.scale, best.fps, info.fps);
    let stop_bppf = required
        * us(
            2f64,
            (anchor.vmaf_neg - level.at_reference) / level.per_halving,
        );
    if !stop_bppf.is_finite() || stop_bppf <= 0.0 {
        return None;
    }
    let crf = complexity.crf_for_bppf(codec, stop_bppf, best.scale, best.fps, info.fps);
    if !crf.is_finite() {
        return None;
    }
    let (min, max) = codec::crf_range(codec);
    Some(crf.clamp(f64::from(min), f64::from(max)))
}
