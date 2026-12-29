use std::collections::BTreeMap;

use crate::edit::{EditError, EditTimeline, seconds};
use crate::media::{MediaInfo, StreamKind};

use super::{
    AudioSelection, EditExportSettings, ExportMode, ExportSource, KEYFRAME_LEAD_NOTICE,
    needs_reencode, source_of, used_sources,
};

pub const FRAME_RATE_TOLERANCE: f64 = 1e-3;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MergeMismatch {
    Unsupported,
    VideoCodec,
    VideoProfile,
    Extradata,
    Resolution,
    PixelAspect,
    PixelFormat,
    FrameRate,
    TimeBase,
    AudioPresence,
    AudioCodec,
    SampleRate,
    Channels,
    StreamLayout,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MergeDecision {
    Copy,
    FullRequested,
    Edits,
    Settings,
    AudioTrack,
    NoKeyframes,
    CutOffKeyframe,
    Incompatible,
}

pub fn check(sources: &[&MediaInfo]) -> Option<MergeMismatch> {
    let Some((first, rest)) = sources.split_first() else {
        return Some(MergeMismatch::Unsupported);
    };
    if sources
        .iter()
        .any(|i| i.is_audio_only || i.is_gif_source() || i.sequence.is_some())
    {
        return Some(MergeMismatch::Unsupported);
    }
    if first.pixel_format.is_none() {
        return Some(MergeMismatch::PixelFormat);
    }
    if first.video_time_base.is_none() {
        return Some(MergeMismatch::TimeBase);
    }
    if first.has_audio() && sample_rate(first) <= 0 {
        return Some(MergeMismatch::SampleRate);
    }
    rest.iter().find_map(|other| compare(first, other))
}

pub fn decide(
    timeline: &EditTimeline,
    sources: &BTreeMap<usize, ExportSource>,
    mode: ExportMode,
    settings: &EditExportSettings,
    audio_track: AudioSelection,
) -> Result<MergeDecision, EditError> {
    if mode == ExportMode::Full {
        return Ok(MergeDecision::FullRequested);
    }
    if !timeline.texts().is_empty()
        || timeline.has_effects()
        || timeline.has_transitions()
        || timeline.music().is_some()
        || !timeline.layers().is_empty()
        || !timeline.audio_clips().is_empty()
        || timeline.clips().iter().any(needs_reencode)
    {
        return Ok(MergeDecision::Edits);
    }
    if !settings.is_default() {
        return Ok(MergeDecision::Settings);
    }
    if audio_track != AudioSelection::All && audio_track != AudioSelection::FIRST {
        return Ok(MergeDecision::AudioTrack);
    }
    let used = used_sources(timeline)
        .into_iter()
        .map(|s| source_of(sources, s))
        .collect::<Result<Vec<_>, _>>()?;
    if used.iter().any(|s| s.keyframes.is_empty()) {
        return Ok(MergeDecision::NoKeyframes);
    }
    if mode == ExportMode::Smart {
        for clip in timeline.clips() {
            let source = source_of(sources, clip.source)?;
            if !on_keyframe(&source.keyframes, seconds(clip.source_start())) {
                return Ok(MergeDecision::CutOffKeyframe);
            }
        }
    }
    let infos: Vec<_> = used.iter().map(|s| &s.info).collect();
    Ok(match check(&infos) {
        None => MergeDecision::Copy,
        Some(_) => MergeDecision::Incompatible,
    })
}

fn compare(a: &MediaInfo, b: &MediaInfo) -> Option<MergeMismatch> {
    if !same(Some(&a.video_codec), Some(&b.video_codec)) {
        return Some(MergeMismatch::VideoCodec);
    }
    if !same(a.video_profile.as_ref(), b.video_profile.as_ref()) {
        return Some(MergeMismatch::VideoProfile);
    }
    if !same(
        a.video_extradata_hash.as_ref(),
        b.video_extradata_hash.as_ref(),
    ) {
        return Some(MergeMismatch::Extradata);
    }
    if a.width != b.width || a.height != b.height {
        return Some(MergeMismatch::Resolution);
    }
    if i64::from(a.par_num) * i64::from(b.par_den) != i64::from(b.par_num) * i64::from(a.par_den) {
        return Some(MergeMismatch::PixelAspect);
    }
    if !same(a.pixel_format.as_ref(), b.pixel_format.as_ref()) {
        return Some(MergeMismatch::PixelFormat);
    }
    if (a.fps - b.fps).abs() > FRAME_RATE_TOLERANCE {
        return Some(MergeMismatch::FrameRate);
    }
    if !same(a.video_time_base.as_ref(), b.video_time_base.as_ref()) {
        return Some(MergeMismatch::TimeBase);
    }
    if a.has_audio() != b.has_audio() {
        return Some(MergeMismatch::AudioPresence);
    }
    if a.has_audio() {
        if !same(a.audio_codec.as_ref(), b.audio_codec.as_ref()) {
            return Some(MergeMismatch::AudioCodec);
        }
        if sample_rate(a) != sample_rate(b) {
            return Some(MergeMismatch::SampleRate);
        }
        if a.audio_channels != b.audio_channels {
            return Some(MergeMismatch::Channels);
        }
    }
    let same_layout = a
        .streams
        .iter()
        .map(|s| s.kind)
        .eq(b.streams.iter().map(|s| s.kind));
    (!same_layout).then_some(MergeMismatch::StreamLayout)
}

fn on_keyframe(keyframes: &[f64], at: f64) -> bool {
    keyframes
        .iter()
        .any(|k| (k - at).abs() < KEYFRAME_LEAD_NOTICE)
}

fn sample_rate(info: &MediaInfo) -> i32 {
    info.streams
        .iter()
        .find(|s| s.kind == StreamKind::Audio)
        .map_or(0, |s| s.sample_rate)
}

fn same(a: Option<&String>, b: Option<&String>) -> bool {
    match (a, b) {
        (Some(a), Some(b)) => a.eq_ignore_ascii_case(b),
        (None, None) => true,
        _ => false,
    }
}
