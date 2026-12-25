use super::PlanError;
use super::arguments;
use super::codec::{self, HostPlatform};
use super::complexity::{ComplexityProfile, SizeEstimate};
use super::filters;
use super::hdr::{self, HdrResolution};
use super::layout::{self, CeilingBudget, Layout, runnable_video_bitrate_k, size_mb};
use super::options::{AdviceCode, FillBand, FillPolicy, PlanOptions, StrategyAdvice};
use super::picking::{self, ProbeState};
use super::plan::{
    AudioChannelOverride, AudioCodecChoice, CodecPreference, EncodeMode, EncodePlan,
    EncoderAvailability, EncoderPathOverride, FrameRateMode, Intent, ReasonCode, ReasonNote,
};
use super::strategy::{self, CompressionRegime, SpeedMode};
use super::streams::{self, AudioChoice, OutputContainer, StreamNote, StreamPlan, StreamRequest};
use crate::media::{MEGABAYT_KBIT, MediaInfo, StreamKind};
use crate::sayi::{bicim, us, yuvarla};

pub const TWO_PASS_UNCERTAINTY: f64 = 0.012;
pub const SOURCE_SIZE_CAP: f64 = 0.95;
pub const HARDWARE_DELIVERY_RESERVE_K: i32 = 11;
pub const BUDGET_FILL_AIM: f64 = 0.985;
pub const DEAD_YIELD: f64 = 0.5;
pub const QUALITY_SCAN_STEP: f64 = 1.005;
pub const QUALITY_SEARCH_MAX_EVALUATIONS: usize = 1400;
const QUALITY_BISECTION_MAX_STEPS: usize = 4;
const QUALITY_BRACKET_EVALUATIONS: usize = 2;
const QUALITY_BISECTION_RESOLUTION: f64 = 0.20;
const SOURCE_QUALITY_SCORE: f64 = 100.0;
const MOTION_CUT_CHEAP_SAVING_SHARE: f64 = 0.20;
const MOTION_CUT_EXPENSIVE_SAVING_SHARE: f64 = 0.10;
const NO_AUDIO_STREAM: &str = "kaynakta ses akisi yok";
const SILENCED_BY_CHANNELS: &str = "ses kanali=None";
const FAST_HARDWARE_ORDER: [&str; 7] = [
    "av1_nvenc",
    "hevc_nvenc",
    "av1_qsv",
    "hevc_qsv",
    "av1_amf",
    "hevc_amf",
    "h264_nvenc",
];
const COMPATIBLE_HARDWARE_ORDER: [&str; 3] = ["h264_nvenc", "h264_qsv", "h264_amf"];

type Availability<'a> = Option<&'a dyn EncoderAvailability>;

#[derive(Debug, Clone, PartialEq)]
pub struct PlanResult {
    pub plan: EncodePlan,
    pub estimate: SizeEstimate,
    pub predicted_quality: f64,
    pub profile: ComplexityProfile,
    pub advice: StrategyAdvice,
    pub hardware_not_measured: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QualityTargetBound {
    Matched,
    AboveSourceCeiling,
    BelowFloor,
}

#[derive(Debug, Clone, PartialEq)]
pub struct QualityTargetResult {
    pub target_mb: f64,
    pub predicted_quality: f64,
    pub requested_quality: f64,
    pub bound: QualityTargetBound,
    pub evaluations: usize,
    pub plan: PlanResult,
}

fn whole(x: f64) -> i32 {
    yuvarla(x, 0) as i32
}

fn mode_text(mode: EncodeMode) -> &'static str {
    match mode {
        EncodeMode::Crf => "crf",
        EncodeMode::TwoPass => "2pass",
        EncodeMode::PassThrough => "passthrough",
    }
}

fn delivery_reserve_k(name: &str) -> f64 {
    if codec::is_hardware(name) {
        f64::from(HARDWARE_DELIVERY_RESERVE_K)
    } else {
        0.0
    }
}

pub fn build(
    info: &MediaInfo,
    options: &PlanOptions,
    profile: Option<&ComplexityProfile>,
    availability: Availability,
) -> Result<PlanResult, PlanError> {
    let mut probe = ProbeState::default();
    let trimmed = options.trim.map_or_else(|| info.clone(), |t| t.apply(info));
    let mut planned = filters::planned_source(&trimmed, &options.filters);
    if let Some(cap) = options.max_fps.filter(|c| *c > 0.0 && *c < planned.fps) {
        planned.fps = cap;
    }
    let mut result = build_core(&planned, options, profile, availability, &mut probe)?;
    let plan = &mut result.plan;
    plan.trim = options.trim;
    plan.frame_rate = options.frame_rate;
    plan.frame_rate_ceiling = options.max_fps;
    plan.encoder_threads = options.encoder_threads;
    plan.priority = options.priority;
    plan.codec_not_measured = probe.codec_not_measured;
    plan.filters = options.filters.clone();
    plan.suggested_crop = if options.filters.crop.is_none() {
        options.detected_crop
    } else {
        None
    };
    result.hardware_not_measured = probe.not_measured;
    Ok(result)
}

fn planned_preference(options: &PlanOptions, regime: CompressionRegime) -> CodecPreference {
    if options.codec == CodecPreference::Auto {
        regime.auto_preference()
    } else {
        options.codec
    }
}

struct CodecPick {
    codec: String,
    locked: Option<&'static str>,
    preferred: String,
    dark: bool,
    hdr10_plus_cut: bool,
}

fn pick_video_codec(
    info: &MediaInfo,
    options: &PlanOptions,
    regime: CompressionRegime,
    mean_luma: Option<f64>,
    availability: Availability,
    probe: &mut ProbeState,
    codes: &mut Vec<ReasonNote>,
) -> Result<CodecPick, PlanError> {
    let preference = planned_preference(options, regime);
    let fast = options.speed_mode == SpeedMode::Fast;
    let order: &[&'static str] = if options.codec == CodecPreference::Compatible {
        &COMPATIBLE_HARDWARE_ORDER
    } else {
        &FAST_HARDWARE_ORDER
    };
    let locked =
        picking::normalize_locked_codec(options.locked_codec.as_deref(), HostPlatform::current())?;
    let mut codec = match locked {
        Some(locked) => picking::pick_locked_codec(locked, availability, probe),
        None if fast => picking::pick_fast_codec(preference, order, availability, probe).to_owned(),
        None => picking::pick_codec(preference, availability, probe).to_owned(),
    };
    let path = options.encoder_path;
    let wants_hardware = path == EncoderPathOverride::Hardware;
    let path_note = |code, engine: &str, used: &str| ReasonNote {
        fallback_codec: Some(used.to_owned()),
        ..ReasonNote::manual(code, format!("{path:?}"), engine.to_owned())
    };
    let mut path_preferred = None;
    if path != EncoderPathOverride::Auto {
        if locked.is_some() {
            if codec::is_hardware(&codec) != wants_hardware {
                codes.push(path_note(
                    ReasonCode::ManualEncoderPathSupersededByCodec,
                    &codec,
                    &codec,
                ));
            }
        } else {
            let engine = codec.clone();
            if !wants_hardware && codec::is_hardware(&codec) {
                codec = picking::locked_fallback_codec(&codec).to_owned();
            } else if wants_hardware && !codec::is_hardware(&codec) {
                codec = picking::pick_fast_codec(preference, order, availability, probe).to_owned();
            }
            if codec::is_hardware(&codec) != wants_hardware {
                path_preferred = Some(codec.clone());
                codes.push(path_note(
                    ReasonCode::ManualEncoderPathUnmet,
                    &engine,
                    &codec,
                ));
            } else if codec != engine {
                path_preferred = Some(if wants_hardware {
                    order[0].to_owned()
                } else {
                    codec.clone()
                });
                codes.push(path_note(
                    ReasonCode::ManualEncoderPathOverride,
                    &engine,
                    &codec,
                ));
            }
        }
    }
    let switched = |code, from: &str, to: &str| ReasonNote {
        requested_codec: Some(from.to_owned()),
        fallback_codec: Some(to.to_owned()),
        engine_would_have_chosen: Some(from.to_owned()),
        ..ReasonNote::new(code)
    };
    let dark = hdr::dark_switch_applies(
        options.codec,
        locked,
        regime,
        &codec,
        mean_luma,
        hdr::is_hdr_source(info),
    ) && picking::dark_codec_usable(availability, probe);
    if dark {
        codes.push(ReasonNote {
            score: mean_luma.unwrap_or(0.0),
            ..switched(ReasonCode::DarkContentHevc, &codec, hdr::DARK_CODEC)
        });
        codec = hdr::DARK_CODEC.to_owned();
    }
    let hdr10_plus_cut =
        info.has_hdr10_plus && (options.trim.is_some() || options.filters.detelecine);
    let mut routed = false;
    if locked.is_none()
        && options.codec == CodecPreference::Auto
        && !fast
        && path == EncoderPathOverride::Auto
        && !hdr10_plus_cut
        && let Some(bridge) = hdr::hdr10_plus_codec(info, options.hdr_policy, &codec, availability)
    {
        codes.push(switched(ReasonCode::Hdr10PlusRoutedToX265, &codec, bridge));
        codec = bridge.to_owned();
        routed = true;
    }
    let preferred = if dark || routed {
        codec.clone()
    } else if let Some(locked) = locked {
        locked.to_owned()
    } else if let Some(path_preferred) = path_preferred {
        path_preferred
    } else if fast {
        order[0].to_owned()
    } else {
        picking::preferred_codec(preference).to_owned()
    };
    Ok(CodecPick {
        codec,
        locked,
        preferred,
        dark,
        hdr10_plus_cut,
    })
}

fn apply_manual_audio(
    options: &PlanOptions,
    has_audio: bool,
    audio: &mut (i32, Option<i32>),
    codes: &mut Vec<ReasonNote>,
) {
    let requested = options.audio_channels;
    if let Some(manual) = options.locked_audio_kbps {
        let (code, engine) = if !has_audio {
            (
                ReasonCode::ManualAudioBitrateUnmet,
                NO_AUDIO_STREAM.to_owned(),
            )
        } else if requested == AudioChannelOverride::None {
            (
                ReasonCode::ManualAudioBitrateSupersededByChannels,
                SILENCED_BY_CHANNELS.to_owned(),
            )
        } else {
            let engine = audio.0.to_string();
            audio.0 = manual;
            (ReasonCode::ManualAudioBitrateOverride, engine)
        };
        codes.push(ReasonNote::manual(code, manual.to_string(), engine));
    }
    if requested == AudioChannelOverride::Auto {
        return;
    }
    let (code, engine) = if has_audio {
        let engine = audio
            .1
            .map_or_else(|| "source".to_owned(), |c| c.to_string());
        match requested {
            AudioChannelOverride::Stereo => audio.1 = Some(2),
            AudioChannelOverride::Mono => audio.1 = Some(1),
            AudioChannelOverride::None => *audio = (0, None),
            AudioChannelOverride::Source => audio.1 = None,
            AudioChannelOverride::Auto => {}
        }
        (ReasonCode::ManualAudioChannelsOverride, engine)
    } else {
        (
            ReasonCode::ManualAudioChannelsUnmet,
            NO_AUDIO_STREAM.to_owned(),
        )
    };
    codes.push(ReasonNote::manual(code, format!("{requested:?}"), engine));
}

fn stream_request(options: &PlanOptions) -> StreamRequest {
    StreamRequest {
        keep_all_tracks: options.keep_all_tracks,
        platform_delivery: options.platform_delivery,
        preferred_language: options.preferred_language.clone(),
        audio_loudnorm: options.audio_loudnorm,
        audio_gain_db: options.audio_gain_db,
        external_subtitles: options.external_subtitles.clone(),
        burned_subtitle: options.filters.burn_subtitle,
        explicit_audio_codec: options.audio_codec != AudioCodecChoice::Auto,
        drop_metadata: options.drop_metadata,
        subtitle_languages: options.subtitle_languages.clone(),
        first_subtitle_only: options.first_subtitle_only,
        audio_sample_rate: options.audio_sample_rate,
        audio_drc_scale: options.audio_drc_scale,
        audio_denoise: options.audio_denoise,
        external_audio: options.external_audio.clone(),
    }
}

fn hdr_notes(
    info: &MediaInfo,
    pick: &CodecPick,
    hdr: &HdrResolution,
    notes: &mut Vec<AdviceCode>,
    codes: &mut Vec<ReasonNote>,
) {
    if hdr.policy_changed {
        notes.push(AdviceCode::HdrTonemapped);
        codes.push(ReasonNote::new(ReasonCode::HdrTonemapped));
    }
    let plus_lost = hdr.dynamic_metadata_dropped && info.has_hdr10_plus;
    let dolby_dropped =
        hdr.dynamic_metadata_dropped && info.has_dolby_vision() && !hdr.dolby_vision_carried;
    if pick.hdr10_plus_cut && (hdr.hdr10_plus_bridge || plus_lost) {
        codes.push(ReasonNote::new(ReasonCode::Hdr10PlusDroppedInCut));
    } else if hdr.hdr10_plus_on_svt_av1 {
        codes.push(ReasonNote {
            requested_codec: Some(pick.codec.clone()),
            engine_would_have_chosen: Some("libx265".into()),
            ..ReasonNote::new(ReasonCode::Hdr10PlusNotCarriedOnSvtAv1)
        });
    }
    if dolby_dropped || (plus_lost && !pick.hdr10_plus_cut && !hdr.hdr10_plus_on_svt_av1) {
        codes.push(ReasonNote::new(ReasonCode::HdrDynamicMetadataDropped));
    }
}

fn content_notes(
    complexity: &ComplexityProfile,
    options: &PlanOptions,
    notes: &mut Vec<AdviceCode>,
) {
    if complexity.measured {
        if options.allow_resolution_drop {
            if complexity.detail_exponent >= 0.6 {
                notes.push(AdviceCode::ScaleSavesMuch);
            } else if complexity.detail_exponent <= 0.2 {
                notes.push(AdviceCode::ScaleSavesLittle);
            }
        }
        if complexity.reference_bppf <= 0.02 {
            notes.push(AdviceCode::ContentIsSimple);
        } else if complexity.reference_bppf >= 0.25 {
            notes.push(AdviceCode::ContentIsComplex);
        }
    }
    if complexity.motion_measured && options.allow_fps_drop {
        let cheap_below = (2.0 * (1.0 - MOTION_CUT_CHEAP_SAVING_SHARE)).log2();
        let expensive_above = (2.0 * (1.0 - MOTION_CUT_EXPENSIVE_SAVING_SHARE)).log2();
        if complexity.motion_exponent <= cheap_below {
            notes.push(AdviceCode::MotionCutIsCheap);
        } else if complexity.motion_exponent >= expensive_above {
            notes.push(AdviceCode::MotionCutIsExpensive);
        }
    }
}

fn transparency_crf(name: &str, intent: Intent) -> f64 {
    let scaled = strategy::transparency_offset(intent) * codec::crf_halving_step(name) / 6.0;
    clamp_crf(name, codec::reference_crf(name) + scaled)
}

fn clamp_crf(name: &str, crf: f64) -> f64 {
    let (min, max) = codec::crf_range(name);
    crf.clamp(f64::from(min), f64::from(max))
}

fn remove_first(notes: &mut Vec<AdviceCode>, code: AdviceCode) {
    if let Some(index) = notes.iter().position(|n| *n == code) {
        notes.remove(index);
    }
}

fn hardware_yield_note(
    name: &str,
    complexity: &ComplexityProfile,
    best: &Layout,
    codes: &mut Vec<ReasonNote>,
) {
    let value = picking::hardware_bitrate_yield(name, complexity, best.scale, best.fps);
    if value < 1.0 {
        codes.push(ReasonNote {
            factor: value,
            fallback_codec: Some(name.to_owned()),
            ..ReasonNote::new(ReasonCode::HardwareBitrateBias)
        });
    }
}

fn build_core(
    info: &MediaInfo,
    options: &PlanOptions,
    profile: Option<&ComplexityProfile>,
    availability: Availability,
    probe: &mut ProbeState,
) -> Result<PlanResult, PlanError> {
    let complexity = profile
        .cloned()
        .unwrap_or_else(|| ComplexityProfile::from_source_bitrate(info))
        .without_sample_container_bias(info.width, info.height);
    let source_mb = info.file_size_mb();
    let duration = info.duration_seconds;
    let regime = CompressionRegime::of(source_mb, options.target_mb);
    let ratio = strategy::ratio(source_mb, options.target_mb);
    let mut notes = Vec::new();
    let mut codes = Vec::new();
    let suggested_preference = regime.auto_preference();
    let preference = planned_preference(options, regime);
    let pick = pick_video_codec(
        info,
        options,
        regime,
        complexity.mean_luma,
        availability,
        probe,
        &mut codes,
    )?;
    let codec = pick.codec.as_str();
    let carriable = filters::color_matrix_filter(info, options.filters.color_matrix).is_none();
    let hdr = hdr::resolve(info, options.hdr_policy, codec, availability, carriable);
    probe.not_measured |= hdr.not_measured;
    let advise = |predicted_quality, notes| StrategyAdvice {
        regime,
        ratio,
        suggested_codec: picking::suggested_codec(
            info,
            regime,
            suggested_preference,
            availability,
            complexity.mean_luma,
        ),
        suggested_preference,
        predicted_quality,
        notes,
    };
    if can_pass_through(info, options, codec, &hdr) {
        notes.push(AdviceCode::BudgetIsGenerous);
        return Ok(PlanResult {
            plan: pass_through_plan(info, options),
            estimate: source_estimate(info, &complexity),
            predicted_quality: SOURCE_QUALITY_SCORE,
            advice: advise(SOURCE_QUALITY_SCORE, notes),
            profile: complexity,
            hardware_not_measured: false,
        });
    }
    let target_mb = effective_target_mb(options.target_mb, source_mb);
    if target_mb < options.target_mb - 1e-9 {
        codes.push(ReasonNote {
            mb: target_mb,
            target_mb: options.target_mb,
            ..ReasonNote::new(ReasonCode::TargetCappedToSource)
        });
    }
    let band = FillBand::of(target_mb);
    let aim_mb = retry_aim_mb(target_mb, None);
    hdr_notes(info, &pick, &hdr, &mut notes, &mut codes);
    if codec != pick.preferred {
        notes.push(AdviceCode::EncoderFallback);
        codes.push(ReasonNote {
            requested_codec: Some(pick.preferred.clone()),
            fallback_codec: Some(codec.to_owned()),
            fallback_cause: probe.fallback_cause(),
            ..ReasonNote::new(ReasonCode::EncoderFallback)
        });
    }
    if pick.locked.is_none()
        && options.codec != CodecPreference::Auto
        && suggested_preference == CodecPreference::MaxCompression
        && preference == CodecPreference::Compatible
    {
        notes.push(AdviceCode::CodecUpgradeRecommended);
    }
    if codec::costs_quality_in_hardware(codec)
        && matches!(
            regime,
            CompressionRegime::Aggressive | CompressionRegime::Extreme
        )
    {
        notes.push(AdviceCode::HardwareCodecCostsQuality);
    }
    if regime == CompressionRegime::Extreme {
        notes.push(AdviceCode::ExtremeRatioWarning);
    }

    let total_k = aim_mb * MEGABAYT_KBIT / duration.max(0.1);
    let mut audio = picking::pick_audio(info, options, regime, total_k, &mut notes);
    let has_audio = info.has_audio() || options.external_audio.is_some();
    apply_manual_audio(options, has_audio, &mut audio, &mut codes);
    let (mut audio_k, audio_channels) = audio;
    if options.keep_all_tracks && !options.platform_delivery && audio_k > 0 {
        let tracks = info
            .streams
            .iter()
            .filter(|s| s.kind == StreamKind::Audio)
            .count();
        if tracks > 1 {
            let share = whole(total_k * regime.audio_budget_share() / tracks as f64);
            audio_k = audio_k.min(share).max(streams::MINIMUM_TRACK_K);
        }
    }
    let request = stream_request(options);
    let container = options
        .delivered_container
        .filter(|c| *c != OutputContainer::WebM || codec::fits_webm(codec))
        .unwrap_or_else(|| streams::container_for(&request, Some(codec)));
    let choice = AudioChoice {
        bitrate_k: audio_k,
        channels: audio_channels,
        codec: (has_audio && audio_k > 0).then(|| picking::pick_audio_codec(options.audio_codec)),
        allow_passthrough: options.locked_audio_kbps.is_none()
            && options.audio_channels == AudioChannelOverride::Auto
            && audio_channels.is_none(),
        preserve_source_channels: options.audio_channels == AudioChannelOverride::Source,
    };
    let mut stream_plan = streams::decide(info, &request, container, choice, target_mb);
    if pick.locked.is_some_and(codec::is_vp9)
        && !codec::is_vp9(codec)
        && stream_plan.container != OutputContainer::WebM
    {
        stream_plan
            .notes
            .push(if stream_plan.container == OutputContainer::Mp4 {
                StreamNote::Vp9FellBackToMp4
            } else {
                StreamNote::Vp9FellBack
            });
    }
    let side_k = stream_plan.side_k;
    let reserve_k = delivery_reserve_k(codec);
    let video_k = (total_k * layout::CONTAINER_OVERHEAD - side_k - reserve_k).max(0.0);
    let effective = PlanOptions {
        codec: preference,
        allow_resolution_drop: options.allow_resolution_drop && regime.allows_resolution_drop(),
        allow_fps_drop: options.allow_fps_drop && regime.allows_fps_drop(),
        ..options.with_target(target_mb)
    };
    let (mut best, source_fps_viable) =
        layout::search(info, &effective, &complexity, codec, video_k, regime);
    content_notes(&complexity, &effective, &mut notes);
    if !best.meets_floor {
        notes.push(AdviceCode::TargetBelowCodecFloor);
    } else if best.fps < info.fps - 0.01 && !source_fps_viable {
        notes.push(AdviceCode::FrameRateCutForFloor);
    }
    if best.width != info.width || best.height != info.height {
        notes.push(AdviceCode::ResolutionReduced);
        codes.push(ReasonNote {
            width: best.width,
            height: best.height,
            scale_percent: best.scale * 100.0,
            ..ReasonNote::new(ReasonCode::ResolutionScaled)
        });
    }
    if best.fps < info.fps - 0.01 {
        notes.push(AdviceCode::FrameRateReduced);
        codes.push(ReasonNote {
            fps: best.fps,
            ..ReasonNote::new(ReasonCode::FrameRateReduced)
        });
    }

    let crf_for = |k: f64, l: &Layout| {
        let bppf = layout::bits_per_pixel(k, l.width, l.height, l.fps);
        complexity.crf_for_bppf(codec, bppf, l.scale, l.fps, info.fps)
    };
    let video_k_at = |crf: f64, l: &Layout| {
        let bppf = complexity.bppf_at_crf(codec, crf, l.scale, l.fps, info.fps);
        layout::video_bitrate_k(bppf, l.width, l.height, l.fps)
    };
    let budget_crf = crf_for(video_k, &best);
    let mut ceiling_crf = transparency_crf(codec, options.intent);
    let mut quality_stop = false;
    if let Some(stop) = layout::measured_quality_stop_crf(&complexity, codec, &best, info)
        && stop > ceiling_crf + 1e-9
    {
        quality_stop = true;
        ceiling_crf = stop;
    }
    let mut ceiling_k = video_k_at(ceiling_crf, &best);
    let mut ceiling_mb = size_mb(ceiling_k, side_k, duration);
    let start_plan = |best: &Layout| {
        let mut plan = new_plan(
            codec,
            &effective,
            info,
            best,
            (audio_k, audio_channels),
            &hdr,
            &stream_plan,
        );
        plan.turbo_first_pass |= pick.dark;
        plan
    };
    let mut plan;
    if budget_crf <= ceiling_crf && ceiling_mb < band.lower_mb {
        let budget = CeilingBudget {
            ceiling_crf,
            audio_k: side_k,
            cap_mb: band.lower_mb,
            video_k,
        };
        let recovered =
            layout::recover_at_ceiling(info, &effective, &complexity, codec, best, &budget, regime);
        if recovered.scale > best.scale + 1e-6 || recovered.fps > best.fps + 0.01 {
            codes.push(ReasonNote {
                width: recovered.width,
                height: recovered.height,
                fps: recovered.fps,
                crf: ceiling_crf,
                ..ReasonNote::new(ReasonCode::ResolutionRestoredAtCeiling)
            });
            best = recovered;
            remove_first(&mut notes, AdviceCode::ResolutionReduced);
            remove_first(&mut notes, AdviceCode::FrameRateReduced);
            codes.retain(|n| {
                !matches!(
                    n.code,
                    ReasonCode::ResolutionScaled | ReasonCode::FrameRateReduced
                )
            });
            remove_first(&mut notes, AdviceCode::FrameRateCutForFloor);
            if best.width != info.width || best.height != info.height {
                notes.push(AdviceCode::ResolutionReduced);
            }
            if best.fps < info.fps - 0.01 {
                notes.push(AdviceCode::FrameRateReduced);
            }
            ceiling_k = video_k_at(ceiling_crf, &best);
            ceiling_mb = size_mb(ceiling_k, side_k, duration);
        }
        notes.push(AdviceCode::BudgetIsGenerous);
        notes.push(AdviceCode::QualityCeilingReached);
        codes.push(ReasonNote {
            budget_crf,
            crf: ceiling_crf,
            mb: ceiling_mb,
            target_mb,
            ..ReasonNote::new(ReasonCode::BudgetExceedsCeiling)
        });
        plan = start_plan(&best);
        plan.mode = EncodeMode::Crf;
        plan.crf = Some(whole(ceiling_crf));
        plan.video_bitrate_k = whole(ceiling_k.max(0.0));
        if options.fill_policy == FillPolicy::FillTarget && !quality_stop {
            let min_crf = f64::from(codec::crf_range(codec).0);
            let total_budget_k =
                aim_mb * MEGABAYT_KBIT * layout::CONTAINER_OVERHEAD / duration.max(0.1);
            let desired_k = (total_budget_k - side_k - reserve_k).max(0.0);
            let fill_crf = crf_for(desired_k, &best);
            let crf_step = complexity.crf_step_size_effect(codec, best.scale, best.fps);
            let coarse = crf_step > band.relative_width();
            plan.video_bitrate_k = whole(desired_k);
            let fill_note = |code, crf| ReasonNote {
                crf,
                mb: aim_mb,
                target_mb: band.upper_mb,
                band_lower_mb: band.lower_mb,
                ..ReasonNote::new(code)
            };
            if fill_crf >= min_crf && !coarse {
                plan.crf = Some(whole(fill_crf));
                codes.push(fill_note(ReasonCode::FillCrfLowered, fill_crf));
            } else {
                plan.mode = EncodeMode::TwoPass;
                plan.crf = None;
                let code = if coarse {
                    ReasonCode::FillTwoPassBandTooNarrowForCrf
                } else {
                    ReasonCode::FillTwoPassBandCenter
                };
                codes.push(ReasonNote {
                    factor: crf_step,
                    ..fill_note(code, min_crf)
                });
                hardware_yield_note(codec, &complexity, &best, &mut codes);
            }
        }
    } else {
        notes.push(AdviceCode::TargetEnforcedTwoPass);
        codes.push(ReasonNote {
            budget_crf,
            crf: ceiling_crf,
            target_mb,
            ..ReasonNote::new(ReasonCode::BudgetBelowCeilingTwoPass)
        });
        plan = start_plan(&best);
        plan.mode = EncodeMode::TwoPass;
        plan.video_bitrate_k = whole(video_k.max(0.0));
        hardware_yield_note(codec, &complexity, &best, &mut codes);
    }
    if codec::is_vp9(codec)
        && plan.mode == EncodeMode::Crf
        && options.locked_crf.is_none()
        && options.locked_mode.is_none()
    {
        plan.mode = EncodeMode::TwoPass;
        plan.crf = None;
        codes.push(ReasonNote::new(ReasonCode::Vp9CrfUnmeasuredTwoPass));
    }
    if best.meets_floor && plan.mode == EncodeMode::TwoPass {
        let floor_bppf = complexity.floor_bppf(codec, best.fps, info.fps);
        let floor_k =
            layout::video_bitrate_k(floor_bppf, best.width, best.height, best.fps).ceil() as i32;
        let deliver_k = floor_k.max(codec::usable_bitrate_k(
            codec,
            best.width,
            best.height,
            best.fps,
        ));
        if plan.video_bitrate_k < deliver_k {
            if size_mb(f64::from(deliver_k), side_k, duration) <= target_mb {
                plan.video_bitrate_k = deliver_k;
            } else {
                notes.push(AdviceCode::TargetBelowCodecFloor);
            }
        }
    }
    codes.push(if complexity.measured {
        ReasonNote {
            score: best.score,
            bppf: complexity.reference_bppf,
            detail_exponent: complexity.detail_exponent,
            ..ReasonNote::new(ReasonCode::PredictedQualityMeasured)
        }
    } else {
        ReasonNote {
            score: best.score,
            ..ReasonNote::new(ReasonCode::PredictedQualityEstimated)
        }
    });
    if options.min_resolution_height.is_some() || options.min_fps.is_some() {
        let bare = PlanOptions {
            min_resolution_height: None,
            min_fps: None,
            ..options.clone()
        };
        let engine = build_core(
            info,
            &bare,
            profile,
            availability,
            &mut ProbeState::default(),
        )?
        .plan;
        manual_floor_notes(options, &plan, &engine, &mut codes);
    }
    apply_locked_rate(
        options,
        info,
        &complexity,
        &best,
        side_k,
        &mut plan,
        &mut codes,
    );
    if plan.mode == EncodeMode::Crf && !codec::has_quality_scale(codec) {
        plan.mode = EncodeMode::TwoPass;
        plan.crf = None;
        codes.push(ReasonNote {
            requested_codec: Some(codec.to_owned()),
            ..ReasonNote::new(ReasonCode::NoQualityScaleBitrate)
        });
    }
    apply_locked_tools(options, &mut plan, &mut codes);
    if plan.mode == EncodeMode::TwoPass {
        let runnable_k = runnable_video_bitrate_k(plan.width, plan.height, plan.fps);
        if plan.video_bitrate_k < runnable_k {
            if !notes.contains(&AdviceCode::TargetBelowCodecFloor) {
                notes.push(AdviceCode::TargetBelowCodecFloor);
            }
            plan.video_bitrate_k = runnable_k;
        }
    }
    plan.hdr10_plus_bridge = hdr.hdr10_plus_bridge && !pick.hdr10_plus_cut;
    if plan.hdr10_plus_bridge && plan.fps < info.fps - 0.01 {
        plan.hdr10_plus_bridge = false;
        codes.push(ReasonNote {
            fps: plan.fps,
            ..ReasonNote::new(ReasonCode::Hdr10PlusDroppedInCut)
        });
    }
    plan.reason_codes = codes;
    plan.effective_target_mb = Some(target_mb);
    plan.layout_step_min_height =
        (effective.allow_resolution_drop && options.fixed_resolution.is_none()).then(|| {
            plan.height
                .min(layout::effective_floors(&effective, regime).min_height)
        });
    Ok(PlanResult {
        estimate: estimate(&plan, info, Some(&complexity)),
        predicted_quality: best.score,
        advice: advise(best.score, notes),
        plan,
        profile: complexity,
        hardware_not_measured: false,
    })
}

fn manual_floor_notes(
    options: &PlanOptions,
    plan: &EncodePlan,
    engine: &EncodePlan,
    codes: &mut Vec<ReasonNote>,
) {
    if let Some(requested) = options.min_resolution_height {
        let code = if plan.height < requested {
            Some(ReasonCode::ManualMinResolutionUnmet)
        } else if plan.height > engine.height {
            Some(ReasonCode::ManualMinResolutionOverride)
        } else {
            None
        };
        codes.extend(code.map(|code| ReasonNote {
            width: plan.width,
            height: plan.height,
            ..ReasonNote::manual(code, requested.to_string(), engine.height.to_string())
        }));
    }
    if let Some(requested) = options.min_fps {
        let code = if plan.fps < requested - 0.01 {
            Some(ReasonCode::ManualMinFpsUnmet)
        } else if plan.fps > engine.fps + 0.01 {
            Some(ReasonCode::ManualMinFpsOverride)
        } else {
            None
        };
        codes.extend(code.map(|code| ReasonNote {
            fps: plan.fps,
            ..ReasonNote::manual(code, bicim(requested, "0.##"), bicim(engine.fps, "0.##"))
        }));
    }
}

fn apply_locked_rate(
    options: &PlanOptions,
    info: &MediaInfo,
    complexity: &ComplexityProfile,
    best: &Layout,
    side_k: f64,
    plan: &mut EncodePlan,
    codes: &mut Vec<ReasonNote>,
) {
    let codec = plan.codec.clone();
    let engine_mode = plan.mode;
    if let Some(manual) = options.locked_crf {
        let (min, max) = codec::crf_range(&codec);
        let clamped = clamp_crf(&codec, manual);
        let engine_crf = plan.crf.map_or_else(
            || format!("{}@{}k", mode_text(engine_mode), plan.video_bitrate_k),
            |c| c.to_string(),
        );
        let bppf = complexity.bppf_at_crf(&codec, clamped, best.scale, best.fps, info.fps);
        let crf = whole(clamped);
        plan.mode = EncodeMode::Crf;
        plan.crf = Some(crf);
        plan.video_bitrate_k = whole(
            layout::video_bitrate_k(bppf, best.width, best.height, best.fps)
                .max(f64::from(layout::MIN_VIDEO_BITRATE_K)),
        );
        if (clamped - manual).abs() > 1e-9 {
            codes.push(ReasonNote {
                crf: clamped,
                ..ReasonNote::manual(
                    ReasonCode::ManualCrfClamped,
                    bicim(manual, "0.##"),
                    format!("{min}-{max}"),
                )
            });
        }
        codes.push(ReasonNote {
            crf: clamped,
            mb: size_mb(
                f64::from(plan.video_bitrate_k),
                side_k,
                info.duration_seconds,
            ),
            ..ReasonNote::manual(ReasonCode::ManualCrfOverride, crf.to_string(), engine_crf)
        });
        if let Some(mode) = options.locked_mode.filter(|m| *m != EncodeMode::Crf) {
            codes.push(ReasonNote::manual(
                ReasonCode::ManualModeSupersededByCrf,
                format!("{mode:?}"),
                "crf".to_owned(),
            ));
        }
    } else if let Some(requested) = options.locked_mode
        && engine_mode != requested
        && engine_mode != EncodeMode::PassThrough
    {
        match requested {
            EncodeMode::TwoPass => {
                plan.mode = EncodeMode::TwoPass;
                plan.crf = None;
            }
            EncodeMode::Crf => {
                let bppf = layout::bits_per_pixel(
                    f64::from(plan.video_bitrate_k),
                    plan.width,
                    plan.height,
                    plan.fps,
                );
                let derived = complexity.crf_for_bppf(&codec, bppf, best.scale, best.fps, info.fps);
                plan.mode = EncodeMode::Crf;
                plan.crf = Some(whole(clamp_crf(&codec, derived)));
            }
            EncodeMode::PassThrough => {}
        }
        codes.push(ReasonNote::manual(
            ReasonCode::ManualModeOverride,
            format!("{requested:?}"),
            mode_text(engine_mode).to_owned(),
        ));
    }
}

fn apply_locked_tools(options: &PlanOptions, plan: &mut EncodePlan, codes: &mut Vec<ReasonNote>) {
    let codec = plan.codec.clone();
    if let Some(tune) = options
        .locked_tune
        .as_ref()
        .filter(|t| arguments::is_valid_tune(&codec, t))
    {
        plan.tune = Some(tune.clone());
        codes.push(ReasonNote::manual(
            ReasonCode::ManualTuneOverride,
            tune.clone(),
            None,
        ));
    }
    if let Some(manual) = options
        .locked_preset
        .as_ref()
        .filter(|p| arguments::is_valid_preset(&codec, p))
    {
        let engine = std::mem::replace(&mut plan.preset, manual.clone());
        codes.push(ReasonNote::manual(
            ReasonCode::ManualPresetOverride,
            manual.clone(),
            engine,
        ));
        if plan.turbo_first_pass && plan.mode == EncodeMode::TwoPass {
            let first = arguments::first_pass_preset(&codec, manual, true);
            if !first.eq_ignore_ascii_case(manual) {
                codes.push(ReasonNote::manual(
                    ReasonCode::ManualPresetFirstPassRelaxed,
                    manual.clone(),
                    first,
                ));
            }
        }
    }
}

fn new_plan(
    name: &str,
    options: &PlanOptions,
    info: &MediaInfo,
    best: &Layout,
    (audio_k, audio_channels): (i32, Option<i32>),
    hdr: &HdrResolution,
    streams: &StreamPlan,
) -> EncodePlan {
    let silent = !info.has_audio() && options.external_audio.is_none() || audio_k <= 0;
    let audio_codec = (!silent).then(|| match streams.audio.first() {
        Some(track) if track.copies() => "copy".to_owned(),
        Some(track) => track.codec.clone(),
        None => picking::pick_audio_codec(options.audio_codec).to_owned(),
    });
    EncodePlan {
        codec: name.to_owned(),
        streams: Some(streams.clone()),
        audio_codec,
        audio_bitrate_k: audio_k,
        audio_channels,
        width: best.width,
        height: best.height,
        fps: best.fps,
        preset: picking::pick_preset(name, options.codec, options.speed_mode, options.intent),
        turbo_first_pass: options.speed_mode == SpeedMode::Fast
            && name.eq_ignore_ascii_case("libx265"),
        pixel_format: codec::output_pixel_format(name, &hdr.pixel_format),
        hdr_video_filter: hdr.video_filter.clone(),
        hdr_color_args: hdr.color_args.clone(),
        dolby_vision_carried: hdr.dolby_vision_carried,
        ..EncodePlan::default()
    }
}

fn has_reencode_override(options: &PlanOptions) -> bool {
    options.locked_mode.is_some()
        || options.locked_crf.is_some()
        || options.locked_preset.is_some()
        || options.locked_tune.is_some()
        || options.locked_audio_kbps.is_some()
        || options.audio_channels != AudioChannelOverride::Auto
        || options.audio_loudnorm
        || options.audio_denoise
        || options.audio_gain_db.is_some_and(|g| g != 0.0)
        || !options.external_subtitles.is_empty()
        || options.external_audio.is_some()
        || options.drop_metadata
        || !options.subtitle_languages.is_empty()
        || options.first_subtitle_only
        || options.frame_rate != FrameRateMode::Auto
        || options.max_fps.is_some()
}

fn can_pass_through(
    info: &MediaInfo,
    options: &PlanOptions,
    name: &str,
    hdr: &HdrResolution,
) -> bool {
    let source_mb = info.file_size_mb();
    !has_reencode_override(options)
        && !streams::audio_request_changes(info, options.audio_sample_rate, options.audio_drc_scale)
        && !options.filters.changes_picture_for(info)
        && source_mb > 0.0
        && source_mb <= options.target_mb
        && !hdr.policy_changed
        && (options.codec == CodecPreference::Auto
            || codec::family(&info.video_codec) == codec::family(name))
}

fn pass_through_plan(info: &MediaInfo, options: &PlanOptions) -> EncodePlan {
    let video_bps = (info.total_bitrate_bps - info.audio_bitrate_bps).max(0);
    let mut codes = vec![ReasonNote {
        mb: info.file_size_mb(),
        target_mb: options.target_mb,
        ..ReasonNote::new(ReasonCode::SourceAlreadyUnderTarget)
    }];
    let mut drop = |item: &str, requested: String, actual: String| {
        codes.push(ReasonNote::manual(
            ReasonCode::ManualOverrideDroppedOnPassThrough,
            format!("{item}={requested}"),
            actual,
        ));
    };
    if options.encoder_path != EncoderPathOverride::Auto {
        drop(
            "kodlayici yolu",
            format!("{:?}", options.encoder_path),
            "kopya, kodlayici hic calismiyor".to_owned(),
        );
    }
    if let Some(min) = options.min_resolution_height.filter(|h| *h > info.height) {
        drop(
            "cozunurluk tabani",
            format!("{min}p"),
            format!("kaynagin kendi {}p'si", info.height),
        );
    }
    if let Some(min) = options.min_fps.filter(|f| *f > info.fps + 0.01) {
        drop(
            "kare hizi tabani",
            bicim(min, "0.##"),
            format!("kaynagin kendi {} fps'i", bicim(info.fps, "0.##")),
        );
    }
    EncodePlan {
        codec: info.video_codec.clone(),
        mode: EncodeMode::PassThrough,
        video_bitrate_k: whole(video_bps as f64 / 1000.0),
        audio_codec: info.audio_codec.clone(),
        audio_bitrate_k: whole(info.audio_bitrate_bps as f64 / 1000.0),
        width: info.width,
        height: info.height,
        fps: info.fps,
        preset: "copy".to_owned(),
        pixel_format: info
            .pixel_format
            .clone()
            .unwrap_or_else(|| "yuv420p".to_owned()),
        reason_codes: codes,
        ..EncodePlan::default()
    }
}

fn source_estimate(info: &MediaInfo, complexity: &ComplexityProfile) -> SizeEstimate {
    let mb = info.file_size_mb();
    SizeEstimate {
        expected_mb: mb,
        low_mb: mb,
        high_mb: mb,
        measured: complexity.measured,
        enforced: true,
    }
}

pub fn estimate(
    plan: &EncodePlan,
    info: &MediaInfo,
    profile: Option<&ComplexityProfile>,
) -> SizeEstimate {
    let complexity = profile
        .cloned()
        .unwrap_or_else(|| ComplexityProfile::from_source_bitrate(info))
        .without_sample_container_bias(info.width, info.height);
    if plan.mode == EncodeMode::PassThrough {
        return source_estimate(info, &complexity);
    }
    let scale = if info.height <= 0 {
        1.0
    } else {
        f64::from(plan.height) / f64::from(info.height)
    };
    let duration = info.duration_seconds;
    if plan.mode == EncodeMode::TwoPass {
        let expected = size_mb(
            f64::from(plan.video_bitrate_k),
            plan.non_video_k(),
            duration,
        );
        let yield_ = picking::hardware_bitrate_yield(&plan.codec, &complexity, scale, plan.fps);
        return SizeEstimate {
            expected_mb: expected,
            low_mb: (expected * (1.0 - TWO_PASS_UNCERTAINTY)).min(expected * yield_),
            high_mb: expected * (1.0 + TWO_PASS_UNCERTAINTY),
            measured: complexity.measured,
            enforced: true,
        };
    }
    let crf = plan
        .crf
        .map_or_else(|| codec::reference_crf(&plan.codec), f64::from);
    let bppf = complexity.bppf_at_crf(&plan.codec, crf, scale, plan.fps, info.fps);
    let video_k = layout::video_bitrate_k(bppf, plan.width, plan.height, plan.fps);
    let expected = size_mb(video_k, plan.non_video_k(), duration);
    let band = complexity.estimate_band_for(&plan.codec, scale, plan.fps);
    SizeEstimate {
        expected_mb: expected,
        low_mb: expected * (1.0 - band),
        high_mb: expected * (1.0 + band),
        measured: complexity.measured,
        enforced: false,
    }
}

pub fn effective_target_mb(target_mb: f64, source_mb: f64) -> f64 {
    if source_mb > 0.0 {
        target_mb.min(source_mb * SOURCE_SIZE_CAP)
    } else {
        target_mb
    }
}

pub fn retry_aim_mb(target_mb: f64, measured_efficiency: Option<f64>) -> f64 {
    if measured_efficiency.is_some() {
        return BUDGET_FILL_AIM * target_mb;
    }
    let band = FillBand::of(target_mb);
    band.center_mb()
        .min(target_mb / (1.0 + TWO_PASS_UNCERTAINTY))
        .max(band.lower_mb)
}

pub fn raw_encoder_yield(plan: &EncodePlan, actual_mb: f64, duration: f64) -> Option<f64> {
    if plan.mode != EncodeMode::TwoPass || plan.video_bitrate_k <= 0 {
        return None;
    }
    let requested = size_mb(f64::from(plan.video_bitrate_k), 0.0, duration);
    let delivered = (actual_mb - size_mb(0.0, plan.non_video_k(), duration)).max(0.0);
    (requested > 0.01).then_some(delivered / requested)
}

pub fn measured_encoder_efficiency(
    plan: &EncodePlan,
    actual_mb: f64,
    duration: f64,
) -> Option<f64> {
    raw_encoder_yield(plan, actual_mb, duration).filter(|e| *e > DEAD_YIELD && *e < 2.0)
}

pub fn estimated_mb(plan: &EncodePlan, duration: f64) -> Option<f64> {
    (plan.mode != EncodeMode::Crf).then(|| {
        size_mb(
            f64::from(plan.video_bitrate_k),
            plan.non_video_k(),
            duration,
        )
    })
}

pub fn video_budget_k(target_mb: f64, audio_k: i32, duration: f64) -> i32 {
    (target_mb * MEGABAYT_KBIT * layout::CONTAINER_OVERHEAD / duration.max(0.1)
        - f64::from(audio_k))
    .floor()
    .max(0.0) as i32
}

pub fn correct(plan: &EncodePlan, actual_mb: f64, target_mb: f64, duration: f64) -> EncodePlan {
    let audio_mb = size_mb(0.0, plan.non_video_k(), duration);
    let efficiency = measured_encoder_efficiency(plan, actual_mb, duration);
    let aimed_video_mb = (retry_aim_mb(target_mb, efficiency) - audio_mb).max(0.01);
    let factor = aimed_video_mb / (actual_mb - audio_mb).max(0.01);
    let requested_video_mb = aimed_video_mb / efficiency.unwrap_or(1.0);
    let budget_k = (requested_video_mb * MEGABAYT_KBIT * layout::CONTAINER_OVERHEAD
        / duration.max(0.1))
    .max(0.0);
    let scaled_k = whole((f64::from(plan.video_bitrate_k) * factor).min(budget_k));
    EncodePlan {
        mode: EncodeMode::TwoPass,
        crf: None,
        peak_equals_rate: false,
        bitrate_bias: picking::hardware_delivery_bias(efficiency),
        video_bitrate_k: scaled_k.max(runnable_video_bitrate_k(plan.width, plan.height, plan.fps)),
        reason_codes: vec![ReasonNote {
            mb: actual_mb,
            target_mb,
            audio_mb,
            factor,
            band_lower_mb: FillBand::of(target_mb).lower_mb,
            ..ReasonNote::new(ReasonCode::RetryScaled)
        }],
        ..plan.clone()
    }
}

pub fn quality_floor_target_mb(info: &MediaInfo) -> f64 {
    size_mb(
        f64::from(layout::MIN_VIDEO_BITRATE_K),
        0.0,
        info.duration_seconds.max(0.1),
    )
    .max(0.02)
}

pub fn quality_ceiling_target_mb(info: &MediaInfo) -> f64 {
    let floor = quality_floor_target_mb(info);
    let source = info.file_size_mb();
    let cap = if source > 0.0 {
        source * SOURCE_SIZE_CAP
    } else {
        floor * 4096.0
    };
    cap.max(floor * 1.01)
}

pub fn target_mb_for_quality(
    info: &MediaInfo,
    options: &PlanOptions,
    requested: f64,
    profile: Option<&ComplexityProfile>,
    availability: Availability,
) -> Result<QualityTargetResult, PlanError> {
    let mut evaluations = 0;
    let mut at = |mb: f64| {
        evaluations += 1;
        build(info, &options.with_target(mb), profile, availability).map(|r| (evaluations, r))
    };
    let finish = |target_mb, bound, evaluations, plan: PlanResult| QualityTargetResult {
        target_mb,
        predicted_quality: plan.predicted_quality,
        requested_quality: requested,
        bound,
        evaluations,
        plan,
    };
    let floor_mb = quality_floor_target_mb(info);
    let ceiling_mb = quality_ceiling_target_mb(info);
    let (count, low) = at(floor_mb)?;
    if low.predicted_quality >= requested {
        let bound = if low.predicted_quality > requested + QUALITY_BISECTION_RESOLUTION {
            QualityTargetBound::BelowFloor
        } else {
            QualityTargetBound::Matched
        };
        return Ok(finish(floor_mb, bound, count, low));
    }
    let (mut count, ceiling) = at(ceiling_mb)?;
    if ceiling.predicted_quality < requested {
        return Ok(finish(
            ceiling_mb,
            QualityTargetBound::AboveSourceCeiling,
            count,
            ceiling,
        ));
    }
    let span = ceiling_mb / floor_mb;
    let scan_budget = (QUALITY_SEARCH_MAX_EVALUATIONS
        - QUALITY_BISECTION_MAX_STEPS
        - QUALITY_BRACKET_EVALUATIONS) as i32;
    let steps = ((span.ln() / QUALITY_SCAN_STEP.ln()).ceil() as i32).clamp(1, scan_budget);
    let (mut low_mb, mut best_mb, mut best) = (floor_mb, ceiling_mb, ceiling);
    for i in 1..steps {
        let mb = floor_mb * us(span, f64::from(i) / f64::from(steps));
        let (n, probe) = at(mb)?;
        count = n;
        if probe.predicted_quality >= requested {
            best_mb = mb;
            best = probe;
            break;
        }
        low_mb = mb;
    }
    for _ in 0..QUALITY_BISECTION_MAX_STEPS {
        let mid_mb = (low_mb * best_mb).sqrt();
        if count >= QUALITY_SEARCH_MAX_EVALUATIONS
            || mid_mb <= low_mb * 1.000001
            || mid_mb >= best_mb * 0.999999
        {
            break;
        }
        let (n, mid) = at(mid_mb)?;
        count = n;
        if mid.predicted_quality >= requested {
            best = mid;
            best_mb = mid_mb;
        } else {
            low_mb = mid_mb;
        }
    }
    Ok(finish(best_mb, QualityTargetBound::Matched, count, best))
}
