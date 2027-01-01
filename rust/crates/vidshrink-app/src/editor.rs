use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf, absolute};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use gpui::RenderImage;
use image::Frame;
use smallvec::smallvec;
use vidshrink_core::MediaInfo;
use vidshrink_core::edit::export::{AudioSelection, EditExportSettings, ExportMode};
use vidshrink_core::edit::peaks::AudioPeaks;
use vidshrink_core::edit::preview::EdlPreview;
use vidshrink_core::edit::project::{EditProject, EditProjectJob};
use vidshrink_core::edit::{EditTimeline, TICKS_PER_SECOND, seconds, ticks};
use vidshrink_core::engine::retry::megabytes;
use vidshrink_ffmpeg::capabilities::Capabilities;
use vidshrink_ffmpeg::command::EncodeProgress;
use vidshrink_ffmpeg::edit_assets::{memory_budget_bytes, source_stamp};
use vidshrink_ffmpeg::edit_export::{EditExport, EditExportError};
use vidshrink_ffmpeg::edit_media;
use vidshrink_ffmpeg::edit_projects::{EditProjectStore, FOLDER_NAME};
use vidshrink_ffmpeg::probe_media;
use vidshrink_ffmpeg::runner::Runner;
use vidshrink_ffmpeg::thumbnails::{DEFAULT_BYTE_LIMIT, FfmpegThumbnails, ThumbnailQueue};
use vidshrink_ffmpeg::tools::{Cancel, Tools};
use vidshrink_mpv::{HardwareDecoding, MpvEngine, SeekPrecision};

use crate::app::PlayerSurfaceState;

pub const THUMB_HEIGHT: i32 = 48;

#[derive(Debug, Clone)]
pub struct EditorLoadedSource {
    pub source_path: PathBuf,
    pub source_str: String,
    pub info: MediaInfo,
    pub timeline: EditTimeline,
    pub sources: Vec<String>,
    pub mode: ExportMode,
    pub audio_track: AudioSelection,
    pub restored_from_autosave: bool,
}

#[derive(Debug, Clone)]
pub struct EditorExportProgress {
    pub stage: String,
    pub fraction: f64,
    pub remaining: Option<Duration>,
    pub output_mb: f64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EditorExportStatus {
    Completed,
    Canceled,
    Failed,
}

#[derive(Debug, Clone)]
pub struct EditorExportOutcome {
    pub status: EditorExportStatus,
    pub output_path: Option<PathBuf>,
    pub output_mb: f64,
    pub message: Option<String>,
}

#[derive(Default)]
pub struct EditorExportState {
    pub running: bool,
    pub progress: Option<EditorExportProgress>,
    pub outcome: Option<EditorExportOutcome>,
}

pub type EditorExportSnapshot = (
    bool,
    Option<EditorExportProgress>,
    Option<EditorExportOutcome>,
);

pub struct EditorExportHandle {
    cancel: Cancel,
    state: Arc<Mutex<EditorExportState>>,
}

impl EditorExportHandle {
    pub fn start(job: EditProjectJob, output_path: PathBuf) -> Self {
        let cancel = Cancel::default();
        let state = Arc::new(Mutex::new(EditorExportState {
            running: true,
            progress: Some(EditorExportProgress {
                stage: crate::i18n::tr("rust.ui.editor.t374"),
                fraction: 0.0,
                remaining: None,
                output_mb: 0.0,
            }),
            outcome: None,
        }));
        let worker_cancel = cancel.clone();
        let worker_state = Arc::clone(&state);
        thread::spawn(move || {
            let outcome = run_editor_export(&job, &output_path, &worker_cancel, &worker_state);
            let mut guard = worker_state.lock().unwrap_or_else(|e| e.into_inner());
            guard.outcome = Some(outcome);
            guard.running = false;
        });
        Self { cancel, state }
    }

    pub fn cancel(&self) {
        self.cancel.cancel();
    }

    pub fn snapshot(&self) -> EditorExportSnapshot {
        let guard = self.state.lock().unwrap_or_else(|e| e.into_inner());
        (guard.running, guard.progress.clone(), guard.outcome.clone())
    }
}

impl Drop for EditorExportHandle {
    fn drop(&mut self) {
        self.cancel.cancel();
    }
}

pub struct EditorWorkspace {
    pub audio_panel: crate::app::editor::AudioPanel,
    pub silence_panel: crate::app::editor::SilencePanel,
    pub proxy_panel: crate::app::editor::ProxyPanel,
    pub slide_panel: crate::app::editor::SlidePanel,
    pub cut_panel: crate::app::editor::CutPanel,
    pub delivery_panel: crate::app::editor::DeliveryPanel,
    pub color_panel: crate::app::editor::ColorPanel,
    pub clip_panel: crate::app::editor::ClipPanel,
    pub text_panel: crate::app::editor::TextPanel,
    pub media_panel: crate::app::editor::MediaPanel,
    pub source_path: Option<PathBuf>,
    pub source_info: Option<MediaInfo>,
    pub sources: Vec<String>,
    pub timeline: EditTimeline,
    pub selected_clip: usize,
    pub playhead_ticks: i64,
    pub edl: Option<EdlPreview>,
    pub preview_engine: Option<MpvEngine>,
    pub preview_surface: PlayerSurfaceState,
    pub export_mode: ExportMode,
    pub audio_track: AudioSelection,
    pub loading: bool,
    pub load_error: Option<String>,
    pub autosave_dirty_since: Option<Instant>,
    pub last_autosave_note: Option<String>,
    pub peaks: Option<Arc<AudioPeaks>>,
    pub peaks_cancel: Option<Cancel>,
    pub thumb_queue: Option<ThumbnailQueue>,
    pub thumb_dirty: Arc<AtomicBool>,
    pub thumb_source: Option<usize>,
    pub thumb_images: HashMap<(usize, i64), Arc<RenderImage>>,
    pub export_handle: Option<EditorExportHandle>,
    pub export_last_progress: Option<EditorExportProgress>,
    pub export_last_outcome: Option<EditorExportOutcome>,
}

impl Default for EditorWorkspace {
    fn default() -> Self {
        Self {
            audio_panel: Default::default(),
            silence_panel: Default::default(),
            proxy_panel: Default::default(),
            slide_panel: Default::default(),
            cut_panel: Default::default(),
            delivery_panel: Default::default(),
            color_panel: Default::default(),
            clip_panel: Default::default(),
            text_panel: Default::default(),
            media_panel: Default::default(),
            source_path: None,
            source_info: None,
            sources: Vec::new(),
            timeline: EditTimeline::default(),
            selected_clip: 0,
            playhead_ticks: 0,
            edl: None,
            preview_engine: None,
            preview_surface: PlayerSurfaceState::default(),
            export_mode: ExportMode::Smart,
            audio_track: AudioSelection::default(),
            loading: false,
            load_error: None,
            autosave_dirty_since: None,
            last_autosave_note: None,
            peaks: None,
            peaks_cancel: None,
            thumb_queue: None,
            thumb_dirty: Arc::new(AtomicBool::new(false)),
            thumb_source: None,
            thumb_images: HashMap::new(),
            export_handle: None,
            export_last_progress: None,
            export_last_outcome: None,
        }
    }
}

impl EditorWorkspace {
    pub fn ensure_thumb_queue(&mut self) {
        if self.thumb_queue.is_some() {
            return;
        }
        if let Ok(tools) = Tools::locate(None) {
            let dirty = Arc::clone(&self.thumb_dirty);
            let queue = ThumbnailQueue::new(
                FfmpegThumbnails(tools.ffmpeg),
                DEFAULT_BYTE_LIMIT,
                move |_| {
                    dirty.store(true, Ordering::Release);
                },
            );
            self.thumb_queue = Some(queue);
        }
    }

    pub fn ensure_preview_engine(&mut self) -> Result<(), String> {
        if self.preview_engine.is_some() {
            return Ok(());
        }
        let engine =
            MpvEngine::new_with_options(HardwareDecoding::No).map_err(|e| e.to_string())?;
        self.preview_engine = Some(engine);
        Ok(())
    }

    pub fn rebuild_preview(&mut self, keep_playing: bool) -> Result<(), String> {
        if self.sources.is_empty() || self.timeline.clips().is_empty() {
            self.edl = None;
            if let Some(ref engine) = self.preview_engine {
                let _ = engine.pause();
            }
            return Ok(());
        }
        let preview = EdlPreview::new(
            self.proxy_panel.preview_sources(&self.sources),
            &self.timeline,
            &BTreeMap::new(),
            &[],
        )
        .map_err(|e| e.to_string())?;
        let uri = preview.uri();
        self.playhead_ticks = self.playhead_ticks.clamp(0, preview.timeline_duration());
        let edl_target = preview
            .to_edl(self.playhead_ticks)
            .map(seconds)
            .unwrap_or(0.0);
        self.edl = Some(preview);

        if self.ensure_preview_engine().is_ok()
            && let Some(ref engine) = self.preview_engine
        {
            let _ = engine.open_async_at(&uri, (edl_target > 0.001).then_some(edl_target));
            if keep_playing {
                let _ = engine.play();
            } else {
                let _ = engine.pause();
            }
        }
        self.request_clip_thumbnails();
        Ok(())
    }

    pub fn seek_timeline(&mut self, target_ticks: i64) {
        let max_t = self.timeline.duration();
        let clamped = target_ticks.clamp(0, max_t);
        self.playhead_ticks = clamped;
        if let Some(idx) = self.timeline.clip_index_at(clamped) {
            self.selected_clip = idx;
        }
        self.request_clip_thumbnails();
        if let (Some(edl), Some(engine)) = (&self.edl, &self.preview_engine)
            && let Ok(edl_ticks) = edl.to_edl(clamped)
        {
            let _ = engine.seek(seconds(edl_ticks), SeekPrecision::Exact);
        }
    }

    pub fn sync_playhead_from_engine(&mut self) {
        if let (Some(edl), Some(engine)) = (&self.edl, &self.preview_engine) {
            let pos = engine.position();
            if pos.is_finite() && pos >= 0.0 {
                let edl_ticks = ticks(pos).clamp(0, edl.edl_duration());
                if let Ok(tl_ticks) = edl.to_timeline(edl_ticks) {
                    self.playhead_ticks = tl_ticks.clamp(0, self.timeline.duration());
                }
            }
        }
    }

    fn requested_thumbnail_ticks(&self, source: usize) -> Vec<i64> {
        self.timeline
            .clips()
            .iter()
            .filter(|clip| clip.source == source)
            .map(|clip| clip.source_start() + clip.source_length() / 2)
            .collect()
    }

    pub fn request_clip_thumbnails(&mut self) {
        let Some(clip) = self.timeline.clips().get(self.selected_clip) else {
            return;
        };
        let source = clip.source;
        let Some(path) = self.sources.get(source) else {
            return;
        };
        let Some(queue) = &self.thumb_queue else {
            return;
        };
        if self.thumb_source != Some(source) {
            self.thumb_source = Some(source);
            queue.open(Some(path), THUMB_HEIGHT);
        }
        queue.request(&self.requested_thumbnail_ticks(source));
    }

    pub fn poll_ready_thumbnails(&mut self) -> bool {
        if !self.thumb_dirty.swap(false, Ordering::AcqRel) {
            return false;
        }
        let (Some(queue), Some(source)) = (&self.thumb_queue, self.thumb_source) else {
            return false;
        };
        let mut updated = false;
        for tick in self.requested_thumbnail_ticks(source) {
            let key = (source, tick);
            if self.thumb_images.contains_key(&key) {
                continue;
            }
            if let Some(bytes) = queue.get(tick)
                && let Ok(img) = image::load_from_memory(&bytes)
            {
                let mut rgba = img.to_rgba8();
                for px in rgba.as_chunks_mut::<4>().0 {
                    px.swap(0, 2);
                }
                if self.thumb_images.len() >= 256 {
                    self.thumb_images.retain(|(cached, _), _| *cached == source);
                }
                let render_img = Arc::new(RenderImage::new(smallvec![Frame::new(rgba)]));
                self.thumb_images.insert(key, render_img);
                updated = true;
            }
        }
        updated
    }

    pub fn mark_dirty(&mut self) {
        self.autosave_dirty_since = Some(Instant::now());
    }

    pub fn flush_autosave(&mut self, storage_dir: &Path) {
        if self.autosave_dirty_since.take().is_none() {
            return;
        }
        if let Ok(project) = self.build_project() {
            let _ = save_editor_project(storage_dir, &project);
            self.last_autosave_note = Some(crate::i18n::tr("rust.ui.editor.autosaved"));
        }
    }

    pub fn build_project(&self) -> Result<EditProject, String> {
        let first = self
            .sources
            .first()
            .ok_or_else(|| crate::i18n::tr("rust.ui.editor.t375"))?;
        let primary = source_stamp(first).ok_or_else(|| {
            crate::i18n::tr_fmt("rust.ui.convert_tab.t215", &[&first.to_string()])
        })?;
        let mut extras = Vec::new();
        for extra in self.sources.iter().skip(1) {
            let stamp = source_stamp(extra)
                .ok_or_else(|| crate::i18n::tr_fmt("rust.ui.editor.t373", &[&extra.to_string()]))?;
            extras.push(stamp);
        }
        let mut project = EditProject::from_timeline(primary, &self.timeline, extras)
            .map_err(|e| e.to_string())?;
        project.export_mode = Some(mode_key(self.export_mode).to_string());
        project.audio_track = self.audio_track;
        Ok(project)
    }

    pub fn build_export_job(&self) -> Result<EditProjectJob, String> {
        if self.sources.is_empty() || self.timeline.clips().is_empty() {
            return Err(crate::i18n::tr("rust.ui.editor.t376"));
        }
        Ok(EditProjectJob {
            sources: self.sources.clone(),
            timeline: self.timeline.clone(),
            mode: self.export_mode,
            audio_track: self.audio_track,
        })
    }
}

pub fn mode_key(mode: ExportMode) -> &'static str {
    match mode {
        ExportMode::Smart => "Smart",
        ExportMode::Fast => "Fast",
        ExportMode::Full => "Full",
    }
}

pub fn mode_label(mode: ExportMode) -> String {
    match mode {
        ExportMode::Smart => crate::i18n::tr("editor.export.smart"),
        ExportMode::Fast => crate::i18n::tr("main.player.speed.fast"),
        ExportMode::Full => crate::i18n::tr("rust.ui.common.full"),
    }
}

pub fn format_ticks(t: i64) -> String {
    let total_secs = seconds(t.max(0));
    let whole = total_secs.floor() as u64;
    let tenths = ((total_secs - whole as f64) * 10.0).floor() as u64;
    let h = whole / 3600;
    let m = (whole % 3600) / 60;
    let s = whole % 60;
    if h > 0 {
        format!("{h:02}:{m:02}:{s:02}.{tenths}")
    } else {
        format!("{m:02}:{s:02}.{tenths}")
    }
}

pub fn project_store_dir(storage_dir: &Path) -> PathBuf {
    storage_dir.join(FOLDER_NAME)
}

pub fn load_editor_source(
    input_path: &Path,
    storage_dir: &Path,
) -> Result<EditorLoadedSource, String> {
    let tools = Tools::locate(None).map_err(|e| e.to_string())?;
    let input = absolute(input_path).map_err(|e| e.to_string())?;
    if !input.is_file() {
        return Err(crate::i18n::tr("rust.ui.convert.t370"));
    }
    let cancel = Cancel::default();
    let info = probe_media(&tools, &input, false, &cancel).map_err(|e| e.to_string())?;
    if info.duration_seconds <= 0.0 || !info.duration_seconds.is_finite() {
        return Err(crate::i18n::tr("rust.ui.editor.t377"));
    }
    let source_str = input.to_string_lossy().into_owned();
    let store = EditProjectStore::new(
        project_store_dir(storage_dir),
        EditProjectStore::DEFAULT_CAP,
    )
    .map_err(|e| e.to_string())?;

    if let Some(project) = store.load(&source_str)
        && let Ok(job) = project.to_job(source_stamp)
    {
        return Ok(EditorLoadedSource {
            source_path: input,
            source_str,
            info,
            timeline: job.timeline,
            sources: job.sources,
            mode: job.mode,
            audio_track: job.audio_track,
            restored_from_autosave: true,
        });
    }

    let duration_ticks = ticks(info.duration_seconds).max(1);
    let timeline = EditTimeline::from_source(duration_ticks).map_err(|e| e.to_string())?;
    Ok(EditorLoadedSource {
        source_path: input,
        source_str: source_str.clone(),
        info,
        timeline,
        sources: vec![source_str],
        mode: ExportMode::Smart,
        audio_track: AudioSelection::default(),
        restored_from_autosave: false,
    })
}

pub fn save_editor_project(storage_dir: &Path, project: &EditProject) -> Result<(), String> {
    let store = EditProjectStore::new(
        project_store_dir(storage_dir),
        EditProjectStore::DEFAULT_CAP,
    )
    .map_err(|e| e.to_string())?;
    store.save(project).map_err(|e| e.to_string())
}

pub fn load_editor_peaks(source: &str, cancel: &Cancel) -> Result<Arc<AudioPeaks>, String> {
    let tools = Tools::locate(None).map_err(|e| e.to_string())?;
    edit_media::load_peaks(&tools.ffmpeg, source, cancel).map_err(|e| e.to_string())
}

pub fn editor_output_base(source: &Path, videos: &Path) -> PathBuf {
    match source.file_name() {
        Some(name) if vidshrink_ffmpeg::edit_batch::is_generated_still(source) => videos.join(name),
        _ => source.to_path_buf(),
    }
}

pub fn unique_editor_output(source: &Path) -> PathBuf {
    let stem = source
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "duzenlenen".to_string());
    let ext = source
        .extension()
        .and_then(|e| e.to_str())
        .filter(|e| {
            matches!(
                e.to_ascii_lowercase().as_str(),
                "mp4" | "mkv" | "mov" | "webm"
            )
        })
        .unwrap_or("mp4");
    let mut candidate = source.with_file_name(format!("{stem}_duzenlenen.{ext}"));
    let mut index = 2;
    while candidate == source || candidate.exists() {
        candidate = source.with_file_name(format!("{stem}_duzenlenen_{index}.{ext}"));
        index += 1;
    }
    candidate
}

pub fn run_editor_export(
    job: &EditProjectJob,
    output_path: &Path,
    cancel: &Cancel,
    state: &Arc<Mutex<EditorExportState>>,
) -> EditorExportOutcome {
    let fail = |msg: String| EditorExportOutcome {
        status: if cancel.is_canceled() {
            EditorExportStatus::Canceled
        } else {
            EditorExportStatus::Failed
        },
        output_path: None,
        output_mb: 0.0,
        message: Some(msg),
    };

    let output = match absolute(output_path) {
        Ok(p) => p,
        Err(err) => return fail(err.to_string()),
    };
    if job.sources.iter().any(|src| {
        matches!(
            (Path::new(src).canonicalize(), output.canonicalize()),
            (Ok(a), Ok(b)) if a == b
        ) || Path::new(src) == output
    }) {
        return fail(crate::i18n::tr("rust.ui.convert.t372"));
    }
    if let Some(parent) = output.parent()
        && let Err(err) = std::fs::create_dir_all(parent)
    {
        return fail(err.to_string());
    }

    let tools = match Tools::locate(None) {
        Ok(t) => t,
        Err(err) => return fail(err.to_string()),
    };
    let capabilities = match Capabilities::load(&tools, cancel) {
        Ok(c) => c,
        Err(err) => return fail(err.to_string()),
    };
    let runner = Runner {
        tools: &tools,
        capabilities: &capabilities,
        cancel,
    };
    let settings = EditExportSettings::default();
    let export = EditExport {
        memory_budget_bytes: memory_budget_bytes(),
        ..EditExport::of(job, &settings)
    };
    let plan = match runner.prepare_edit(&export, &output) {
        Ok(p) => p,
        Err(err) if err.is_canceled() => {
            return EditorExportOutcome {
                status: EditorExportStatus::Canceled,
                output_path: None,
                output_mb: 0.0,
                message: Some(crate::i18n::tr("rust.ui.editor.t378")),
            };
        }
        Err(err) => return fail(err.to_string()),
    };

    let mut report = |progress: &EncodeProgress| {
        let mut guard = state.lock().unwrap_or_else(|e| e.into_inner());
        guard.progress = Some(EditorExportProgress {
            stage: progress.stage.clone(),
            fraction: progress.fraction.clamp(0.0, 1.0),
            remaining: progress.remaining,
            output_mb: progress.output_mb,
        });
    };

    match runner.export_edit(&plan, Some(&mut report)) {
        Ok(()) => {
            let mb = std::fs::metadata(&plan.output_path)
                .map(|m| megabytes(m.len()))
                .unwrap_or(0.0);
            EditorExportOutcome {
                status: EditorExportStatus::Completed,
                output_path: Some(PathBuf::from(plan.output_path)),
                output_mb: mb,
                message: None,
            }
        }
        Err(err) if err.is_canceled() => EditorExportOutcome {
            status: EditorExportStatus::Canceled,
            output_path: None,
            output_mb: 0.0,
            message: Some(crate::i18n::tr("rust.ui.editor.t378")),
        },
        Err(EditExportError::Edit(err)) => fail(err.to_string()),
        Err(err) => fail(err.to_string()),
    }
}

pub fn step_ticks(secs: f64) -> i64 {
    (secs * TICKS_PER_SECOND as f64).round() as i64
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::Command as ProcessCommand;

    #[test]
    fn slideshow_export_never_lands_in_the_pruned_still_folder() {
        let videos = Path::new("videolar");
        let still = Path::new("projeler")
            .join(vidshrink_core::edit::still::FOLDER_NAME)
            .join("resim.mp4");
        assert_eq!(editor_output_base(&still, videos), videos.join("resim.mp4"));
        let own = Path::new("tatil").join("a.mp4");
        assert_eq!(editor_output_base(&own, videos), own);
    }

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "vidshrink-editor-test-{name}-{}",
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
    fn editor_split_delete_edl_autosave_and_export_roundtrip() {
        let Ok(tools) = Tools::locate(None) else {
            eprintln!("SKIPPED: ffmpeg/ffprobe bulunamadı");
            return;
        };
        let dir = temp_dir("roundtrip");
        let storage_dir = dir.join("storage");
        let input = dir.join("sample.mp4");
        if !generate_sample(&tools.ffmpeg, &input, 6) {
            eprintln!("SKIPPED: test videosu üretilemedi");
            let _ = std::fs::remove_dir_all(&dir);
            return;
        }

        let loaded = load_editor_source(&input, &storage_dir).expect("load source");
        assert!(!loaded.restored_from_autosave);
        let mut tl = loaded.timeline;
        assert_eq!(tl.clips().len(), 1);

        assert!(tl.split(ticks(2.0)).expect("first split"));
        assert!(tl.split(ticks(4.0)).expect("second split"));
        assert_eq!(tl.clips().len(), 3);

        tl.delete(1).expect("delete middle");
        assert_eq!(tl.clips().len(), 2);
        let expected_secs = seconds(tl.duration());
        assert!((expected_secs - 4.0).abs() < 0.05);

        let edl = EdlPreview::new(loaded.sources.clone(), &tl, &BTreeMap::new(), &[])
            .expect("edl preview");
        assert!(edl.uri().starts_with("edl://"));
        assert_eq!(edl.parts().len(), 2);
        let cut_tick = ticks(2.0);
        let edl_cut = edl.to_edl(cut_tick).expect("to_edl");
        let back = edl.to_timeline(edl_cut).expect("to_timeline");
        assert!((back - cut_tick).abs() <= 1);

        let primary = source_stamp(&loaded.source_str).expect("stamp");
        let project =
            EditProject::from_timeline(primary, &tl, Vec::new()).expect("project from timeline");
        save_editor_project(&storage_dir, &project).expect("autosave");

        let reloaded = load_editor_source(&input, &storage_dir).expect("reload");
        assert!(reloaded.restored_from_autosave);
        assert_eq!(reloaded.timeline.clips().len(), 2);
        assert_eq!(reloaded.timeline.clips(), tl.clips());

        let job = EditProjectJob {
            sources: reloaded.sources,
            timeline: reloaded.timeline,
            mode: ExportMode::Full,
            audio_track: AudioSelection::default(),
        };
        let out_path = unique_editor_output(&input);
        let cancel = Cancel::default();
        let state = Arc::new(Mutex::new(EditorExportState::default()));
        let outcome = run_editor_export(&job, &out_path, &cancel, &state);
        assert_eq!(
            outcome.status,
            EditorExportStatus::Completed,
            "{:?}",
            outcome.message
        );
        let exported = outcome.output_path.expect("exported path");
        assert!(exported.is_file());
        let probed = probe_media(&tools, &exported, false, &cancel).expect("probe exported");
        let one_frame = 1.0 / 30.0 + 0.005;
        assert!(
            (probed.duration_seconds - expected_secs).abs() <= one_frame,
            "exported {:.4}s vs timeline {:.4}s",
            probed.duration_seconds,
            expected_secs
        );
        assert!(!has_partial_files(&dir));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn editor_clip_transition_and_geometry_survive_disk_and_export() {
        let Ok(tools) = Tools::locate(None) else {
            eprintln!("SKIPPED: ffmpeg/ffprobe");
            return;
        };
        let dir = temp_dir("clip-settings");
        let source = dir.join("sample.mp4");
        assert!(generate_sample(&tools.ffmpeg, &source, 4));
        let loaded = load_editor_source(&source, &dir).unwrap();
        let mut timeline = loaded.timeline;
        assert!(timeline.split(ticks(2.0)).unwrap());
        let blend = vidshrink_core::edit::ClipTransition::new(
            vidshrink_core::edit::transition::TransitionKind::Dissolve,
            ticks(0.5),
        )
        .unwrap();
        assert!(timeline.set_transition(&[1], Some(blend)).unwrap());
        assert!(
            timeline
                .set_effects(&[0], |fx| {
                    let mut fx = fx.clone();
                    fx.flip_h = true;
                    fx
                })
                .unwrap()
        );
        let stamp = source_stamp(&loaded.source_str).unwrap();
        let project = EditProject::from_timeline(stamp, &timeline, Vec::new()).unwrap();
        save_editor_project(&dir, &project).unwrap();

        let restored = load_editor_source(&source, &dir).unwrap();
        assert!(restored.restored_from_autosave);
        assert_eq!(restored.timeline.clips(), timeline.clips());
        let job = EditProjectJob {
            sources: restored.sources,
            timeline: restored.timeline,
            mode: ExportMode::Full,
            audio_track: restored.audio_track,
        };
        let cancel = Cancel::default();
        let output = dir.join("edited.mp4");
        let state = Arc::new(Mutex::new(EditorExportState::default()));
        let outcome = run_editor_export(&job, &output, &cancel, &state);
        assert_eq!(
            outcome.status,
            EditorExportStatus::Completed,
            "{:?}",
            outcome.message
        );
        let probed = probe_media(&tools, &output, false, &cancel).unwrap();
        let expected = seconds(timeline.duration() - timeline.transition_overlap());
        assert!(
            (probed.duration_seconds - expected).abs() <= 0.1,
            "duration {}",
            probed.duration_seconds
        );
        assert!(!has_partial_files(&dir));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn editor_export_cancel_leaves_no_partial_files() {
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
        let tl = EditTimeline::from_source(ticks(8.0)).expect("timeline");
        let job = EditProjectJob {
            sources: vec![input.to_string_lossy().into_owned()],
            timeline: tl,
            mode: ExportMode::Full,
            audio_track: AudioSelection::default(),
        };
        let out_path = unique_editor_output(&input);
        let cancel = Cancel::default();
        let trigger = cancel.clone();
        let state = Arc::new(Mutex::new(EditorExportState::default()));
        let killer = thread::spawn(move || {
            thread::sleep(Duration::from_millis(120));
            trigger.cancel();
        });
        let outcome = run_editor_export(&job, &out_path, &cancel, &state);
        let _ = killer.join();
        assert_eq!(outcome.status, EditorExportStatus::Canceled);
        assert!(outcome.output_path.is_none());
        assert!(!out_path.exists());
        assert!(!has_partial_files(&dir));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn edl_preview_open_at_seeks_to_exact_position() {
        let Ok(tools) = Tools::locate(None) else {
            eprintln!("SKIPPED: ffmpeg/ffprobe bulunamadı");
            return;
        };
        let Ok(engine) = MpvEngine::new_with_options(HardwareDecoding::No) else {
            eprintln!("SKIPPED: libmpv bulunamadı");
            return;
        };
        let dir = temp_dir("edl-seek");
        let input = dir.join("sample.mp4");
        if !generate_sample(&tools.ffmpeg, &input, 10) {
            eprintln!("SKIPPED: test videosu üretilemedi");
            let _ = std::fs::remove_dir_all(&dir);
            return;
        }
        let mut tl = EditTimeline::from_source(ticks(10.0)).expect("timeline");
        assert!(tl.split(ticks(3.0)).expect("split 1"));
        assert!(tl.split(ticks(5.0)).expect("split 2"));
        tl.delete(1).expect("delete middle");
        let edl = EdlPreview::new(
            vec![input.to_string_lossy().into_owned()],
            &tl,
            &BTreeMap::new(),
            &[],
        )
        .expect("edl");
        let uri = edl.uri();
        let target = 5.0;
        engine
            .open_blocking_at(&uri, Some(target), Duration::from_secs(8))
            .expect("open edl");
        let deadline = Instant::now() + Duration::from_secs(4);
        let mut pos = 0.0;
        while Instant::now() < deadline {
            pos = engine.position();
            if (pos - target).abs() < 0.35 {
                break;
            }
            thread::sleep(Duration::from_millis(40));
        }
        assert!(
            (pos - target).abs() < 0.35,
            "EDL seek hedefi {target}s yerine {pos:.3}s konumunda kaldı"
        );
        drop(engine);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn editor_export_handle_drop_cancels_flag() {
        let cancel = Cancel::default();
        let handle = EditorExportHandle {
            cancel: cancel.clone(),
            state: Arc::new(Mutex::new(EditorExportState::default())),
        };
        assert!(!cancel.is_canceled());
        drop(handle);
        assert!(cancel.is_canceled());
    }
}
