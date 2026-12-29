use std::collections::BTreeMap;

use crate::edit::{EditClip, EditError, EditState, EditTimeline, TextLayer};
use crate::engine::chapters::{OutputChapter, carries, metadata_text};
use crate::engine::streams::metadata_arguments;
use crate::media::MediaInfo;

use super::copy::{Copied, add_subtitles, carried_subtitles, direct, segmented};
use super::full::{FullJob, LutForMix};
use super::mixing::{add_audio_clips, add_music, after_last_input, input_count};
use super::paths;
use super::smart::SmartJob;
use super::steps::{audio_maps, join, strings};
use super::{
    AudioSelection, EditExportSettings, ExportList, ExportMode, ExportPlan, ExportSource,
    ExportStep, ExportSubtitle, ForcedFull, MergeDecision, chapters, clips_where, merge,
    needs_reencode, over_limit, reverse_limit_seconds, smart_audio_copies, smart_encoding,
    source_of, supports_segments, tracks, used_sources,
};

#[derive(Clone, Copy)]
pub struct ExportRequest<'a> {
    pub mode: ExportMode,
    pub memory_budget_bytes: i64,
    pub settings: &'a EditExportSettings,
    pub audio: AudioSelection,
    pub drop_metadata: bool,
    pub clip_chapters: bool,
    pub chapter_title: &'a str,
    pub has_encoder: Option<&'a dyn Fn(&str) -> bool>,
    pub lut_for_mix: LutForMix<'a>,
}

#[derive(Debug, Clone, Copy)]
pub struct ExportTarget<'a> {
    pub output: &'a str,
    pub work: &'a str,
}

#[derive(Default)]
struct Built {
    steps: Vec<ExportStep>,
    leads: Vec<f64>,
    subtitle: Option<ExportSubtitle>,
}

impl From<Copied> for Built {
    fn from(copied: Copied) -> Self {
        Self {
            steps: copied.steps,
            leads: copied.leads,
            subtitle: None,
        }
    }
}

impl From<ExportStep> for Built {
    fn from(step: ExportStep) -> Self {
        (step, None).into()
    }
}

impl From<(ExportStep, Option<ExportSubtitle>)> for Built {
    fn from((step, subtitle): (ExportStep, Option<ExportSubtitle>)) -> Self {
        Self {
            steps: vec![step],
            leads: Vec::new(),
            subtitle,
        }
    }
}

pub fn build(
    timeline: &EditTimeline,
    sources: &BTreeMap<usize, ExportSource>,
    request: &ExportRequest<'_>,
    target: ExportTarget<'_>,
) -> Result<ExportPlan, EditError> {
    let used = used_sources(timeline);
    let mut plan = match used[..] {
        [] => return Err(EditError::EmptyTimeline),
        [only] => {
            let source = source_of(sources, only)?;
            build_single(timeline, source, &request.for_source(only), target)?
        }
        _ => build_merged(timeline, sources, &used, request, target)?,
    };
    add_chapters(&mut plan, timeline, sources, request)?;
    Ok(plan)
}

pub fn build_single(
    timeline: &EditTimeline,
    source: &ExportSource,
    request: &ExportRequest<'_>,
    target: ExportTarget<'_>,
) -> Result<ExportPlan, EditError> {
    if timeline.clips().is_empty() {
        return Err(EditError::EmptyTimeline);
    }
    let ExportTarget { output, work } = target;
    let settings = request.settings;
    let whole = &source.info;
    let keyframes = &source.keyframes;
    let tracks = tracks::tracks(whole, request.audio);
    let info = &tracks::select(whole, request.audio);
    let each_track = |test: &dyn Fn(&MediaInfo) -> bool| {
        test(info)
            && tracks
                .iter()
                .all(|t| test(&tracks::select(whole, AudioSelection::Track(*t))))
    };
    let motion = clips_where(timeline, needs_reencode);
    let special = !motion.is_empty();
    let mut smart = if request.mode == ExportMode::Smart {
        smart_encoding(info, &source.cuts, request.has_encoder)
    } else {
        None
    };
    let audio_forced = smart.is_some()
        && !keyframes.is_empty()
        && !each_track(&|t| smart_audio_copies(t, special, output));
    if audio_forced {
        smart = None;
    }
    let mut effective = request.mode;
    if effective == ExportMode::Smart && smart.is_none()
        || effective == ExportMode::Fast && special && !each_track(&supports_segments)
        || keyframes.is_empty()
    {
        effective = ExportMode::Full;
    }
    let mut forced = ForcedFull {
        audio: audio_forced,
        ..ForcedFull::default()
    };
    if effective != ExportMode::Full && force_full(timeline, settings, &mut forced) {
        effective = ExportMode::Full;
    }
    let full = FullJob {
        timeline,
        settings,
        lut_for_mix: request.lut_for_mix,
        output,
        work,
    };
    let audio_only = effective == ExportMode::Full && settings.audio_only;
    let built: Built = match (effective, smart) {
        (ExportMode::Full, _) if settings.audio_only => full
            .audio_only(info, tracks.first().copied().unwrap_or(0))?
            .into(),
        (ExportMode::Smart, Some(encoding)) => Built {
            steps: SmartJob {
                info,
                encoding: &encoding,
                cuts: &source.cuts,
                keyframes,
                tracks: &tracks,
                output,
                work,
            }
            .steps(timeline),
            ..Built::default()
        },
        (ExportMode::Fast, _) if !special => {
            let maps = audio_maps(info, &tracks);
            direct(timeline, |_| Ok(source), maps, output, work)?.into()
        }
        (ExportMode::Fast, _) => segmented(timeline, info, keyframes, &tracks, output, work).into(),
        _ => full.single(info, &tracks)?.into(),
    };
    let limit = reverse_limit_seconds(info, request.memory_budget_bytes);
    let mut plan = ExportPlan {
        requested: request.mode,
        effective,
        steps: built.steps,
        reverse_over_limit: clips_where(timeline, |c| over_limit(c, limit)),
        reverse_limit_seconds: limit,
        output_path: output.to_owned(),
        work_directory: work.to_owned(),
        keyframe_leads: built.leads,
        forced_full: forced,
        merge_decision: None,
        font_families: fonts(timeline, audio_only, effective),
        subtitle: built.subtitle,
        motion_clips: motion,
    };
    let subtitles = if request.audio == AudioSelection::All
        && !special
        && !timeline.has_transitions()
        && !audio_only
    {
        carried_subtitles(whole, output)
    } else {
        Vec::new()
    };
    if !subtitles.is_empty() {
        add_subtitles(&mut plan, timeline, whole, &subtitles);
    }
    add_sound(&mut plan, timeline, settings)?;
    if request.drop_metadata {
        let streams = tracks::streams(whole);
        let kept = if audio_only { 1 } else { tracks.len() };
        let languages: Vec<_> = tracks
            .iter()
            .take(if info.has_audio() { kept } else { 0 })
            .map(|t| streams.get(*t).and_then(|s| s.language.as_deref()))
            .collect();
        let subtitles: Vec<_> = subtitles
            .iter()
            .map(|(_, s)| s.language.as_deref())
            .collect();
        drop_metadata(&mut plan, &languages, &subtitles);
    }
    Ok(plan)
}

pub fn build_segments(
    timeline: &EditTimeline,
    sources: &BTreeMap<usize, ExportSource>,
    request: &ExportRequest<'_>,
    targets: &[ExportTarget<'_>],
) -> Result<Vec<ExportPlan>, EditError> {
    let clips = timeline.clips();
    if clips.is_empty() {
        return Err(EditError::EmptyTimeline);
    }
    if targets.len() != clips.len() {
        return Err(EditError::TargetCount);
    }
    let whole = match used_sources(timeline)[..] {
        [only] => {
            let source = source_of(sources, only)?;
            let request = request.for_source(only);
            Some(build_single(timeline, source, &request, targets[0])?)
        }
        _ => None,
    };
    let mut plans = Vec::with_capacity(clips.len());
    for (i, (clip, target)) in clips.iter().zip(targets).enumerate() {
        let source = source_of(sources, clip.source)?;
        let piece = alone(clip, segment_texts(timeline, i)?, timeline)?;
        let mut request = request.for_source(clip.source);
        if let Some(whole) = &whole {
            request.mode = whole.effective;
        }
        let mut plan = build_single(&piece, source, &request, *target)?;
        if let Some(whole) = &whole {
            plan.requested = whole.requested;
            plan.forced_full = ForcedFull {
                music: plan.forced_full.music,
                layers: plan.forced_full.layers,
                ..whole.forced_full
            };
        }
        plan.motion_clips.fill(i);
        plan.reverse_over_limit.fill(i);
        add_chapters(&mut plan, &piece, sources, &request)?;
        plans.push(plan);
    }
    Ok(plans)
}

fn build_merged(
    timeline: &EditTimeline,
    sources: &BTreeMap<usize, ExportSource>,
    used: &[usize],
    request: &ExportRequest<'_>,
    ExportTarget { output, work }: ExportTarget<'_>,
) -> Result<ExportPlan, EditError> {
    let settings = request.settings;
    let decision = merge::decide(timeline, sources, request.mode, settings, request.audio)?;
    let copied = decision == MergeDecision::Copy;
    let (sources, track) = if copied {
        (sources.clone(), 0)
    } else {
        with_track(sources, request.audio)
    };
    let mut limit = f64::INFINITY;
    for index in used {
        let info = &source_of(&sources, *index)?.info;
        limit = limit.min(reverse_limit_seconds(info, request.memory_budget_bytes));
    }
    let full = FullJob {
        timeline,
        settings,
        lut_for_mix: request.lut_for_mix,
        output,
        work,
    };
    let built: Built = if copied {
        let first = &source_of(&sources, timeline.clips()[0].source)?.info;
        let maps = audio_maps(first, &[0]);
        let clip_source = |clip: &EditClip| source_of(&sources, clip.source);
        direct(timeline, clip_source, maps, output, work)?.into()
    } else if settings.audio_only {
        full.merged_audio_only(&sources, used, track)?.into()
    } else {
        full.merged(&sources, used, track)?.into()
    };
    let effective = if copied {
        request.mode
    } else {
        ExportMode::Full
    };
    let over = |clip: &EditClip| {
        sources.get(&clip.source).is_some_and(|s| {
            over_limit(
                clip,
                reverse_limit_seconds(&s.info, request.memory_budget_bytes),
            )
        })
    };
    let mut plan = ExportPlan {
        requested: request.mode,
        effective,
        steps: built.steps,
        reverse_over_limit: if copied {
            Vec::new()
        } else {
            clips_where(timeline, over)
        },
        reverse_limit_seconds: limit,
        output_path: output.to_owned(),
        work_directory: work.to_owned(),
        motion_clips: if copied {
            Vec::new()
        } else {
            clips_where(timeline, needs_reencode)
        },
        keyframe_leads: built.leads,
        forced_full: ForcedFull {
            merge: !copied && request.mode != ExportMode::Full,
            ..ForcedFull::default()
        },
        merge_decision: Some(decision),
        font_families: fonts(timeline, settings.audio_only, effective),
        subtitle: built.subtitle,
    };
    if request.drop_metadata {
        drop_metadata(&mut plan, &[], &[]);
    }
    if !copied {
        add_sound(&mut plan, timeline, settings)?;
    }
    Ok(plan)
}

pub fn chapters_for(
    timeline: &EditTimeline,
    sources: &BTreeMap<usize, ExportSource>,
    clip_chapters: bool,
    chapter_title: &str,
    leads: &[f64],
) -> Result<Vec<OutputChapter>, EditError> {
    if clip_chapters && timeline.clips().len() > 1 {
        return chapters::from_clips(timeline, chapter_title, leads);
    }
    let marks = used_sources(timeline)
        .into_iter()
        .filter_map(|index| Some((index, sources.get(&index)?)))
        .filter(|(_, source)| !source.info.chapters.is_empty())
        .map(|(index, source)| {
            let marks = chapters::relative(&source.info.chapters, source.start_time);
            (index, marks)
        })
        .collect();
    chapters::shifted(timeline, &marks, chapter_title, leads)
}

impl ExportRequest<'_> {
    fn for_source(&self, index: usize) -> Self {
        Self {
            audio: if index == 0 {
                self.audio
            } else {
                AudioSelection::default()
            },
            ..*self
        }
    }
}

fn force_full(
    timeline: &EditTimeline,
    settings: &EditExportSettings,
    forced: &mut ForcedFull,
) -> bool {
    forced.text = !timeline.texts().is_empty();
    forced.effects = timeline.has_effects();
    if forced.text || forced.effects {
        return true;
    }
    if !settings.is_default() {
        forced.settings = true;
    } else if timeline.has_transitions() {
        forced.transitions = true;
    } else if timeline.music().is_some() || !timeline.audio_clips().is_empty() {
        forced.music = true;
    } else if !timeline.layers().is_empty() {
        forced.layers = true;
    } else {
        return false;
    }
    true
}

fn with_track(
    sources: &BTreeMap<usize, ExportSource>,
    audio: AudioSelection,
) -> (BTreeMap<usize, ExportSource>, usize) {
    let audio = match audio {
        AudioSelection::All => AudioSelection::FIRST,
        other => other,
    };
    let mut sources = sources.clone();
    let mut track = 0;
    if let Some(first) = sources.get_mut(&0) {
        if let AudioSelection::Track(resolved) = tracks::resolve(&first.info, audio) {
            track = resolved;
        }
        first.info = tracks::select(&first.info, audio);
    }
    (sources, track)
}

fn add_sound(
    plan: &mut ExportPlan,
    timeline: &EditTimeline,
    settings: &EditExportSettings,
) -> Result<(), EditError> {
    let Some(last) = plan.steps.last_mut() else {
        return Ok(());
    };
    if !timeline.audio_clips().is_empty() {
        add_audio_clips(last, timeline.audio_clips(), settings, &plan.output_path)?;
    }
    if let Some(music) = timeline.music() {
        add_music(last, music, settings, &plan.output_path)?;
    }
    Ok(())
}

fn add_chapters(
    plan: &mut ExportPlan,
    timeline: &EditTimeline,
    sources: &BTreeMap<usize, ExportSource>,
    request: &ExportRequest<'_>,
) -> Result<(), EditError> {
    let had_chapters = used_sources(timeline)
        .iter()
        .any(|i| sources.get(i).is_some_and(|s| !s.info.chapters.is_empty()));
    let extension = paths::extension(&plan.output_path).to_lowercase();
    let chapters = if carries(extension.trim_start_matches('.')) {
        chapters_for(
            timeline,
            sources,
            request.clip_chapters,
            request.chapter_title,
            &plan.keyframe_leads,
        )?
    } else {
        Vec::new()
    };
    let Some(last) = plan.steps.last_mut() else {
        return Ok(());
    };
    let map = if !chapters.is_empty() {
        let path = join(&plan.work_directory, "chapters.ffmeta");
        let index = input_count(&last.args);
        let at = after_last_input(&last.args);
        last.args
            .splice(at..at, strings(["-f", "ffmetadata", "-i", &path]));
        last.extra_lists.push(ExportList {
            path,
            content: metadata_text(&chapters),
        });
        index.to_string()
    } else if had_chapters {
        "-1".to_owned()
    } else {
        return Ok(());
    };
    before_output(last, strings(["-map_chapters", &map]));
    Ok(())
}

fn drop_metadata(plan: &mut ExportPlan, audio: &[Option<&str>], subtitles: &[Option<&str>]) {
    if let Some(last) = plan.steps.last_mut() {
        before_output(last, metadata_arguments(true, audio, subtitles));
    }
}

fn before_output(step: &mut ExportStep, args: impl IntoIterator<Item = String>) {
    let end = step.args.len() - 1;
    step.args.splice(end..end, args);
}

fn fonts(timeline: &EditTimeline, audio_only: bool, effective: ExportMode) -> Vec<String> {
    let mut families: Vec<String> = Vec::new();
    if audio_only || effective != ExportMode::Full {
        return families;
    }
    for text in timeline.texts() {
        let name = text.font_name.to_uppercase();
        if !families.iter().any(|f| f.to_uppercase() == name) {
            families.push(text.font_name.clone());
        }
    }
    families
}

fn alone(
    clip: &EditClip,
    texts: Vec<TextLayer>,
    timeline: &EditTimeline,
) -> Result<EditTimeline, EditError> {
    let state = EditState {
        clips: vec![clip.clone()],
        texts,
        frame: timeline.frame(),
        ..EditState::default()
    };
    EditTimeline::new(state, None, Vec::new())
}

fn segment_texts(timeline: &EditTimeline, index: usize) -> Result<Vec<TextLayer>, EditError> {
    let from = timeline.clip_start(index)?;
    let to = from + timeline.clips()[index].timeline_length();
    let mut texts = Vec::new();
    for text in timeline.texts() {
        let start = text.start.max(from);
        let end = text.end.min(to);
        if end <= start {
            continue;
        }
        let cut = if start == text.start && end == text.end {
            text.clone()
        } else {
            text.trimmed_to(start, end)?
        };
        texts.push(cut.moved_to(start - from));
    }
    Ok(texts)
}
