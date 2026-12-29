use std::collections::{BTreeMap, BTreeSet};

use super::{ClipSpeed, EditClip, EditError, EditTimeline, number, seconds};
use crate::media::MediaInfo;
use crate::sayi::us;

mod build;
pub mod chapters;
pub mod codec;
mod copy;
mod full;
pub mod graph;
pub mod merge;
pub mod mixing;
pub mod paths;
pub mod settings;
mod smart;
mod steps;
pub mod tracks;

pub use build::{ExportRequest, ExportTarget, build, build_segments, build_single, chapters_for};
pub use codec::{SmartCutEncoding, SmartCutPoint};
pub use full::LutForMix;
pub use merge::MergeDecision;
pub use settings::EditExportSettings;
pub use tracks::AudioSelection;

pub const MEASURED_REVERSE_MB_PER_SECOND_1080P30: f64 = 99.0;
pub const REVERSE_OVERHEAD: f64 = 1.08;
pub const FULL_VIDEO_CODEC: &str = "libx264";
pub const FULL_CRF: &str = "18";
pub const AUDIO_CODEC: &str = "aac";
pub const MERGE_AUDIO_FORMAT: &str =
    "aresample=48000,aformat=sample_fmts=fltp:channel_layouts=stereo";
pub const MERGE_SILENCE: &str = "anullsrc=r=48000:cl=stereo";
pub const KEYFRAME_LEAD_NOTICE: f64 = 0.005;
pub const SUBTITLE_FILE_NAME: &str = "text.ass";
pub const VIDEO_LIST_NAME: &str = "list.ffconcat";
pub const AUDIO_LIST_NAME: &str = "audio.ffconcat";
pub const SUBTITLE_LIST_NAME: &str = "subtitle.ffconcat";
pub const FONTS_FOLDER_NAME: &str = "fonts";
const SEEK_NUDGE_SECONDS: f64 = 0.001;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExportMode {
    Fast,
    Smart,
    Full,
}

impl ExportMode {
    pub const ALL: [Self; 3] = [Self::Fast, Self::Smart, Self::Full];

    pub fn name(self) -> &'static str {
        match self {
            Self::Fast => "Fast",
            Self::Smart => "Smart",
            Self::Full => "Full",
        }
    }

    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|m| m.name() == name)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExportList {
    pub path: String,
    pub content: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ExportStep {
    pub args: Vec<String>,
    pub duration_seconds: f64,
    pub list: Option<ExportList>,
    pub audio_list: Option<ExportList>,
    pub extra_lists: Vec<ExportList>,
}

impl ExportStep {
    fn new(args: Vec<String>, duration_seconds: f64) -> Self {
        Self {
            args,
            duration_seconds,
            list: None,
            audio_list: None,
            extra_lists: Vec::new(),
        }
    }
}

#[derive(Debug, Clone)]
pub struct ExportSource {
    pub info: MediaInfo,
    pub keyframes: Vec<f64>,
    pub start_time: f64,
    pub cuts: Vec<SmartCutPoint>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExportSubtitle {
    pub path: String,
    pub content: String,
    pub fonts_directory: String,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ForcedFull {
    pub text: bool,
    pub effects: bool,
    pub audio: bool,
    pub merge: bool,
    pub settings: bool,
    pub transitions: bool,
    pub music: bool,
    pub layers: bool,
}

#[derive(Debug, Clone)]
pub struct ExportPlan {
    pub requested: ExportMode,
    pub effective: ExportMode,
    pub steps: Vec<ExportStep>,
    pub reverse_over_limit: Vec<usize>,
    pub reverse_limit_seconds: f64,
    pub output_path: String,
    pub work_directory: String,
    pub motion_clips: Vec<usize>,
    pub keyframe_leads: Vec<f64>,
    pub forced_full: ForcedFull,
    pub merge_decision: Option<MergeDecision>,
    pub subtitle: Option<ExportSubtitle>,
    pub font_families: Vec<String>,
}

impl ExportPlan {
    pub fn fell_back_to_full(&self) -> bool {
        self.requested != ExportMode::Full && self.effective == ExportMode::Full
    }

    pub fn total_work_seconds(&self) -> f64 {
        self.steps.iter().map(|s| s.duration_seconds).sum()
    }
}

pub fn keyframe_lead_summary(plans: &[ExportPlan]) -> (Vec<usize>, f64) {
    let noticed: Vec<_> = plans
        .iter()
        .flat_map(|p| p.keyframe_leads.iter().copied())
        .enumerate()
        .filter(|(_, lead)| *lead >= KEYFRAME_LEAD_NOTICE)
        .collect();
    let longest = noticed.iter().fold(0.0, |most: f64, (_, l)| most.max(*l));
    (noticed.into_iter().map(|(i, _)| i).collect(), longest)
}

pub fn copy_only_audio(codec: &str) -> &'static [&'static str] {
    match codec.to_ascii_lowercase().as_str() {
        "opus" => &[".mkv", ".mp4"],
        "ac3" => &[".mkv", ".mp4", ".mov", ".m4v"],
        "eac3" | "mp3" => &[".mkv", ".mp4", ".mov"],
        _ => &[],
    }
}

fn matching_encoder(codec: &str) -> Option<&'static str> {
    match codec.to_ascii_lowercase().as_str() {
        "h264" => Some("libx264"),
        "hevc" => Some("libx265"),
        _ => None,
    }
}

pub fn needs_reencode(clip: &EditClip) -> bool {
    clip.speed() != ClipSpeed::NORMAL || clip.reversed()
}

pub fn supports_segments(info: &MediaInfo) -> bool {
    matching_encoder(&info.video_codec).is_some() && audio_copies(info)
}

pub fn smart_encoding(
    info: &MediaInfo,
    cuts: &[SmartCutPoint],
    has_encoder: Option<&dyn Fn(&str) -> bool>,
) -> Option<SmartCutEncoding> {
    if cuts.is_empty() {
        None
    } else {
        codec::resolve(info, has_encoder)
    }
}

pub fn smart_audio_copies(info: &MediaInfo, motion: bool, output_path: &str) -> bool {
    audio_copies(info)
        || !motion
            && info.audio_codec.as_deref().is_some_and(|codec| {
                let extension = paths::extension(output_path);
                copy_only_audio(codec)
                    .iter()
                    .any(|c| c.eq_ignore_ascii_case(extension))
            })
}

fn audio_copies(info: &MediaInfo) -> bool {
    !info.has_audio()
        || info
            .audio_codec
            .as_deref()
            .is_some_and(|c| c.eq_ignore_ascii_case(AUDIO_CODEC))
}

pub fn atempo_chain(speed: ClipSpeed) -> Vec<f64> {
    if speed == ClipSpeed::NORMAL {
        return Vec::new();
    }
    let value = speed.to_f64();
    let mut count = 1;
    while us(2.0, f64::from(count)) < value || us(0.5, f64::from(count)) > value {
        count += 1;
    }
    vec![us(value, 1.0 / f64::from(count)); count as usize]
}

pub fn atempo_filter(speed: ClipSpeed) -> String {
    atempo_chain(speed)
        .into_iter()
        .map(|f| format!("atempo={}", number(f)))
        .collect::<Vec<_>>()
        .join(",")
}

pub fn reverse_bytes_per_second(info: &MediaInfo) -> f64 {
    let bytes_per_pixel = if info.bit_depth > 8 { 3.0 } else { 1.5 };
    f64::from(info.width)
        * f64::from(info.height)
        * bytes_per_pixel
        * info.fps.max(1.0)
        * REVERSE_OVERHEAD
}

pub fn reverse_limit_seconds(info: &MediaInfo, memory_budget_bytes: i64) -> f64 {
    let rate = reverse_bytes_per_second(info);
    if rate <= 0.0 {
        f64::INFINITY
    } else {
        memory_budget_bytes as f64 / rate
    }
}

pub fn reverse_over_limit(
    timeline: &EditTimeline,
    info: &MediaInfo,
    memory_budget_bytes: i64,
) -> Vec<usize> {
    let limit = reverse_limit_seconds(info, memory_budget_bytes);
    clips_where(timeline, |c| over_limit(c, limit))
}

fn over_limit(clip: &EditClip, limit: f64) -> bool {
    clip.reversed() && seconds(clip.source_length()) > limit
}

fn clips_where(timeline: &EditTimeline, wanted: impl Fn(&EditClip) -> bool) -> Vec<usize> {
    timeline
        .clips()
        .iter()
        .enumerate()
        .filter(|(_, c)| wanted(c))
        .map(|(i, _)| i)
        .collect()
}

pub fn parse_keyframes(csv: &str) -> (Vec<f64>, f64) {
    let finite = |text: &str| text.trim().parse::<f64>().ok().filter(|v| v.is_finite());
    let mut keyframes = Vec::new();
    let mut start_time = 0.0;
    for line in csv.split('\n') {
        match line.trim().split_once(',') {
            None => start_time = finite(line).unwrap_or(start_time),
            Some((time, flags)) if flags.starts_with('K') => keyframes.extend(finite(time)),
            Some(_) => {}
        }
    }
    let mut relative: Vec<_> = keyframes
        .into_iter()
        .map(|k| (k - start_time).max(0.0))
        .collect();
    relative.sort_by(f64::total_cmp);
    relative.dedup();
    (relative, start_time)
}

pub fn keyframe_probe_args(source: &str) -> [&str; 10] {
    [
        "-v",
        "error",
        "-select_streams",
        "v:0",
        "-show_packets",
        "-show_entries",
        "packet=pts_time,flags:format=start_time",
        "-of",
        "csv=p=0",
        source,
    ]
}

pub fn used_sources(timeline: &EditTimeline) -> Vec<usize> {
    let distinct: BTreeSet<_> = timeline.clips().iter().map(|c| c.source).collect();
    distinct.into_iter().collect()
}

fn source_of(
    sources: &BTreeMap<usize, ExportSource>,
    index: usize,
) -> Result<&ExportSource, EditError> {
    sources.get(&index).ok_or(EditError::MissingSource)
}
