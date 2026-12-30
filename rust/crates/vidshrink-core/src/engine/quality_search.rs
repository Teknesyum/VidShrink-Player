use crate::sayi::bicim;
use serde::{Deserialize, Serialize};

pub const MINIMUM_BRACKET_RATIO: f64 = 0.002;
pub const MAX_ROUNDS: usize = 4;
pub const TOLERANCE_POINTS: f64 = 1.0;
pub const FALLBACK_STEP: f64 = 1.25;
const SAME_TARGET_RATIO: f64 = 0.001;

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchProbe {
    pub target_mb: f64,
    pub value: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum TargetStepKind {
    Multiplicative,
    Bisect,
    Exhausted,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TargetStep {
    pub kind: TargetStepKind,
    pub target_mb: f64,
    pub reason: String,
}

fn valid(value: f64) -> bool {
    value.is_finite() && value > 0.0
}

pub fn bracket_next(
    probes: &[SearchProbe],
    mut side: impl FnMut(f64) -> i32,
    extrapolate: impl FnOnce(SearchProbe) -> f64,
) -> Option<TargetStep> {
    use TargetStepKind::*;
    let last = *probes.last()?;
    let mut under: Option<SearchProbe> = None;
    let mut over: Option<SearchProbe> = None;
    for &probe in probes.iter().filter(|p| valid(p.value)) {
        match side(probe.value) {
            s if s < 0
                && under.is_none_or(|old| {
                    probe.target_mb > old.target_mb || old.target_mb.is_nan()
                }) =>
            {
                under = Some(probe)
            }
            s if s > 0
                && over.is_none_or(|old| {
                    probe.target_mb < old.target_mb
                        || (probe.target_mb.is_nan() && !old.target_mb.is_nan())
                }) =>
            {
                over = Some(probe)
            }
            _ => {}
        }
    }
    let mb = |n| bicim(n, "0.####");
    let value = |n| bicim(n, "0.###");
    let step = |kind, target_mb, reason| {
        Some(TargetStep {
            kind,
            target_mb,
            reason,
        })
    };

    if let (Some(low), Some(high)) = (under, over)
        && low.target_mb < high.target_mb
    {
        let span = high.target_mb - low.target_mb;
        if span / high.target_mb <= MINIMUM_BRACKET_RATIO {
            return step(
                Exhausted,
                low.target_mb,
                format!(
                    "kıskaç {}–{} MB'a indi; aradaki aralık yoklandı, iki komşu sonuç da bandın dışında.",
                    mb(low.target_mb),
                    mb(high.target_mb)
                ),
            );
        }
        let middle = low.target_mb + span / 2.0;
        return step(
            Bisect,
            middle,
            format!(
                "kıskaç kuruldu: {} MB → {} (altta), {} MB → {} (üstte); orta nokta {} MB.",
                mb(low.target_mb),
                value(low.value),
                mb(high.target_mb),
                value(high.value),
                mb(middle)
            ),
        );
    }

    if !valid(last.value) {
        return step(
            Exhausted,
            last.target_mb,
            "son yoklama değer vermedi.".to_owned(),
        );
    }
    let scaled = extrapolate(last);
    if !valid(scaled) {
        return step(
            Exhausted,
            last.target_mb,
            "kestirim geçerli bir hedef vermedi.".to_owned(),
        );
    }
    step(
        Multiplicative,
        scaled,
        format!(
            "kıskaç yok; {} MB → {} üzerinden {} MB deneniyor.",
            mb(last.target_mb),
            value(last.value),
            mb(scaled)
        ),
    )
}

#[derive(Debug, Clone, Copy, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchRound {
    pub round: usize,
    pub max_rounds: usize,
    pub target_mb: f64,
    pub measured_quality: Option<f64>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchResult {
    pub target_mb: f64,
    pub measured_quality: Option<f64>,
    pub requested_quality: f64,
    pub search_rounds: Vec<SearchRound>,
    pub converged: bool,
}

impl SearchResult {
    pub fn deviation(&self) -> Option<f64> {
        self.measured_quality.map(|v| v - self.requested_quality)
    }
}

#[derive(Debug, Clone, Copy)]
pub struct SearchOptions {
    pub requested_quality: f64,
    pub start_mb: f64,
    pub floor_mb: f64,
    pub ceiling_mb: f64,
    pub max_rounds: usize,
    pub tolerance: f64,
}

#[derive(Debug, PartialEq, Eq)]
pub enum SearchError<E> {
    InvalidOptions,
    Canceled,
    Sample(E),
}

pub fn should_run(
    enabled: bool,
    quality_drives_target: bool,
    meter_available: bool,
    plan_overridden: bool,
) -> bool {
    enabled && quality_drives_target && meter_available && !plan_overridden
}

pub fn measured_search<E>(
    options: SearchOptions,
    mut sample: impl FnMut(f64) -> Result<Option<f64>, E>,
    mut predicted_at: impl FnMut(f64) -> f64,
    mut target_for_predicted: impl FnMut(f64) -> f64,
    mut progress: impl FnMut(SearchRound),
    mut canceled: impl FnMut() -> bool,
) -> Result<SearchResult, SearchError<E>> {
    let SearchOptions {
        requested_quality: requested,
        start_mb,
        floor_mb,
        ceiling_mb,
        max_rounds,
        tolerance,
    } = options;
    if max_rounds == 0
        || floor_mb.is_nan()
        || ceiling_mb.is_nan()
        || floor_mb <= 0.0
        || ceiling_mb < floor_mb
    {
        return Err(SearchError::InvalidOptions);
    }
    let side = |quality| {
        if quality < requested - tolerance {
            -1
        } else if quality > requested + tolerance {
            1
        } else {
            0
        }
    };
    let mut extrapolate = |last: SearchProbe| {
        let need_more = last.value < requested;
        let bias = predicted_at(last.target_mb) - last.value;
        let modelled = target_for_predicted(requested + bias);
        if modelled.is_finite()
            && (modelled / last.target_mb - 1.0).abs() > SAME_TARGET_RATIO
            && (modelled > last.target_mb) == need_more
        {
            modelled
        } else if need_more {
            last.target_mb * FALLBACK_STEP
        } else {
            last.target_mb / FALLBACK_STEP
        }
    };

    let mut probes = Vec::new();
    let mut rounds = Vec::new();
    let mut next = start_mb.clamp(floor_mb, ceiling_mb);
    let mut converged = false;
    for round in 1..=max_rounds {
        if canceled() {
            return Err(SearchError::Canceled);
        }
        let mut update = SearchRound {
            round,
            max_rounds,
            target_mb: next,
            measured_quality: None,
        };
        progress(update);
        update.measured_quality = sample(next).map_err(SearchError::Sample)?;
        rounds.push(update);
        progress(update);
        let Some(value) = update.measured_quality.filter(|&v| valid(v)) else {
            break;
        };
        probes.push(SearchProbe {
            target_mb: next,
            value,
        });
        if side(value) == 0 {
            converged = true;
            break;
        }
        let step = bracket_next(&probes, side, &mut extrapolate).expect("sample was pushed");
        if step.kind == TargetStepKind::Exhausted {
            break;
        }
        let candidate = step.target_mb.clamp(floor_mb, ceiling_mb);
        if probes
            .iter()
            .any(|p| (candidate / p.target_mb - 1.0).abs() <= SAME_TARGET_RATIO)
        {
            break;
        }
        next = candidate;
    }
    let deviation = |p: &SearchProbe| (p.value - requested).abs();
    let chosen = probes
        .iter()
        .filter(|p| deviation(p) <= tolerance)
        .min_by(|a, b| {
            deviation(a)
                .total_cmp(&deviation(b))
                .then(a.target_mb.total_cmp(&b.target_mb))
        })
        .or_else(|| {
            probes
                .iter()
                .filter(|p| p.value >= requested)
                .min_by(|a, b| a.target_mb.total_cmp(&b.target_mb))
        })
        .or_else(|| probes.iter().min_by(|a, b| b.value.total_cmp(&a.value)));
    Ok(SearchResult {
        target_mb: chosen.map_or(start_mb, |p| p.target_mb),
        measured_quality: chosen.map(|p| p.value),
        requested_quality: requested,
        search_rounds: rounds,
        converged,
    })
}
