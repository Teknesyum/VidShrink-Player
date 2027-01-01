use std::path::{Path, PathBuf, absolute};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use serde::{Deserialize, Serialize};

use vidshrink_core::MediaInfo;
use vidshrink_core::engine::codec::crf_range;
use vidshrink_core::engine::conversion::{
    self, ConversionPlan, ConversionQualityMode, default_audio_codec,
};
use vidshrink_core::engine::filters::BURN_FILTER_NAME;
use vidshrink_core::engine::intermediate;
use vidshrink_core::engine::presets::{CONVERSION_USER_FILE, ConversionPreset, NO_AUDIO};
use vidshrink_core::engine::queue::{JournalJob, clamp_parallel};
use vidshrink_core::engine::retry::megabytes;
use vidshrink_core::engine::streams::{is_image_subtitle, is_text_subtitle};
use vidshrink_core::json::Json;
use vidshrink_core::media::StreamKind;
use vidshrink_ffmpeg::attempts::EncodeError;
use vidshrink_ffmpeg::capabilities::Capabilities;
use vidshrink_ffmpeg::command::EncodeProgress;
use vidshrink_ffmpeg::convert::writes_folder;
use vidshrink_ffmpeg::journal::{FOLDER_NAME as JOURNAL_FOLDER, QueueJournal, is_alive};
use vidshrink_ffmpeg::preset_files;
use vidshrink_ffmpeg::probe_media;
use vidshrink_ffmpeg::queue::{EncoderSlots, JobEnd, JobPump, PumpEvent};
use vidshrink_ffmpeg::runner::Runner;
use vidshrink_ffmpeg::tools::{Cancel, Tools};

pub const CONVERT_CONTAINERS: [(&str, &str); 14] = [
    ("mp4", "MP4"),
    ("mkv", "MKV"),
    ("webm", "WebM"),
    ("mov", "MOV"),
    ("avi", "AVI"),
    ("gif", "GIF"),
    ("webp", "WebP"),
    ("mp3", "MP3"),
    ("m4a", "M4A"),
    ("wav", "WAV"),
    ("flac", "FLAC"),
    ("opus", "Opus"),
    ("png", "PNG"),
    ("jpg", "JPG"),
];

pub const CONVERT_VIDEO_CODECS: [(&str, &str); 7] = [
    ("libx264", "H.264"),
    ("libx265", "H.265"),
    ("libvpx-vp9", "VP9"),
    ("libsvtav1", "AV1"),
    ("copy", "rust.ui.common.copy"),
    ("prores_ks:standard", "ProRes"),
    ("dnxhd:dnxhr_sq", "DNxHR"),
];

pub const CONVERT_AUDIO_CODECS: [(Option<&str>, &str); 7] = [
    (Some("aac"), "AAC"),
    (Some("libopus"), "Opus"),
    (Some("libmp3lame"), "MP3"),
    (Some("pcm_s16le"), "PCM"),
    (Some("flac"), "FLAC"),
    (Some("copy"), "rust.ui.common.copy"),
    (None, "rust.ui.common.no_audio"),
];

pub const BURN_SIZES: [i32; 8] = [12, 16, 20, 24, 28, 32, 40, 48];

pub const BURN_COLORS: [(&str, &str); 4] = [
    ("FFFFFF", "main.subtitles.style.color.white"),
    ("FFFF00", "main.subtitles.style.color.yellow"),
    ("00FFFF", "main.subtitles.style.color.cyan"),
    ("00FF00", "main.subtitles.style.color.green"),
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SubtitleChoice {
    pub ordinal: i32,
    pub label: String,
    pub text: bool,
    pub burnable: bool,
}

pub fn subtitle_choices(info: &MediaInfo, text_burn: bool) -> Vec<SubtitleChoice> {
    info.streams
        .iter()
        .filter(|s| s.kind == StreamKind::Subtitle)
        .zip(0..)
        .map(|(s, ordinal)| {
            let text = is_text_subtitle(&s.codec);
            let number = ordinal + 1;
            SubtitleChoice {
                ordinal,
                label: match s.title.as_ref().or(s.language.as_ref()) {
                    Some(name) => format!("#{number} {name}"),
                    None => format!("#{number}"),
                },
                text,
                burnable: if text {
                    text_burn
                } else {
                    is_image_subtitle(&s.codec)
                },
            }
        })
        .collect()
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ConvertUiOptions {
    pub container: String,
    pub video_codec_id: String,
    pub audio_codec: Option<String>,
    pub quality_mode: ConversionQualityMode,
    pub crf: i32,
    pub video_bitrate_k: i32,
    pub audio_bitrate_k: i32,
    pub subtitle_tracks: Option<Vec<i32>>,
    pub burn_subtitle: Option<i32>,
    pub burn_font: Option<String>,
    pub burn_font_size: Option<i32>,
    pub burn_color: Option<String>,
    pub burn_box: bool,
}

impl Default for ConvertUiOptions {
    fn default() -> Self {
        Self {
            container: "mp4".to_string(),
            video_codec_id: "libx264".to_string(),
            audio_codec: Some("aac".to_string()),
            quality_mode: ConversionQualityMode::Crf,
            crf: 23,
            video_bitrate_k: 2500,
            audio_bitrate_k: 128,
            subtitle_tracks: None,
            burn_subtitle: None,
            burn_font: None,
            burn_font_size: None,
            burn_color: None,
            burn_box: false,
        }
    }
}

impl ConvertUiOptions {
    pub fn without_source_choices(&self) -> Self {
        Self {
            subtitle_tracks: None,
            burn_subtitle: None,
            burn_font: None,
            burn_font_size: None,
            burn_color: None,
            burn_box: false,
            ..self.clone()
        }
    }

    pub fn apply_preset(&mut self, preset: &ConversionPreset) {
        *self = Self {
            subtitle_tracks: self.subtitle_tracks.take(),
            burn_subtitle: self.burn_subtitle,
            burn_font: self.burn_font.take(),
            burn_font_size: self.burn_font_size,
            burn_color: self.burn_color.take(),
            burn_box: self.burn_box,
            ..Self::from_preset(preset)
        };
    }

    pub fn carries_subtitle(&self, ordinal: i32) -> bool {
        self.subtitle_tracks
            .as_ref()
            .is_none_or(|tracks| tracks.contains(&ordinal))
    }

    pub fn toggle_subtitle(&mut self, ordinal: i32, count: i32) {
        let kept: Vec<i32> = (0..count)
            .filter(|i| self.carries_subtitle(*i) != (*i == ordinal))
            .collect();
        self.subtitle_tracks = (kept.len() as i32 != count).then_some(kept);
    }

    pub fn select_container(&mut self, container: &str) {
        self.container = container.to_string();
        if let Some(fixed) = default_audio_codec(container) {
            self.audio_codec = Some(fixed.to_string());
        } else if container == "webm" {
            if !matches!(
                self.video_codec_id.as_str(),
                "libvpx-vp9" | "libsvtav1" | "copy"
            ) {
                self.video_codec_id = "libvpx-vp9".to_string();
            }
            if self.audio_codec.is_some() {
                self.audio_codec = Some("libopus".to_string());
            }
        } else if container == "avi" && !matches!(self.video_codec_id.as_str(), "libx264" | "copy")
        {
            self.video_codec_id = "libx264".to_string();
        }
        self.clamp_crf();
    }

    pub fn select_video_codec(&mut self, codec_id: &str) {
        self.video_codec_id = codec_id.to_string();
        self.clamp_crf();
    }

    pub fn clamp_crf(&mut self) {
        let (codec, _) = self.resolved_video_codec();
        let (min, max) = crf_range(&codec);
        self.crf = self.crf.clamp(min, max);
    }

    pub fn crf_bounds(&self) -> (i32, i32) {
        let (codec, _) = self.resolved_video_codec();
        crf_range(&codec)
    }

    fn resolved_video_codec(&self) -> (String, Option<String>) {
        if let Some(profile) = intermediate::from_id(&self.video_codec_id) {
            (
                profile.encoder.to_string(),
                Some(profile.profile.to_string()),
            )
        } else {
            (self.video_codec_id.clone(), None)
        }
    }

    pub fn to_plan(&self) -> ConversionPlan {
        let (video_codec, video_profile) = self.resolved_video_codec();
        let audio_codec = match default_audio_codec(&self.container) {
            Some(fixed) => Some(fixed.to_string()),
            None => self.audio_codec.clone(),
        };
        ConversionPlan {
            container: self.container.clone(),
            video_codec,
            video_profile,
            quality_mode: self.quality_mode,
            crf: self.crf,
            video_bitrate_k: self.video_bitrate_k,
            audio_codec,
            audio_bitrate_k: self.audio_bitrate_k,
            subtitle_tracks: self.subtitle_tracks.clone(),
            burn_subtitle: self
                .burn_subtitle
                .filter(|_| !conversion::audio_only_container(&self.container)),
            burn_font: self.burn_font.clone(),
            burn_font_size: self.burn_font_size,
            burn_color: self.burn_color.clone(),
            burn_box: self.burn_box,
            ..ConversionPlan::default()
        }
    }

    pub fn from_preset(preset: &ConversionPreset) -> Self {
        let audio_codec = if preset.audio_codec == NO_AUDIO {
            None
        } else {
            Some(preset.audio_codec.clone())
        };
        let mut opts = Self {
            container: preset.container.clone(),
            video_codec_id: preset.video_codec.clone(),
            audio_codec,
            quality_mode: preset.quality_mode,
            crf: if preset.quality_mode == ConversionQualityMode::Crf {
                preset.quality
            } else {
                23
            },
            video_bitrate_k: if preset.quality_mode == ConversionQualityMode::Bitrate {
                preset.quality
            } else {
                2500
            },
            audio_bitrate_k: preset.audio_bitrate_k.max(32),
            ..Self::default()
        };
        opts.clamp_crf();
        opts
    }

    pub fn to_preset(&self, id: String, name: String) -> ConversionPreset {
        ConversionPreset {
            id,
            name: Some(name),
            container: self.container.clone(),
            video_codec: self.video_codec_id.clone(),
            quality_mode: self.quality_mode,
            quality: match self.quality_mode {
                ConversionQualityMode::Crf => self.crf,
                ConversionQualityMode::Bitrate => self.video_bitrate_k,
            },
            audio_codec: self
                .audio_codec
                .clone()
                .unwrap_or_else(|| NO_AUDIO.to_string()),
            audio_bitrate_k: self.audio_bitrate_k,
            ..ConversionPreset::default()
        }
    }
}

#[derive(Debug, Clone)]
pub struct ConvertSourceInfo {
    pub path: PathBuf,
    pub info: MediaInfo,
    pub size_mb: f64,
    pub text_burn: bool,
}

#[derive(Debug, Clone)]
pub struct ConvertProgressSnapshot {
    pub stage: String,
    pub fraction: f64,
    pub remaining: Option<Duration>,
    pub output_mb: f64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConvertStatus {
    Completed,
    Canceled,
    Failed,
}

#[derive(Debug, Clone)]
pub struct ConvertOutcome {
    pub status: ConvertStatus,
    pub input_mb: f64,
    pub output_mb: f64,
    pub output_path: Option<PathBuf>,
    pub message: Option<String>,
}

#[derive(Default)]
pub struct ConvertJobState {
    pub running: bool,
    pub progress: Option<ConvertProgressSnapshot>,
    pub outcome: Option<ConvertOutcome>,
}

pub type ConvertSnapshot = (
    bool,
    Option<ConvertProgressSnapshot>,
    Option<ConvertOutcome>,
);

pub struct ConvertHandle {
    cancel: Cancel,
    state: Arc<Mutex<ConvertJobState>>,
}

impl ConvertHandle {
    pub fn start(input_path: PathBuf, options: ConvertUiOptions) -> Self {
        let cancel = Cancel::default();
        let state = Arc::new(Mutex::new(ConvertJobState {
            running: true,
            progress: Some(ConvertProgressSnapshot {
                stage: crate::i18n::tr("rust.ui.convert.t365"),
                fraction: 0.0,
                remaining: None,
                output_mb: 0.0,
            }),
            outcome: None,
        }));
        let worker_cancel = cancel.clone();
        let worker_state = Arc::clone(&state);
        thread::spawn(move || {
            let outcome = run_convert(&input_path, &options, &worker_cancel, &worker_state);
            let mut guard = worker_state.lock().unwrap_or_else(|e| e.into_inner());
            guard.outcome = Some(outcome);
            guard.running = false;
        });
        Self { cancel, state }
    }

    pub fn cancel(&self) {
        self.cancel.cancel();
    }

    pub fn snapshot(&self) -> ConvertSnapshot {
        let guard = self.state.lock().unwrap_or_else(|e| e.into_inner());
        (guard.running, guard.progress.clone(), guard.outcome.clone())
    }
}

pub struct ConvertQueueJob {
    pub id: u64,
    pub input_path: PathBuf,
    pub options: ConvertUiOptions,
    pub needs_options: bool,
    pub state: Arc<Mutex<ConvertJobState>>,
}

impl ConvertQueueJob {
    pub fn snapshot(&self) -> ConvertSnapshot {
        let guard = self.state.lock().unwrap_or_else(|e| e.into_inner());
        (guard.running, guard.progress.clone(), guard.outcome.clone())
    }
}

pub struct ConvertQueueManager {
    pump: JobPump<ConvertQueueJob>,
    journal: Arc<QueueJournal>,
    history: Arc<Mutex<Vec<Arc<ConvertQueueJob>>>>,
    dirty: Arc<AtomicBool>,
    next_id: AtomicU64,
    parallel_limit: usize,
    max_parallel: usize,
}

impl ConvertQueueManager {
    pub fn new(storage_dir: &Path) -> Self {
        let cores = thread::available_parallelism()
            .map(|n| n.get())
            .unwrap_or(2);
        let max_parallel = clamp_parallel(4, cores);
        let journal = Arc::new(QueueJournal::new(
            storage_dir.join(JOURNAL_FOLDER),
            std::process::id(),
        ));
        let history: Arc<Mutex<Vec<Arc<ConvertQueueJob>>>> = Arc::new(Mutex::new(Vec::new()));
        let dirty = Arc::new(AtomicBool::new(false));
        let dirty_notify = Arc::clone(&dirty);
        let history_run = Arc::clone(&history);
        let pump = JobPump::new(
            1,
            move |job: &ConvertQueueJob, cancel: &Cancel| {
                if job.needs_options {
                    let msg = crate::i18n::tr("rust.ui.convert.t366");
                    let mut guard = job.state.lock().unwrap_or_else(|e| e.into_inner());
                    guard.running = false;
                    guard.outcome = Some(ConvertOutcome {
                        status: ConvertStatus::Failed,
                        input_mb: 0.0,
                        output_mb: 0.0,
                        output_path: None,
                        message: Some(msg.clone()),
                    });
                    return JobEnd::Failed(msg);
                }
                let codec = job.options.to_plan().video_codec;
                {
                    let mut guard = job.state.lock().unwrap_or_else(|e| e.into_inner());
                    guard.running = true;
                    guard.progress = Some(ConvertProgressSnapshot {
                        stage: crate::i18n::tr("rust.ui.convert.t367"),
                        fraction: 0.0,
                        remaining: None,
                        output_mb: 0.0,
                    });
                }
                let Some(_slot) = EncoderSlots::shared().enter(&codec, cancel) else {
                    let mut guard = job.state.lock().unwrap_or_else(|e| e.into_inner());
                    guard.running = false;
                    guard.outcome = Some(ConvertOutcome {
                        status: ConvertStatus::Canceled,
                        input_mb: 0.0,
                        output_mb: 0.0,
                        output_path: None,
                        message: Some(crate::i18n::tr("rust.ui.convert.t368")),
                    });
                    return JobEnd::Canceled;
                };
                let outcome = run_convert(&job.input_path, &job.options, cancel, &job.state);
                let end = match outcome.status {
                    ConvertStatus::Completed => JobEnd::Done,
                    ConvertStatus::Canceled => JobEnd::Canceled,
                    ConvertStatus::Failed => JobEnd::Failed(
                        outcome
                            .message
                            .clone()
                            .unwrap_or_else(|| crate::i18n::tr("rust.ui.convert.t369")),
                    ),
                };
                {
                    let mut guard = job.state.lock().unwrap_or_else(|e| e.into_inner());
                    guard.outcome = Some(outcome);
                    guard.running = false;
                }
                let _ = &history_run;
                end
            },
            move |_ev: PumpEvent<ConvertQueueJob>| {
                dirty_notify.store(true, Ordering::Release);
            },
        );
        Self {
            pump,
            journal,
            history,
            dirty,
            next_id: AtomicU64::new(1),
            parallel_limit: 1,
            max_parallel,
        }
    }

    pub fn restore_orphans(&self) -> usize {
        let orphans = self.journal.take_orphans(is_alive, Path::is_file);
        if orphans.is_empty() {
            return 0;
        }
        self.pump.set_paused(true);
        let count = orphans.len();
        for item in orphans {
            let path = PathBuf::from(&item.path);
            let parsed = item
                .options
                .as_ref()
                .and_then(|j| serde_json::from_str::<ConvertUiOptions>(&j.to_indented()).ok());
            let (options, needs_options) = match parsed {
                Some(opts) => (opts, false),
                None => (ConvertUiOptions::default(), true),
            };
            self.enqueue_inner(path, options, needs_options);
        }
        count
    }

    pub fn enqueue(&self, input_path: PathBuf, options: ConvertUiOptions) -> Arc<ConvertQueueJob> {
        self.enqueue_inner(input_path, options, false)
    }

    fn enqueue_inner(
        &self,
        input_path: PathBuf,
        options: ConvertUiOptions,
        needs_options: bool,
    ) -> Arc<ConvertQueueJob> {
        let id = self.next_id.fetch_add(1, Ordering::Relaxed);
        let job = Arc::new(ConvertQueueJob {
            id,
            input_path,
            options,
            needs_options,
            state: Arc::new(Mutex::new(ConvertJobState::default())),
        });
        self.history
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .push(Arc::clone(&job));
        self.pump.enqueue(Arc::clone(&job));
        self.sync_journal();
        job
    }

    pub fn pending(&self) -> Vec<Arc<ConvertQueueJob>> {
        self.pump.pending()
    }

    pub fn running(&self) -> Vec<Arc<ConvertQueueJob>> {
        self.pump.running()
    }

    pub fn finished(&self) -> Vec<Arc<ConvertQueueJob>> {
        let guard = self.history.lock().unwrap_or_else(|e| e.into_inner());
        guard
            .iter()
            .filter(|j| j.snapshot().2.is_some())
            .cloned()
            .collect()
    }

    pub fn clear_finished(&self) {
        let mut guard = self.history.lock().unwrap_or_else(|e| e.into_inner());
        guard.retain(|j| j.snapshot().2.is_none());
    }

    pub fn remove_pending(&self, job: &Arc<ConvertQueueJob>) -> bool {
        let removed = self.pump.remove_pending(job);
        if removed {
            self.history
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .retain(|j| !Arc::ptr_eq(j, job));
            self.sync_journal();
        }
        removed
    }

    pub fn move_pending(&self, job: &Arc<ConvertQueueJob>, delta: isize) -> bool {
        let moved = self.pump.move_pending(job, delta);
        if moved {
            self.sync_journal();
        }
        moved
    }

    pub fn cancel_job(&self, job: &Arc<ConvertQueueJob>) -> bool {
        self.pump.cancel(job)
    }

    pub fn cancel_all(&self) {
        self.pump.cancel_all();
        self.sync_journal();
    }

    pub fn paused(&self) -> bool {
        self.pump.paused()
    }

    pub fn set_paused(&self, paused: bool) {
        self.pump.set_paused(paused);
    }

    pub fn parallel_limit(&self) -> usize {
        self.parallel_limit
    }

    pub fn max_parallel(&self) -> usize {
        self.max_parallel
    }

    pub fn set_parallel_limit(&mut self, limit: usize) {
        let clamped = limit.clamp(1, self.max_parallel);
        self.parallel_limit = clamped;
        self.pump.set_limit(clamped);
    }

    pub fn has_active(&self) -> bool {
        !self.pump.running().is_empty() || !self.pump.pending().is_empty()
    }

    pub fn poll_events(&self) -> bool {
        if self.dirty.swap(false, Ordering::AcqRel) {
            self.sync_journal();
            true
        } else {
            false
        }
    }

    pub fn sync_journal(&self) {
        let mut active = Vec::new();
        for job in self.pump.running().into_iter().chain(self.pump.pending()) {
            let path_str = job.input_path.to_string_lossy().into_owned();
            let options = if job.needs_options {
                None
            } else {
                serde_json::to_string(&job.options)
                    .ok()
                    .and_then(|s| Json::parse(&s).ok())
            };
            active.push(JournalJob {
                path: path_str,
                target_mb: 0.0,
                ceiling: true,
                options,
            });
        }
        let _ = self.journal.update("convert", active);
    }
}

pub fn load_conversion_presets(storage_dir: &Path) -> Vec<ConversionPreset> {
    preset_files::load_conversion(storage_dir).unwrap_or_default()
}

pub fn save_conversion_preset(
    storage_dir: &Path,
    preset: ConversionPreset,
) -> Result<Vec<ConversionPreset>, String> {
    preset_files::save_conversion(storage_dir, preset).map_err(|e| e.to_string())
}

pub fn delete_conversion_preset(
    storage_dir: &Path,
    id: &str,
) -> Result<Vec<ConversionPreset>, String> {
    let mut list = load_conversion_presets(storage_dir);
    list.retain(|p| p.id != id);
    preset_files::export_conversion(&storage_dir.join(CONVERSION_USER_FILE), &list)
        .map_err(|e| e.to_string())?;
    Ok(list)
}

pub fn probe_convert_source(input_path: &Path) -> Result<ConvertSourceInfo, String> {
    let tools = Tools::locate(None).map_err(|e| e.to_string())?;
    let input = absolute(input_path).map_err(|e| e.to_string())?;
    let cancel = Cancel::default();
    let info = probe_media(&tools, &input, false, &cancel).map_err(|e| e.to_string())?;
    let size_mb = std::fs::metadata(&input)
        .map(|m| megabytes(m.len()))
        .unwrap_or(0.0);
    let has_text = info
        .streams
        .iter()
        .any(|s| s.kind == StreamKind::Subtitle && is_text_subtitle(&s.codec));
    let text_burn = !has_text
        || Capabilities::load(&tools, &cancel).map_or(true, |c| c.has_filter(BURN_FILTER_NAME));
    Ok(ConvertSourceInfo {
        path: input,
        info,
        size_mb,
        text_burn,
    })
}

pub fn unique_convert_output(input: &Path, plan: &ConversionPlan) -> PathBuf {
    let name = input
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    let suffix = "_converted";
    let cut = name.len().saturating_sub(suffix.len());
    let stem = match name.get(cut..) {
        Some(tail) if tail.eq_ignore_ascii_case(suffix) => &name[..cut],
        _ => &name,
    };
    if writes_folder(plan) {
        let mut candidate = input.with_file_name(format!("{stem}_frames"));
        let mut index = 2;
        while candidate == input || candidate.exists() {
            candidate = input.with_file_name(format!("{stem}_frames_{index}"));
            index += 1;
        }
        return candidate;
    }
    let ext = &plan.container;
    let mut candidate = input.with_file_name(format!("{stem}{suffix}.{ext}"));
    let mut index = 2;
    while candidate == input || candidate.exists() {
        candidate = input.with_file_name(format!("{stem}{suffix}_{index}.{ext}"));
        index += 1;
    }
    candidate
}

fn same_file(input: &Path, output: &Path) -> bool {
    let same = matches!(
        (input.canonicalize(), output.canonicalize()),
        (Ok(a), Ok(b)) if a == b
    );
    same || input == output
}

pub fn run_convert(
    input_path: &Path,
    options: &ConvertUiOptions,
    cancel: &Cancel,
    state: &Arc<Mutex<ConvertJobState>>,
) -> ConvertOutcome {
    let input_mb = std::fs::metadata(input_path)
        .map(|m| megabytes(m.len()))
        .unwrap_or(0.0);
    let fail = |msg: String| ConvertOutcome {
        status: if cancel.is_canceled() {
            ConvertStatus::Canceled
        } else {
            ConvertStatus::Failed
        },
        input_mb,
        output_mb: 0.0,
        output_path: None,
        message: Some(msg),
    };

    if !input_path.is_file() {
        return fail(crate::i18n::tr("rust.ui.convert.t370"));
    }

    let tools = match Tools::locate(None) {
        Ok(t) => t,
        Err(err) => return fail(err.to_string()),
    };
    let input = match absolute(input_path) {
        Ok(p) => p,
        Err(err) => return fail(err.to_string()),
    };
    let info = match probe_media(&tools, &input, false, cancel) {
        Ok(i) => i,
        Err(err) => {
            if cancel.is_canceled() {
                return ConvertOutcome {
                    status: ConvertStatus::Canceled,
                    input_mb,
                    output_mb: 0.0,
                    output_path: None,
                    message: Some(crate::i18n::tr("rust.ui.convert.t371")),
                };
            }
            return fail(err.to_string());
        }
    };

    let plan = options.to_plan();
    let capabilities = match Capabilities::load(&tools, cancel) {
        Ok(c) => c,
        Err(err) => {
            if cancel.is_canceled() {
                return ConvertOutcome {
                    status: ConvertStatus::Canceled,
                    input_mb,
                    output_mb: 0.0,
                    output_path: None,
                    message: Some(crate::i18n::tr("rust.ui.convert.t371")),
                };
            }
            return fail(err.to_string());
        }
    };

    if !conversion::container_available(&plan.container, Some(&capabilities)) {
        return fail(crate::i18n::tr_fmt(
            "rust.ui.convert.t363",
            &[&plan.container.to_string()],
        ));
    }

    let errors = conversion::validate(&info, &plan);
    if !errors.is_empty() {
        return fail(crate::i18n::tr_fmt(
            "rust.ui.convert.t364",
            &[&errors.join(" ").to_string()],
        ));
    }

    let output = unique_convert_output(&input, &plan);
    if same_file(&input, &output) {
        return fail(crate::i18n::tr("rust.ui.convert.t372"));
    }

    let mut report = |progress: &EncodeProgress| {
        let mut guard = state.lock().unwrap_or_else(|e| e.into_inner());
        guard.progress = Some(ConvertProgressSnapshot {
            stage: progress.stage.clone(),
            fraction: progress.fraction.clamp(0.0, 1.0),
            remaining: progress.remaining,
            output_mb: progress.output_mb,
        });
    };

    let runner = Runner {
        tools: &tools,
        capabilities: &capabilities,
        cancel,
    };
    match runner.convert(&info, &plan, &output, Some(&mut report)) {
        Ok(bytes) => ConvertOutcome {
            status: ConvertStatus::Completed,
            input_mb,
            output_mb: megabytes(bytes),
            output_path: Some(output),
            message: None,
        },
        Err(EncodeError::Canceled) => ConvertOutcome {
            status: ConvertStatus::Canceled,
            input_mb,
            output_mb: 0.0,
            output_path: None,
            message: Some(crate::i18n::tr("rust.ui.convert.t371")),
        },
        Err(err) => fail(err.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::Command as ProcessCommand;
    use vidshrink_core::engine::conversion::ConversionContext;
    use vidshrink_ffmpeg::capabilities::NULL_SINK;

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "vidshrink-convert-test-{name}-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        let _ = std::fs::create_dir_all(&dir);
        dir
    }

    fn has_partial_files(dir: &Path) -> bool {
        std::fs::read_dir(dir)
            .into_iter()
            .flatten()
            .flatten()
            .any(|e| {
                e.file_name()
                    .to_string_lossy()
                    .starts_with("vidshrink_partial_")
            })
    }

    fn generate_sample(ffmpeg: &Path, path: &Path, duration_secs: u32) -> bool {
        ProcessCommand::new(ffmpeg)
            .args([
                "-y",
                "-v",
                "error",
                "-f",
                "lavfi",
                "-i",
                &format!("testsrc2=size=640x360:rate=30:duration={duration_secs}"),
                "-f",
                "lavfi",
                "-i",
                &format!("sine=frequency=440:duration={duration_secs}"),
                "-c:v",
                "libx264",
                "-preset",
                "ultrafast",
                "-pix_fmt",
                "yuv420p",
                "-c:a",
                "aac",
                "-shortest",
            ])
            .arg(path)
            .status()
            .is_ok_and(|s| s.success())
    }

    #[test]
    fn unique_convert_output_never_matches_input() {
        let input = PathBuf::from("C:/tmp/ornek_converted.mp4");
        let plan = ConvertUiOptions::default().to_plan();
        let out = unique_convert_output(&input, &plan);
        assert_ne!(out, input);
        assert_eq!(
            out.file_name().and_then(|s| s.to_str()),
            Some("ornek_converted_2.mp4")
        );
    }

    #[test]
    fn convert_plan_and_ffmpeg_args_match_cli_exactly() {
        let Ok(tools) = Tools::locate(None) else {
            eprintln!("SKIPPED: ffmpeg/ffprobe bulunamadı");
            return;
        };
        let dir = temp_dir("cli-parity");
        let input = dir.join("source.mp4");
        if !generate_sample(&tools.ffmpeg, &input, 2) {
            eprintln!("SKIPPED: test videosu üretilemedi");
            let _ = std::fs::remove_dir_all(&dir);
            return;
        }
        let cancel = Cancel::default();
        let info = probe_media(&tools, &input, false, &cancel).expect("probe");
        let capabilities = Capabilities::load(&tools, &cancel).expect("caps");
        let ctx = ConversionContext {
            palette: None,
            availability: Some(&capabilities),
            pass: 0,
            pass_log: None,
            null_sink: NULL_SINK,
        };

        let cases: Vec<(ConvertUiOptions, ConversionPlan)> = vec![
            (ConvertUiOptions::default(), ConversionPlan::default()),
            (
                ConvertUiOptions {
                    container: "mkv".to_string(),
                    video_codec_id: "libx265".to_string(),
                    audio_codec: Some("libopus".to_string()),
                    crf: 26,
                    ..ConvertUiOptions::default()
                },
                ConversionPlan {
                    container: "mkv".to_string(),
                    video_codec: "libx265".to_string(),
                    audio_codec: Some("libopus".to_string()),
                    crf: 26,
                    ..ConversionPlan::default()
                },
            ),
            (
                ConvertUiOptions {
                    container: "webm".to_string(),
                    video_codec_id: "libvpx-vp9".to_string(),
                    audio_codec: Some("libopus".to_string()),
                    crf: 32,
                    ..ConvertUiOptions::default()
                },
                ConversionPlan {
                    container: "webm".to_string(),
                    video_codec: "libvpx-vp9".to_string(),
                    audio_codec: Some("libopus".to_string()),
                    crf: 32,
                    ..ConversionPlan::default()
                },
            ),
            (
                ConvertUiOptions {
                    container: "mp3".to_string(),
                    ..ConvertUiOptions::default()
                },
                ConversionPlan {
                    container: "mp3".to_string(),
                    audio_codec: Some("libmp3lame".to_string()),
                    ..ConversionPlan::default()
                },
            ),
            (
                ConvertUiOptions {
                    container: "mov".to_string(),
                    video_codec_id: "prores_ks:standard".to_string(),
                    audio_codec: Some("pcm_s16le".to_string()),
                    ..ConvertUiOptions::default()
                },
                ConversionPlan {
                    container: "mov".to_string(),
                    video_codec: "prores_ks".to_string(),
                    video_profile: Some("standard".to_string()),
                    audio_codec: Some("pcm_s16le".to_string()),
                    ..ConversionPlan::default()
                },
            ),
        ];

        for (ui_opts, cli_plan) in cases {
            let ui_plan = ui_opts.to_plan();
            assert_eq!(ui_plan, cli_plan);
            let out_str = dir
                .join(format!("out.{}", ui_plan.container))
                .to_string_lossy()
                .into_owned();
            let ui_args = conversion::build(&info, &ui_plan, &out_str, ctx).expect("ui args");
            let cli_args = conversion::build(&info, &cli_plan, &out_str, ctx).expect("cli args");
            assert_eq!(ui_args, cli_args);
        }

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn real_file_converts_and_keeps_source_intact() {
        let Ok(tools) = Tools::locate(None) else {
            eprintln!("SKIPPED: ffmpeg/ffprobe bulunamadı");
            return;
        };
        let dir = temp_dir("real");
        let input = dir.join("sample.mp4");
        if !generate_sample(&tools.ffmpeg, &input, 2) {
            eprintln!("SKIPPED: test videosu üretilemedi");
            let _ = std::fs::remove_dir_all(&dir);
            return;
        }
        let source_len = std::fs::metadata(&input).expect("source meta").len();
        let cancel = Cancel::default();
        let state = Arc::new(Mutex::new(ConvertJobState::default()));
        let opts = ConvertUiOptions {
            container: "mkv".to_string(),
            video_codec_id: "copy".to_string(),
            audio_codec: Some("copy".to_string()),
            ..ConvertUiOptions::default()
        };
        let outcome = run_convert(&input, &opts, &cancel, &state);
        assert_eq!(
            outcome.status,
            ConvertStatus::Completed,
            "{:?}",
            outcome.message
        );
        let out_path = outcome.output_path.expect("output path");
        assert_ne!(out_path, input);
        assert!(out_path.is_file());
        assert!(std::fs::metadata(&out_path).expect("out meta").len() > 0);
        assert_eq!(
            std::fs::metadata(&input).expect("source meta after").len(),
            source_len
        );
        assert!(!has_partial_files(&dir));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn preset_keeps_source_choices_and_other_files_drop_them() {
        let mut opts = ConvertUiOptions {
            burn_subtitle: Some(1),
            burn_color: Some("FFFF00".to_string()),
            burn_box: true,
            ..ConvertUiOptions::default()
        };
        opts.toggle_subtitle(0, 2);
        assert_eq!(opts.subtitle_tracks, Some(vec![1]));
        let mut preset = opts.to_preset("x".to_string(), "x".to_string());
        preset.container = "mkv".to_string();
        opts.apply_preset(&preset);
        assert_eq!(opts.container, "mkv");
        assert_eq!(opts.burn_subtitle, Some(1));
        assert_eq!(opts.subtitle_tracks, Some(vec![1]));
        let plan = opts.to_plan();
        assert_eq!(plan.burn_subtitle, Some(1));
        assert_eq!(plan.burn_color.as_deref(), Some("FFFF00"));
        assert!(plan.burn_box);

        let other = opts.without_source_choices();
        assert_eq!(other.container, "mkv");
        assert_eq!(other.subtitle_tracks, None);
        assert_eq!(other.to_plan().burn_subtitle, None);

        opts.toggle_subtitle(0, 2);
        assert_eq!(opts.subtitle_tracks, None);
        opts.select_container("mp3");
        assert_eq!(opts.to_plan().burn_subtitle, None);
    }

    fn brightest_pixel(ffmpeg: &Path, video: &Path) -> u8 {
        let out = ProcessCommand::new(ffmpeg)
            .args(["-v", "error", "-ss", "1", "-i"])
            .arg(video)
            .args(["-frames:v", "1", "-pix_fmt", "gray", "-f", "rawvideo", "-"])
            .output()
            .expect("kare okunur");
        out.stdout.into_iter().max().expect("kare boş değil")
    }

    #[test]
    fn burned_subtitle_reaches_the_picture() {
        let Ok(tools) = Tools::locate(None) else {
            eprintln!("SKIPPED: ffmpeg/ffprobe bulunamadı");
            return;
        };
        let dir = temp_dir("burn");
        let srt = dir.join("yazi.srt");
        std::fs::write(&srt, "1\n00:00:00,000 --> 00:00:03,000\nMERHABA\n").expect("srt");
        let input = dir.join("kara.mkv");
        let made = ProcessCommand::new(&tools.ffmpeg)
            .args(["-y", "-v", "error", "-f", "lavfi", "-i"])
            .arg("color=black:size=320x180:rate=10:duration=3")
            .arg("-i")
            .arg(&srt)
            .args(["-c:v", "libx264", "-pix_fmt", "yuv420p", "-c:s", "srt"])
            .arg(&input)
            .status()
            .is_ok_and(|s| s.success());
        let source = probe_convert_source(&input);
        if !made || !source.as_ref().is_ok_and(|s| s.text_burn) {
            eprintln!("SKIPPED: altyazılı örnek üretilemedi ya da subtitles süzgeci yok");
            let _ = std::fs::remove_dir_all(&dir);
            return;
        }
        let source = source.expect("kaynak");
        let choices = subtitle_choices(&source.info, source.text_burn);
        assert_eq!(choices.len(), 1);
        assert!(choices[0].text && choices[0].burnable);
        assert!(!subtitle_choices(&source.info, false)[0].burnable);

        let cancel = Cancel::default();
        let run = |burn: Option<i32>| {
            let state = Arc::new(Mutex::new(ConvertJobState::default()));
            let opts = ConvertUiOptions {
                burn_subtitle: burn,
                ..ConvertUiOptions::default()
            };
            let outcome = run_convert(&input, &opts, &cancel, &state);
            assert_eq!(
                outcome.status,
                ConvertStatus::Completed,
                "{:?}",
                outcome.message
            );
            brightest_pixel(&tools.ffmpeg, &outcome.output_path.expect("çıktı"))
        };
        assert!(run(None) < 60);
        assert!(run(Some(0)) > 180);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn convert_cancel_leaves_no_partial_files() {
        let Ok(tools) = Tools::locate(None) else {
            eprintln!("SKIPPED: ffmpeg/ffprobe bulunamadı");
            return;
        };
        let dir = temp_dir("cancel");
        let input = dir.join("sample.mp4");
        if !generate_sample(&tools.ffmpeg, &input, 8) {
            eprintln!("SKIPPED: test videosu üretilemedi");
            let _ = std::fs::remove_dir_all(&dir);
            return;
        }
        let cancel = Cancel::default();
        let cancel_trigger = cancel.clone();
        let state = Arc::new(Mutex::new(ConvertJobState::default()));
        let opts = ConvertUiOptions {
            container: "mkv".to_string(),
            video_codec_id: "libx265".to_string(),
            audio_codec: Some("aac".to_string()),
            crf: 23,
            ..ConvertUiOptions::default()
        };
        let killer = thread::spawn(move || {
            thread::sleep(Duration::from_millis(120));
            cancel_trigger.cancel();
        });
        let outcome = run_convert(&input, &opts, &cancel, &state);
        let _ = killer.join();
        assert_eq!(outcome.status, ConvertStatus::Canceled);
        assert!(outcome.output_path.is_none());
        assert!(!has_partial_files(&dir));
        let leftovers: Vec<_> = std::fs::read_dir(&dir)
            .into_iter()
            .flatten()
            .flatten()
            .filter(|e| e.path() != input)
            .collect();
        assert!(
            leftovers.is_empty(),
            "iptal sonrası artık dosya kaldı: {leftovers:?}"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn convert_queue_pump_journal_and_presets_roundtrip() {
        let Ok(tools) = Tools::locate(None) else {
            eprintln!("SKIPPED: ffmpeg/ffprobe bulunamadı");
            return;
        };
        let dir = temp_dir("queue-presets");
        let storage = dir.join("storage");
        let opts = ConvertUiOptions {
            container: "mkv".to_string(),
            video_codec_id: "copy".to_string(),
            audio_codec: Some("copy".to_string()),
            crf: 20,
            ..ConvertUiOptions::default()
        };
        let preset = opts.to_preset("user-mkv-copy".to_string(), "Hızlı MKV".to_string());
        let saved = save_conversion_preset(&storage, preset).expect("save preset");
        assert_eq!(saved.len(), 1);
        let reloaded = load_conversion_presets(&storage);
        assert_eq!(reloaded.len(), 1);
        let restored = ConvertUiOptions::from_preset(&reloaded[0]);
        assert_eq!(restored.container, "mkv");
        assert_eq!(restored.video_codec_id, "copy");
        assert_eq!(restored.audio_codec.as_deref(), Some("copy"));

        let a = dir.join("a.mp4");
        let b = dir.join("b.mp4");
        if !generate_sample(&tools.ffmpeg, &a, 1) || !generate_sample(&tools.ffmpeg, &b, 1) {
            eprintln!("SKIPPED: test videosu üretilemedi");
            let _ = std::fs::remove_dir_all(&dir);
            return;
        }
        let mgr = ConvertQueueManager::new(&storage);
        let ja = mgr.enqueue(a.clone(), restored.clone());
        let jb = mgr.enqueue(b.clone(), restored);
        let deadline = std::time::Instant::now() + Duration::from_secs(20);
        while mgr.has_active() && std::time::Instant::now() < deadline {
            let _ = mgr.poll_events();
            thread::sleep(Duration::from_millis(30));
        }
        let _ = mgr.poll_events();
        mgr.sync_journal();
        assert!(!mgr.has_active());
        assert_eq!(
            ja.snapshot().2.expect("ja outcome").status,
            ConvertStatus::Completed
        );
        assert_eq!(
            jb.snapshot().2.expect("jb outcome").status,
            ConvertStatus::Completed
        );
        assert!(!has_partial_files(&dir));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn restored_orphan_queue_starts_paused_with_saved_options() {
        let dir = temp_dir("orphan-paused");
        let storage = dir.join("storage");
        let sample = dir.join("clip.mp4");
        std::fs::write(&sample, b"fake").expect("write clip");

        let dead_pid = 999_999u32;
        let dead_journal = QueueJournal::new(storage.join(JOURNAL_FOLDER), dead_pid);
        let path_str = sample.to_string_lossy().into_owned();
        let custom_opts = ConvertUiOptions {
            container: "webm".to_string(),
            video_codec_id: "libvpx-vp9".to_string(),
            audio_codec: Some("libopus".to_string()),
            crf: 30,
            ..ConvertUiOptions::default()
        };
        let opts_json =
            Json::parse(&serde_json::to_string(&custom_opts).expect("json")).expect("parse json");
        dead_journal
            .update(
                "convert",
                vec![JournalJob {
                    path: path_str,
                    target_mb: 0.0,
                    ceiling: true,
                    options: Some(opts_json),
                }],
            )
            .expect("write dead journal");

        let mgr = ConvertQueueManager::new(&storage);
        let restored = mgr.restore_orphans();
        assert_eq!(restored, 1);
        assert!(mgr.paused());
        assert!(mgr.running().is_empty());
        let pending = mgr.pending();
        assert_eq!(pending.len(), 1);
        assert!(!pending[0].needs_options);
        assert_eq!(pending[0].options, custom_opts);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
