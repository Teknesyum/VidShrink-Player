use crate::bench::{BenchConfig, BenchRecorder};
use crate::gestures::{
    HOLD_SPEED, LeftClickGesture, LeftClickOutcome, SleepBlocker, SleepOwner, parse_goto_time,
};
use crate::playlist::{collect_media_paths, find_folder_neighbor};
use crate::shrink::{
    MeasuredPlanEntry, PendingOvershoot, PreviewMeasureHandle, ProbeCache, ShrinkBatchHandle,
    ShrinkCodec, ShrinkCropMode, ShrinkOutcome, ShrinkPreview, ShrinkProgressSnapshot,
    ShrinkQueueItem, ShrinkStatus, ShrinkUiOptions, parse_size_mb, trim_output_manual,
};
use crate::storage::{AppSettings, PlaybackHistory, PlayerQueueStore, app_data_dir, now_unix_ms};
use gpui::{
    AnyElement, Bounds, ClickEvent, ClipboardItem, ElementInputHandler, EntityInputHandler,
    ExternalPaths, FocusHandle, FontWeight, ImageSource, KeyDownEvent, MouseButton, MouseDownEvent,
    MouseMoveEvent, MouseUpEvent, ObjectFit, PathPromptOptions, Pixels, Render, RenderImage, Role,
    ScrollDelta, ScrollEvent, SharedString, UTF16Selection, Window, WindowAppearance, canvas, div,
    img, prelude::*, px,
};
use image::{Frame, RgbaImage};
use smallvec::smallvec;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use vidshrink_core::engine::filters::{DeinterlaceMode, DenoiseFilter, SharpenMode, TransposeMode};
use vidshrink_core::engine::options::FillPolicy;
use vidshrink_core::engine::plan::{
    AudioChannelOverride, EncodePriority, EncoderPathOverride, HdrPolicy, Intent,
};
use vidshrink_core::engine::retry::TrimSide;
use vidshrink_core::engine::strategy::SpeedMode;
use vidshrink_core::engine::streams::OutputContainer;
use vidshrink_core::{EditTime, EditTimeline, PlaybackFocus, SurfaceId};
use vidshrink_ffmpeg::attempts::OvershootChoice;
use vidshrink_ffmpeg::tools::Tools;
use vidshrink_mpv::{
    AspectRatioOverride, AudioOutputConfig, HardwareDecoding, MpvEngine, MpvOptions, PictureAdjust,
    PlaybackTrackKind, SeekPrecision, SilenceSkipConfig, SoundAdjust, has_vulkan_device,
};
use vidshrink_ui::{
    drawer::InspectorDrawer,
    palette, palettes, pick_palette_name,
    shell::{AppTab, ChromeAutoHide, ChromeAutoHideInput, TitleBarProps, render_title_bar},
    system_high_contrast, system_reduced_motion, tema, use_palette,
};

const TOP_REVEAL_ZONE_PX: f32 = 48.0;
const BOTTOM_REVEAL_ZONE_PX: f32 = 88.0;

fn sp(v: f32) -> gpui::Rems {
    gpui::Rems(v / 16.0)
}

#[derive(Default)]
struct PlayerSurfaceState {
    current_image: Option<Arc<RenderImage>>,
    retired_image: Option<Arc<RenderImage>>,
    last_serial: u64,
    frames_uploaded: u64,
    redraws_uploaded: u64,
}

impl PlayerSurfaceState {
    fn upload_frame(
        &mut self,
        window: &mut Window,
        width: u32,
        height: u32,
        bgra: Vec<u8>,
        is_new_frame: bool,
    ) -> (Option<f64>, Option<f64>) {
        let t_wrap = Instant::now();
        let Some(buffer) = RgbaImage::from_raw(width, height, bgra) else {
            return (None, None);
        };
        let next = Arc::new(RenderImage::new(smallvec![Frame::new(buffer)]));
        let wrap_ms = t_wrap.elapsed().as_secs_f64() * 1000.0;

        let t_drop = Instant::now();
        let mut dropped = false;
        if let Some(old) = self.retired_image.take() {
            let _ = window.drop_image(old);
            dropped = true;
        }
        let drop_ms = dropped.then(|| t_drop.elapsed().as_secs_f64() * 1000.0);

        self.retired_image = self.current_image.take();
        self.current_image = Some(next);
        if is_new_frame {
            self.frames_uploaded = self.frames_uploaded.saturating_add(1);
        } else {
            self.redraws_uploaded = self.redraws_uploaded.saturating_add(1);
        }
        (Some(wrap_ms), drop_ms)
    }

    fn clear(&mut self, window: &mut Window) {
        if let Some(old) = self.retired_image.take() {
            let _ = window.drop_image(old);
        }
        if let Some(curr) = self.current_image.take() {
            let _ = window.drop_image(curr);
        }
        self.last_serial = 0;
    }

    #[cfg(test)]
    fn reset_for_device_recovery(&mut self, window: Option<&mut Window>) {
        if let Some(w) = window {
            if let Some(old) = self.retired_image.take() {
                let _ = w.drop_image(old);
            }
            if let Some(curr) = self.current_image.take() {
                let _ = w.drop_image(curr);
            }
        } else {
            self.retired_image = None;
            self.current_image = None;
        }
        self.last_serial = 0;
    }
}

struct ComparisonState {
    engine: MpvEngine,
    surface: PlayerSurfaceState,
    source_path: PathBuf,
    output_path: PathBuf,
    input_mb: f64,
    output_mb: f64,
    showing_output: bool,
    playing: bool,
    seeking: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum PlayerPrompt {
    GoToTime(String),
    OpenUrl(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PlayerDrawerTab {
    Picture,
    Sound,
    SubtitlesChapters,
    QueueHistory,
}

impl PlayerDrawerTab {
    const ALL: [Self; 4] = [
        Self::Picture,
        Self::Sound,
        Self::SubtitlesChapters,
        Self::QueueHistory,
    ];

    fn label(self) -> &'static str {
        match self {
            Self::Picture => "Görüntü",
            Self::Sound => "Ses",
            Self::SubtitlesChapters => "Altyazı",
            Self::QueueHistory => "Liste/Geçmiş",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum InspectorTab {
    Clip,
    Color,
    Audio,
    Text,
    Export,
}

impl InspectorTab {
    const ALL: [Self; 5] = [
        Self::Clip,
        Self::Color,
        Self::Audio,
        Self::Text,
        Self::Export,
    ];

    fn label(self) -> &'static str {
        match self {
            Self::Clip => "Klip",
            Self::Color => "Renk/LUT",
            Self::Audio => "Ses",
            Self::Text => "Metin",
            Self::Export => "Dışa Aktar",
        }
    }
}

pub struct VidShrinkApp {
    focus_handle: FocusHandle,
    active_tab: AppTab,
    inspector_tab: InspectorTab,
    inspector: InspectorDrawer,
    chrome: ChromeAutoHide,
    last_frame: Instant,
    focus: PlaybackFocus,
    player_playing: bool,
    editor_playing: bool,
    pointer_in_top_zone: bool,
    pointer_in_bottom_zone: bool,
    pointer_on_bar: bool,
    volume: f64,
    muted: bool,
    hwdec: HardwareDecoding,
    seeking: bool,
    timeline: EditTimeline,
    selected_clip: usize,
    playhead: EditTime,
    mpv_status: String,
    mpv_initializing: bool,
    mpv_engine: Option<MpvEngine>,
    surface: PlayerSurfaceState,
    current_media_path: Option<PathBuf>,
    current_media_name: Option<String>,
    pending_open: Option<PathBuf>,
    status_line: String,
    bench: Option<BenchRecorder>,
    shrink_queue: Vec<PathBuf>,
    shrink_options: ShrinkUiOptions,
    shrink_handle: Option<ShrinkBatchHandle>,
    shrink_last_items: Vec<ShrinkQueueItem>,
    shrink_last_progress: Option<ShrinkProgressSnapshot>,
    shrink_last_outcome: Option<ShrinkOutcome>,
    shrink_probe_cache: Option<Arc<ProbeCache>>,
    shrink_measure_handle: Option<PreviewMeasureHandle>,
    shrink_measure_stage: Option<String>,
    shrink_measured: Option<Arc<MeasuredPlanEntry>>,
    shrink_preview: Option<ShrinkPreview>,
    shrink_preview_error: Option<String>,
    shrink_last_overshoot: Option<PendingOvershoot>,
    shrink_size_editing: bool,
    shrink_size_text: String,
    show_media_info: bool,
    ab_loop_a: Option<f64>,
    ab_loop_b: Option<f64>,
    cached_speed: f64,
    cached_repeat: bool,
    cached_rotation: i32,
    cached_tone_mapping: bool,
    player_drawer: InspectorDrawer,
    player_drawer_tab: PlayerDrawerTab,
    picture_adjust: PictureAdjust,
    sound_adjust: SoundAdjust,
    silence_skip: bool,
    stereo_downmix: bool,
    sub_delay_sec: f64,
    audio_delay_sec: f64,
    sub_scale: f64,
    reduced_motion: bool,
    ffmpeg_status: String,
    ffprobe_status: String,
    vulkan_available: bool,
    compare: Option<ComparisonState>,
    settings: AppSettings,
    storage_dir: PathBuf,
    history: PlaybackHistory,
    queue_store: PlayerQueueStore,
    sleep_blocker: SleepBlocker,
    left_gesture: LeftClickGesture,
    hold_fast_active: bool,
    pre_hold_speed: f64,
    cached_zoom: f64,
    cached_pan: (f64, f64),
    cached_aspect: AspectRatioOverride,
    pan_last_pos: Option<(f32, f32)>,
    last_pointer_pos: (f32, f32),
    last_pointer_activity: Instant,
    last_scrub_seek: Instant,
    hover_seek_sec: Option<f64>,
    osd: Option<(String, Instant)>,
    player_prompt: Option<PlayerPrompt>,
    show_shortcuts_help: bool,
    last_history_save: Instant,
    history_filter: String,
    history_filter_editing: bool,
    marked_ime_text: Option<String>,
    kbd_focus_index: Option<usize>,
    app_started_at: Instant,
}

impl VidShrinkApp {
    pub fn new(
        initial_media: Option<PathBuf>,
        bench_config: Option<BenchConfig>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let focus_handle = cx.focus_handle();
        window.focus(&focus_handle, cx);

        let is_bench = bench_config.is_some();
        let storage_dir = app_data_dir();
        let settings = if is_bench {
            AppSettings::default()
        } else {
            AppSettings::load_from(&storage_dir)
        };
        let history = if is_bench {
            PlaybackHistory::default()
        } else {
            PlaybackHistory::load_from(&storage_dir)
        };
        let queue_store = if is_bench {
            PlayerQueueStore::default()
        } else {
            PlayerQueueStore::load_from(&storage_dir)
        };

        let hwdec = bench_config
            .as_ref()
            .map(|c| c.hwdec)
            .unwrap_or(if settings.hwdec_auto_copy {
                HardwareDecoding::AutoCopy
            } else {
                HardwareDecoding::No
            });
        let pending_open = bench_config
            .as_ref()
            .map(|c| c.video_path.clone())
            .or(initial_media);
        let active_tab = AppTab::Player;

        let bench = bench_config.map(BenchRecorder::new);
        let timeline = EditTimeline::from_source("", "Ana Klip", EditTime::from_seconds(0.0));
        let reduced_motion = settings
            .reduced_motion
            .unwrap_or_else(system_reduced_motion);
        let mut chrome = ChromeAutoHide::new();
        chrome.set_reduced_motion(reduced_motion);
        let mut inspector = InspectorDrawer::with_bounds(340.0, 0.0, 460.0, true);
        inspector.set_reduced_motion(reduced_motion);
        let mut player_drawer = InspectorDrawer::with_bounds(340.0, 0.0, 420.0, false);
        player_drawer.set_reduced_motion(reduced_motion);

        let initial_codec = match settings.shrink_codec.as_str() {
            "H264" => ShrinkCodec::H264,
            "Hevc" => ShrinkCodec::Hevc,
            "Av1" => ShrinkCodec::Av1,
            "Vp9" => ShrinkCodec::Vp9,
            _ => ShrinkCodec::Auto,
        };
        let shrink_options = ShrinkUiOptions {
            target_mb: settings.shrink_target_mb,
            codec: initial_codec,
            ..ShrinkUiOptions::default()
        };
        let now = Instant::now();

        let mut app = Self {
            focus_handle,
            active_tab,
            inspector_tab: InspectorTab::Clip,
            inspector,
            chrome,
            last_frame: now,
            focus: PlaybackFocus::new(),
            player_playing: false,
            editor_playing: false,
            pointer_in_top_zone: false,
            pointer_in_bottom_zone: false,
            pointer_on_bar: false,
            volume: settings.volume,
            muted: settings.muted,
            hwdec,
            seeking: false,
            timeline,
            selected_clip: 0,
            playhead: EditTime::from_seconds(0.0),
            mpv_status: "Başlatılıyor...".to_string(),
            mpv_initializing: true,
            mpv_engine: None,
            surface: PlayerSurfaceState::default(),
            current_media_path: None,
            current_media_name: None,
            pending_open,
            status_line: "Oynatma motoru hazırlanıyor...".to_string(),
            bench,
            shrink_queue: Vec::new(),
            shrink_options,
            shrink_handle: None,
            shrink_last_items: Vec::new(),
            shrink_last_progress: None,
            shrink_last_outcome: None,
            shrink_probe_cache: None,
            shrink_measure_handle: None,
            shrink_measure_stage: None,
            shrink_measured: None,
            shrink_preview: None,
            shrink_preview_error: None,
            shrink_last_overshoot: None,
            shrink_size_editing: false,
            shrink_size_text: format!("{:.0}", settings.shrink_target_mb),
            show_media_info: false,
            ab_loop_a: None,
            ab_loop_b: None,
            cached_speed: 1.0,
            cached_repeat: false,
            cached_rotation: 0,
            cached_tone_mapping: settings.hdr_tone_mapping,
            player_drawer,
            player_drawer_tab: PlayerDrawerTab::Picture,
            picture_adjust: PictureAdjust::default(),
            sound_adjust: SoundAdjust::default(),
            silence_skip: settings.silence_skip,
            stereo_downmix: settings.stereo_downmix,
            sub_delay_sec: 0.0,
            audio_delay_sec: 0.0,
            sub_scale: settings.sub_scale,
            reduced_motion,
            ffmpeg_status: "Kontrol ediliyor...".to_string(),
            ffprobe_status: "Kontrol ediliyor...".to_string(),
            vulkan_available: false,
            compare: None,
            settings,
            storage_dir,
            history,
            queue_store,
            sleep_blocker: SleepBlocker::default(),
            left_gesture: LeftClickGesture::new(),
            hold_fast_active: false,
            pre_hold_speed: 1.0,
            cached_zoom: 0.0,
            cached_pan: (0.0, 0.0),
            cached_aspect: AspectRatioOverride::Auto,
            pan_last_pos: None,
            last_pointer_pos: (0.0, 0.0),
            last_pointer_activity: now,
            last_scrub_seek: now,
            hover_seek_sec: None,
            osd: None,
            player_prompt: None,
            show_shortcuts_help: false,
            last_history_save: now,
            history_filter: String::new(),
            history_filter_editing: false,
            marked_ime_text: None,
            kbd_focus_index: None,
            app_started_at: now,
        };

        app.apply_active_theme(window);
        app.init_engine_async(cx);
        app
    }

    fn apply_active_theme(&self, window: &Window) {
        if self.bench.is_some() {
            return;
        }
        let sys_light = match window.appearance() {
            WindowAppearance::Light | WindowAppearance::VibrantLight => Some(true),
            WindowAppearance::Dark | WindowAppearance::VibrantDark => Some(false),
        };
        let picked = pick_palette_name(
            &self.settings.theme_name,
            self.settings.theme_chosen_by_user,
            self.settings.theme_follow_system,
            sys_light,
            system_high_contrast(),
        );
        use_palette(picked);
    }

    fn init_engine_async(&mut self, cx: &mut Context<Self>) {
        let opts = MpvOptions {
            hwdec: self.hwdec,
            media_controls: self.bench.is_none() && self.settings.media_controls,
        };
        let task = cx.background_executor().spawn(async move {
            let engine_res = MpvEngine::new_with_config(opts);
            let tools_res = Tools::locate(None).map_err(|e| e.to_string());
            let vk = has_vulkan_device();
            (engine_res, tools_res, vk)
        });
        cx.spawn(async move |this, cx| {
            let (result, tools_res, vk) = task.await;
            let _ = this.update(cx, |app, cx| {
                app.mpv_initializing = false;
                app.vulkan_available = vk;
                match tools_res {
                    Ok(t) => {
                        app.ffmpeg_status = t.ffmpeg.display().to_string();
                        app.ffprobe_status = t.ffprobe.display().to_string();
                    }
                    Err(err) => {
                        app.ffmpeg_status = format!("Bulunamadı ({err})");
                        app.ffprobe_status = format!("Bulunamadı ({err})");
                    }
                }
                match result {
                    Ok(engine) => {
                        let lib_name = engine
                            .lib_path()
                            .file_name()
                            .and_then(|s| s.to_str())
                            .unwrap_or("libmpv");
                        app.mpv_status = format!("Hazır ({lib_name})");
                        if let Err(err) = engine.set_volume(app.volume) {
                            app.status_line = format!("Ses ayarı uygulanamadı: {err}");
                        }
                        if app.muted {
                            let _ = engine.set_muted(true);
                        }
                        engine.set_tone_mapping(app.cached_tone_mapping);
                        if app.stereo_downmix {
                            let _ = engine.set_audio_output(AudioOutputConfig {
                                stereo_downmix: true,
                                ..AudioOutputConfig::default()
                            });
                        }
                        if app.silence_skip {
                            let _ = engine.set_silence_skip(SilenceSkipConfig {
                                enabled: true,
                                ..SilenceSkipConfig::default()
                            });
                        }
                        if (app.sub_scale - 1.0).abs() > 0.01 {
                            let _ = engine.set_subtitle_scale(app.sub_scale);
                        }
                        if let Some(ref b) = app.bench
                            && b.config.native_size
                        {
                            engine.set_force_native_size(true);
                        }
                        app.mpv_engine = Some(engine);
                        app.status_line = "Bir video açın veya pencereye sürükleyin.".to_string();
                        if let Some(path) = app.pending_open.take() {
                            app.open_media_path(path, app.bench.is_some(), cx);
                        }
                    }
                    Err(err) => {
                        app.mpv_status = format!("Başlatılamadı: {err}");
                        app.status_line = format!("libmpv hatası: {err}");
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn open_media_dialog(&mut self, cx: &mut Context<Self>) {
        let rx = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("Video dosyası seçin".into()),
        });
        cx.spawn(async move |this, cx| {
            if let Ok(Ok(Some(paths))) = rx.await
                && let Some(path) = paths.into_iter().next()
            {
                let _ = this.update(cx, |app, cx| {
                    app.open_media_path(path, true, cx);
                });
            }
        })
        .detach();
    }

    fn show_osd(&mut self, msg: impl Into<String>) {
        let text = msg.into();
        self.status_line = text.clone();
        self.osd = Some((text, Instant::now() + Duration::from_millis(1800)));
    }

    fn persist_settings(&self) {
        if self.bench.is_none() {
            let _ = self.settings.save_to(&self.storage_dir);
        }
    }

    fn persist_history(&self) {
        if self.bench.is_none() {
            let _ = self.history.save_to(&self.storage_dir);
        }
    }

    fn persist_queue(&self) {
        if self.bench.is_none() {
            let _ = self.queue_store.save_to(&self.storage_dir);
        }
    }

    fn record_current_history(&mut self) {
        if self.bench.is_some() {
            return;
        }
        let Some(ref path) = self.current_media_path else {
            return;
        };
        let Some(ref engine) = self.mpv_engine else {
            return;
        };
        let pos = engine.position();
        let dur = engine.duration();
        if dur <= 0.0 {
            return;
        }
        self.history.record_progress(path, pos, dur, now_unix_ms());
        self.last_history_save = Instant::now();
    }

    fn app_elapsed_sec(&self) -> f64 {
        self.app_started_at.elapsed().as_secs_f64()
    }

    fn open_target_string(&mut self, raw: String, cx: &mut Context<Self>) {
        let trimmed = raw.trim().to_string();
        if trimmed.is_empty() {
            return;
        }
        let lower = trimmed.to_ascii_lowercase();
        if lower.starts_with("http://")
            || lower.starts_with("https://")
            || lower.starts_with("rtsp://")
            || lower.starts_with("rtmp://")
            || lower.starts_with("srt://")
            || lower.starts_with("udp://")
        {
            let Some(engine) = self.mpv_engine.clone() else {
                self.show_osd("Motor henüz hazır değil.");
                cx.notify();
                return;
            };
            self.record_current_history();
            self.persist_history();
            self.active_tab = AppTab::Player;
            self.current_media_path = None;
            self.current_media_name = Some(trimmed.clone());
            self.show_osd(format!("Akış açılıyor: {trimmed}"));
            cx.notify();
            let target = trimmed.clone();
            let task = cx
                .background_executor()
                .spawn(async move { engine.open_blocking(&target, Duration::from_secs(15)) });
            cx.spawn(async move |this, cx| {
                let res = task.await;
                let _ = this.update(cx, |app, cx| {
                    match res {
                        Ok(()) => {
                            app.show_osd(format!("Akış hazır: {trimmed}"));
                            app.start_player(cx);
                        }
                        Err(err) => {
                            app.show_osd(format!("Akış açılamadı: {err}"));
                        }
                    }
                    cx.notify();
                });
            })
            .detach();
        } else {
            self.open_media_path(PathBuf::from(trimmed), true, cx);
        }
    }

    fn open_media_path(&mut self, path: PathBuf, auto_play: bool, cx: &mut Context<Self>) {
        let Some(engine) = self.mpv_engine.clone() else {
            self.pending_open = Some(path);
            self.status_line =
                "Motor henüz hazır değil; açılacak dosya kuyruğa alındı.".to_string();
            cx.notify();
            return;
        };

        self.record_current_history();
        self.persist_history();
        if self.bench.is_none() {
            self.queue_store.select_path(&path);
            self.persist_queue();
        }

        let display_name = path
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("video")
            .to_string();
        let path_str = path.to_string_lossy().to_string();

        self.active_tab = AppTab::Player;
        self.current_media_path = Some(path.clone());
        self.current_media_name = Some(display_name.clone());
        self.ab_loop_a = None;
        self.ab_loop_b = None;
        self.status_line = format!("Açılıyor: {display_name}");
        cx.notify();

        let task = cx
            .background_executor()
            .spawn(async move { engine.open_blocking(&path_str, Duration::from_secs(15)) });
        cx.spawn(async move |this, cx| {
            let res = task.await;
            let _ = this.update(cx, |app, cx| {
                match res {
                    Ok(()) => {
                        app.status_line = format!("Yüklendi: {display_name}");
                        if app.bench.is_none()
                            && app.settings.auto_resume
                            && let Some(ref eng) = app.mpv_engine
                            && let Some(resume) = app.history.resume_position(&path, eng.duration())
                        {
                            let _ = eng.seek(resume, SeekPrecision::Exact);
                            app.show_osd(format!(
                                "Kaldığı yerden devam: {}",
                                format_seconds(resume)
                            ));
                        }
                        if auto_play {
                            app.start_player(cx);
                        }
                        if let (Some(bench), Some(engine)) = (&mut app.bench, &app.mpv_engine) {
                            let stats = engine.stats();
                            bench.mark_started(
                                &stats,
                                app.surface.frames_uploaded,
                                app.surface.redraws_uploaded,
                            );
                        }
                    }
                    Err(err) => {
                        app.status_line = format!("Açılamadı ({display_name}): {err}");
                        if let Some(ref mut bench) = app.bench
                            && let Some(ref engine) = app.mpv_engine
                        {
                            let stats = engine.stats();
                            bench.write_report(
                                &stats,
                                app.surface.frames_uploaded,
                                app.surface.redraws_uploaded,
                            );
                            cx.quit();
                        }
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn start_player(&mut self, cx: &mut Context<Self>) {
        if let Some(engine) = &self.mpv_engine {
            if let Err(err) = engine.play() {
                self.status_line = format!("Oynatılamadı: {err}");
                cx.notify();
                return;
            }
            let claim = self.focus.claim(SurfaceId::Player);
            self.editor_playing = false;
            self.pause_compare_internal();
            self.player_playing = true;
            self.status_line = match claim.paused_previous {
                Some(prev) => format!("Oynatılıyor (duraklatıldı: {}).", prev.label()),
                None => "Oynatılıyor.".to_string(),
            };
        } else {
            self.status_line = "Oynatma motoru hazır değil.".to_string();
        }
        cx.notify();
    }

    fn pause_player(&mut self, cx: &mut Context<Self>) {
        self.player_playing = false;
        self.focus.release(SurfaceId::Player);
        if let Some(engine) = &self.mpv_engine
            && let Err(err) = engine.pause()
        {
            self.status_line = format!("Duraklatılamadı: {err}");
        } else {
            self.status_line = "Duraklatıldı.".to_string();
        }
        self.record_current_history();
        self.persist_history();
        cx.notify();
    }

    fn toggle_player_play(&mut self, cx: &mut Context<Self>) {
        if self.player_playing {
            self.pause_player(cx);
        } else if self.current_media_path.is_some() {
            self.start_player(cx);
        } else {
            self.open_media_dialog(cx);
        }
    }

    fn toggle_mute(&mut self, cx: &mut Context<Self>) {
        self.muted = !self.muted;
        self.settings.muted = self.muted;
        self.persist_settings();
        if let Some(engine) = &self.mpv_engine
            && let Err(err) = engine.set_muted(self.muted)
        {
            self.status_line = format!("Sessiz durumu değiştirilemedi: {err}");
        } else {
            self.show_osd(if self.muted {
                "Ses kapatıldı"
            } else {
                "Ses açıldı"
            });
        }
        cx.notify();
    }

    fn toggle_hwdec(&mut self, cx: &mut Context<Self>) {
        let next = match self.hwdec {
            HardwareDecoding::No => HardwareDecoding::AutoCopy,
            HardwareDecoding::AutoCopy => HardwareDecoding::No,
        };
        self.hwdec = next;
        self.settings.hwdec_auto_copy = next == HardwareDecoding::AutoCopy;
        self.persist_settings();
        if let Some(engine) = &self.mpv_engine {
            match engine.set_hardware_decoding(next) {
                Ok(()) => {
                    self.show_osd(format!(
                        "Donanım çözme: {}",
                        if next == HardwareDecoding::No {
                            "Yazılım"
                        } else {
                            "Otomatik Kopya"
                        }
                    ));
                }
                Err(err) => {
                    self.status_line = format!("Donanım çözme değiştirilemedi: {err}");
                }
            }
        }
        cx.notify();
    }

    fn switch_tab(&mut self, tab: AppTab, _window: &mut Window, cx: &mut Context<Self>) {
        if tab != AppTab::Shrink {
            self.pause_compare_internal();
            self.shrink_size_editing = false;
        }
        if self.active_tab == AppTab::Player && tab != AppTab::Player {
            self.record_current_history();
            self.persist_history();
        }
        self.active_tab = tab;
        self.kbd_focus_index = None;
        self.update_chrome_target();
        cx.notify();
    }

    fn pause_compare_internal(&mut self) {
        if let Some(ref mut cmp) = self.compare
            && cmp.playing
        {
            cmp.playing = false;
            self.focus.release(SurfaceId::Comparison);
            let _ = cmp.engine.pause();
        }
    }

    fn seek_relative(&mut self, delta_secs: f64, cx: &mut Context<Self>) {
        if let Some(engine) = &self.mpv_engine {
            let target = (engine.position() + delta_secs).clamp(0.0, engine.duration().max(0.0));
            if let Err(err) = engine.seek(target, SeekPrecision::Exact) {
                self.status_line = format!("Konuma gidilemedi: {err}");
            }
            cx.notify();
        }
    }

    fn adjust_volume(&mut self, delta: f64, cx: &mut Context<Self>) {
        let ceiling = if self.sound_adjust.boost_200 {
            200.0
        } else {
            100.0
        };
        self.volume = (self.volume + delta).clamp(0.0, ceiling);
        self.settings.volume = self.volume;
        self.persist_settings();
        if let Some(engine) = &self.mpv_engine
            && let Err(err) = engine.set_volume(self.volume)
        {
            self.status_line = format!("Ses ayarı başarısız: {err}");
        } else {
            self.show_osd(format!("Ses: %{:.0}", self.volume));
        }
        cx.notify();
    }

    fn cycle_aspect_ratio(&mut self, cx: &mut Context<Self>) {
        self.cached_aspect = self.cached_aspect.next();
        if let Some(engine) = &self.mpv_engine
            && let Err(err) = engine.set_aspect_override(self.cached_aspect)
        {
            self.status_line = format!("En-boy oranı değiştirilemedi: {err}");
        } else {
            self.show_osd(format!("En-boy oranı: {}", self.cached_aspect.label()));
        }
        cx.notify();
    }

    fn reset_video_view(&mut self, cx: &mut Context<Self>) {
        self.cached_zoom = 0.0;
        self.cached_pan = (0.0, 0.0);
        if let Some(engine) = &self.mpv_engine {
            let _ = engine.reset_video_view();
        }
        self.show_osd("Görünüm sıfırlandı (%100)");
        cx.notify();
    }

    fn cycle_secondary_subtitle(&mut self, cx: &mut Context<Self>) {
        let Some(engine) = &self.mpv_engine else {
            return;
        };
        let tracks: Vec<_> = engine
            .tracks()
            .into_iter()
            .filter(|t| t.kind == PlaybackTrackKind::Subtitle)
            .collect();
        if tracks.is_empty() {
            self.show_osd("İkincil altyazı için iz bulunamadı.");
            cx.notify();
            return;
        }
        let cur = engine.secondary_subtitle_track();
        let next_id = match cur.and_then(|id| tracks.iter().position(|t| t.id == id)) {
            None => Some(tracks[0].id),
            Some(i) if i + 1 < tracks.len() => Some(tracks[i + 1].id),
            Some(_) => None,
        };
        match engine.set_secondary_subtitle_track(next_id) {
            Ok(()) => match next_id {
                Some(id) => self.show_osd(format!("İkincil altyazı (üst): #{id}")),
                None => self.show_osd("İkincil altyazı kapatıldı"),
            },
            Err(err) => self.show_osd(format!("İkincil altyazı hatası: {err}")),
        }
        cx.notify();
    }

    fn toggle_bookmark(&mut self, cx: &mut Context<Self>) {
        let (Some(path), Some(engine)) = (self.current_media_path.clone(), &self.mpv_engine) else {
            return;
        };
        let pos = engine.position();
        let added = self.history.toggle_bookmark(&path, pos);
        self.persist_history();
        self.show_osd(if added {
            format!("Yer imi eklendi: {}", format_seconds(pos))
        } else {
            format!("Yer imi kaldırıldı: {}", format_seconds(pos))
        });
        cx.notify();
    }

    fn jump_bookmark(&mut self, backward: bool, cx: &mut Context<Self>) {
        let (Some(path), Some(engine)) = (self.current_media_path.clone(), &self.mpv_engine) else {
            return;
        };
        let cur = engine.position();
        if let Some(target) = self.history.neighbor_bookmark(&path, cur, backward) {
            let _ = engine.seek(target, SeekPrecision::Exact);
            self.show_osd(format!("Yer imi: {}", format_seconds(target)));
        } else {
            self.show_osd(if backward {
                "Önceki yer imi yok"
            } else {
                "Sonraki yer imi yok"
            });
        }
        cx.notify();
    }

    fn toggle_favorite(&mut self, cx: &mut Context<Self>) {
        let Some(path) = self.current_media_path.clone() else {
            return;
        };
        let fav = self.history.toggle_favorite(&path);
        self.persist_history();
        self.show_osd(if fav {
            "Favorilere eklendi ★"
        } else {
            "Favorilerden çıkarıldı"
        });
        cx.notify();
    }

    fn open_playlist_dialog(&mut self, cx: &mut Context<Self>) {
        let rx = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("Oynatma listesi aç (.m3u, .m3u8, .pls)".into()),
        });
        cx.spawn(async move |this, cx| {
            if let Ok(Ok(Some(paths))) = rx.await
                && let Some(file) = paths.into_iter().next()
                && let Ok(text) = std::fs::read_to_string(&file)
            {
                let base = file
                    .parent()
                    .unwrap_or_else(|| Path::new("."))
                    .to_path_buf();
                let entries = PlayerQueueStore::parse_playlist_text(&text, &base);
                let _ = this.update(cx, |app, cx| {
                    let added = app.queue_store.add_paths(&entries);
                    app.persist_queue();
                    app.show_osd(format!("Listeden {added} medya eklendi."));
                    cx.notify();
                });
            }
        })
        .detach();
    }

    fn save_playlist_dialog(&mut self, cx: &mut Context<Self>) {
        if self.queue_store.items.is_empty() {
            self.show_osd("Kaydedilecek kuyruk boş.");
            cx.notify();
            return;
        }
        let target = self.storage_dir.join("vidshrink-liste.m3u8");
        let _ = std::fs::create_dir_all(&self.storage_dir);
        match std::fs::write(&target, self.queue_store.to_m3u8()) {
            Ok(()) => self.show_osd(format!("Liste kaydedildi: {}", target.display())),
            Err(err) => self.show_osd(format!("Liste kaydedilemedi: {err}")),
        }
        cx.notify();
    }

    fn toggle_media_controls(&mut self, cx: &mut Context<Self>) {
        self.settings.media_controls = !self.settings.media_controls;
        self.persist_settings();
        self.show_osd(if self.settings.media_controls {
            "Ortam tuşları (SMTC) açık — yeniden başlatmada etkinleşir."
        } else {
            "Ortam tuşları (SMTC) kapalı — yeniden başlatmada etkinleşir."
        });
        cx.notify();
    }

    fn toggle_auto_resume(&mut self, cx: &mut Context<Self>) {
        self.settings.auto_resume = !self.settings.auto_resume;
        self.persist_settings();
        self.show_osd(if self.settings.auto_resume {
            "Kaldığı yerden devam: Açık"
        } else {
            "Kaldığı yerden devam: Kapalı"
        });
        cx.notify();
    }

    fn set_ui_scale(&mut self, scale: f32, cx: &mut Context<Self>) {
        let clamped = scale.clamp(0.85, 1.50);
        self.settings.ui_scale = clamped;
        self.persist_settings();
        self.show_osd(format!("Arayüz ölçeği kaydedildi: %{:.0}", clamped * 100.0));
        cx.notify();
    }

    fn reset_settings(&mut self, cx: &mut Context<Self>) {
        self.settings = AppSettings::default();
        self.hwdec = HardwareDecoding::No;
        self.cached_tone_mapping = true;
        self.reduced_motion = system_reduced_motion();
        self.volume = self.settings.volume;
        self.muted = false;
        self.stereo_downmix = false;
        self.silence_skip = false;
        self.sub_scale = 1.0;
        self.chrome.set_reduced_motion(self.reduced_motion);
        self.inspector.set_reduced_motion(self.reduced_motion);
        self.player_drawer.set_reduced_motion(self.reduced_motion);
        if let Some(engine) = &self.mpv_engine {
            let _ = engine.set_hardware_decoding(self.hwdec);
            engine.set_tone_mapping(true);
            let _ = engine.set_volume(self.volume);
            let _ = engine.set_muted(false);
            let _ = engine.set_subtitle_scale(1.0);
        }
        self.persist_settings();
        self.show_osd("Ayarlar varsayılana sıfırlandı.");
        cx.notify();
    }

    fn reveal_in_folder(&self, path: &Path) {
        #[cfg(target_os = "windows")]
        {
            let _ = std::process::Command::new("explorer.exe")
                .arg(format!("/select,{}", path.display()))
                .spawn();
        }
        #[cfg(target_os = "macos")]
        {
            let _ = std::process::Command::new("open")
                .args(["-R", &path.to_string_lossy()])
                .spawn();
        }
        #[cfg(all(not(target_os = "windows"), not(target_os = "macos")))]
        {
            if let Some(parent) = path.parent() {
                let _ = std::process::Command::new("xdg-open").arg(parent).spawn();
            }
        }
    }

    fn open_data_dir(&self) {
        let _ = std::fs::create_dir_all(&self.storage_dir);
        #[cfg(target_os = "windows")]
        {
            let _ = std::process::Command::new("explorer.exe")
                .arg(&self.storage_dir)
                .spawn();
        }
        #[cfg(target_os = "macos")]
        {
            let _ = std::process::Command::new("open")
                .arg(&self.storage_dir)
                .spawn();
        }
        #[cfg(all(not(target_os = "windows"), not(target_os = "macos")))]
        {
            let _ = std::process::Command::new("xdg-open")
                .arg(&self.storage_dir)
                .spawn();
        }
    }

    fn submit_player_prompt(&mut self, cx: &mut Context<Self>) {
        let Some(prompt) = self.player_prompt.take() else {
            return;
        };
        match prompt {
            PlayerPrompt::GoToTime(text) => {
                if let Some(sec) = parse_goto_time(&text) {
                    if let Some(engine) = &self.mpv_engine {
                        let dur = engine.duration();
                        let target = if dur > 0.0 { sec.min(dur) } else { sec };
                        let _ = engine.seek(target, SeekPrecision::Exact);
                        self.show_osd(format!("Konum: {}", format_seconds(target)));
                    }
                } else {
                    self.show_osd(format!("Geçersiz zaman: {text} (örn: 04:18)"));
                }
            }
            PlayerPrompt::OpenUrl(url) => {
                self.open_target_string(url, cx);
            }
        }
        cx.notify();
    }

    fn open_folder_neighbor(&mut self, backward: bool, cx: &mut Context<Self>) {
        let Some(ref current) = self.current_media_path else {
            return;
        };
        if let Some(next) = find_folder_neighbor(current, backward) {
            self.open_media_path(next, true, cx);
        } else {
            self.status_line = if backward {
                "Klasördeki ilk medya dosyasındasınız.".to_string()
            } else {
                "Klasördeki son medya dosyasındasınız.".to_string()
            };
            cx.notify();
        }
    }

    fn apply_picture_adjust(&mut self, adj: PictureAdjust, cx: &mut Context<Self>) {
        self.picture_adjust = adj.clamped();
        if let Some(engine) = &self.mpv_engine
            && let Err(err) = engine.set_picture(self.picture_adjust)
        {
            self.status_line = format!("Görüntü ayarı uygulanamadı: {err}");
        }
        cx.notify();
    }

    fn apply_sound_adjust(&mut self, adj: SoundAdjust, cx: &mut Context<Self>) {
        self.sound_adjust = adj;
        if !adj.boost_200 && self.volume > 100.0 {
            self.volume = 100.0;
        }
        if let Some(engine) = &self.mpv_engine
            && let Err(err) = engine.set_sound(adj)
        {
            self.status_line = format!("Ses ayarı uygulanamadı: {err}");
        }
        cx.notify();
    }

    fn adjust_sub_delay(&mut self, delta: f64, reset: bool, cx: &mut Context<Self>) {
        self.sub_delay_sec = if reset {
            0.0
        } else {
            (self.sub_delay_sec + delta).clamp(-60.0, 60.0)
        };
        if let Some(engine) = &self.mpv_engine
            && let Err(err) = engine.set_subtitle_delay(self.sub_delay_sec)
        {
            self.status_line = format!("Altyazı gecikmesi ayarlanamadı: {err}");
        } else {
            self.status_line = format!("Altyazı gecikmesi: {:+.1} s", self.sub_delay_sec);
        }
        cx.notify();
    }

    fn adjust_audio_delay(&mut self, delta: f64, reset: bool, cx: &mut Context<Self>) {
        self.audio_delay_sec = if reset {
            0.0
        } else {
            (self.audio_delay_sec + delta).clamp(-60.0, 60.0)
        };
        if let Some(engine) = &self.mpv_engine
            && let Err(err) = engine.set_audio_delay(self.audio_delay_sec)
        {
            self.status_line = format!("Ses gecikmesi ayarlanamadı: {err}");
        } else {
            self.status_line = format!("Ses gecikmesi: {:+.1} s", self.audio_delay_sec);
        }
        cx.notify();
    }

    fn toggle_reduced_motion(&mut self, cx: &mut Context<Self>) {
        self.reduced_motion = !self.reduced_motion;
        self.settings.reduced_motion = Some(self.reduced_motion);
        self.persist_settings();
        self.inspector.set_reduced_motion(self.reduced_motion);
        self.player_drawer.set_reduced_motion(self.reduced_motion);
        self.chrome.set_reduced_motion(self.reduced_motion);
        self.show_osd(if self.reduced_motion {
            "İndirgenmiş hareket: Açık"
        } else {
            "İndirgenmiş hareket: Kapalı"
        });
        cx.notify();
    }

    fn adjust_speed(&mut self, next: f64, cx: &mut Context<Self>) {
        let clamped = next.clamp(0.25, 4.0);
        if let Some(engine) = &self.mpv_engine {
            match engine.set_speed(clamped) {
                Ok(()) => {
                    self.cached_speed = clamped;
                    self.status_line = format!("Hız: {clamped:.2}×");
                }
                Err(err) => self.status_line = format!("Hız değiştirilemedi: {err}"),
            }
        }
        cx.notify();
    }

    fn cycle_speed(&mut self, cx: &mut Context<Self>) {
        let current = self.cached_speed;
        let steps = [0.5_f64, 1.0, 1.25, 1.5, 2.0];
        let next = steps
            .iter()
            .copied()
            .find(|&s| s > current + 0.05)
            .unwrap_or(steps[0]);
        self.adjust_speed(next, cx);
    }

    fn rotate_90(&mut self, cx: &mut Context<Self>) {
        if let Some(engine) = &self.mpv_engine {
            let next = (self.cached_rotation + 90) % 360;
            match engine.set_rotation(next) {
                Ok(()) => {
                    self.cached_rotation = next;
                    self.status_line = format!("Döndürme: {next}°");
                }
                Err(err) => self.status_line = format!("Döndürülemedi: {err}"),
            }
        }
        cx.notify();
    }

    fn cycle_ab_loop(&mut self, cx: &mut Context<Self>) {
        let Some(engine) = &self.mpv_engine else {
            return;
        };
        let pos = engine.position();
        match (self.ab_loop_a, self.ab_loop_b) {
            (None, _) => {
                self.ab_loop_a = Some(pos);
                self.ab_loop_b = None;
                let _ = engine.set_ab_loop(Some(pos), None);
                self.status_line = format!("A noktası işaretlendi: {}", format_seconds(pos));
            }
            (Some(a), None) if pos > a + 0.1 => {
                self.ab_loop_b = Some(pos);
                let _ = engine.set_ab_loop(Some(a), Some(pos));
                self.status_line = format!(
                    "A-B döngü etkin: {} – {}",
                    format_seconds(a),
                    format_seconds(pos)
                );
            }
            _ => {
                self.ab_loop_a = None;
                self.ab_loop_b = None;
                let _ = engine.set_ab_loop(None, None);
                self.status_line = "A-B döngü kapatıldı.".to_string();
            }
        }
        cx.notify();
    }

    fn cycle_track(&mut self, kind: PlaybackTrackKind, cx: &mut Context<Self>) {
        let Some(engine) = &self.mpv_engine else {
            return;
        };
        let tracks: Vec<_> = engine
            .tracks()
            .into_iter()
            .filter(|t| t.kind == kind)
            .collect();
        if tracks.is_empty() {
            self.status_line = match kind {
                PlaybackTrackKind::Audio => "Ek ses izi bulunamadı.".to_string(),
                _ => "Altyazı izi bulunamadı.".to_string(),
            };
            cx.notify();
            return;
        }
        let cur_idx = tracks.iter().position(|t| t.selected);
        match kind {
            PlaybackTrackKind::Audio => {
                let next_idx = cur_idx.map_or(0, |i| (i + 1) % tracks.len());
                let t = &tracks[next_idx];
                if let Err(err) = engine.set_audio_track(t.id) {
                    self.status_line = format!("Ses izi seçilemedi: {err}");
                } else {
                    self.status_line = format!(
                        "Ses izi: #{} {}",
                        t.id,
                        t.title.as_deref().or(t.lang.as_deref()).unwrap_or("")
                    );
                }
            }
            PlaybackTrackKind::Subtitle => {
                let next_id = match cur_idx {
                    None => tracks[0].id,
                    Some(i) if i + 1 < tracks.len() => tracks[i + 1].id,
                    Some(_) => 0,
                };
                if let Err(err) = engine.set_subtitle_track(next_id) {
                    self.status_line = format!("Altyazı seçilemedi: {err}");
                } else if next_id == 0 {
                    self.status_line = "Altyazı kapatıldı.".to_string();
                } else {
                    self.status_line = format!("Altyazı izi: #{next_id}");
                }
            }
            PlaybackTrackKind::Video => {}
        }
        cx.notify();
    }

    fn open_subtitle_dialog(&mut self, cx: &mut Context<Self>) {
        let rx = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("Altyazı dosyası seçin (.srt, .ass, .vtt)".into()),
        });
        cx.spawn(async move |this, cx| {
            if let Ok(Ok(Some(paths))) = rx.await
                && let Some(path) = paths.into_iter().next()
            {
                let _ = this.update(cx, |app, cx| {
                    if let Some(engine) = &app.mpv_engine {
                        match engine.add_subtitle(&path) {
                            Ok(()) => {
                                app.status_line = format!("Altyazı eklendi: {}", path.display());
                            }
                            Err(err) => {
                                app.status_line = format!("Altyazı eklenemedi: {err}");
                            }
                        }
                    }
                    cx.notify();
                });
            }
        })
        .detach();
    }

    fn take_screenshot(&mut self, cx: &mut Context<Self>) {
        let Some(engine) = &self.mpv_engine else {
            return;
        };
        let dir = std::env::var_os("USERPROFILE")
            .map(|h| PathBuf::from(h).join("Pictures").join("VidShrink"))
            .or_else(|| {
                self.current_media_path
                    .as_ref()
                    .and_then(|p| p.parent().map(Path::to_path_buf))
            })
            .unwrap_or_else(std::env::temp_dir);
        let _ = std::fs::create_dir_all(&dir);
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_secs());
        let file = dir.join(format!("vidshrink_{stamp}.png"));
        match engine.save_screenshot(&file) {
            Ok(()) => self.status_line = format!("Ekran görüntüsü kaydedildi: {}", file.display()),
            Err(err) => self.status_line = format!("Ekran görüntüsü alınamadı: {err}"),
        }
        cx.notify();
    }

    fn toggle_tone_mapping(&mut self, cx: &mut Context<Self>) {
        if let Some(engine) = &self.mpv_engine {
            let next = !self.cached_tone_mapping;
            engine.set_tone_mapping(next);
            self.cached_tone_mapping = next;
            self.settings.hdr_tone_mapping = next;
            self.persist_settings();
            self.show_osd(format!(
                "HDR ton eşleme: {}",
                if next { "Açık" } else { "Kapalı" }
            ));
        }
        cx.notify();
    }

    fn update_chrome_target(&mut self) {
        self.chrome.update_target(ChromeAutoHideInput {
            active_tab: self.active_tab,
            media_loaded: self.current_media_path.is_some(),
            is_playing: self.player_playing,
            pointer_in_top_zone: self.pointer_in_top_zone,
            pointer_on_bar: self.pointer_on_bar,
            focus_in_bar: false,
            menu_open: false,
            dragging: self.seeking,
        });
    }

    fn is_editing_text(&self) -> bool {
        (self.active_tab == AppTab::Shrink && self.shrink_size_editing)
            || self.player_prompt.is_some()
            || self.history_filter_editing
    }

    fn active_text_mut(&mut self) -> Option<(&mut String, usize)> {
        if self.active_tab == AppTab::Shrink && self.shrink_size_editing {
            return Some((&mut self.shrink_size_text, 12));
        }
        if let Some(PlayerPrompt::GoToTime(s) | PlayerPrompt::OpenUrl(s)) = &mut self.player_prompt
        {
            return Some((s, 512));
        }
        if self.history_filter_editing {
            return Some((&mut self.history_filter, 128));
        }
        None
    }

    fn active_text_ref(&self) -> Option<&str> {
        if self.active_tab == AppTab::Shrink && self.shrink_size_editing {
            return Some(&self.shrink_size_text);
        }
        if let Some(PlayerPrompt::GoToTime(s) | PlayerPrompt::OpenUrl(s)) = &self.player_prompt {
            return Some(s);
        }
        if self.history_filter_editing {
            return Some(&self.history_filter);
        }
        None
    }

    fn insert_text_into_active(&mut self, text: &str) -> bool {
        let is_size = self.active_tab == AppTab::Shrink && self.shrink_size_editing;
        let Some((target, max_chars)) = self.active_text_mut() else {
            return false;
        };
        let mut changed = false;
        for ch in text.chars() {
            if ch.is_control() {
                continue;
            }
            if is_size && !(ch.is_ascii_alphanumeric() || ch == '.' || ch == ',') {
                continue;
            }
            if target.chars().count() >= max_chars {
                break;
            }
            target.push(ch);
            changed = true;
        }
        changed
    }

    fn on_key_down(&mut self, ev: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let key = ev.keystroke.key.as_str();
        let ctrl = ev.keystroke.modifiers.control;
        let alt = ev.keystroke.modifiers.alt;

        if self.active_tab == AppTab::Shrink && self.shrink_size_editing {
            match key {
                "enter" => {
                    if let Some(mb) = parse_size_mb(&self.shrink_size_text) {
                        self.shrink_options.target_mb = mb;
                        self.refresh_shrink_preview();
                        self.status_line = format!("Hedef boyut: {mb:.1} MB");
                    } else {
                        self.status_line = "Geçersiz boyut (örn: 25, 25MB, 1.5GB).".to_string();
                    }
                    self.shrink_size_editing = false;
                    self.marked_ime_text = None;
                }
                "escape" => {
                    self.shrink_size_editing = false;
                    self.marked_ime_text = None;
                }
                "backspace" => {
                    self.shrink_size_text.pop();
                }
                _ => {}
            }
            cx.notify();
            return;
        }

        if self.player_prompt.is_some() {
            match key {
                "enter" => {
                    self.marked_ime_text = None;
                    self.submit_player_prompt(cx);
                }
                "escape" => {
                    self.player_prompt = None;
                    self.marked_ime_text = None;
                    cx.notify();
                }
                "backspace" => {
                    if let Some(PlayerPrompt::GoToTime(s) | PlayerPrompt::OpenUrl(s)) =
                        &mut self.player_prompt
                    {
                        s.pop();
                    }
                    cx.notify();
                }
                "v" if ctrl => {
                    if let Some(clip) = cx.read_from_clipboard()
                        && let Some(text) = clip.text()
                    {
                        self.insert_text_into_active(text.trim());
                    }
                    cx.notify();
                }
                _ => {}
            }
            return;
        }

        if self.history_filter_editing {
            match key {
                "enter" | "escape" => {
                    self.history_filter_editing = false;
                    self.marked_ime_text = None;
                }
                "backspace" => {
                    self.history_filter.pop();
                }
                "v" if ctrl => {
                    if let Some(clip) = cx.read_from_clipboard()
                        && let Some(text) = clip.text()
                    {
                        self.insert_text_into_active(text.trim());
                    }
                }
                _ => {}
            }
            cx.notify();
            return;
        }

        if key == "f1" || (key == "/" && ev.keystroke.modifiers.shift) {
            self.show_shortcuts_help = !self.show_shortcuts_help;
            cx.notify();
            return;
        }

        if self.show_shortcuts_help && key == "escape" {
            self.show_shortcuts_help = false;
            cx.notify();
            return;
        }

        if ctrl {
            let shift = ev.keystroke.modifiers.shift;
            match key {
                "1" | "2" | "3" | "4" | "5" | "6" => {
                    if let Ok(idx) = key.parse::<usize>()
                        && let Some(&target_tab) = AppTab::ALL.get(idx - 1)
                    {
                        self.switch_tab(target_tab, window, cx);
                        return;
                    }
                }
                "tab" => {
                    let cur = AppTab::ALL
                        .iter()
                        .position(|t| *t == self.active_tab)
                        .unwrap_or(0);
                    let len = AppTab::ALL.len();
                    let next = if shift {
                        (cur + len - 1) % len
                    } else {
                        (cur + 1) % len
                    };
                    self.switch_tab(AppTab::ALL[next], window, cx);
                    return;
                }
                "g" => {
                    self.player_prompt = Some(PlayerPrompt::GoToTime(String::new()));
                    cx.notify();
                    return;
                }
                "u" => {
                    self.player_prompt = Some(PlayerPrompt::OpenUrl(String::new()));
                    cx.notify();
                    return;
                }
                "=" | "+" => {
                    self.set_ui_scale(self.settings.ui_scale + 0.05, cx);
                    return;
                }
                "-" => {
                    self.set_ui_scale(self.settings.ui_scale - 0.05, cx);
                    return;
                }
                "0" => {
                    self.set_ui_scale(1.0, cx);
                    return;
                }
                _ => {}
            }
        }

        if self.active_tab == AppTab::Shrink && key == "tab" && self.compare.is_some() {
            self.toggle_compare_source(cx);
            return;
        }

        if matches!(self.active_tab, AppTab::Shrink | AppTab::Settings) && !ctrl && !alt {
            let labels: &[&str] = if self.active_tab == AppTab::Shrink {
                &[
                    "Dosya Ekle",
                    "Hedef Boyut Yaz",
                    "Kodek Değiştir",
                    "Amaç Değiştir",
                    "Hız Değiştir",
                    "Ölçüm Aç/Kapat",
                    "Küçültmeyi Başlat",
                    "İptal Et",
                ]
            } else {
                &[
                    "Donanım Çözme",
                    "HDR Ton Eşleme",
                    "İndirgenmiş Hareket",
                    "Ortam Tuşları",
                    "Otomatik Devam",
                    "Sistem Temasını İzle",
                    "Sonraki Tema",
                    "Varsayılana Sıfırla",
                ]
            };
            if key == "tab" {
                let len = labels.len();
                let next = match (self.kbd_focus_index, ev.keystroke.modifiers.shift) {
                    (None, false) => 0,
                    (None, true) => len - 1,
                    (Some(i), false) => (i + 1) % len,
                    (Some(i), true) => (i + len - 1) % len,
                };
                self.kbd_focus_index = Some(next);
                self.status_line = format!("Klavye odağı: {}", labels[next]);
                cx.notify();
                return;
            }
            if matches!(key, "enter" | "space")
                && let Some(idx) = self.kbd_focus_index
            {
                if self.active_tab == AppTab::Shrink {
                    match idx {
                        0 => self.open_shrink_dialog(cx),
                        1 => {
                            self.shrink_size_editing = true;
                            self.shrink_size_text = format!("{:.0}", self.shrink_options.target_mb);
                        }
                        2 => {
                            let cur = ShrinkCodec::ALL
                                .iter()
                                .position(|c| *c == self.shrink_options.codec)
                                .unwrap_or(0);
                            let next = ShrinkCodec::ALL[(cur + 1) % ShrinkCodec::ALL.len()];
                            self.shrink_options.codec = next;
                            self.settings.shrink_codec = format!("{next:?}");
                            self.persist_settings();
                            self.refresh_shrink_preview();
                        }
                        3 => {
                            self.shrink_options.intent = match self.shrink_options.intent {
                                Intent::Sharing => Intent::Archive,
                                Intent::Archive => Intent::SocialMedia,
                                Intent::SocialMedia => Intent::Sharing,
                            };
                            self.refresh_shrink_preview();
                        }
                        4 => {
                            self.shrink_options.speed_mode = match self.shrink_options.speed_mode {
                                SpeedMode::Quality => SpeedMode::Fast,
                                SpeedMode::Fast => SpeedMode::Quality,
                            };
                            self.refresh_shrink_preview();
                        }
                        5 => {
                            self.shrink_options.measure = !self.shrink_options.measure;
                            self.refresh_shrink_preview();
                        }
                        6 => self.start_shrink(cx),
                        7 => self.cancel_shrink(cx),
                        _ => {}
                    }
                } else {
                    match idx {
                        0 => self.toggle_hwdec(cx),
                        1 => self.toggle_tone_mapping(cx),
                        2 => self.toggle_reduced_motion(cx),
                        3 => self.toggle_media_controls(cx),
                        4 => self.toggle_auto_resume(cx),
                        5 => {
                            self.settings.theme_follow_system = !self.settings.theme_follow_system;
                            self.apply_active_theme(window);
                            self.persist_settings();
                        }
                        6 => {
                            let list = palettes();
                            let cur = palette().name;
                            let pos = list.iter().position(|p| p.name == cur).unwrap_or(0);
                            let next = &list[(pos + 1) % list.len()];
                            self.settings.theme_name = next.name.to_string();
                            self.settings.theme_chosen_by_user = true;
                            self.settings.theme_follow_system = false;
                            use_palette(next.name);
                            self.persist_settings();
                            self.show_osd(format!("Tema: {}", next.title));
                        }
                        7 => self.reset_settings(cx),
                        _ => {}
                    }
                }
                cx.notify();
                return;
            }
        }

        if self.active_tab == AppTab::Player {
            let shift = ev.keystroke.modifiers.shift;
            match key {
                "space" => self.toggle_player_play(cx),
                "left" => self.seek_relative(if shift { -30.0 } else { -5.0 }, cx),
                "right" => self.seek_relative(if shift { 30.0 } else { 5.0 }, cx),
                "up" => self.adjust_volume(5.0, cx),
                "down" => self.adjust_volume(-5.0, cx),
                "m" => self.toggle_mute(cx),
                "a" => self.cycle_aspect_ratio(cx),
                "b" => self.toggle_bookmark(cx),
                "0" if alt => self.reset_video_view(cx),
                "p" => {
                    self.player_drawer_tab = PlayerDrawerTab::QueueHistory;
                    if !self.player_drawer.is_open() {
                        self.player_drawer.set_open(true);
                    }
                    self.last_frame = Instant::now();
                    cx.notify();
                }
                "," => {
                    if let Some(e) = &self.mpv_engine {
                        let _ = e.step_frame(true);
                    }
                }
                "." => {
                    if let Some(e) = &self.mpv_engine {
                        let _ = e.step_frame(false);
                    }
                }
                "[" => {
                    if shift {
                        self.jump_bookmark(true, cx);
                    } else {
                        let s = self
                            .mpv_engine
                            .as_ref()
                            .map(MpvEngine::speed)
                            .unwrap_or(1.0);
                        self.adjust_speed(s - 0.25, cx);
                    }
                }
                "]" => {
                    if shift {
                        self.jump_bookmark(false, cx);
                    } else {
                        let s = self
                            .mpv_engine
                            .as_ref()
                            .map(MpvEngine::speed)
                            .unwrap_or(1.0);
                        self.adjust_speed(s + 0.25, cx);
                    }
                }
                "backspace" => self.adjust_speed(1.0, cx),
                "r" => self.rotate_90(cx),
                "v" => {
                    if let Some(e) = &self.mpv_engine {
                        let vis = !e.subtitle_visible();
                        let _ = e.set_subtitle_visible(vis);
                        self.status_line = format!(
                            "Altyazı görünürlüğü: {}",
                            if vis { "Açık" } else { "Gizli" }
                        );
                        cx.notify();
                    }
                }
                "s" => self.take_screenshot(cx),
                "i" => {
                    self.show_media_info = !self.show_media_info;
                    cx.notify();
                }
                "l" => self.cycle_ab_loop(cx),
                "g" => {
                    self.player_drawer.toggle();
                    self.last_frame = Instant::now();
                    cx.notify();
                }
                "z" => self.adjust_sub_delay(-0.1, false, cx),
                "x" => self.adjust_sub_delay(0.1, false, cx),
                "pageup" => {
                    if shift {
                        if let Some(e) = &self.mpv_engine {
                            let _ = e.step_chapter(true);
                        }
                    } else {
                        self.open_folder_neighbor(true, cx);
                    }
                }
                "pagedown" => {
                    if shift {
                        if let Some(e) = &self.mpv_engine {
                            let _ = e.step_chapter(false);
                        }
                    } else {
                        self.open_folder_neighbor(false, cx);
                    }
                }
                "f11" => window.toggle_fullscreen(),
                "escape" if window.is_fullscreen() => window.toggle_fullscreen(),
                _ => {}
            }
            return;
        }

        match key {
            "f11" => window.toggle_fullscreen(),
            "escape" if window.is_fullscreen() => window.toggle_fullscreen(),
            _ => {}
        }
    }

    fn toggle_editor_play(&mut self, cx: &mut Context<Self>) {
        if self.editor_playing {
            self.editor_playing = false;
            self.focus.release(SurfaceId::Editor);
            self.status_line = "Düzenleyici önizleme duraklatıldı.".to_string();
        } else {
            let claim = self.focus.claim(SurfaceId::Editor);
            self.player_playing = false;
            self.pause_compare_internal();
            if let Some(engine) = &self.mpv_engine
                && let Err(err) = engine.pause()
            {
                self.status_line = format!("Oynatıcı duraklatılamadı: {err}");
            }
            self.editor_playing = true;
            self.status_line = match claim.paused_previous {
                Some(prev) => format!("Düzenleyici önizleme (duraklatıldı: {}).", prev.label()),
                None => "Düzenleyici önizleme başlatıldı.".to_string(),
            };
        }
        cx.notify();
    }

    fn toggle_inspector(&mut self, cx: &mut Context<Self>) {
        self.inspector.toggle();
        self.last_frame = Instant::now();
        cx.notify();
    }

    fn split_at_playhead(&mut self, cx: &mut Context<Self>) {
        match self.timeline.split(self.playhead) {
            Ok(idx) => {
                self.selected_clip = idx;
                self.status_line = format!("Klip {} konumunda bölündü.", self.playhead.format_tc());
            }
            Err(err) => {
                self.status_line = format!("Bölme yapılamadı: {err}");
            }
        }
        cx.notify();
    }

    fn delete_selected_clip(&mut self, cx: &mut Context<Self>) {
        match self.timeline.delete(self.selected_clip) {
            Ok(()) => {
                let count = self.timeline.clips().len();
                self.selected_clip = self.selected_clip.min(count.saturating_sub(1));
                self.status_line = "Seçili klip silindi.".to_string();
            }
            Err(err) => {
                self.status_line = format!("Silinemedi: {err}");
            }
        }
        cx.notify();
    }

    fn undo(&mut self, cx: &mut Context<Self>) {
        if self.timeline.undo() {
            self.selected_clip = self
                .selected_clip
                .min(self.timeline.clips().len().saturating_sub(1));
            self.status_line = "Son işlem geri alındı.".to_string();
            cx.notify();
        }
    }

    fn redo(&mut self, cx: &mut Context<Self>) {
        if self.timeline.redo() {
            self.selected_clip = self
                .selected_clip
                .min(self.timeline.clips().len().saturating_sub(1));
            self.status_line = "İşlem yinelendi.".to_string();
            cx.notify();
        }
    }

    fn tick_bench_probes(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (do_15, do_30, do_45, do_finish) = {
            let Some(ref mut bench) = self.bench else {
                return;
            };
            if bench.finished || bench.started_at.is_none() {
                return;
            }
            let elapsed = bench.elapsed_secs();
            let d15 = if !bench.probe_15_done && elapsed >= 15.0 {
                bench.probe_15_done = true;
                bench
                    .probe_events
                    .push("15s:sekme-ayarlar-oynatici".to_string());
                true
            } else {
                false
            };
            let d30 = if !bench.probe_30_done && elapsed >= 30.0 {
                bench.probe_30_done = true;
                bench.probe_events.push("30s:ust-cubuk-ac".to_string());
                true
            } else {
                false
            };
            let d45 = if !bench.probe_45_done && elapsed >= 45.0 {
                bench.probe_45_done = true;
                bench.probe_events.push("45s:ust-cubuk-gizle".to_string());
                true
            } else {
                false
            };
            (d15, d30, d45, bench.should_finish())
        };
        if do_15 {
            self.active_tab = AppTab::Settings;
            self.active_tab = AppTab::Player;
        }
        if do_30 {
            self.pointer_in_top_zone = true;
            self.update_chrome_target();
        }
        if do_45 {
            self.pointer_in_top_zone = false;
            self.update_chrome_target();
        }
        if do_finish {
            let stats = self
                .mpv_engine
                .as_ref()
                .map(MpvEngine::stats)
                .unwrap_or_default();
            let uploaded = self.surface.frames_uploaded;
            let redraws = self.surface.redraws_uploaded;
            if let Some(ref mut bench) = self.bench {
                bench.write_report(&stats, uploaded, redraws);
            }
            self.surface.clear(window);
            if let Some(engine) = &self.mpv_engine {
                let _ = engine.pause();
            }
            cx.quit();
        }
    }

    fn render_player_tab(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        if self.bench.is_none() && self.settings.theme_follow_system {
            self.apply_active_theme(window);
        }
        let pal = palette();
        let playing = self.player_playing;
        let vol = self.volume;
        let muted = self.muted;
        let hwdec_label = if self.hwdec == HardwareDecoding::No {
            "Yazılım"
        } else {
            "Otomatik Kopya"
        };
        let (pos, dur) = self
            .mpv_engine
            .as_ref()
            .map(|e| (e.position(), e.duration()))
            .unwrap_or((0.0, 0.0));
        let speed = self.cached_speed;
        let repeat = self.cached_repeat;
        let rotation = self.cached_rotation;
        let tone_on = self.cached_tone_mapping;
        let speed_label = SharedString::from(format!("{speed:.2}×"));
        let rot_label = SharedString::from(format!("{rotation}°"));
        let ab_label = match (self.ab_loop_a, self.ab_loop_b) {
            (Some(_), Some(_)) => "A-B ✓",
            (Some(_), None) => "A → B",
            _ => "A-B",
        };
        let ratio = if dur > 0.0 {
            (pos / dur).clamp(0.0, 1.0) as f32
        } else {
            0.0
        };
        let timecode = format!("{} / {}", format_seconds(pos), format_seconds(dur));
        let show_bottom = !playing
            || self.current_media_path.is_none()
            || self.pointer_in_top_zone
            || self.pointer_in_bottom_zone
            || self.seeking
            || self.player_prompt.is_some()
            || Instant::now().duration_since(self.last_pointer_activity)
                < Duration::from_millis(2200);

        let video_layer = if let Some(ref frame_img) = self.surface.current_image {
            img(ImageSource::Render(Arc::clone(frame_img)))
                .size_full()
                .object_fit(ObjectFit::Contain)
                .into_any_element()
        } else {
            div()
                .size_full()
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap(px(tema::SPACE_3))
                .child(
                    div()
                        .text_size(sp(tema::FONT_SIZE_3))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(pal.text_body.to_hsla())
                        .child(if self.current_media_path.is_some() {
                            "Video karesi bekleniyor..."
                        } else {
                            "Video açmak için dosya seçin veya sürükleyin"
                        }),
                )
                .child(
                    div()
                        .text_size(sp(tema::FONT_SIZE_1))
                        .text_color(pal.text_muted.to_hsla())
                        .child(SharedString::from(format!("libmpv: {}", self.mpv_status))),
                )
                .child(action_button(
                    "btn-open-video-empty",
                    "Video Aç",
                    true,
                    cx.listener(|this, _, _, cx| this.open_media_dialog(cx)),
                ))
                .into_any_element()
        };

        let controls_overlay = if show_bottom {
            let seek_track = div()
                .id("player-seek-track")
                .role(Role::Slider)
                .aria_label("Oynatma konumu")
                .aria_numeric_value(pos)
                .relative()
                .w_full()
                .h(px(tema::SPACE_3))
                .flex()
                .items_center()
                .cursor_pointer()
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, ev: &MouseDownEvent, window, cx| {
                        this.seeking = true;
                        let frac = ((f32::from(ev.position.x) - tema::SPACE_4)
                            / (f32::from(window.viewport_size().width) - tema::SPACE_4 * 2.0)
                                .max(1.0))
                        .clamp(0.0, 1.0);
                        if let Some(engine) = &this.mpv_engine {
                            let target = frac as f64 * engine.duration();
                            this.hover_seek_sec = Some(target);
                            if let Err(err) = engine.seek(target, SeekPrecision::Keyframe) {
                                this.status_line = format!("Konuma gidilemedi: {err}");
                            }
                            this.last_scrub_seek = Instant::now();
                        }
                        cx.notify();
                    }),
                )
                .on_mouse_move(cx.listener(|this, ev: &MouseMoveEvent, window, cx| {
                    let frac = ((f32::from(ev.position.x) - tema::SPACE_4)
                        / (f32::from(window.viewport_size().width) - tema::SPACE_4 * 2.0).max(1.0))
                    .clamp(0.0, 1.0);
                    if let Some(engine) = &this.mpv_engine {
                        let dur = engine.duration();
                        if dur > 0.0 {
                            this.hover_seek_sec = Some(frac as f64 * dur);
                            cx.notify();
                        }
                    }
                }))
                .child(
                    div()
                        .w_full()
                        .h(px(4.0))
                        .rounded(px(2.0))
                        .bg(pal.border_decorative.to_hsla())
                        .child(
                            div()
                                .h_full()
                                .w(gpui::relative(ratio))
                                .rounded(px(2.0))
                                .bg(pal.renk_1.to_hsla()),
                        ),
                );

            let hover_label = self
                .hover_seek_sec
                .filter(|_| self.seeking || self.pointer_in_bottom_zone)
                .map(|sec| format!("Konum: {}", format_seconds(sec)));

            let bar = div()
                .absolute()
                .left(px(0.0))
                .right(px(0.0))
                .bottom(px(0.0))
                .px(px(tema::SPACE_4))
                .py(px(tema::SPACE_2))
                .bg(pal.glass.to_hsla())
                .border_t_1()
                .border_color(pal.border_default.to_hsla())
                .flex()
                .flex_col()
                .gap(px(tema::SPACE_1))
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .justify_between()
                        .child(seek_track)
                        .children(hover_label.map(|lbl| {
                            div()
                                .flex_shrink_0()
                                .pl(px(tema::SPACE_2))
                                .text_size(sp(tema::FONT_SIZE_1 - 3.0))
                                .text_color(pal.renk_1.to_hsla())
                                .child(SharedString::from(lbl))
                        })),
                )
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .flex_wrap()
                        .items_center()
                        .justify_between()
                        .gap(px(tema::SPACE_2))
                        .child(
                            div()
                                .flex()
                                .flex_row()
                                .items_center()
                                .gap(px(tema::SPACE_1))
                                .child(action_button(
                                    "btn-player-play",
                                    if playing { "Duraklat" } else { "Oynat" },
                                    true,
                                    cx.listener(|this, _, _, cx| this.toggle_player_play(cx)),
                                ))
                                .child(action_button(
                                    "btn-player-step-back",
                                    "◀|",
                                    false,
                                    cx.listener(|this, _, _, _cx| {
                                        if let Some(e) = &this.mpv_engine {
                                            let _ = e.step_frame(true);
                                        }
                                    }),
                                ))
                                .child(action_button(
                                    "btn-player-step-fwd",
                                    "|▶",
                                    false,
                                    cx.listener(|this, _, _, _cx| {
                                        if let Some(e) = &this.mpv_engine {
                                            let _ = e.step_frame(false);
                                        }
                                    }),
                                ))
                                .child(action_button(
                                    "btn-player-prev-file",
                                    "Önceki",
                                    false,
                                    cx.listener(|this, _, _, cx| {
                                        this.open_folder_neighbor(true, cx);
                                    }),
                                ))
                                .child(action_button(
                                    "btn-player-next-file",
                                    "Sonraki",
                                    false,
                                    cx.listener(|this, _, _, cx| {
                                        this.open_folder_neighbor(false, cx);
                                    }),
                                ))
                                .child(action_button(
                                    "btn-player-open",
                                    "Aç",
                                    false,
                                    cx.listener(|this, _, _, cx| this.open_media_dialog(cx)),
                                ))
                                .child(
                                    div()
                                        .px(px(tema::SPACE_2))
                                        .text_size(sp(tema::FONT_SIZE_1 - 2.0))
                                        .text_color(pal.text_body.to_hsla())
                                        .child(SharedString::from(timecode)),
                                )
                                .child(
                                    div()
                                        .id("btn-player-speed")
                                        .cursor_pointer()
                                        .px(px(tema::SPACE_2))
                                        .py(px(tema::SPACE_1))
                                        .rounded(px(tema::RADIUS))
                                        .text_size(sp(tema::FONT_SIZE_1 - 2.0))
                                        .bg(pal.hover_overlay.to_hsla())
                                        .text_color(pal.text_body.to_hsla())
                                        .border_1()
                                        .border_color(pal.border_decorative.to_hsla())
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.cycle_speed(cx);
                                        }))
                                        .child(speed_label),
                                ),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_row()
                                .flex_wrap()
                                .items_center()
                                .gap(px(tema::SPACE_1))
                                .child(action_button(
                                    "btn-player-audio-track",
                                    "Ses İzi",
                                    false,
                                    cx.listener(|this, _, _, cx| {
                                        this.cycle_track(PlaybackTrackKind::Audio, cx);
                                    }),
                                ))
                                .child(action_button(
                                    "btn-player-sub-track",
                                    "Altyazı",
                                    false,
                                    cx.listener(|this, _, _, cx| {
                                        this.cycle_track(PlaybackTrackKind::Subtitle, cx);
                                    }),
                                ))
                                .child(action_button(
                                    "btn-player-sub-add",
                                    "+Alt",
                                    false,
                                    cx.listener(|this, _, _, cx| {
                                        this.open_subtitle_dialog(cx);
                                    }),
                                ))
                                .child(action_button(
                                    "btn-player-ab",
                                    ab_label,
                                    false,
                                    cx.listener(|this, _, _, cx| this.cycle_ab_loop(cx)),
                                ))
                                .child(action_button(
                                    "btn-player-repeat",
                                    if repeat { "Tekrar ✓" } else { "Tekrar" },
                                    false,
                                    cx.listener(|this, _, _, cx| {
                                        if let Some(e) = &this.mpv_engine {
                                            let next = !this.cached_repeat;
                                            if e.set_repeat_file(next).is_ok() {
                                                this.cached_repeat = next;
                                            }
                                        }
                                        cx.notify();
                                    }),
                                ))
                                .child(
                                    div()
                                        .id("btn-player-rot")
                                        .cursor_pointer()
                                        .px(px(tema::SPACE_2))
                                        .py(px(tema::SPACE_1))
                                        .rounded(px(tema::RADIUS))
                                        .text_size(sp(tema::FONT_SIZE_1 - 2.0))
                                        .bg(pal.hover_overlay.to_hsla())
                                        .text_color(pal.text_body.to_hsla())
                                        .border_1()
                                        .border_color(pal.border_decorative.to_hsla())
                                        .on_click(cx.listener(|this, _, _, cx| this.rotate_90(cx)))
                                        .child(rot_label),
                                )
                                .child(action_button(
                                    "btn-player-hdr",
                                    if tone_on { "HDR ✓" } else { "HDR" },
                                    false,
                                    cx.listener(|this, _, _, cx| this.toggle_tone_mapping(cx)),
                                ))
                                .child(action_button(
                                    "btn-player-hwdec",
                                    hwdec_label,
                                    false,
                                    cx.listener(|this, _, _, cx| this.toggle_hwdec(cx)),
                                ))
                                .child(action_button(
                                    "btn-player-shot",
                                    "Kare",
                                    false,
                                    cx.listener(|this, _, _, cx| this.take_screenshot(cx)),
                                ))
                                .child(action_button(
                                    "btn-player-drawer",
                                    if self.player_drawer.is_open() {
                                        "Gelişmiş ✓"
                                    } else {
                                        "Gelişmiş"
                                    },
                                    false,
                                    cx.listener(|this, _, _, cx| {
                                        this.player_drawer.toggle();
                                        this.last_frame = Instant::now();
                                        cx.notify();
                                    }),
                                ))
                                .child(action_button(
                                    "btn-player-info",
                                    if self.show_media_info {
                                        "Bilgi ✓"
                                    } else {
                                        "Bilgi"
                                    },
                                    false,
                                    cx.listener(|this, _, _, cx| {
                                        this.show_media_info = !this.show_media_info;
                                        cx.notify();
                                    }),
                                ))
                                .child(action_button(
                                    "btn-player-mute",
                                    if muted { "Sesi Aç" } else { "Sustur" },
                                    false,
                                    cx.listener(|this, _, _, cx| this.toggle_mute(cx)),
                                ))
                                .child(action_button(
                                    "btn-vol-down",
                                    "−",
                                    false,
                                    cx.listener(|this, _, _, cx| this.adjust_volume(-5.0, cx)),
                                ))
                                .child(
                                    div()
                                        .text_size(sp(tema::FONT_SIZE_1 - 2.0))
                                        .text_color(pal.text_body.to_hsla())
                                        .child(SharedString::from(format!("{vol:.0}%"))),
                                )
                                .child(action_button(
                                    "btn-vol-up",
                                    "+",
                                    false,
                                    cx.listener(|this, _, _, cx| this.adjust_volume(5.0, cx)),
                                ))
                                .child(action_button(
                                    "btn-player-fs",
                                    if window.is_fullscreen() {
                                        "Pencere"
                                    } else {
                                        "Tam Ekran"
                                    },
                                    false,
                                    cx.listener(|_this, _, window, _cx| {
                                        window.toggle_fullscreen();
                                    }),
                                )),
                        ),
                );
            Some(bar)
        } else {
            None
        };

        let video_canvas = div()
            .id("player-video-canvas")
            .size_full()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, ev: &MouseDownEvent, _window, cx| {
                    let x = f32::from(ev.position.x);
                    let y = f32::from(ev.position.y);
                    this.left_gesture.press(x, y, this.app_elapsed_sec());
                    this.pan_last_pos = Some((x, y));
                    cx.notify();
                }),
            )
            .on_mouse_move(cx.listener(|this, ev: &MouseMoveEvent, window, _cx| {
                let x = f32::from(ev.position.x);
                let y = f32::from(ev.position.y);
                if this.left_gesture.pointer_move(x, y)
                    && this.cached_zoom > 0.01
                    && let Some((lx, ly)) = this.pan_last_pos
                    && let Some(ref engine) = this.mpv_engine
                {
                    let vp = window.viewport_size();
                    let w = f32::from(vp.width).max(1.0);
                    let h = f32::from(vp.height).max(1.0);
                    let nx = (this.cached_pan.0 + ((x - lx) / w) as f64).clamp(-1.0, 1.0);
                    let ny = (this.cached_pan.1 + ((y - ly) / h) as f64).clamp(-1.0, 1.0);
                    this.cached_pan = (nx, ny);
                    let _ = engine.set_video_pan(nx, ny);
                }
                this.pan_last_pos = Some((x, y));
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _ev: &MouseUpEvent, window, cx| {
                    this.pan_last_pos = None;
                    let outcome = this.left_gesture.release(this.app_elapsed_sec());
                    match outcome {
                        LeftClickOutcome::SingleClick => {
                            this.toggle_player_play(cx);
                        }
                        LeftClickOutcome::DoubleClick => {
                            this.toggle_player_play(cx);
                            window.toggle_fullscreen();
                        }
                        LeftClickOutcome::HoldEnded => {
                            if this.hold_fast_active {
                                this.hold_fast_active = false;
                                this.adjust_speed(this.pre_hold_speed, cx);
                            }
                        }
                        LeftClickOutcome::Drag | LeftClickOutcome::None => {}
                    }
                    cx.notify();
                }),
            )
            .child(video_layer);

        let mut root = div()
            .id("player-surface")
            .relative()
            .flex_1()
            .size_full()
            .bg(pal.app_bg.to_hsla())
            .on_drop(cx.listener(|this, paths: &ExternalPaths, _window, cx| {
                let collected = collect_media_paths(paths.paths());
                if let Some(first) = collected.first().cloned() {
                    if collected.len() > 1 {
                        this.queue_store.add_paths(&collected);
                        this.persist_queue();
                    }
                    this.open_media_path(first, true, cx);
                }
            }))
            .on_scroll(cx.listener(|this, ev: &ScrollEvent, _window, cx| {
                let step = match ev.delta {
                    ScrollDelta::Lines(pt) => pt.y as f64,
                    ScrollDelta::Pixels(pt) => f32::from(pt.y) as f64 / 36.0,
                };
                if step.abs() < 0.01 {
                    return;
                }
                if ev.modifiers.control {
                    let next = (this.cached_zoom + step * 0.15).clamp(-0.5, 2.0);
                    this.cached_zoom = next;
                    if let Some(ref engine) = this.mpv_engine {
                        let _ = engine.set_video_zoom(next);
                    }
                    this.show_osd(format!("Yakınlaştırma: %{:.0}", 2.0_f64.powf(next) * 100.0));
                    cx.notify();
                } else if ev.modifiers.shift {
                    let delta_s = if step > 0.0 { 2.0 } else { -2.0 };
                    this.seek_relative(delta_s, cx);
                    this.show_osd(format!("Atlama: {:+.0} sn", delta_s));
                } else {
                    let delta_v = if step > 0.0 { 5.0 } else { -5.0 };
                    this.adjust_volume(delta_v, cx);
                }
            }))
            .child(video_canvas);

        if self.hold_fast_active {
            root = root.child(
                div()
                    .absolute()
                    .top(px(tema::TITLEBAR_H_MAX + tema::SPACE_3))
                    .left(px(0.0))
                    .right(px(0.0))
                    .flex()
                    .justify_center()
                    .child(
                        div()
                            .px(px(tema::SPACE_3))
                            .py(px(tema::SPACE_1))
                            .rounded(px(tema::RADIUS))
                            .bg(pal.renk_1.to_hsla())
                            .text_size(sp(tema::FONT_SIZE_1 - 1.0))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(pal.on_renk_1.to_hsla())
                            .child("2.0× Hızlı Oynatma"),
                    ),
            );
        }

        if let Some((ref text, expires)) = self.osd
            && Instant::now() < expires
        {
            root = root.child(
                div()
                    .absolute()
                    .top(px(tema::TITLEBAR_H_MAX + tema::SPACE_3))
                    .right(px(tema::SPACE_3))
                    .px(px(tema::SPACE_3))
                    .py(px(tema::SPACE_1 + 2.0))
                    .rounded(px(tema::RADIUS))
                    .bg(pal.glass.to_hsla())
                    .border_1()
                    .border_color(pal.border_default.to_hsla())
                    .text_size(sp(tema::FONT_SIZE_1 - 1.0))
                    .text_color(pal.text_body.to_hsla())
                    .child(SharedString::from(text.clone())),
            );
        }

        if let Some(ref prompt) = self.player_prompt {
            let (title, value, hint) = match prompt {
                PlayerPrompt::GoToTime(s) => (
                    "Zamana Git (Ctrl+G)",
                    s.clone(),
                    "örn: 45, 04:18, 1:02:03 · Enter: Git · Esc: İptal",
                ),
                PlayerPrompt::OpenUrl(s) => (
                    "URL / Akış Aç (Ctrl+U)",
                    s.clone(),
                    "https://, rtsp://, srt:// · Ctrl+V: Yapıştır · Enter: Aç",
                ),
            };
            root = root.child(
                div()
                    .absolute()
                    .top(px(tema::TITLEBAR_H_MAX + tema::SPACE_5 * 2.0))
                    .left(px(0.0))
                    .right(px(0.0))
                    .flex()
                    .justify_center()
                    .child(
                        div()
                            .w(px(460.0))
                            .p(px(tema::SPACE_3))
                            .rounded(px(tema::RADIUS))
                            .bg(pal.panel.to_hsla())
                            .border_1()
                            .border_color(pal.renk_1.to_hsla())
                            .flex()
                            .flex_col()
                            .gap(px(tema::SPACE_2))
                            .child(
                                div()
                                    .text_size(sp(tema::FONT_SIZE_1))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(pal.renk_1.to_hsla())
                                    .child(title),
                            )
                            .child(
                                div()
                                    .px(px(tema::SPACE_2))
                                    .py(px(tema::SPACE_1 + 2.0))
                                    .rounded(px(tema::RADIUS))
                                    .bg(pal.surface.to_hsla())
                                    .border_1()
                                    .border_color(pal.border_default.to_hsla())
                                    .text_size(sp(tema::FONT_SIZE_1))
                                    .text_color(pal.text_body.to_hsla())
                                    .child(SharedString::from(format!("{value}|"))),
                            )
                            .child(
                                div()
                                    .text_size(sp(tema::FONT_SIZE_1 - 3.0))
                                    .text_color(pal.text_muted.to_hsla())
                                    .child(hint),
                            ),
                    ),
            );
        }

        if self.show_media_info
            && let Some(ref engine) = self.mpv_engine
        {
            let d = engine.media_details();
            let s = engine.stats();
            let dr = d.dynamic_range().unwrap_or("—");
            let color = d.color_summary();
            let tone = if engine.tone_mapping_active() {
                "Etkin"
            } else if engine.tone_mapping_refused() {
                "Devre dışı"
            } else if engine.tone_mapping_enabled() {
                "Beklemede"
            } else {
                "Kapalı"
            };
            let av_text = if s.av_offset_seconds.is_finite() {
                format!("{:+.1} ms", s.av_offset_seconds * 1000.0)
            } else {
                "—".to_string()
            };
            let lines = [
                format!(
                    "Video: {}  {}×{}  {:.2} fps  {:.2} Mb/s",
                    d.video_codec.as_deref().unwrap_or("—"),
                    d.width,
                    d.height,
                    d.fps,
                    d.video_bitrate_bps / 1_000_000.0
                ),
                format!(
                    "Renk: {dr} {}  ·  HDR Ton: {tone}",
                    if color.is_empty() {
                        String::new()
                    } else {
                        format!("({color})")
                    }
                ),
                format!(
                    "Ses: {}  {} Hz  {} kanal",
                    d.audio_codec.as_deref().unwrap_or("—"),
                    d.audio_sample_rate,
                    d.audio_channels
                ),
                format!(
                    "Çözücü: {}  ·  Kare: {}  ·  Düşen (vo/dec): {}/{}  ·  A/V: {av_text}",
                    s.hwdec_current,
                    s.frames_rendered,
                    s.vo_dropped_frames,
                    s.decoder_dropped_frames
                ),
            ];
            let mut hud = div()
                .absolute()
                .top(px(tema::TITLEBAR_H_MAX + tema::SPACE_3))
                .left(px(tema::SPACE_3))
                .p(px(tema::SPACE_3))
                .rounded(px(tema::RADIUS))
                .bg(pal.glass.to_hsla())
                .border_1()
                .border_color(pal.border_default.to_hsla())
                .flex()
                .flex_col()
                .gap(px(tema::SPACE_1))
                .text_size(sp(tema::FONT_SIZE_1 - 2.0))
                .text_color(pal.text_body.to_hsla());
            for line in lines {
                hud = hud.child(SharedString::from(line));
            }
            root = root.child(hud);
        }

        if let Some(bar) = controls_overlay {
            root = root.child(bar);
        }

        let drawer_w = self.player_drawer.width();
        if drawer_w > 1.0 {
            let mut tab_row = div().flex().flex_row().gap(px(tema::SPACE_1));
            for tab in PlayerDrawerTab::ALL {
                let active = tab == self.player_drawer_tab;
                tab_row = tab_row.child(
                    div()
                        .id(SharedString::from(format!("pdrawer-{}", tab.label())))
                        .cursor_pointer()
                        .px(px(tema::SPACE_2))
                        .py(px(tema::SPACE_1))
                        .rounded(px(tema::RADIUS))
                        .text_size(sp(tema::FONT_SIZE_1 - 2.0))
                        .bg(if active {
                            pal.renk_1.to_hsla()
                        } else {
                            pal.hover_overlay.to_hsla()
                        })
                        .text_color(if active {
                            pal.on_renk_1.to_hsla()
                        } else {
                            pal.text_body.to_hsla()
                        })
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.player_drawer_tab = tab;
                            cx.notify();
                        }))
                        .child(tab.label()),
                );
            }

            let content: AnyElement = match self.player_drawer_tab {
                PlayerDrawerTab::Picture => {
                    let p = self.picture_adjust;
                    let mirrored = self.mpv_engine.as_ref().is_some_and(MpvEngine::mirrored);
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(tema::SPACE_2))
                        .child(slider_step_row(
                            "pic-br",
                            format!("Parlaklık: {:+}", p.brightness),
                            cx.listener(move |this, _, _, cx| {
                                let mut n = this.picture_adjust;
                                n.brightness -= 5;
                                this.apply_picture_adjust(n, cx);
                            }),
                            cx.listener(move |this, _, _, cx| {
                                let mut n = this.picture_adjust;
                                n.brightness += 5;
                                this.apply_picture_adjust(n, cx);
                            }),
                        ))
                        .child(slider_step_row(
                            "pic-ct",
                            format!("Kontrast: {:+}", p.contrast),
                            cx.listener(move |this, _, _, cx| {
                                let mut n = this.picture_adjust;
                                n.contrast -= 5;
                                this.apply_picture_adjust(n, cx);
                            }),
                            cx.listener(move |this, _, _, cx| {
                                let mut n = this.picture_adjust;
                                n.contrast += 5;
                                this.apply_picture_adjust(n, cx);
                            }),
                        ))
                        .child(slider_step_row(
                            "pic-sat",
                            format!("Doygunluk: {:+}", p.saturation),
                            cx.listener(move |this, _, _, cx| {
                                let mut n = this.picture_adjust;
                                n.saturation -= 5;
                                this.apply_picture_adjust(n, cx);
                            }),
                            cx.listener(move |this, _, _, cx| {
                                let mut n = this.picture_adjust;
                                n.saturation += 5;
                                this.apply_picture_adjust(n, cx);
                            }),
                        ))
                        .child(slider_step_row(
                            "pic-sh",
                            format!("Keskinlik: {:+}", p.sharpness),
                            cx.listener(move |this, _, _, cx| {
                                let mut n = this.picture_adjust;
                                n.sharpness -= 10;
                                this.apply_picture_adjust(n, cx);
                            }),
                            cx.listener(move |this, _, _, cx| {
                                let mut n = this.picture_adjust;
                                n.sharpness += 10;
                                this.apply_picture_adjust(n, cx);
                            }),
                        ))
                        .child(slider_step_row(
                            "pic-crop",
                            format!("Kenar Kırpma: %{}", p.crop_percent),
                            cx.listener(move |this, _, _, cx| {
                                let mut n = this.picture_adjust;
                                n.crop_percent = (n.crop_percent - 1).max(0);
                                this.apply_picture_adjust(n, cx);
                            }),
                            cx.listener(move |this, _, _, cx| {
                                let mut n = this.picture_adjust;
                                n.crop_percent = (n.crop_percent + 1).min(20);
                                this.apply_picture_adjust(n, cx);
                            }),
                        ))
                        .child(
                            div()
                                .flex()
                                .flex_row()
                                .flex_wrap()
                                .gap(px(tema::SPACE_1))
                                .child(action_button(
                                    "pic-deint",
                                    if p.deinterlace {
                                        "Tarama Çözücü ✓"
                                    } else {
                                        "Tarama Çözücü"
                                    },
                                    false,
                                    cx.listener(|this, _, _, cx| {
                                        let mut n = this.picture_adjust;
                                        n.deinterlace = !n.deinterlace;
                                        this.apply_picture_adjust(n, cx);
                                    }),
                                ))
                                .child(action_button(
                                    "pic-mirror",
                                    if mirrored { "Aynalı ✓" } else { "Aynala" },
                                    false,
                                    cx.listener(|this, _, _, cx| {
                                        if let Some(e) = &this.mpv_engine {
                                            let _ = e.set_mirrored(!e.mirrored());
                                        }
                                        cx.notify();
                                    }),
                                ))
                                .child(action_button(
                                    "pic-aspect",
                                    match self.cached_aspect {
                                        AspectRatioOverride::Auto => "En-Boy: Oto",
                                        AspectRatioOverride::Ratio16x9 => "En-Boy: 16:9",
                                        AspectRatioOverride::Ratio4x3 => "En-Boy: 4:3",
                                        AspectRatioOverride::Ratio21x9 => "En-Boy: 21:9",
                                        AspectRatioOverride::Ratio1x1 => "En-Boy: 1:1",
                                        AspectRatioOverride::Ratio9x16 => "En-Boy: 9:16",
                                    },
                                    false,
                                    cx.listener(|this, _, _, cx| this.cycle_aspect_ratio(cx)),
                                ))
                                .child(action_button(
                                    "pic-view-reset",
                                    "Yakınlaştırmayı Sıfırla",
                                    false,
                                    cx.listener(|this, _, _, cx| this.reset_video_view(cx)),
                                ))
                                .child(action_button(
                                    "pic-reset",
                                    "Sıfırla",
                                    false,
                                    cx.listener(|this, _, _, cx| {
                                        this.apply_picture_adjust(PictureAdjust::default(), cx);
                                    }),
                                )),
                        )
                        .into_any_element()
                }
                PlayerDrawerTab::Sound => {
                    let s = self.sound_adjust;
                    let silence_on = self.silence_skip;
                    let stereo = self.stereo_downmix;
                    let cur_dev = self
                        .mpv_engine
                        .as_ref()
                        .map(MpvEngine::current_audio_device)
                        .unwrap_or_else(|| "auto".to_string());
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(tema::SPACE_2))
                        .child(action_button(
                            "snd-boost",
                            if s.boost_200 {
                                "%200 Ses Güçlendirme ✓"
                            } else {
                                "%200 Ses Güçlendirme"
                            },
                            false,
                            cx.listener(|this, _, _, cx| {
                                let mut n = this.sound_adjust;
                                n.boost_200 = !n.boost_200;
                                this.apply_sound_adjust(n, cx);
                            }),
                        ))
                        .child(action_button(
                            "snd-norm",
                            if s.normalize {
                                "Ses Dengeleme ✓"
                            } else {
                                "Ses Dengeleme"
                            },
                            false,
                            cx.listener(|this, _, _, cx| {
                                let mut n = this.sound_adjust;
                                n.normalize = !n.normalize;
                                this.apply_sound_adjust(n, cx);
                            }),
                        ))
                        .child(action_button(
                            "snd-silence",
                            if silence_on {
                                "Sessizliği Hızlandır (2.5×) ✓"
                            } else {
                                "Sessizliği Hızlandır (2.5×)"
                            },
                            false,
                            cx.listener(|this, _, _, cx| {
                                this.silence_skip = !this.silence_skip;
                                if let Some(e) = &this.mpv_engine {
                                    let _ = e.set_silence_skip(SilenceSkipConfig {
                                        enabled: this.silence_skip,
                                        ..SilenceSkipConfig::default()
                                    });
                                }
                                cx.notify();
                            }),
                        ))
                        .child(action_button(
                            "snd-stereo",
                            if stereo {
                                "Stereo İndirgeme ✓"
                            } else {
                                "Stereo İndirgeme"
                            },
                            false,
                            cx.listener(|this, _, _, cx| {
                                this.stereo_downmix = !this.stereo_downmix;
                                if let Some(e) = &this.mpv_engine {
                                    let _ = e.set_audio_output(AudioOutputConfig {
                                        stereo_downmix: this.stereo_downmix,
                                        ..AudioOutputConfig::default()
                                    });
                                }
                                cx.notify();
                            }),
                        ))
                        .child(slider_step_row(
                            "snd-delay",
                            format!("Ses Gecikmesi: {:+.1} s", self.audio_delay_sec),
                            cx.listener(|this, _, _, cx| this.adjust_audio_delay(-0.1, false, cx)),
                            cx.listener(|this, _, _, cx| this.adjust_audio_delay(0.1, false, cx)),
                        ))
                        .child(action_button(
                            "snd-delay-zero",
                            "Ses Gecikmesini Sıfırla",
                            false,
                            cx.listener(|this, _, _, cx| this.adjust_audio_delay(0.0, true, cx)),
                        ))
                        .child(
                            div()
                                .text_size(sp(tema::FONT_SIZE_1 - 2.0))
                                .text_color(pal.text_muted.to_hsla())
                                .child(SharedString::from(format!("Çıkış: {cur_dev}"))),
                        )
                        .child(action_button(
                            "snd-dev-cycle",
                            "Ses Aygıtını Değiştir",
                            false,
                            cx.listener(|this, _, _, cx| {
                                if let Some(e) = &this.mpv_engine {
                                    let devs = e.audio_devices();
                                    if !devs.is_empty() {
                                        let cur = e.current_audio_device();
                                        let idx = devs
                                            .iter()
                                            .position(|d| d.name == cur)
                                            .map_or(0, |i| (i + 1) % devs.len());
                                        let chosen = devs[idx].clone();
                                        let _ = e.set_audio_device(&chosen.name);
                                        this.status_line =
                                            format!("Ses aygıtı: {}", chosen.description);
                                    }
                                }
                                cx.notify();
                            }),
                        ))
                        .into_any_element()
                }
                PlayerDrawerTab::SubtitlesChapters => {
                    let chapters = self
                        .mpv_engine
                        .as_ref()
                        .map(MpvEngine::chapters)
                        .unwrap_or_default();
                    let mut chap_list = div().flex().flex_col().gap(px(tema::SPACE_1));
                    if chapters.is_empty() {
                        chap_list = chap_list.child(
                            div()
                                .text_size(sp(tema::FONT_SIZE_1 - 2.0))
                                .text_color(pal.text_muted.to_hsla())
                                .child("Bu dosyada bölüm bulunmuyor."),
                        );
                    } else {
                        for ch in chapters {
                            let t = ch.time_seconds;
                            let label = if ch.title.is_empty() {
                                format!("Bölüm {} — {}", ch.index + 1, format_seconds(t))
                            } else {
                                format!("{} — {}", ch.title, format_seconds(t))
                            };
                            chap_list = chap_list.child(
                                div()
                                    .id(SharedString::from(format!("chap-{}", ch.index)))
                                    .cursor_pointer()
                                    .px(px(tema::SPACE_2))
                                    .py(px(tema::SPACE_1))
                                    .rounded(px(tema::RADIUS))
                                    .bg(pal.surface.to_hsla())
                                    .text_size(sp(tema::FONT_SIZE_1 - 2.0))
                                    .text_color(pal.text_body.to_hsla())
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        if let Some(e) = &this.mpv_engine {
                                            let _ = e.seek(t, SeekPrecision::Exact);
                                        }
                                        cx.notify();
                                    }))
                                    .child(SharedString::from(label)),
                            );
                        }
                    }

                    div()
                        .flex()
                        .flex_col()
                        .gap(px(tema::SPACE_2))
                        .child(slider_step_row(
                            "sub-delay",
                            format!("Altyazı Gecikmesi: {:+.1} s", self.sub_delay_sec),
                            cx.listener(|this, _, _, cx| this.adjust_sub_delay(-0.1, false, cx)),
                            cx.listener(|this, _, _, cx| this.adjust_sub_delay(0.1, false, cx)),
                        ))
                        .child(slider_step_row(
                            "sub-scale",
                            format!("Altyazı Boyutu: {:.2}×", self.sub_scale),
                            cx.listener(|this, _, _, cx| {
                                this.sub_scale = (this.sub_scale - 0.1).clamp(0.4, 3.0);
                                if let Some(e) = &this.mpv_engine {
                                    let _ = e.set_subtitle_scale(this.sub_scale);
                                }
                                cx.notify();
                            }),
                            cx.listener(|this, _, _, cx| {
                                this.sub_scale = (this.sub_scale + 0.1).clamp(0.4, 3.0);
                                if let Some(e) = &this.mpv_engine {
                                    let _ = e.set_subtitle_scale(this.sub_scale);
                                }
                                cx.notify();
                            }),
                        ))
                        .child(
                            div()
                                .flex()
                                .flex_row()
                                .flex_wrap()
                                .gap(px(tema::SPACE_1))
                                .child(action_button(
                                    "sub-prev-line",
                                    "Önceki Satır",
                                    false,
                                    cx.listener(|this, _, _, _cx| {
                                        if let Some(e) = &this.mpv_engine {
                                            let _ = e.seek_subtitle(true);
                                        }
                                    }),
                                ))
                                .child(action_button(
                                    "sub-next-line",
                                    "Sonraki Satır",
                                    false,
                                    cx.listener(|this, _, _, _cx| {
                                        if let Some(e) = &this.mpv_engine {
                                            let _ = e.seek_subtitle(false);
                                        }
                                    }),
                                ))
                                .child(action_button(
                                    "sub-secondary-cycle",
                                    "İkincil Altyazı (Üst)",
                                    false,
                                    cx.listener(|this, _, _, cx| this.cycle_secondary_subtitle(cx)),
                                )),
                        )
                        .child(
                            div()
                                .text_size(sp(tema::FONT_SIZE_1 - 2.0))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(pal.text_label.to_hsla())
                                .child("Bölümler"),
                        )
                        .child(chap_list)
                        .into_any_element()
                }
                PlayerDrawerTab::QueueHistory => {
                    let cur_path = self.current_media_path.clone();
                    let is_fav = cur_path
                        .as_deref()
                        .is_some_and(|p| self.history.is_favorite(p));
                    let bookmarks = cur_path
                        .as_deref()
                        .map(|p| self.history.bookmarks_for(p))
                        .unwrap_or_default();
                    let recent = self.history.recent_entries(&self.history_filter, 8);

                    let mut bm_list = div().flex().flex_row().flex_wrap().gap(px(tema::SPACE_1));
                    for (idx, bm) in bookmarks.iter().enumerate() {
                        let t = bm.seconds;
                        bm_list = bm_list.child(
                            div()
                                .id(SharedString::from(format!("bm-{idx}")))
                                .cursor_pointer()
                                .px(px(tema::SPACE_2))
                                .py(px(tema::SPACE_1 * 0.5))
                                .rounded(px(tema::RADIUS))
                                .bg(pal.surface.to_hsla())
                                .border_1()
                                .border_color(pal.border_decorative.to_hsla())
                                .text_size(sp(tema::FONT_SIZE_1 - 3.0))
                                .text_color(pal.renk_1.to_hsla())
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    if let Some(e) = &this.mpv_engine {
                                        let _ = e.seek(t, SeekPrecision::Exact);
                                    }
                                    cx.notify();
                                }))
                                .child(SharedString::from(format_seconds(t))),
                        );
                    }

                    let mut q_list = div().flex().flex_col().gap(px(tema::SPACE_1));
                    for (idx, qpath) in self.queue_store.items.iter().enumerate().take(8) {
                        let fname = qpath
                            .file_name()
                            .and_then(|s| s.to_str())
                            .unwrap_or("medya")
                            .to_string();
                        let active = self.queue_store.current_index == Some(idx);
                        let open_p = qpath.clone();
                        q_list = q_list.child(
                            div()
                                .flex()
                                .flex_row()
                                .items_center()
                                .gap(px(tema::SPACE_1))
                                .child(
                                    div()
                                        .id(SharedString::from(format!("q-item-{idx}")))
                                        .flex_1()
                                        .min_w(px(0.0))
                                        .overflow_hidden()
                                        .whitespace_nowrap()
                                        .text_ellipsis()
                                        .cursor_pointer()
                                        .px(px(tema::SPACE_2))
                                        .py(px(tema::SPACE_1 * 0.5))
                                        .rounded(px(tema::RADIUS))
                                        .bg(if active {
                                            pal.renk_1.with_alpha(0x22).to_hsla()
                                        } else {
                                            pal.surface.to_hsla()
                                        })
                                        .text_size(sp(tema::FONT_SIZE_1 - 2.0))
                                        .text_color(pal.text_body.to_hsla())
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.open_media_path(open_p.clone(), true, cx);
                                        }))
                                        .child(SharedString::from(fname)),
                                )
                                .child(
                                    div()
                                        .id(SharedString::from(format!("q-del-{idx}")))
                                        .cursor_pointer()
                                        .px(px(tema::SPACE_1))
                                        .text_size(sp(tema::FONT_SIZE_1 - 2.0))
                                        .text_color(pal.text_muted.to_hsla())
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.queue_store.remove_at(idx);
                                            this.persist_queue();
                                            cx.notify();
                                        }))
                                        .child("×"),
                                ),
                        );
                    }

                    let mut h_list = div().flex().flex_col().gap(px(tema::SPACE_1));
                    for (idx, row) in recent.iter().enumerate() {
                        let fname = row
                            .path
                            .file_name()
                            .and_then(|s| s.to_str())
                            .unwrap_or("dosya");
                        let badge = if row.favorite { "★ " } else { "" };
                        let label = format!(
                            "{badge}{fname} — {} / {}",
                            format_seconds(row.position),
                            format_seconds(row.duration)
                        );
                        let p = row.path.clone();
                        h_list = h_list.child(
                            div()
                                .id(SharedString::from(format!("hist-{idx}")))
                                .cursor_pointer()
                                .overflow_hidden()
                                .whitespace_nowrap()
                                .text_ellipsis()
                                .px(px(tema::SPACE_2))
                                .py(px(tema::SPACE_1 * 0.5))
                                .rounded(px(tema::RADIUS))
                                .bg(pal.surface.to_hsla())
                                .text_size(sp(tema::FONT_SIZE_1 - 2.0))
                                .text_color(pal.text_body.to_hsla())
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.open_media_path(p.clone(), true, cx);
                                }))
                                .child(SharedString::from(label)),
                        );
                    }

                    div()
                        .flex()
                        .flex_col()
                        .gap(px(tema::SPACE_2))
                        .child(
                            div()
                                .flex()
                                .flex_row()
                                .flex_wrap()
                                .gap(px(tema::SPACE_1))
                                .child(action_button(
                                    "bm-toggle",
                                    "+Yer İmi (B)",
                                    false,
                                    cx.listener(|this, _, _, cx| this.toggle_bookmark(cx)),
                                ))
                                .child(action_button(
                                    "bm-prev",
                                    "◀ İmi",
                                    false,
                                    cx.listener(|this, _, _, cx| this.jump_bookmark(true, cx)),
                                ))
                                .child(action_button(
                                    "bm-next",
                                    "İmi ▶",
                                    false,
                                    cx.listener(|this, _, _, cx| this.jump_bookmark(false, cx)),
                                ))
                                .child(action_button(
                                    "fav-toggle",
                                    if is_fav { "★ Favori" } else { "☆ Favori" },
                                    false,
                                    cx.listener(|this, _, _, cx| this.toggle_favorite(cx)),
                                )),
                        )
                        .child(bm_list)
                        .child(
                            div()
                                .text_size(sp(tema::FONT_SIZE_1 - 2.0))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(pal.text_label.to_hsla())
                                .child(SharedString::from(format!(
                                    "Kuyruk ({})",
                                    self.queue_store.items.len()
                                ))),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_row()
                                .flex_wrap()
                                .gap(px(tema::SPACE_1))
                                .child(action_button(
                                    "q-open-list",
                                    "Liste Aç",
                                    false,
                                    cx.listener(|this, _, _, cx| this.open_playlist_dialog(cx)),
                                ))
                                .child(action_button(
                                    "q-save-list",
                                    "Kaydet",
                                    false,
                                    cx.listener(|this, _, _, cx| this.save_playlist_dialog(cx)),
                                ))
                                .child(action_button(
                                    "q-clear-list",
                                    "Temizle",
                                    false,
                                    cx.listener(|this, _, _, cx| {
                                        this.queue_store.clear();
                                        this.persist_queue();
                                        cx.notify();
                                    }),
                                )),
                        )
                        .child(q_list)
                        .child(
                            div()
                                .flex()
                                .flex_row()
                                .justify_between()
                                .items_center()
                                .child(
                                    div()
                                        .text_size(sp(tema::FONT_SIZE_1 - 2.0))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(pal.text_label.to_hsla())
                                        .child("Son İzlenenler"),
                                )
                                .child(action_button(
                                    "hist-clear",
                                    "Geçmişi Temizle",
                                    false,
                                    cx.listener(|this, _, _, cx| {
                                        this.history.clear_history_keep_pins();
                                        this.persist_history();
                                        this.show_osd(
                                            "İzleme geçmişi temizlendi (favoriler korundu).",
                                        );
                                        cx.notify();
                                    }),
                                )),
                        )
                        .child(
                            div()
                                .id("hist-filter-input")
                                .role(Role::TextInput)
                                .aria_label("Geçmişte ara")
                                .cursor_pointer()
                                .px(px(tema::SPACE_2))
                                .py(px(tema::SPACE_1 * 0.5))
                                .rounded(px(tema::RADIUS))
                                .bg(pal.surface.to_hsla())
                                .border_1()
                                .border_color(if self.history_filter_editing {
                                    pal.renk_1.to_hsla()
                                } else {
                                    pal.border_decorative.to_hsla()
                                })
                                .text_size(sp(tema::FONT_SIZE_1 - 2.0))
                                .text_color(pal.text_body.to_hsla())
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.history_filter_editing = true;
                                    cx.notify();
                                }))
                                .child(SharedString::from(if self.history_filter_editing {
                                    format!("Ara: {}|", self.history_filter)
                                } else if self.history_filter.is_empty() {
                                    "Geçmişte ara...".to_string()
                                } else {
                                    format!("Ara: {}", self.history_filter)
                                })),
                        )
                        .child(h_list)
                        .into_any_element()
                }
            };

            let drawer_panel = div()
                .absolute()
                .top(px(tema::TITLEBAR_H_MAX + tema::SPACE_2))
                .right(px(tema::SPACE_2))
                .bottom(px(tema::SPACE_5 * 3.0))
                .w(px(drawer_w))
                .overflow_hidden()
                .p(px(tema::SPACE_3))
                .rounded(px(tema::RADIUS))
                .bg(pal.panel.to_hsla())
                .border_1()
                .border_color(pal.border_default.to_hsla())
                .flex()
                .flex_col()
                .gap(px(tema::SPACE_2))
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .justify_between()
                        .items_center()
                        .child(
                            div()
                                .text_size(sp(tema::FONT_SIZE_2))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(pal.text_label.to_hsla())
                                .child("Gelişmiş Ayarlar"),
                        )
                        .child(action_button(
                            "btn-pdrawer-close",
                            "Kapat",
                            false,
                            cx.listener(|this, _, _, cx| {
                                this.player_drawer.set_open(false);
                                this.last_frame = Instant::now();
                                cx.notify();
                            }),
                        )),
                )
                .child(tab_row)
                .child(content);

            root = root.child(drawer_panel);
        }

        root.into_any_element()
    }

    fn render_editor_tab(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let pal = palette();
        let drawer_width = self.inspector.width();
        let drawer_open = self.inspector.is_open();
        let playing = self.editor_playing;
        let selected_clip = self.timeline.clips().get(self.selected_clip).cloned();

        let monitor = div()
            .flex_1()
            .flex()
            .flex_col()
            .gap(px(tema::SPACE_2))
            .child(
                div()
                    .flex_1()
                    .rounded(px(tema::RADIUS))
                    .bg(pal.app_bg.to_hsla())
                    .border_1()
                    .border_color(pal.border_default.to_hsla())
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .gap(px(tema::SPACE_1))
                    .child(
                        div()
                            .text_size(sp(tema::FONT_SIZE_3))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(pal.text_body.to_hsla())
                            .child(if playing {
                                "Kurgu Önizleme Oynuyor"
                            } else {
                                "Kurgu Monitörü"
                            }),
                    )
                    .child(
                        div()
                            .text_size(sp(tema::FONT_SIZE_1))
                            .text_color(pal.renk_1.to_hsla())
                            .child(SharedString::from(format!(
                                "{} / {}",
                                self.playhead.format_tc(),
                                self.timeline.duration().format_tc()
                            ))),
                    ),
            )
            .child(
                div()
                    .h(px(46.0))
                    .px(px(tema::SPACE_3))
                    .rounded(px(tema::RADIUS))
                    .bg(pal.panel.to_hsla())
                    .border_1()
                    .border_color(pal.border_default.to_hsla())
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(tema::SPACE_2))
                            .child(action_button(
                                "btn-ed-play",
                                if playing { "Duraklat" } else { "Oynat" },
                                true,
                                cx.listener(|this, _, _, cx| this.toggle_editor_play(cx)),
                            ))
                            .child(action_button(
                                "btn-ed-split",
                                "Böl",
                                false,
                                cx.listener(|this, _, _, cx| this.split_at_playhead(cx)),
                            ))
                            .child(action_button(
                                "btn-ed-del",
                                "Sil",
                                false,
                                cx.listener(|this, _, _, cx| this.delete_selected_clip(cx)),
                            ))
                            .child(action_button(
                                "btn-ed-undo",
                                "Geri Al",
                                false,
                                cx.listener(|this, _, _, cx| this.undo(cx)),
                            ))
                            .child(action_button(
                                "btn-ed-redo",
                                "Yinele",
                                false,
                                cx.listener(|this, _, _, cx| this.redo(cx)),
                            )),
                    )
                    .child(action_button(
                        "btn-inspector-toggle",
                        if drawer_open {
                            "Denetçi Gizle"
                        } else {
                            "Denetçi Aç"
                        },
                        false,
                        cx.listener(|this, _, _, cx| this.toggle_inspector(cx)),
                    )),
            );

        let inspector_panel = if drawer_width > 1.0 {
            let mut subtabs = div().flex().flex_row().gap(px(tema::SPACE_1));
            for tab in InspectorTab::ALL {
                let active = tab == self.inspector_tab;
                subtabs = subtabs.child(
                    div()
                        .id(SharedString::from(format!("insp-{}", tab.label())))
                        .cursor_pointer()
                        .px(px(tema::SPACE_2))
                        .py(px(tema::SPACE_1))
                        .rounded(px(tema::RADIUS))
                        .text_size(sp(tema::FONT_SIZE_1 - 1.0))
                        .font_weight(if active {
                            FontWeight::SEMIBOLD
                        } else {
                            FontWeight::NORMAL
                        })
                        .bg(if active {
                            pal.renk_1.to_hsla()
                        } else {
                            pal.hover_overlay.to_hsla()
                        })
                        .text_color(if active {
                            pal.on_renk_1.to_hsla()
                        } else {
                            pal.text_body.to_hsla()
                        })
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.inspector_tab = tab;
                            cx.notify();
                        }))
                        .child(tab.label()),
                );
            }

            let detail_text = match (self.inspector_tab, selected_clip) {
                (InspectorTab::Clip, Some(c)) => format!(
                    "Klip: {}\nKaynak: {}\nHız: {:.2}×\nSüre: {}",
                    c.label,
                    c.source_path,
                    c.speed,
                    c.timeline_duration().format_tc()
                ),
                (InspectorTab::Color, Some(c)) => format!(
                    "Parlaklık: {:.2}\nKontrast: {:.2}\nDoygunluk: {:.2}\nSıcaklık: {:.2}",
                    c.effects.brightness,
                    c.effects.contrast,
                    c.effects.saturation,
                    c.effects.temperature
                ),
                (InspectorTab::Audio, Some(c)) => format!(
                    "Ses Düzeyi: {:.0}%\nSessiz: {}",
                    c.effects.volume * 100.0,
                    if c.effects.muted { "Evet" } else { "Hayır" }
                ),
                (InspectorTab::Text, _) => "Metin katmanı ayarları yakında eklenecek.".to_string(),
                (InspectorTab::Export, _) => {
                    "Dışa aktarım ayarları çekirdek bağlantısından sonra açılacak.".to_string()
                }
                (_, None) => "Başlamak için bir video klibi yükleyin.".to_string(),
            };

            Some(
                div()
                    .w(px(drawer_width))
                    .overflow_hidden()
                    .rounded(px(tema::RADIUS))
                    .bg(pal.panel.to_hsla())
                    .border_1()
                    .border_color(pal.border_default.to_hsla())
                    .p(px(tema::SPACE_3))
                    .flex()
                    .flex_col()
                    .gap(px(tema::SPACE_3))
                    .child(
                        div()
                            .text_size(sp(tema::FONT_SIZE_2))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(pal.text_label.to_hsla())
                            .child("Denetçi"),
                    )
                    .child(subtabs)
                    .child(
                        div()
                            .flex_1()
                            .p(px(tema::SPACE_3))
                            .rounded(px(tema::RADIUS))
                            .bg(pal.surface.to_hsla())
                            .text_size(sp(tema::FONT_SIZE_1))
                            .text_color(pal.text_body.to_hsla())
                            .child(SharedString::from(detail_text)),
                    ),
            )
        } else {
            None
        };

        let mut upper = div()
            .flex_1()
            .flex()
            .flex_row()
            .gap(px(tema::SPACE_3))
            .child(monitor);
        if let Some(panel) = inspector_panel {
            upper = upper.child(panel);
        }

        let mut timeline_clips = div()
            .flex_1()
            .flex()
            .flex_row()
            .items_center()
            .gap(px(tema::SPACE_1));

        for (i, clip) in self.timeline.clips().iter().enumerate() {
            let selected = i == self.selected_clip;
            let start = self.timeline.clip_start(i).unwrap_or_default();
            let mid = EditTime(start.0 + clip.timeline_duration().0 / 2);
            timeline_clips = timeline_clips.child(
                div()
                    .id(SharedString::from(format!("clip-{}", clip.id)))
                    .flex_grow(1.0)
                    .h(px(64.0))
                    .min_w(px(60.0))
                    .px(px(tema::SPACE_3))
                    .rounded(px(tema::RADIUS))
                    .cursor_pointer()
                    .bg(if selected {
                        pal.renk_1.with_alpha(0x38).to_hsla()
                    } else {
                        pal.renk_3.with_alpha(0x26).to_hsla()
                    })
                    .border_1()
                    .border_color(if selected {
                        pal.renk_1.to_hsla()
                    } else {
                        pal.border_default.to_hsla()
                    })
                    .flex()
                    .flex_col()
                    .justify_center()
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.selected_clip = i;
                        this.playhead = mid;
                        cx.notify();
                    }))
                    .child(
                        div()
                            .text_size(sp(tema::FONT_SIZE_1))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(pal.text_body.to_hsla())
                            .child(SharedString::from(clip.label.clone())),
                    )
                    .child(
                        div()
                            .text_size(sp(tema::FONT_SIZE_1 - 2.0))
                            .text_color(pal.text_muted.to_hsla())
                            .child(SharedString::from(clip.timeline_duration().format_tc())),
                    ),
            );
        }

        let timeline_dock = div()
            .h(px(140.0))
            .p(px(tema::SPACE_3))
            .rounded(px(tema::RADIUS))
            .bg(pal.panel.to_hsla())
            .border_1()
            .border_color(pal.border_default.to_hsla())
            .flex()
            .flex_col()
            .gap(px(tema::SPACE_2))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .justify_between()
                    .child(
                        div()
                            .text_size(sp(tema::FONT_SIZE_1))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(pal.text_label.to_hsla())
                            .child("Zaman Çizelgesi"),
                    )
                    .child(
                        div()
                            .text_size(sp(tema::FONT_SIZE_1 - 1.0))
                            .text_color(pal.text_muted.to_hsla())
                            .child(SharedString::from(format!(
                                "{} klip · Toplam {}",
                                self.timeline.clips().len(),
                                self.timeline.duration().format_tc()
                            ))),
                    ),
            )
            .child(timeline_clips);

        div()
            .flex_1()
            .flex()
            .flex_col()
            .p(px(tema::SPACE_3))
            .gap(px(tema::SPACE_3))
            .child(upper)
            .child(timeline_dock)
            .into_any_element()
    }

    fn render_settings_tab(&self, cx: &mut Context<Self>) -> AnyElement {
        let pal = palette();
        let hw_mode = if self.hwdec == HardwareDecoding::No {
            "Yazılım"
        } else {
            "Otomatik Kopya"
        };
        let rows = [
            ("libmpv Durumu", self.mpv_status.as_str()),
            (
                "Vulkan Ton Eşleme Aygıtı",
                if self.vulkan_available { "Var" } else { "Yok" },
            ),
            ("ffmpeg", self.ffmpeg_status.as_str()),
            ("ffprobe", self.ffprobe_status.as_str()),
            ("Veri Klasörü", self.storage_dir.to_str().unwrap_or("—")),
            (
                "Aktif Oynatma Odağı",
                self.focus.owner().map(SurfaceId::label).unwrap_or("Boş"),
            ),
        ];

        let mut list = div().flex().flex_col().gap(px(tema::SPACE_2));
        for (k, v) in rows {
            list = list.child(
                div()
                    .p(px(tema::SPACE_3))
                    .rounded(px(tema::RADIUS))
                    .bg(pal.panel.to_hsla())
                    .border_1()
                    .border_color(pal.border_default.to_hsla())
                    .flex()
                    .flex_row()
                    .justify_between()
                    .gap(px(tema::SPACE_3))
                    .child(
                        div()
                            .flex_shrink_0()
                            .text_color(pal.text_label.to_hsla())
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(k),
                    )
                    .child(
                        div()
                            .min_w(px(0.0))
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .text_ellipsis()
                            .text_color(pal.text_body.to_hsla())
                            .child(SharedString::from(v.to_string())),
                    ),
            );
        }

        let controls = div()
            .flex()
            .flex_row()
            .flex_wrap()
            .gap(px(tema::SPACE_2))
            .child(action_button(
                "set-hwdec",
                if self.hwdec == HardwareDecoding::No {
                    "Donanım Çözme: Yazılım"
                } else {
                    "Donanım Çözme: Otomatik Kopya"
                },
                false,
                cx.listener(|this, _, _, cx| this.toggle_hwdec(cx)),
            ))
            .child(action_button(
                "set-hdr",
                if self.cached_tone_mapping {
                    "HDR Ton Eşleme: Açık"
                } else {
                    "HDR Ton Eşleme: Kapalı"
                },
                false,
                cx.listener(|this, _, _, cx| this.toggle_tone_mapping(cx)),
            ))
            .child(action_button(
                "set-motion",
                if self.reduced_motion {
                    "İndirgenmiş Hareket: Açık"
                } else {
                    "İndirgenmiş Hareket: Kapalı"
                },
                false,
                cx.listener(|this, _, _, cx| this.toggle_reduced_motion(cx)),
            ))
            .child(action_button(
                "set-media-ctrl",
                if self.settings.media_controls {
                    "Ortam Tuşları (SMTC): Açık"
                } else {
                    "Ortam Tuşları (SMTC): Kapalı"
                },
                false,
                cx.listener(|this, _, _, cx| this.toggle_media_controls(cx)),
            ))
            .child(action_button(
                "set-resume",
                if self.settings.auto_resume {
                    "Otomatik Devam: Açık"
                } else {
                    "Otomatik Devam: Kapalı"
                },
                false,
                cx.listener(|this, _, _, cx| this.toggle_auto_resume(cx)),
            ))
            .child(action_button(
                "set-open-data",
                "Veri Klasörünü Aç",
                false,
                cx.listener(|this, _, _, _cx| this.open_data_dir()),
            ))
            .child(action_button(
                "set-reset-all",
                "Varsayılana Sıfırla",
                false,
                cx.listener(|this, _, _, cx| this.reset_settings(cx)),
            ));

        let scale_row = div()
            .flex()
            .flex_row()
            .flex_wrap()
            .items_center()
            .gap(px(tema::SPACE_2))
            .child(
                div()
                    .text_size(sp(tema::FONT_SIZE_1 - 1.0))
                    .text_color(pal.text_label.to_hsla())
                    .child("Arayüz Ölçeği:"),
            )
            .child(action_button(
                "scale-100",
                if (self.settings.ui_scale - 1.0).abs() < 0.02 {
                    "%100 ✓"
                } else {
                    "%100"
                },
                false,
                cx.listener(|this, _, _, cx| this.set_ui_scale(1.0, cx)),
            ))
            .child(action_button(
                "scale-115",
                if (self.settings.ui_scale - 1.15).abs() < 0.02 {
                    "%115 ✓"
                } else {
                    "%115"
                },
                false,
                cx.listener(|this, _, _, cx| this.set_ui_scale(1.15, cx)),
            ))
            .child(action_button(
                "scale-125",
                if (self.settings.ui_scale - 1.25).abs() < 0.02 {
                    "%125 ✓"
                } else {
                    "%125"
                },
                false,
                cx.listener(|this, _, _, cx| this.set_ui_scale(1.25, cx)),
            ))
            .child(action_button(
                "scale-150",
                if (self.settings.ui_scale - 1.50).abs() < 0.02 {
                    "%150 ✓"
                } else {
                    "%150"
                },
                false,
                cx.listener(|this, _, _, cx| this.set_ui_scale(1.50, cx)),
            ));

        let cur_pal = palette();
        let all_palettes = palettes();
        let mut dark_chips = div().flex().flex_row().flex_wrap().gap(px(tema::SPACE_1));
        let mut light_chips = div().flex().flex_row().flex_wrap().gap(px(tema::SPACE_1));
        for p in all_palettes {
            let selected = cur_pal.name == p.name;
            let name = p.name;
            let title = if selected {
                format!("{} ✓", p.title)
            } else {
                p.title.to_string()
            };
            let chip = div()
                .id(SharedString::from(format!("theme-{name}")))
                .role(Role::Button)
                .aria_label(SharedString::from(format!("Tema: {}", p.title)))
                .aria_selected(selected)
                .cursor_pointer()
                .px(px(tema::SPACE_2 + 2.0))
                .py(px(tema::SPACE_1))
                .rounded(px(tema::RADIUS))
                .bg(p.surface.to_hsla())
                .border_1()
                .border_color(if selected {
                    cur_pal.renk_1.to_hsla()
                } else {
                    p.border_decorative.to_hsla()
                })
                .flex()
                .flex_row()
                .items_center()
                .gap(px(tema::SPACE_1))
                .text_size(sp(tema::FONT_SIZE_1 - 2.0))
                .text_color(p.text_body.to_hsla())
                .on_click(cx.listener(move |this, _, _window, cx| {
                    this.settings.theme_name = name.to_string();
                    this.settings.theme_chosen_by_user = true;
                    this.settings.theme_follow_system = false;
                    use_palette(name);
                    this.persist_settings();
                    this.show_osd(format!("Tema: {name}"));
                    cx.notify();
                }))
                .child(
                    div()
                        .w(px(10.0))
                        .h(px(10.0))
                        .rounded(px(5.0))
                        .bg(p.renk_1.to_hsla()),
                )
                .child(SharedString::from(title));
            if p.light {
                light_chips = light_chips.child(chip);
            } else {
                dark_chips = dark_chips.child(chip);
            }
        }

        let theme_section = div()
            .p(px(tema::SPACE_3))
            .rounded(px(tema::RADIUS))
            .bg(pal.panel.to_hsla())
            .border_1()
            .border_color(pal.border_default.to_hsla())
            .flex()
            .flex_col()
            .gap(px(tema::SPACE_2))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .flex_wrap()
                    .justify_between()
                    .items_center()
                    .gap(px(tema::SPACE_2))
                    .child(
                        div()
                            .text_size(sp(tema::FONT_SIZE_2))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(pal.text_label.to_hsla())
                            .child(SharedString::from(format!(
                                "Temalar ({} · Etkin: {})",
                                all_palettes.len(),
                                cur_pal.title
                            ))),
                    )
                    .child(action_button(
                        "theme-follow-sys",
                        if self.settings.theme_follow_system {
                            "Sistem Temasını İzle: Açık ✓"
                        } else {
                            "Sistem Temasını İzle: Kapalı"
                        },
                        self.settings.theme_follow_system,
                        cx.listener(|this, _, window, cx| {
                            this.settings.theme_follow_system = !this.settings.theme_follow_system;
                            this.apply_active_theme(window);
                            this.persist_settings();
                            cx.notify();
                        }),
                    )),
            )
            .child(
                div()
                    .text_size(sp(tema::FONT_SIZE_1 - 2.0))
                    .text_color(pal.text_muted.to_hsla())
                    .child("Koyu Temalar"),
            )
            .child(dark_chips)
            .child(
                div()
                    .text_size(sp(tema::FONT_SIZE_1 - 2.0))
                    .text_color(pal.text_muted.to_hsla())
                    .child("Açık Temalar"),
            )
            .child(light_chips);

        div()
            .id("settings-scroll")
            .flex_1()
            .overflow_y_scroll()
            .p(px(tema::SPACE_4))
            .flex()
            .flex_col()
            .gap(px(tema::SPACE_3))
            .child(
                div()
                    .text_size(sp(tema::FONT_SIZE_3))
                    .font_weight(FontWeight::BOLD)
                    .text_color(pal.renk_1.to_hsla())
                    .child("Ayarlar ve Sistem Durumu"),
            )
            .child(
                div()
                    .text_size(sp(tema::FONT_SIZE_1 - 1.0))
                    .text_color(pal.text_muted.to_hsla())
                    .child(SharedString::from(format!("Etkin çözücü: {hw_mode}"))),
            )
            .child(controls)
            .child(scale_row)
            .child(theme_section)
            .child(list)
            .into_any_element()
    }

    fn open_shrink_dialog(&mut self, cx: &mut Context<Self>) {
        let rx = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: true,
            prompt: Some("Küçültülecek video dosyalarını seçin".into()),
        });
        cx.spawn(async move |this, cx| {
            if let Ok(Ok(Some(paths))) = rx.await
                && !paths.is_empty()
            {
                let _ = this.update(cx, |app, cx| {
                    app.add_shrink_files(paths, cx);
                });
            }
        })
        .detach();
    }

    fn add_shrink_files(&mut self, paths: Vec<PathBuf>, cx: &mut Context<Self>) {
        let mut added = 0usize;
        for p in paths {
            if !self.shrink_queue.contains(&p) {
                self.shrink_queue.push(p);
                added += 1;
            }
        }
        if added > 0 {
            self.shrink_last_outcome = None;
            self.status_line = format!(
                "{added} dosya kuyruğa eklendi (toplam: {}).",
                self.shrink_queue.len()
            );
            if let Some(first) = self.shrink_queue.first().cloned() {
                self.probe_shrink_preview(first, cx);
            }
        }
        cx.notify();
    }

    fn probe_shrink_preview(&mut self, input: PathBuf, cx: &mut Context<Self>) {
        if let Some(prev) = self.shrink_measure_handle.take() {
            prev.cancel();
        }
        self.shrink_measure_stage = Some("Dosya inceleniyor...".to_string());
        self.shrink_measured = None;
        self.shrink_preview = None;
        self.shrink_preview_error = None;
        let opts = self.shrink_options.clone();
        let task = cx
            .background_executor()
            .spawn(async move { ProbeCache::load(&input).map(Arc::new) });
        cx.spawn(async move |this, cx| {
            let res = task.await;
            let _ = this.update(cx, |app, cx| {
                match res {
                    Ok(cache) => {
                        app.shrink_probe_cache = Some(Arc::clone(&cache));
                        app.shrink_measure_handle = Some(PreviewMeasureHandle::start(cache, opts));
                    }
                    Err(err) => {
                        app.shrink_probe_cache = None;
                        app.shrink_measure_stage = None;
                        app.shrink_preview_error = Some(err);
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn refresh_shrink_preview(&mut self) {
        if let Some(prev) = self.shrink_measure_handle.take() {
            prev.cancel();
        }
        self.shrink_measured = None;
        if let Some(ref cache) = self.shrink_probe_cache {
            self.shrink_measure_stage = Some("Ölçüm hazırlanıyor...".to_string());
            self.shrink_preview_error = None;
            self.shrink_measure_handle = Some(PreviewMeasureHandle::start(
                Arc::clone(cache),
                self.shrink_options.clone(),
            ));
        }
    }

    fn pick_shrink_output_dir(&mut self, cx: &mut Context<Self>) {
        let rx = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some("Çıktı klasörünü seçin".into()),
        });
        cx.spawn(async move |this, cx| {
            if let Ok(Ok(Some(paths))) = rx.await
                && let Some(dir) = paths.into_iter().next()
            {
                let _ = this.update(cx, |app, cx| {
                    app.shrink_options.output_dir = Some(dir);
                    cx.notify();
                });
            }
        })
        .detach();
    }

    fn run_manual_trim(&mut self, source: PathBuf, target_mb: f64, cx: &mut Context<Self>) {
        self.show_osd("Kayıpsız sondan kırpma başlatıldı...");
        cx.notify();
        let task = cx
            .background_executor()
            .spawn(async move { trim_output_manual(&source, target_mb, TrimSide::End) });
        cx.spawn(async move |this, cx| {
            let res = task.await;
            let _ = this.update(cx, |app, cx| {
                match res {
                    Ok((out_path, mb)) => {
                        app.show_osd(format!(
                            "Kırpma tamamlandı: {:.2} MB ({})",
                            mb,
                            out_path
                                .file_name()
                                .and_then(|s| s.to_str())
                                .unwrap_or("çıktı")
                        ));
                    }
                    Err(err) => app.show_osd(format!("Kırpma başarısız: {err}")),
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn start_shrink(&mut self, cx: &mut Context<Self>) {
        if self.shrink_handle.as_ref().is_some_and(|h| h.snapshot().0) {
            return;
        }
        if self.shrink_queue.is_empty() {
            self.status_line = "Önce en az bir video dosyası ekleyin.".to_string();
            cx.notify();
            return;
        }
        if let Some(prev) = self.shrink_measure_handle.take() {
            prev.cancel();
            self.shrink_measure_stage = None;
        }
        self.shrink_last_outcome = None;
        self.shrink_last_progress = None;
        self.shrink_last_overshoot = None;
        self.shrink_last_items.clear();
        self.shrink_handle = Some(ShrinkBatchHandle::start(
            self.shrink_queue.clone(),
            self.shrink_options.clone(),
            self.shrink_measured.clone(),
        ));
        self.status_line = format!(
            "Toplu küçültme başlatıldı ({} dosya)...",
            self.shrink_queue.len()
        );
        cx.notify();
    }

    fn cancel_shrink(&mut self, cx: &mut Context<Self>) {
        if let Some(handle) = &self.shrink_handle {
            handle.cancel();
            self.status_line = "Küçültme iptal ediliyor...".to_string();
            cx.notify();
        }
    }

    fn open_compare_panel(
        &mut self,
        source_path: PathBuf,
        output_path: PathBuf,
        input_mb: f64,
        output_mb: f64,
        cx: &mut Context<Self>,
    ) {
        let engine = match MpvEngine::new_with_options(HardwareDecoding::No) {
            Ok(e) => e,
            Err(err) => {
                self.status_line = format!("Karşılaştırma motoru açılamadı: {err}");
                cx.notify();
                return;
            }
        };
        let target = output_path.to_string_lossy().to_string();
        if let Err(err) = engine.open_blocking(&target, Duration::from_secs(10)) {
            self.status_line = format!("Karşılaştırma dosyası açılamadı: {err}");
            cx.notify();
            return;
        }
        let _ = engine.pause();
        self.compare = Some(ComparisonState {
            engine,
            surface: PlayerSurfaceState::default(),
            source_path,
            output_path,
            input_mb,
            output_mb,
            showing_output: true,
            playing: false,
            seeking: false,
        });
        self.status_line = "Karşılaştırma hazır (A/B veya Tab ile değiştirin).".to_string();
        cx.notify();
    }

    fn close_compare_panel(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(mut cmp) = self.compare.take() {
            self.focus.release(SurfaceId::Comparison);
            let _ = cmp.engine.pause();
            cmp.surface.clear(window);
        }
        cx.notify();
    }

    fn toggle_compare_play(&mut self, cx: &mut Context<Self>) {
        let Some(ref mut cmp) = self.compare else {
            return;
        };
        if cmp.playing {
            cmp.playing = false;
            self.focus.release(SurfaceId::Comparison);
            let _ = cmp.engine.pause();
        } else {
            let _ = self.focus.claim(SurfaceId::Comparison);
            self.player_playing = false;
            self.editor_playing = false;
            if let Some(main) = &self.mpv_engine {
                let _ = main.pause();
            }
            if let Err(err) = cmp.engine.play() {
                self.status_line = format!("Karşılaştırma oynatılamadı: {err}");
                cx.notify();
                return;
            }
            cmp.playing = true;
        }
        cx.notify();
    }

    fn toggle_compare_source(&mut self, cx: &mut Context<Self>) {
        let Some(ref mut cmp) = self.compare else {
            return;
        };
        let pos = cmp.engine.position();
        let was_playing = cmp.playing;
        cmp.showing_output = !cmp.showing_output;
        let target = if cmp.showing_output {
            cmp.output_path.to_string_lossy().to_string()
        } else {
            cmp.source_path.to_string_lossy().to_string()
        };
        if let Err(err) = cmp.engine.open_blocking(&target, Duration::from_secs(10)) {
            self.status_line = format!("Karşılaştırma kaynağı açılamadı: {err}");
            cx.notify();
            return;
        }
        let _ = cmp.engine.seek(pos, SeekPrecision::Exact);
        if was_playing {
            let _ = cmp.engine.play();
        } else {
            let _ = cmp.engine.pause();
        }
        self.status_line = if cmp.showing_output {
            "Karşılaştırma: Çıktı (B)".to_string()
        } else {
            "Karşılaştırma: Kaynak (A)".to_string()
        };
        cx.notify();
    }

    fn render_shrink_tab(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let pal = palette();
        let (running, _active_idx, items, progress, outcome, overshoot) =
            if let Some(handle) = &self.shrink_handle {
                let snap = handle.snapshot();
                self.shrink_last_items = snap.2.clone();
                self.shrink_last_progress = snap.3.clone();
                self.shrink_last_overshoot = snap.5.clone();
                if snap.4.is_some() {
                    self.shrink_last_outcome = snap.4.clone();
                }
                snap
            } else {
                (
                    false,
                    None,
                    self.shrink_last_items.clone(),
                    self.shrink_last_progress.clone(),
                    self.shrink_last_outcome.clone(),
                    self.shrink_last_overshoot.clone(),
                )
            };

        let mut target_row = div()
            .flex()
            .flex_row()
            .flex_wrap()
            .items_center()
            .gap(px(tema::SPACE_2));
        for (preset, label) in [
            (8.0_f64, "8 MB"),
            (10.0, "10 MB Discord"),
            (16.0, "16 MB WhatsApp"),
            (25.0, "25 MB"),
            (50.0, "50 MB"),
            (100.0, "100 MB"),
        ] {
            let active = (self.shrink_options.target_mb - preset).abs() < 0.01;
            let id = SharedString::from(format!("shrink-preset-{preset:.0}"));
            target_row = target_row.child(
                div()
                    .id(id)
                    .cursor_pointer()
                    .px(px(tema::SPACE_3))
                    .py(px(tema::SPACE_1 + 2.0))
                    .rounded(px(tema::RADIUS))
                    .text_size(sp(tema::FONT_SIZE_1 - 1.0))
                    .bg(if active {
                        pal.renk_1.to_hsla()
                    } else {
                        pal.hover_overlay.to_hsla()
                    })
                    .text_color(if active {
                        pal.on_renk_1.to_hsla()
                    } else {
                        pal.text_body.to_hsla()
                    })
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if !running {
                            this.shrink_options.target_mb = preset;
                            this.settings.shrink_target_mb = preset;
                            this.persist_settings();
                            this.refresh_shrink_preview();
                            cx.notify();
                        }
                    }))
                    .child(label),
            );
        }
        for (id, label, delta) in [
            ("shrink-dec-5", "−5", -5.0_f64),
            ("shrink-dec-1", "−1", -1.0_f64),
            ("shrink-inc-1", "+1", 1.0_f64),
            ("shrink-inc-5", "+5", 5.0_f64),
        ] {
            target_row = target_row.child(action_button(
                id,
                label,
                false,
                cx.listener(move |this, _, _, cx| {
                    if !running {
                        this.shrink_options.target_mb =
                            (this.shrink_options.target_mb + delta).clamp(1.0, 4096.0);
                        this.refresh_shrink_preview();
                        cx.notify();
                    }
                }),
            ));
        }

        let mut codec_row = div()
            .flex()
            .flex_row()
            .flex_wrap()
            .items_center()
            .gap(px(tema::SPACE_2));
        for codec in ShrinkCodec::ALL {
            let active = self.shrink_options.codec == codec;
            let id = SharedString::from(format!("shrink-codec-{}", codec.label()));
            codec_row = codec_row.child(
                div()
                    .id(id)
                    .cursor_pointer()
                    .px(px(tema::SPACE_3))
                    .py(px(tema::SPACE_1 + 2.0))
                    .rounded(px(tema::RADIUS))
                    .text_size(sp(tema::FONT_SIZE_1 - 1.0))
                    .bg(if active {
                        pal.renk_1.to_hsla()
                    } else {
                        pal.hover_overlay.to_hsla()
                    })
                    .text_color(if active {
                        pal.on_renk_1.to_hsla()
                    } else {
                        pal.text_body.to_hsla()
                    })
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if !running {
                            this.shrink_options.codec = codec;
                            this.settings.shrink_codec = format!("{codec:?}");
                            this.persist_settings();
                            this.refresh_shrink_preview();
                            cx.notify();
                        }
                    }))
                    .child(codec.label()),
            );
        }

        let o = &self.shrink_options;
        let opts_row = div()
            .flex()
            .flex_row()
            .flex_wrap()
            .gap(px(tema::SPACE_1))
            .child(action_button(
                "opt-intent",
                match o.intent {
                    Intent::Sharing => "Amaç: Paylaşım",
                    Intent::Archive => "Amaç: Arşiv",
                    Intent::SocialMedia => "Amaç: Sosyal",
                },
                false,
                cx.listener(|this, _, _, cx| {
                    this.shrink_options.intent = match this.shrink_options.intent {
                        Intent::Sharing => Intent::Archive,
                        Intent::Archive => Intent::SocialMedia,
                        Intent::SocialMedia => Intent::Sharing,
                    };
                    this.refresh_shrink_preview();
                    cx.notify();
                }),
            ))
            .child(action_button(
                "opt-speed",
                match o.speed_mode {
                    SpeedMode::Quality => "Hız: Kalite",
                    SpeedMode::Fast => "Hız: Hızlı",
                },
                false,
                cx.listener(|this, _, _, cx| {
                    this.shrink_options.speed_mode = match this.shrink_options.speed_mode {
                        SpeedMode::Quality => SpeedMode::Fast,
                        SpeedMode::Fast => SpeedMode::Quality,
                    };
                    this.refresh_shrink_preview();
                    cx.notify();
                }),
            ))
            .child(action_button(
                "opt-encpath",
                match o.encoder_path {
                    EncoderPathOverride::Auto => "Yol: Oto",
                    EncoderPathOverride::Software => "Yol: Yazılım",
                    EncoderPathOverride::Hardware => "Yol: Donanım",
                },
                false,
                cx.listener(|this, _, _, cx| {
                    this.shrink_options.encoder_path = match this.shrink_options.encoder_path {
                        EncoderPathOverride::Auto => EncoderPathOverride::Software,
                        EncoderPathOverride::Software => EncoderPathOverride::Hardware,
                        EncoderPathOverride::Hardware => EncoderPathOverride::Auto,
                    };
                    this.refresh_shrink_preview();
                    cx.notify();
                }),
            ))
            .child(action_button(
                "opt-container",
                match o.container {
                    None => "Kap: Oto",
                    Some(OutputContainer::Mp4) => "Kap: MP4",
                    Some(OutputContainer::Mkv) => "Kap: MKV",
                    Some(OutputContainer::WebM) => "Kap: WebM",
                    Some(OutputContainer::Mov) => "Kap: MOV",
                },
                false,
                cx.listener(|this, _, _, cx| {
                    this.shrink_options.container = match this.shrink_options.container {
                        None => Some(OutputContainer::Mp4),
                        Some(OutputContainer::Mp4) => Some(OutputContainer::Mkv),
                        Some(OutputContainer::Mkv) => Some(OutputContainer::WebM),
                        Some(OutputContainer::WebM) => Some(OutputContainer::Mov),
                        Some(OutputContainer::Mov) => None,
                    };
                    this.refresh_shrink_preview();
                    cx.notify();
                }),
            ))
            .child(action_button(
                "opt-hdr",
                match o.hdr_policy {
                    HdrPolicy::Preserve => "HDR: Koru",
                    HdrPolicy::TonemapToSdr => "HDR: SDR",
                },
                false,
                cx.listener(|this, _, _, cx| {
                    this.shrink_options.hdr_policy = match this.shrink_options.hdr_policy {
                        HdrPolicy::Preserve => HdrPolicy::TonemapToSdr,
                        HdrPolicy::TonemapToSdr => HdrPolicy::Preserve,
                    };
                    this.refresh_shrink_preview();
                    cx.notify();
                }),
            ))
            .child(action_button(
                "opt-fill",
                match o.fill_policy {
                    FillPolicy::FillTarget => "Hedef: Doldur",
                    FillPolicy::QualityCeiling => "Hedef: Tavan",
                },
                false,
                cx.listener(|this, _, _, cx| {
                    this.shrink_options.fill_policy = match this.shrink_options.fill_policy {
                        FillPolicy::FillTarget => FillPolicy::QualityCeiling,
                        FillPolicy::QualityCeiling => FillPolicy::FillTarget,
                    };
                    this.refresh_shrink_preview();
                    cx.notify();
                }),
            ))
            .child(action_button(
                "opt-audio-ch",
                match o.audio_channels {
                    AudioChannelOverride::Auto => "Ses: Oto",
                    AudioChannelOverride::Stereo => "Ses: Stereo",
                    AudioChannelOverride::Mono => "Ses: Mono",
                    AudioChannelOverride::None => "Ses: Yok",
                    AudioChannelOverride::Source => "Ses: Kaynak",
                },
                false,
                cx.listener(|this, _, _, cx| {
                    this.shrink_options.audio_channels = match this.shrink_options.audio_channels {
                        AudioChannelOverride::Auto => AudioChannelOverride::Stereo,
                        AudioChannelOverride::Stereo => AudioChannelOverride::Mono,
                        AudioChannelOverride::Mono => AudioChannelOverride::None,
                        _ => AudioChannelOverride::Auto,
                    };
                    this.refresh_shrink_preview();
                    cx.notify();
                }),
            ))
            .child(action_button(
                "opt-res-drop",
                if o.allow_resolution_drop {
                    "Çözünürlük Düşür ✓"
                } else {
                    "Çözünürlük Sabit"
                },
                false,
                cx.listener(|this, _, _, cx| {
                    this.shrink_options.allow_resolution_drop =
                        !this.shrink_options.allow_resolution_drop;
                    this.refresh_shrink_preview();
                    cx.notify();
                }),
            ))
            .child(action_button(
                "opt-fps-drop",
                if o.allow_fps_drop {
                    "FPS Düşür ✓"
                } else {
                    "FPS Sabit"
                },
                false,
                cx.listener(|this, _, _, cx| {
                    this.shrink_options.allow_fps_drop = !this.shrink_options.allow_fps_drop;
                    this.refresh_shrink_preview();
                    cx.notify();
                }),
            ))
            .child(action_button(
                "opt-loudnorm",
                if o.audio_loudnorm {
                    "Ses Denge ✓"
                } else {
                    "Ses Denge"
                },
                false,
                cx.listener(|this, _, _, cx| {
                    this.shrink_options.audio_loudnorm = !this.shrink_options.audio_loudnorm;
                    this.refresh_shrink_preview();
                    cx.notify();
                }),
            ))
            .child(action_button(
                "opt-denoise",
                if o.audio_denoise {
                    "Gürültü Azalt ✓"
                } else {
                    "Gürültü Azalt"
                },
                false,
                cx.listener(|this, _, _, cx| {
                    this.shrink_options.audio_denoise = !this.shrink_options.audio_denoise;
                    this.refresh_shrink_preview();
                    cx.notify();
                }),
            ))
            .child(action_button(
                "opt-meta",
                if o.drop_metadata {
                    "Üstveri Sil ✓"
                } else {
                    "Üstveri Koru"
                },
                false,
                cx.listener(|this, _, _, cx| {
                    this.shrink_options.drop_metadata = !this.shrink_options.drop_metadata;
                    this.refresh_shrink_preview();
                    cx.notify();
                }),
            ));

        let filters_row = div()
            .flex()
            .flex_row()
            .flex_wrap()
            .gap(px(tema::SPACE_1))
            .child(action_button(
                "flt-transpose",
                match o.transpose {
                    TransposeMode::None => "Döndür: Yok",
                    TransposeMode::Clockwise => "Döndür: 90° Sağ",
                    TransposeMode::CounterClockwise => "Döndür: 90° Sol",
                    TransposeMode::UpsideDown => "Döndür: 180°",
                    TransposeMode::FlipHorizontal => "Döndür: Yatay Ayna",
                    TransposeMode::FlipVertical => "Döndür: Dikey Ayna",
                },
                false,
                cx.listener(|this, _, _, cx| {
                    this.shrink_options.transpose = match this.shrink_options.transpose {
                        TransposeMode::None => TransposeMode::Clockwise,
                        TransposeMode::Clockwise => TransposeMode::CounterClockwise,
                        TransposeMode::CounterClockwise => TransposeMode::UpsideDown,
                        TransposeMode::UpsideDown => TransposeMode::FlipHorizontal,
                        TransposeMode::FlipHorizontal => TransposeMode::FlipVertical,
                        TransposeMode::FlipVertical => TransposeMode::None,
                    };
                    this.refresh_shrink_preview();
                    cx.notify();
                }),
            ))
            .child(action_button(
                "flt-denoise",
                match o.denoise {
                    DenoiseFilter::Off => "Gürültü: Yok",
                    DenoiseFilter::Hqdn3d => "Gürültü: Hızlı",
                    DenoiseFilter::NlMeans => "Gürültü: NLMeans",
                },
                false,
                cx.listener(|this, _, _, cx| {
                    this.shrink_options.denoise = match this.shrink_options.denoise {
                        DenoiseFilter::Off => DenoiseFilter::Hqdn3d,
                        DenoiseFilter::Hqdn3d => DenoiseFilter::NlMeans,
                        DenoiseFilter::NlMeans => DenoiseFilter::Off,
                    };
                    this.refresh_shrink_preview();
                    cx.notify();
                }),
            ))
            .child(action_button(
                "flt-sharpen",
                match o.sharpen {
                    SharpenMode::Off => "Keskinlik: Yok",
                    SharpenMode::Light => "Keskinlik: Hafif",
                    SharpenMode::Medium => "Keskinlik: Orta",
                    SharpenMode::Strong => "Keskinlik: Güçlü",
                },
                false,
                cx.listener(|this, _, _, cx| {
                    this.shrink_options.sharpen = match this.shrink_options.sharpen {
                        SharpenMode::Off => SharpenMode::Light,
                        SharpenMode::Light => SharpenMode::Medium,
                        SharpenMode::Medium => SharpenMode::Strong,
                        SharpenMode::Strong => SharpenMode::Off,
                    };
                    this.refresh_shrink_preview();
                    cx.notify();
                }),
            ))
            .child(action_button(
                "flt-deint",
                match o.deinterlace {
                    DeinterlaceMode::Auto => "Tarama Çöz: Oto",
                    DeinterlaceMode::Off => "Tarama Çöz: Yok",
                    DeinterlaceMode::On => "Tarama Çöz: Açık",
                },
                false,
                cx.listener(|this, _, _, cx| {
                    this.shrink_options.deinterlace = match this.shrink_options.deinterlace {
                        DeinterlaceMode::Auto => DeinterlaceMode::On,
                        DeinterlaceMode::On => DeinterlaceMode::Off,
                        DeinterlaceMode::Off => DeinterlaceMode::Auto,
                    };
                    this.refresh_shrink_preview();
                    cx.notify();
                }),
            ))
            .child(action_button(
                "flt-gray",
                if o.grayscale {
                    "Siyah-Beyaz ✓"
                } else {
                    "Siyah-Beyaz"
                },
                false,
                cx.listener(|this, _, _, cx| {
                    this.shrink_options.grayscale = !this.shrink_options.grayscale;
                    this.refresh_shrink_preview();
                    cx.notify();
                }),
            ))
            .child(action_button(
                "flt-ab-trim",
                "Oynatıcı A-B Aralığını Al",
                false,
                cx.listener(|this, _, _, cx| {
                    if let (Some(a), Some(b)) = (this.ab_loop_a, this.ab_loop_b)
                        && b > a + 0.1
                    {
                        this.shrink_options.trim_start_sec = Some(a);
                        this.shrink_options.trim_end_sec = Some(b);
                        this.refresh_shrink_preview();
                        this.show_osd(format!(
                            "Kırpma aralığı alındı: {} – {}",
                            format_seconds(a),
                            format_seconds(b)
                        ));
                    } else {
                        this.show_osd("Önce Oynatıcıda L tuşuyla A ve B noktalarını işaretleyin.");
                    }
                    cx.notify();
                }),
            ))
            .children(
                (o.trim_start_sec.is_some() || o.trim_end_sec.is_some()).then(|| {
                    action_button(
                        "flt-ab-clear",
                        "Kırpmayı Temizle",
                        false,
                        cx.listener(|this, _, _, cx| {
                            this.shrink_options.trim_start_sec = None;
                            this.shrink_options.trim_end_sec = None;
                            this.refresh_shrink_preview();
                            cx.notify();
                        }),
                    )
                }),
            )
            .child(action_button(
                "flt-measure",
                if o.measure {
                    "Ölçüm: Açık ✓"
                } else {
                    "Ölçüm: Hızlı"
                },
                false,
                cx.listener(|this, _, _, cx| {
                    this.shrink_options.measure = !this.shrink_options.measure;
                    this.refresh_shrink_preview();
                    cx.notify();
                }),
            ))
            .child(action_button(
                "flt-resolve",
                if o.auto_resolve_filters {
                    "Oto Süzgeç ✓"
                } else {
                    "Oto Süzgeç"
                },
                false,
                cx.listener(|this, _, _, cx| {
                    this.shrink_options.auto_resolve_filters =
                        !this.shrink_options.auto_resolve_filters;
                    this.refresh_shrink_preview();
                    cx.notify();
                }),
            ))
            .child(action_button(
                "flt-autocrop",
                match o.auto_crop {
                    None => "Siyah Kenar: Yok",
                    Some(ShrinkCropMode::Auto) => "Siyah Kenar: Oto",
                    Some(ShrinkCropMode::Conservative) => "Siyah Kenar: Temkinli",
                },
                false,
                cx.listener(|this, _, _, cx| {
                    this.shrink_options.auto_crop = match this.shrink_options.auto_crop {
                        None => Some(ShrinkCropMode::Auto),
                        Some(ShrinkCropMode::Auto) => Some(ShrinkCropMode::Conservative),
                        Some(ShrinkCropMode::Conservative) => None,
                    };
                    this.refresh_shrink_preview();
                    cx.notify();
                }),
            ))
            .child(action_button(
                "flt-priority",
                match o.priority {
                    EncodePriority::Normal => "Öncelik: Normal",
                    EncodePriority::BelowNormal => "Öncelik: Düşük",
                    EncodePriority::Low => "Öncelik: Çok Düşük",
                    EncodePriority::AboveNormal => "Öncelik: Yüksek",
                },
                false,
                cx.listener(|this, _, _, cx| {
                    this.shrink_options.priority = match this.shrink_options.priority {
                        EncodePriority::Normal => EncodePriority::BelowNormal,
                        EncodePriority::BelowNormal => EncodePriority::Low,
                        EncodePriority::Low => EncodePriority::AboveNormal,
                        EncodePriority::AboveNormal => EncodePriority::Normal,
                    };
                    this.refresh_shrink_preview();
                    cx.notify();
                }),
            ))
            .child(action_button(
                "flt-outdir",
                if o.output_dir.is_some() {
                    "Çıktı: Özel Klasör"
                } else {
                    "Çıktı: Kaynak Yanı"
                },
                false,
                cx.listener(|this, _, _, cx| this.pick_shrink_output_dir(cx)),
            ))
            .children(o.output_dir.is_some().then(|| {
                action_button(
                    "flt-outdir-reset",
                    "Klasörü Sıfırla",
                    false,
                    cx.listener(|this, _, _, cx| {
                        this.shrink_options.output_dir = None;
                        cx.notify();
                    }),
                )
            }));

        let preview_block = if let Some(ref stage) = self.shrink_measure_stage {
            Some(
                div()
                    .p(px(tema::SPACE_2))
                    .rounded(px(tema::RADIUS))
                    .bg(pal.surface.to_hsla())
                    .border_1()
                    .border_color(pal.border_decorative.to_hsla())
                    .flex()
                    .flex_row()
                    .justify_between()
                    .items_center()
                    .text_size(sp(tema::FONT_SIZE_1 - 2.0))
                    .text_color(pal.renk_1.to_hsla())
                    .child(SharedString::from(format!("Ölçüm sürüyor: {stage}")))
                    .child(action_button(
                        "btn-measure-cancel",
                        "Ölçümü İptal Et",
                        false,
                        cx.listener(|this, _, _, cx| {
                            if let Some(h) = this.shrink_measure_handle.take() {
                                h.cancel();
                            }
                            this.shrink_measure_stage = None;
                            cx.notify();
                        }),
                    )),
            )
        } else if let Some(ref pv) = self.shrink_preview {
            let measure_tag = if pv.measured {
                if pv.calibrated {
                    format!("Ölçülmüş · {} sahne", pv.scene_count)
                } else {
                    format!("Örneklenmiş · {} sahne", pv.scene_count)
                }
            } else {
                "Hızlı tahmin".to_string()
            };
            let mut box_el = div()
                .p(px(tema::SPACE_2))
                .rounded(px(tema::RADIUS))
                .bg(pal.surface.to_hsla())
                .border_1()
                .border_color(pal.border_decorative.to_hsla())
                .flex()
                .flex_col()
                .gap(px(tema::SPACE_1))
                .text_size(sp(tema::FONT_SIZE_1 - 2.0))
                .text_color(pal.text_body.to_hsla())
                .child(SharedString::from(format!(
                    "Canlı Plan ({} · {measure_tag})  ·  {} {}×{} {:.1} fps / {} ({:.2} MB) → {} [{}] {}×{} {:.1} fps · {} kb/s video · {} kb/s ses · tahmini kalite {:.0}",
                    pv.regime_label,
                    pv.source_codec,
                    pv.source_width,
                    pv.source_height,
                    pv.source_fps,
                    format_seconds(pv.source_duration),
                    pv.source_mb,
                    pv.plan_codec,
                    pv.plan_mode,
                    pv.plan_width,
                    pv.plan_height,
                    pv.plan_fps,
                    pv.video_bitrate_k,
                    pv.audio_bitrate_k,
                    pv.predicted_quality,
                )));
            if let Some(crop) = pv.detected_crop {
                box_el = box_el.child(
                    div()
                        .text_color(pal.renk_1.to_hsla())
                        .child(SharedString::from(format!("• Siyah kenar kırpma: {crop}"))),
                );
            }
            if let (Some(a), Some(b)) = (o.trim_start_sec, o.trim_end_sec) {
                box_el = box_el.child(div().text_color(pal.renk_1.to_hsla()).child(
                    SharedString::from(format!(
                        "• Kırpma: {} – {}",
                        format_seconds(a),
                        format_seconds(b)
                    )),
                ));
            }
            for note in &pv.advice_notes {
                box_el = box_el.child(
                    div()
                        .text_color(pal.text_muted.to_hsla())
                        .child(SharedString::from(format!("• {note}"))),
                );
            }
            Some(box_el)
        } else {
            self.shrink_preview_error.as_ref().map(|err| {
                div()
                    .p(px(tema::SPACE_2))
                    .rounded(px(tema::RADIUS))
                    .bg(pal.surface.to_hsla())
                    .text_size(sp(tema::FONT_SIZE_1 - 2.0))
                    .text_color(pal.danger_text.to_hsla())
                    .child(SharedString::from(format!("Plan hatası: {err}")))
            })
        };

        let mut queue_block = div().flex().flex_col().gap(px(tema::SPACE_1));
        if self.shrink_queue.is_empty() {
            queue_block = queue_block.child(
                div()
                    .text_size(sp(tema::FONT_SIZE_1 - 2.0))
                    .text_color(pal.text_muted.to_hsla())
                    .child("Henüz dosya eklenmedi. Seçin veya buraya sürükleyin (çoklu seçim desteklenir)."),
            );
        } else if !items.is_empty() {
            for (idx, it) in items.iter().enumerate() {
                let fname = it
                    .input_path
                    .file_name()
                    .and_then(|s| s.to_str())
                    .unwrap_or("dosya");
                let text = if let Some(ref _out) = it.output_path {
                    format!(
                        "{} — {} ({:.2} MB → {:.2} MB)",
                        fname,
                        it.status.label(),
                        it.input_mb,
                        it.output_mb
                    )
                } else {
                    format!("{} — {} ({:.2} MB)", fname, it.status.label(), it.input_mb)
                };
                let mut row = div()
                    .p(px(tema::SPACE_2))
                    .rounded(px(tema::RADIUS))
                    .bg(pal.surface.to_hsla())
                    .flex()
                    .flex_row()
                    .justify_between()
                    .items_center()
                    .gap(px(tema::SPACE_2))
                    .text_size(sp(tema::FONT_SIZE_1 - 2.0))
                    .text_color(pal.text_body.to_hsla())
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.0))
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .text_ellipsis()
                            .child(SharedString::from(text)),
                    );
                if let Some(out_path) = it.output_path.clone() {
                    let src_path = it.input_path.clone();
                    let p_open = out_path.clone();
                    let p_reveal = out_path.clone();
                    let in_mb = it.input_mb;
                    let out_mb = it.output_mb;
                    row = row
                        .child(action_button(
                            if idx == 0 { "q-open-0" } else { "q-open-n" },
                            "Oynat",
                            false,
                            cx.listener(move |this, _, _, cx| {
                                this.pause_compare_internal();
                                this.open_media_path(p_open.clone(), true, cx);
                            }),
                        ))
                        .child(action_button(
                            if idx == 0 { "q-cmp-0" } else { "q-cmp-n" },
                            "A/B",
                            false,
                            cx.listener(move |this, _, _, cx| {
                                this.open_compare_panel(
                                    src_path.clone(),
                                    out_path.clone(),
                                    in_mb,
                                    out_mb,
                                    cx,
                                );
                            }),
                        ))
                        .child(action_button(
                            if idx == 0 { "q-rev-0" } else { "q-rev-n" },
                            "Klasörde",
                            false,
                            cx.listener(move |this, _, _, _cx| {
                                this.reveal_in_folder(&p_reveal);
                            }),
                        ));
                }
                queue_block = queue_block.child(row);
            }
        } else {
            for (idx, p) in self.shrink_queue.iter().enumerate() {
                let name = p
                    .file_name()
                    .and_then(|s| s.to_str())
                    .unwrap_or("dosya")
                    .to_string();
                let mb = std::fs::metadata(p)
                    .map(|m| m.len() as f64 / (1024.0 * 1024.0))
                    .unwrap_or(0.0);
                queue_block = queue_block.child(
                    div()
                        .p(px(tema::SPACE_2))
                        .rounded(px(tema::RADIUS))
                        .bg(pal.surface.to_hsla())
                        .flex()
                        .flex_row()
                        .justify_between()
                        .items_center()
                        .gap(px(tema::SPACE_2))
                        .text_size(sp(tema::FONT_SIZE_1 - 2.0))
                        .text_color(pal.text_body.to_hsla())
                        .child(SharedString::from(format!(
                            "{name} ({mb:.2} MB) — Bekliyor"
                        )))
                        .child(
                            div()
                                .id(SharedString::from(format!("shrink-rm-{idx}")))
                                .cursor_pointer()
                                .px(px(tema::SPACE_2))
                                .text_color(pal.text_muted.to_hsla())
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    if idx < this.shrink_queue.len() {
                                        this.shrink_queue.remove(idx);
                                        if this.shrink_queue.is_empty() {
                                            this.shrink_probe_cache = None;
                                            this.shrink_preview = None;
                                            this.shrink_preview_error = None;
                                        }
                                        cx.notify();
                                    }
                                }))
                                .child("×"),
                        ),
                );
            }
        }

        let progress_block = progress.map(|p| {
            let pct = (p.fraction * 100.0).clamp(0.0, 100.0);
            let rem = p
                .remaining
                .map(|r| format!(" · kalan {} sn", r.as_secs()))
                .unwrap_or_default();
            let size_text = if p.output_mb > 0.0 {
                format!(" · {:.2} MB", p.output_mb)
            } else {
                String::new()
            };
            div()
                .p(px(tema::SPACE_3))
                .rounded(px(tema::RADIUS))
                .bg(pal.surface.to_hsla())
                .border_1()
                .border_color(pal.border_decorative.to_hsla())
                .flex()
                .flex_col()
                .gap(px(tema::SPACE_2))
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .justify_between()
                        .text_size(sp(tema::FONT_SIZE_1 - 1.0))
                        .child(
                            div()
                                .text_color(pal.text_body.to_hsla())
                                .child(SharedString::from(p.stage)),
                        )
                        .child(
                            div()
                                .text_color(pal.renk_1.to_hsla())
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(SharedString::from(format!("%{pct:.0}{size_text}{rem}"))),
                        ),
                )
                .child(
                    div()
                        .w_full()
                        .h(px(8.0))
                        .rounded(px(4.0))
                        .bg(pal.border_decorative.to_hsla())
                        .child(
                            div()
                                .h_full()
                                .w(gpui::relative(p.fraction.clamp(0.0, 1.0) as f32))
                                .rounded(px(4.0))
                                .bg(pal.renk_1.to_hsla()),
                        ),
                )
        });

        let overshoot_block = overshoot.map(|ov| {
            let mut btns = div().flex().flex_row().flex_wrap().gap(px(tema::SPACE_2));
            if ov.can_retry {
                btns = btns.child(action_button(
                    "ov-retry",
                    "Yeniden Kodla",
                    true,
                    cx.listener(|this, _, _, cx| {
                        if let Some(h) = &this.shrink_handle {
                            h.respond_overshoot(OvershootChoice::Retry);
                        }
                        cx.notify();
                    }),
                ));
            }
            for (i, tp) in ov.trims.iter().enumerate() {
                let side = tp.side;
                let lbl = match side {
                    TrimSide::End => format!("Sondan Kırp ({})", format_seconds(tp.kept_seconds())),
                    TrimSide::Start => {
                        format!("Baştan Kırp ({})", format_seconds(tp.kept_seconds()))
                    }
                    TrimSide::Both => {
                        format!("İki Uçtan Kırp ({})", format_seconds(tp.kept_seconds()))
                    }
                };
                btns = btns.child(
                    div()
                        .id(SharedString::from(format!("ov-trim-{i}")))
                        .cursor_pointer()
                        .px(px(tema::SPACE_3))
                        .py(px(tema::SPACE_1 + 2.0))
                        .rounded(px(tema::RADIUS))
                        .bg(pal.hover_overlay.to_hsla())
                        .border_1()
                        .border_color(pal.warning_border.to_hsla())
                        .text_size(sp(tema::FONT_SIZE_1 - 2.0))
                        .text_color(pal.text_body.to_hsla())
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if let Some(h) = &this.shrink_handle {
                                h.respond_overshoot(OvershootChoice::Trim(side));
                            }
                            cx.notify();
                        }))
                        .child(SharedString::from(lbl)),
                );
            }
            btns = btns
                .child(action_button(
                    "ov-accept",
                    "Büyük Çıktıyı Kabul Et",
                    false,
                    cx.listener(|this, _, _, cx| {
                        if let Some(h) = &this.shrink_handle {
                            h.respond_overshoot(OvershootChoice::AcceptLarger);
                        }
                        cx.notify();
                    }),
                ))
                .child(action_button(
                    "ov-leave",
                    "Bırak",
                    false,
                    cx.listener(|this, _, _, cx| {
                        if let Some(h) = &this.shrink_handle {
                            h.respond_overshoot(OvershootChoice::Leave);
                        }
                        cx.notify();
                    }),
                ));

            div()
                .p(px(tema::SPACE_3))
                .rounded(px(tema::RADIUS))
                .bg(pal.surface.to_hsla())
                .border_1()
                .border_color(pal.warning_border.to_hsla())
                .flex()
                .flex_col()
                .gap(px(tema::SPACE_2))
                .child(
                    div()
                        .text_size(sp(tema::FONT_SIZE_1 - 1.0))
                        .text_color(pal.warning.to_hsla())
                        .child(SharedString::from(format!(
                            "Hedef aşıldı ({} · deneme {}/{}): {:.2} MB çıktı, hedef {:.2} MB. Nasıl devam edilsin?",
                            ov.file_name, ov.attempt, ov.max_attempts, ov.actual_mb, ov.target_mb
                        ))),
                )
                .child(btns)
        });

        let outcome_block = outcome
            .filter(|res| !matches!(res.status, ShrinkStatus::Pending | ShrinkStatus::Running))
            .map(|res| {
                let summary = if let Some(path) = &res.output_path {
                    format!(
                        "{}: {:.2} MB → {:.2} MB (hedef {:.1} MB)\nÇıktı: {}",
                        res.status.label(),
                        res.input_mb,
                        res.output_mb,
                        res.target_mb,
                        path.display()
                    )
                } else {
                    format!(
                        "{}: {}",
                        res.status.label(),
                        res.message.as_deref().unwrap_or("")
                    )
                };
                let mut box_el = div()
                    .p(px(tema::SPACE_3))
                    .rounded(px(tema::RADIUS))
                    .bg(pal.surface.to_hsla())
                    .border_1()
                    .border_color(pal.border_default.to_hsla())
                    .flex()
                    .flex_col()
                    .gap(px(tema::SPACE_2))
                    .text_size(sp(tema::FONT_SIZE_1 - 1.0))
                    .text_color(pal.text_body.to_hsla())
                    .child(SharedString::from(summary));

                if let Some(out_path) = res.output_path.clone() {
                    let src_path = res.input_path.clone();
                    let p_open = out_path.clone();
                    let p_cmp = out_path.clone();
                    let p_trim = out_path;
                    let target_mb = res.target_mb;
                    let show_trim = res.status == ShrinkStatus::CeilingExceeded;
                    let in_mb = res.input_mb;
                    let out_mb = res.output_mb;
                    let mut action_row = div()
                        .flex()
                        .flex_row()
                        .flex_wrap()
                        .gap(px(tema::SPACE_2))
                        .child(action_button(
                            "btn-shrink-open-player",
                            "Çıktıyı Oynatıcıda Aç",
                            false,
                            cx.listener(move |this, _, _, cx| {
                                this.pause_compare_internal();
                                this.open_media_path(p_open.clone(), true, cx);
                            }),
                        ))
                        .child(action_button(
                            "btn-shrink-compare",
                            "Kaynak ↔ Çıktı Karşılaştır (A/B)",
                            true,
                            cx.listener(move |this, _, _, cx| {
                                this.open_compare_panel(
                                    src_path.clone(),
                                    p_cmp.clone(),
                                    in_mb,
                                    out_mb,
                                    cx,
                                );
                            }),
                        ));
                    if show_trim {
                        action_row = action_row.child(action_button(
                            "btn-shrink-manual-trim",
                            "Sondan Kayıpsız Kırp",
                            false,
                            cx.listener(move |this, _, _, cx| {
                                this.run_manual_trim(p_trim.clone(), target_mb, cx);
                            }),
                        ));
                    }
                    box_el = box_el.child(action_row);
                }
                box_el
            });

        let mut card = div()
            .w_full()
            .max_w(px(860.0))
            .p(px(tema::SPACE_4))
            .rounded(px(tema::RADIUS))
            .bg(pal.panel.to_hsla())
            .border_1()
            .border_color(pal.border_default.to_hsla())
            .flex()
            .flex_col()
            .gap(px(tema::SPACE_2))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .justify_between()
                    .items_center()
                    .child(
                        div()
                            .text_size(sp(tema::FONT_SIZE_3))
                            .font_weight(FontWeight::BOLD)
                            .text_color(pal.renk_1.to_hsla())
                            .child("Videoyu Hedef Boyuta Küçült"),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .gap(px(tema::SPACE_2))
                            .child(action_button(
                                "btn-shrink-pick",
                                "Dosya Ekle",
                                false,
                                cx.listener(|this, _, _, cx| {
                                    if !this.shrink_handle.as_ref().is_some_and(|h| h.snapshot().0)
                                    {
                                        this.open_shrink_dialog(cx);
                                    }
                                }),
                            ))
                            .child(action_button(
                                "btn-shrink-clear",
                                "Kuyruğu Temizle",
                                false,
                                cx.listener(|this, _, _, cx| {
                                    if !this.shrink_handle.as_ref().is_some_and(|h| h.snapshot().0)
                                    {
                                        this.shrink_queue.clear();
                                        this.shrink_last_items.clear();
                                        this.shrink_probe_cache = None;
                                        this.shrink_preview = None;
                                        this.shrink_preview_error = None;
                                        this.shrink_last_outcome = None;
                                        cx.notify();
                                    }
                                }),
                            )),
                    ),
            )
            .child(queue_block)
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(tema::SPACE_1))
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(tema::SPACE_2))
                            .child(
                                div()
                                    .text_size(sp(tema::FONT_SIZE_1 - 1.0))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(pal.text_label.to_hsla())
                                    .child(SharedString::from(format!(
                                        "Hedef Boyut: {:.1} MB",
                                        self.shrink_options.target_mb
                                    ))),
                            )
                            .child(
                                div()
                                    .id("shrink-size-input")
                                    .role(Role::TextInput)
                                    .aria_label("Hedef boyut girişi")
                                    .cursor_pointer()
                                    .px(px(tema::SPACE_2))
                                    .py(px(tema::SPACE_1 * 0.5))
                                    .rounded(px(tema::RADIUS))
                                    .bg(pal.surface.to_hsla())
                                    .border_1()
                                    .border_color(if self.shrink_size_editing {
                                        pal.renk_1.to_hsla()
                                    } else {
                                        pal.border_decorative.to_hsla()
                                    })
                                    .text_size(sp(tema::FONT_SIZE_1 - 2.0))
                                    .text_color(pal.text_body.to_hsla())
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.shrink_size_editing = true;
                                        this.shrink_size_text =
                                            format!("{:.0}", this.shrink_options.target_mb);
                                        cx.notify();
                                    }))
                                    .child(SharedString::from(if self.shrink_size_editing {
                                        format!("{}|", self.shrink_size_text)
                                    } else {
                                        "Yazarak gir (örn. 25, 1.5GB)".to_string()
                                    })),
                            ),
                    )
                    .child(target_row),
            )
            .child(codec_row)
            .child(opts_row)
            .child(filters_row);

        if let Some(block) = preview_block {
            card = card.child(block);
        }

        card = card.child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(tema::SPACE_2))
                .child(action_button(
                    "btn-shrink-start",
                    if running {
                        "Çalışıyor..."
                    } else {
                        "Küçültmeyi Başlat"
                    },
                    true,
                    cx.listener(|this, _, _, cx| this.start_shrink(cx)),
                ))
                .child(action_button(
                    "btn-shrink-cancel",
                    "İptal Et",
                    false,
                    cx.listener(|this, _, _, cx| this.cancel_shrink(cx)),
                )),
        );

        if let Some(block) = progress_block {
            card = card.child(block);
        }
        if let Some(block) = overshoot_block {
            card = card.child(block);
        }
        if let Some(block) = outcome_block {
            card = card.child(block);
        }

        if let Some(ref cmp) = self.compare {
            let pct_delta = if cmp.input_mb > 0.0 {
                ((cmp.output_mb - cmp.input_mb) / cmp.input_mb) * 100.0
            } else {
                0.0
            };
            let pos = cmp.engine.position();
            let dur = cmp.engine.duration();
            let ratio = if dur > 0.0 {
                (pos / dur).clamp(0.0, 1.0) as f32
            } else {
                0.0
            };
            let preview = if let Some(ref frame_img) = cmp.surface.current_image {
                img(ImageSource::Render(Arc::clone(frame_img)))
                    .size_full()
                    .object_fit(ObjectFit::Contain)
                    .into_any_element()
            } else {
                div()
                    .size_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_color(pal.text_muted.to_hsla())
                    .child("Kare bekleniyor...")
                    .into_any_element()
            };
            let compare_panel = div()
                .w_full()
                .max_w(px(860.0))
                .p(px(tema::SPACE_3))
                .rounded(px(tema::RADIUS))
                .bg(pal.panel.to_hsla())
                .border_1()
                .border_color(pal.border_default.to_hsla())
                .flex()
                .flex_col()
                .gap(px(tema::SPACE_2))
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .justify_between()
                        .items_center()
                        .child(
                            div()
                                .text_size(sp(tema::FONT_SIZE_1 - 1.0))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(pal.renk_1.to_hsla())
                                .child(SharedString::from(format!(
                                    "{}  ·  {:.2} MB → {:.2} MB ({pct_delta:+.1}%)",
                                    if cmp.showing_output {
                                        "ÇIKTI (B)"
                                    } else {
                                        "KAYNAK (A)"
                                    },
                                    cmp.input_mb,
                                    cmp.output_mb
                                ))),
                        )
                        .child(action_button(
                            "btn-cmp-close",
                            "Karşılaştırmayı Kapat",
                            false,
                            cx.listener(|this, _, window, cx| this.close_compare_panel(window, cx)),
                        )),
                )
                .child(
                    div()
                        .w_full()
                        .h(px(260.0))
                        .rounded(px(tema::RADIUS))
                        .bg(pal.app_bg.to_hsla())
                        .overflow_hidden()
                        .child(preview),
                )
                .child(
                    div()
                        .id("cmp-seek-track")
                        .role(Role::Slider)
                        .aria_label("Karşılaştırma konumu")
                        .aria_numeric_value(pos)
                        .cursor_pointer()
                        .w_full()
                        .h(px(tema::SPACE_3))
                        .flex()
                        .items_center()
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, ev: &MouseDownEvent, window, cx| {
                                if let Some(ref mut cmp) = this.compare {
                                    cmp.seeking = true;
                                    let w = (f32::from(window.viewport_size().width) - 64.0)
                                        .clamp(1.0, 836.0);
                                    let left = ((f32::from(window.viewport_size().width) - w)
                                        * 0.5)
                                        .max(0.0);
                                    let frac =
                                        ((f32::from(ev.position.x) - left) / w).clamp(0.0, 1.0);
                                    let target = frac as f64 * cmp.engine.duration();
                                    let _ = cmp.engine.seek(target, SeekPrecision::Keyframe);
                                    cx.notify();
                                }
                            }),
                        )
                        .child(
                            div()
                                .w_full()
                                .h(px(6.0))
                                .rounded(px(3.0))
                                .bg(pal.border_decorative.to_hsla())
                                .child(
                                    div()
                                        .h_full()
                                        .w(gpui::relative(ratio))
                                        .rounded(px(3.0))
                                        .bg(pal.renk_1.to_hsla()),
                                ),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .justify_between()
                        .child(
                            div()
                                .flex()
                                .flex_row()
                                .items_center()
                                .gap(px(tema::SPACE_2))
                                .child(action_button(
                                    "btn-cmp-play",
                                    if cmp.playing { "Duraklat" } else { "Oynat" },
                                    true,
                                    cx.listener(|this, _, _, cx| this.toggle_compare_play(cx)),
                                ))
                                .child(action_button(
                                    "btn-cmp-step-back",
                                    "◀|",
                                    false,
                                    cx.listener(|this, _, _, _cx| {
                                        if let Some(ref cmp) = this.compare {
                                            let _ = cmp.engine.step_frame(true);
                                        }
                                    }),
                                ))
                                .child(action_button(
                                    "btn-cmp-step-fwd",
                                    "|▶",
                                    false,
                                    cx.listener(|this, _, _, _cx| {
                                        if let Some(ref cmp) = this.compare {
                                            let _ = cmp.engine.step_frame(false);
                                        }
                                    }),
                                ))
                                .child(action_button(
                                    "btn-cmp-toggle",
                                    if cmp.showing_output {
                                        "Kaynağı Göster (A)"
                                    } else {
                                        "Çıktıyı Göster (B)"
                                    },
                                    false,
                                    cx.listener(|this, _, _, cx| this.toggle_compare_source(cx)),
                                )),
                        )
                        .child(
                            div()
                                .text_size(sp(tema::FONT_SIZE_1 - 2.0))
                                .text_color(pal.text_muted.to_hsla())
                                .child(SharedString::from(format!(
                                    "{} / {}",
                                    format_seconds(pos),
                                    format_seconds(dur)
                                ))),
                        ),
                );

            return div()
                .id("shrink-surface")
                .flex_1()
                .p(px(tema::SPACE_4))
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap(px(tema::SPACE_3))
                .child(compare_panel)
                .child(card)
                .into_any_element();
        }

        div()
            .id("shrink-surface")
            .flex_1()
            .p(px(tema::SPACE_4))
            .flex()
            .items_center()
            .justify_center()
            .on_drop(cx.listener(|this, paths: &ExternalPaths, _window, cx| {
                if !this.shrink_handle.as_ref().is_some_and(|h| h.snapshot().0) {
                    let expanded = collect_media_paths(paths.paths());
                    if !expanded.is_empty() {
                        this.add_shrink_files(expanded, cx);
                    }
                }
            }))
            .child(card)
            .into_any_element()
    }

    fn render_placeholder_tab(&self, title: &str, detail: &str) -> AnyElement {
        let pal = palette();
        div()
            .flex_1()
            .p(px(tema::SPACE_4))
            .flex()
            .items_center()
            .justify_center()
            .child(
                div()
                    .max_w(px(560.0))
                    .p(px(tema::SPACE_5))
                    .rounded(px(tema::RADIUS))
                    .bg(pal.panel.to_hsla())
                    .border_1()
                    .border_color(pal.border_default.to_hsla())
                    .flex()
                    .flex_col()
                    .gap(px(tema::SPACE_2))
                    .child(
                        div()
                            .text_size(sp(tema::FONT_SIZE_3))
                            .font_weight(FontWeight::BOLD)
                            .text_color(pal.renk_1.to_hsla())
                            .child(SharedString::from(title.to_string())),
                    )
                    .child(
                        div()
                            .text_size(sp(tema::FONT_SIZE_1))
                            .text_color(pal.text_body.to_hsla())
                            .child(SharedString::from(detail.to_string())),
                    ),
            )
            .into_any_element()
    }
}

impl Render for VidShrinkApp {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.bench.is_none() {
            let target_rem = 16.0 * self.settings.ui_scale;
            if (f32::from(window.rem_size()) - target_rem).abs() > 0.05 {
                window.set_rem_size(px(target_rem));
            }
        }
        if self.bench.is_none() && self.settings.theme_follow_system {
            self.apply_active_theme(window);
        }
        let pal = palette();
        let now = Instant::now();
        let dt = now.duration_since(self.last_frame).as_secs_f64();
        self.last_frame = now;

        self.update_chrome_target();
        if self.inspector.is_animating() {
            self.inspector.tick(dt);
        }
        if self.player_drawer.is_animating() {
            self.player_drawer.tick(dt);
        }
        if self.chrome.is_animating() {
            self.chrome.tick(dt);
        }

        let render_start = Instant::now();
        let mut take_ms: Option<f64> = None;
        let mut wrap_ms: Option<f64> = None;
        let mut drop_ms: Option<f64> = None;

        if let Some(ref engine) = self.mpv_engine {
            let vp = window.viewport_size();
            let scale = window.scale_factor();
            let phys_w = (f32::from(vp.width) * scale).round().max(2.0) as u32;
            let phys_h = (f32::from(vp.height) * scale).round().max(2.0) as u32;
            engine.set_viewport_size(phys_w, phys_h);

            let t_take = Instant::now();
            let maybe_frame = engine.take_frame_if_newer(&mut self.surface.last_serial);
            if maybe_frame.is_some() {
                take_ms = Some(t_take.elapsed().as_secs_f64() * 1000.0);
            }
            if let Some(frame) = maybe_frame {
                let (w_ms, d_ms) = self.surface.upload_frame(
                    window,
                    frame.width,
                    frame.height,
                    frame.bgra,
                    frame.is_new_frame,
                );
                wrap_ms = w_ms;
                drop_ms = d_ms;
            }
            if engine.eof_reached() && self.player_playing && self.bench.is_none() {
                self.record_current_history();
                self.persist_history();
                if self.queue_store.items.len() > 1
                    && let Some(next_file) = self.queue_store.advance(false)
                {
                    self.persist_queue();
                    self.open_media_path(next_file, true, cx);
                } else {
                    self.player_playing = false;
                    self.focus.release(SurfaceId::Player);
                    self.status_line = "Oynatma tamamlandı.".to_string();
                }
            }
        }

        if self.left_gesture.is_down() && self.left_gesture.poll_hold(self.app_elapsed_sec()) {
            self.pre_hold_speed = self.cached_speed;
            self.hold_fast_active = true;
            if let Some(ref engine) = self.mpv_engine {
                let _ = engine.set_speed(HOLD_SPEED);
            }
        }

        if self.bench.is_none()
            && self.player_playing
            && now.duration_since(self.last_history_save) >= Duration::from_secs(5)
        {
            self.record_current_history();
            self.persist_history();
        }

        let mut measure_running = false;
        if let Some(ref handle) = self.shrink_measure_handle {
            let (running, stage, result) = handle.snapshot();
            if running {
                measure_running = true;
                self.shrink_measure_stage = Some(stage);
            } else {
                self.shrink_measure_handle = None;
                self.shrink_measure_stage = None;
                if let Some(res) = result {
                    match res {
                        Ok(entry) => {
                            self.shrink_preview = Some(entry.preview.clone());
                            self.shrink_measured = Some(entry);
                            self.shrink_preview_error = None;
                        }
                        Err(err) => {
                            self.shrink_measured = None;
                            self.shrink_preview = None;
                            self.shrink_preview_error = Some(err);
                        }
                    }
                }
            }
        }

        let shrink_running = self.shrink_handle.as_ref().is_some_and(|h| h.snapshot().0);
        let mut compare_active = false;
        if let Some(ref mut cmp) = self.compare {
            let vp = window.viewport_size();
            let scale = window.scale_factor();
            let phys_w = (f32::from(vp.width) * scale * 0.6).round().max(320.0) as u32;
            let phys_h = (f32::from(vp.height) * scale * 0.4).round().max(180.0) as u32;
            cmp.engine.set_viewport_size(phys_w, phys_h);
            if let Some(frame) = cmp.engine.take_frame_if_newer(&mut cmp.surface.last_serial) {
                cmp.surface.upload_frame(
                    window,
                    frame.width,
                    frame.height,
                    frame.bgra,
                    frame.is_new_frame,
                );
            }
            if cmp.engine.eof_reached() && cmp.playing {
                cmp.playing = false;
                self.focus.release(SurfaceId::Comparison);
            }
            compare_active = cmp.playing || cmp.seeking;
        }

        if self.bench.is_none() {
            self.sleep_blocker
                .set_active(SleepOwner::Player, self.player_playing);
            self.sleep_blocker
                .set_active(SleepOwner::Comparison, compare_active);
            self.sleep_blocker
                .set_active(SleepOwner::Shrink, shrink_running);
        }

        let osd_active = self.osd.as_ref().is_some_and(|(_, exp)| now < *exp);
        if self.osd.is_some() && !osd_active {
            self.osd = None;
        }
        let pointer_timer_active = self.player_playing
            && now.duration_since(self.last_pointer_activity) < Duration::from_millis(2200);

        if let Some(ref mut bench) = self.bench {
            bench.record_frame(dt);
            if bench.needs_t10_vo_dropped()
                && let Some(ref engine) = self.mpv_engine
            {
                bench.record_t10_vo_dropped(engine.stats().vo_dropped_frames);
            }
        }
        self.tick_bench_probes(window, cx);

        let needs_next_frame = self.player_playing
            || self.seeking
            || self.left_gesture.is_down()
            || self.inspector.is_animating()
            || self.player_drawer.is_animating()
            || self.chrome.is_animating()
            || self.mpv_initializing
            || shrink_running
            || measure_running
            || compare_active
            || osd_active
            || pointer_timer_active
            || self.bench.is_some();
        if needs_next_frame {
            window.request_animation_frame();
        }

        let floating_player = self.active_tab == AppTab::Player;
        let title_bar = render_title_bar(
            TitleBarProps {
                active_tab: self.active_tab,
                version: "v2.0",
                media_name: self.current_media_name.as_deref(),
                is_maximized: window.is_maximized(),
                offset_y: if floating_player {
                    self.chrome.offset_y()
                } else {
                    0.0
                },
                visibility: if floating_player {
                    self.chrome.visibility()
                } else {
                    1.0
                },
                interactive: if floating_player {
                    self.chrome.is_interactive()
                } else {
                    true
                },
                floating: floating_player,
            },
            Self::switch_tab,
            |this, hovering, _window, cx| {
                if this.pointer_on_bar != hovering {
                    this.pointer_on_bar = hovering;
                    this.update_chrome_target();
                    cx.notify();
                }
            },
            cx,
        );

        let body = match self.active_tab {
            AppTab::Player => self.render_player_tab(window, cx),
            AppTab::Editor => self.render_editor_tab(cx),
            AppTab::Shrink => self.render_shrink_tab(cx),
            AppTab::Convert => self.render_placeholder_tab(
                "Dönüştür",
                "MP4 / MKV / WebM / ProRes / DNxHR / GIF dönüştürme araçları çekirdek geçişinden sonra açılacak.",
            ),
            AppTab::Recorder => self.render_placeholder_tab(
                "Kaydedici",
                "Ekran, pencere ve bölge kaydı sekme içi kompakt düzenle bağlanacak.",
            ),
            AppTab::Settings => self.render_settings_tab(cx),
        };

        let mut root = div()
            .id("vidshrink-root")
            .track_focus(&self.focus_handle)
            .on_key_down(cx.listener(Self::on_key_down))
            .on_mouse_move(cx.listener(|this, ev: &MouseMoveEvent, window, cx| {
                let x = f32::from(ev.position.x);
                let y = f32::from(ev.position.y);
                let h = f32::from(window.viewport_size().height);
                let moved_dist =
                    (x - this.last_pointer_pos.0).abs() + (y - this.last_pointer_pos.1).abs();
                if moved_dist >= 2.0 {
                    this.last_pointer_pos = (x, y);
                    this.last_pointer_activity = Instant::now();
                }
                if this.seeking
                    && let Some(ref engine) = this.mpv_engine
                    && this.last_scrub_seek.elapsed() >= Duration::from_millis(40)
                {
                    let frac = ((x - tema::SPACE_4)
                        / (f32::from(window.viewport_size().width) - tema::SPACE_4 * 2.0).max(1.0))
                    .clamp(0.0, 1.0);
                    let target = frac as f64 * engine.duration();
                    this.hover_seek_sec = Some(target);
                    let _ = engine.seek(target, SeekPrecision::Keyframe);
                    this.last_scrub_seek = Instant::now();
                }
                let in_top = y <= TOP_REVEAL_ZONE_PX;
                let in_bottom = y >= (h - BOTTOM_REVEAL_ZONE_PX).max(0.0);
                let changed =
                    in_top != this.pointer_in_top_zone || in_bottom != this.pointer_in_bottom_zone;
                if changed || moved_dist >= 2.0 {
                    this.pointer_in_top_zone = in_top;
                    this.pointer_in_bottom_zone = in_bottom;
                    if !in_top {
                        this.pointer_on_bar = false;
                    }
                    this.update_chrome_target();
                    cx.notify();
                }
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, ev: &MouseUpEvent, window, cx| {
                    if this.seeking {
                        this.seeking = false;
                        let frac = ((f32::from(ev.position.x) - tema::SPACE_4)
                            / (f32::from(window.viewport_size().width) - tema::SPACE_4 * 2.0)
                                .max(1.0))
                        .clamp(0.0, 1.0);
                        if let Some(ref engine) = this.mpv_engine {
                            let target = frac as f64 * engine.duration();
                            let _ = engine.seek(target, SeekPrecision::Exact);
                        }
                        this.update_chrome_target();
                        cx.notify();
                    }
                    if let Some(ref mut cmp) = this.compare
                        && cmp.seeking
                    {
                        cmp.seeking = false;
                        let w = (f32::from(window.viewport_size().width) - 64.0).clamp(1.0, 836.0);
                        let left = ((f32::from(window.viewport_size().width) - w) * 0.5).max(0.0);
                        let frac = ((f32::from(ev.position.x) - left) / w).clamp(0.0, 1.0);
                        let target = frac as f64 * cmp.engine.duration();
                        let _ = cmp.engine.seek(target, SeekPrecision::Exact);
                        cx.notify();
                    }
                }),
            )
            .relative()
            .size_full()
            .flex()
            .flex_col()
            .bg(pal.surface.to_hsla())
            .text_color(pal.text_body.to_hsla());

        if floating_player {
            root = root.child(body).child(title_bar);
        } else {
            let status_bar = div()
                .h(px(28.0))
                .px(px(tema::SPACE_3))
                .bg(pal.app_bg.to_hsla())
                .border_t_1()
                .border_color(pal.border_decorative.to_hsla())
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .text_size(sp(tema::FONT_SIZE_1 - 2.0))
                .child(
                    div()
                        .text_color(pal.text_body.to_hsla())
                        .child(SharedString::from(self.status_line.clone())),
                );
            root = root.child(title_bar).child(body).child(status_bar);
        }

        if self.show_shortcuts_help {
            let rows = [
                ("Space / Sol Tık", "Oynat / Duraklat"),
                ("Çift Tık / F11", "Tam Ekran"),
                ("Basılı Tut (0.5 sn)", "2.0× Geçici Hız"),
                ("Tekerlek / ↑↓", "Ses ±%5"),
                ("Ctrl + Tekerlek / Alt+0", "Yakınlaştırma / Sıfırla"),
                ("Shift + Tekerlek / ←→", "Atlama (±2s / ±5s / ±30s)"),
                ("Ctrl+G / Ctrl+U", "Zamana Git / URL Akış Aç"),
                ("B / Shift+[ / Shift+]", "Yer İmi Ekle / Önceki / Sonraki"),
                ("A / R / L", "En-Boy / 90° Döndür / A-B Döngü"),
                ("G / P / I", "Gelişmiş Çekmece / Liste / Bilgi"),
                ("Ctrl+= / Ctrl+- / Ctrl+0", "Arayüz Ölçeği"),
                ("Tab (Küçült A/B)", "Kaynak ↔ Çıktı Geçişi"),
                ("F1 / ?", "Bu Rehberi Aç / Kapat"),
            ];
            let mut body_rows = div().flex().flex_col().gap(px(tema::SPACE_1));
            for (k, v) in rows {
                body_rows = body_rows.child(
                    div()
                        .flex()
                        .flex_row()
                        .justify_between()
                        .gap(px(tema::SPACE_4))
                        .text_size(sp(tema::FONT_SIZE_1 - 2.0))
                        .child(
                            div()
                                .text_color(pal.renk_1.to_hsla())
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(k),
                        )
                        .child(div().text_color(pal.text_body.to_hsla()).child(v)),
                );
            }
            root = root.child(
                div()
                    .absolute()
                    .inset_0()
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(
                        div()
                            .id("shortcuts-dialog")
                            .role(Role::Dialog)
                            .aria_label("Kısayollar Rehberi")
                            .w(px(520.0))
                            .p(px(tema::SPACE_4))
                            .rounded(px(tema::RADIUS))
                            .bg(pal.panel.to_hsla())
                            .border_1()
                            .border_color(pal.renk_1.to_hsla())
                            .flex()
                            .flex_col()
                            .gap(px(tema::SPACE_2))
                            .child(
                                div()
                                    .flex()
                                    .flex_row()
                                    .justify_between()
                                    .items_center()
                                    .child(
                                        div()
                                            .text_size(sp(tema::FONT_SIZE_2))
                                            .font_weight(FontWeight::BOLD)
                                            .text_color(pal.renk_1.to_hsla())
                                            .child("Kısayollar Rehberi"),
                                    )
                                    .child(action_button(
                                        "btn-help-close",
                                        "Kapat",
                                        false,
                                        cx.listener(|this, _, _, cx| {
                                            this.show_shortcuts_help = false;
                                            cx.notify();
                                        }),
                                    )),
                            )
                            .child(body_rows),
                    ),
            );
        }

        if let Some(ref mut bench) = self.bench {
            bench.record_stage_timings(
                take_ms,
                wrap_ms,
                drop_ms,
                render_start.elapsed().as_secs_f64() * 1000.0,
            );
        }

        if self.is_editing_text() {
            let view = cx.entity();
            let focus_handle = self.focus_handle.clone();
            root = root.child(
                canvas(
                    |_, _, _| {},
                    move |bounds, _, window, cx| {
                        window.handle_input(
                            &focus_handle,
                            ElementInputHandler::new(bounds, view),
                            cx,
                        );
                    },
                )
                .absolute()
                .size_full(),
            );
        }

        root
    }
}

impl EntityInputHandler for VidShrinkApp {
    fn accepts_text_input(&self, _window: &mut Window, _cx: &mut Context<Self>) -> bool {
        self.is_editing_text()
    }

    fn text_for_range(
        &mut self,
        range_utf16: std::ops::Range<usize>,
        _adjusted_range: &mut Option<std::ops::Range<usize>>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<String> {
        let text = self.active_text_ref()?;
        let utf16: Vec<u16> = text.encode_utf16().collect();
        let start = range_utf16.start.min(utf16.len());
        let end = range_utf16.end.min(utf16.len());
        if start <= end {
            String::from_utf16(&utf16[start..end]).ok()
        } else {
            None
        }
    }

    fn selected_text_range(
        &mut self,
        _ignore_disabled_input: bool,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<UTF16Selection> {
        let len = self.active_text_ref()?.encode_utf16().count();
        Some(UTF16Selection {
            range: len..len,
            reversed: false,
        })
    }

    fn marked_text_range(
        &self,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<std::ops::Range<usize>> {
        let marked = self.marked_ime_text.as_ref()?;
        let base_len = self
            .active_text_ref()
            .map_or(0, |t| t.encode_utf16().count());
        let mlen = marked.encode_utf16().count();
        Some(base_len..(base_len + mlen))
    }

    fn unmark_text(&mut self, _window: &mut Window, _cx: &mut Context<Self>) {
        self.marked_ime_text = None;
    }

    fn paste(&mut self, item: ClipboardItem, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(text) = item.text() {
            self.replace_text_in_range(None, &text, window, cx);
        }
    }

    fn replace_text_in_range(
        &mut self,
        _range: Option<std::ops::Range<usize>>,
        text: &str,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.marked_ime_text = None;
        if self.insert_text_into_active(text) {
            cx.notify();
        }
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        _range: Option<std::ops::Range<usize>>,
        new_text: &str,
        _new_selected_range: Option<std::ops::Range<usize>>,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.marked_ime_text = if new_text.is_empty() {
            None
        } else {
            Some(new_text.to_string())
        };
        cx.notify();
    }

    fn bounds_for_range(
        &mut self,
        _range_utf16: std::ops::Range<usize>,
        element_bounds: Bounds<Pixels>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        Some(element_bounds)
    }

    fn character_index_for_point(
        &mut self,
        _point: gpui::Point<Pixels>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<usize> {
        self.active_text_ref().map(|t| t.encode_utf16().count())
    }
}

fn slider_step_row(
    id_prefix: &'static str,
    label: String,
    on_dec: impl Fn(&ClickEvent, &mut Window, &mut gpui::App) + 'static,
    on_inc: impl Fn(&ClickEvent, &mut Window, &mut gpui::App) + 'static,
) -> AnyElement {
    let pal = palette();
    div()
        .flex()
        .flex_row()
        .items_center()
        .justify_between()
        .gap(px(tema::SPACE_1))
        .child(
            div()
                .text_size(sp(tema::FONT_SIZE_1 - 2.0))
                .text_color(pal.text_body.to_hsla())
                .child(SharedString::from(label)),
        )
        .child(
            div()
                .flex()
                .flex_row()
                .gap(px(tema::SPACE_1))
                .child(action_button(id_prefix, "−", false, on_dec))
                .child(action_button(
                    match id_prefix {
                        "pic-br" => "pic-br-inc",
                        "pic-ct" => "pic-ct-inc",
                        "pic-sat" => "pic-sat-inc",
                        "pic-sh" => "pic-sh-inc",
                        "pic-crop" => "pic-crop-inc",
                        "snd-delay" => "snd-delay-inc",
                        "sub-delay" => "sub-delay-inc",
                        "sub-scale" => "sub-scale-inc",
                        _ => "step-inc",
                    },
                    "+",
                    false,
                    on_inc,
                )),
        )
        .into_any_element()
}

fn action_button(
    id: &'static str,
    label: &'static str,
    primary: bool,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut gpui::App) + 'static,
) -> AnyElement {
    let pal = palette();
    div()
        .id(id)
        .role(Role::Button)
        .aria_label(label)
        .cursor_pointer()
        .px(px(tema::SPACE_3))
        .py(px(tema::SPACE_1 + 2.0))
        .rounded(px(tema::RADIUS))
        .text_size(sp(tema::FONT_SIZE_1 - 1.0))
        .font_weight(if primary {
            FontWeight::SEMIBOLD
        } else {
            FontWeight::MEDIUM
        })
        .bg(if primary {
            pal.renk_1.to_hsla()
        } else {
            pal.hover_overlay.to_hsla()
        })
        .text_color(if primary {
            pal.on_renk_1.to_hsla()
        } else {
            pal.text_body.to_hsla()
        })
        .border_1()
        .border_color(if primary {
            pal.renk_1.to_hsla()
        } else {
            pal.border_decorative.to_hsla()
        })
        .on_click(on_click)
        .child(label)
        .into_any_element()
}

fn format_seconds(secs: f64) -> String {
    if !secs.is_finite() || secs <= 0.0 {
        return "00:00".to_string();
    }
    let total = secs.floor() as u64;
    let h = total / 3600;
    let m = (total % 3600) / 60;
    let s = total % 60;
    if h > 0 {
        format!("{h:02}:{m:02}:{s:02}")
    } else {
        format!("{m:02}:{s:02}")
    }
}

#[allow(dead_code)]
fn _path_exists(p: &Path) -> bool {
    p.exists()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn simulated_device_loss_resets_surface_without_losing_upload_counter() {
        let mut surface = PlayerSurfaceState {
            frames_uploaded: 10,
            redraws_uploaded: 2,
            last_serial: 42,
            ..PlayerSurfaceState::default()
        };
        surface.reset_for_device_recovery(None);
        assert_eq!(surface.last_serial, 0);
        assert!(surface.current_image.is_none());
        assert!(surface.retired_image.is_none());
        assert_eq!(surface.frames_uploaded, 10);
        assert_eq!(surface.redraws_uploaded, 2);
    }
}
