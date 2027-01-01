mod convert_tab;
pub(crate) mod editor;
mod editor_tab;
mod player_tab;
mod recorder_tab;
mod recorder_windows;
mod settings_tab;
mod shrink_tab;

use crate::bench::{BenchConfig, BenchRecorder};
use crate::convert::{
    ConvertHandle, ConvertOutcome, ConvertProgressSnapshot, ConvertQueueManager, ConvertSourceInfo,
    ConvertUiOptions, load_conversion_presets,
};
use crate::core_bridges::{
    AiPlanSession, ColorMatchHandle, ColorMatchResult, ColorMatchStatus, PerformanceProbeHandle,
    PerformanceProbeStatus, QualityMeasureHandle, QualityMeasureStatus, QualitySearchHandle,
    QualitySearchStatus, RemuxHandle, RemuxStatus, RemuxTrackRow, ShortPreviewHandle,
    ShortPreviewStatus,
};
use crate::editor::EditorWorkspace;
use crate::gestures::{
    HOLD_SPEED, LeftClickGesture, LeftClickOutcome, SleepBlocker, SleepOwner, parse_goto_time,
};
use crate::i18n::{UiStrings, app_version};
use crate::instance::{InstanceBridge, InstanceCommand};
use crate::mpris_bridge::{MPRIS_ENV, MprisBridge, MprisCommand, should_start_mpris};
use crate::playlist::{collect_media_paths, find_folder_neighbor};
use crate::recorder::{RecorderPhase, RecorderSettings, RecorderWorker};
use crate::recorder_helpers::{
    HotkeyController, InputHookController, InputOverlayState, PushToTalkState, gpui_key_to_vk,
};
use crate::recorder_targets::{enumerate_screens, enumerate_window_titles};
use crate::shrink::{
    AUDIO_KBPS_STEPS, EnqueueResult, FIXED_RES_STEPS, MeasuredPlanEntry, PendingOvershoot,
    PreviewMeasureHandle, ProbeCache, ShrinkBatchHandle, ShrinkCodec, ShrinkCropMode,
    ShrinkOutcome, ShrinkPreview, ShrinkProgressSnapshot, ShrinkQueueItem, ShrinkStatus,
    ShrinkUiOptions, ShrinkWatchHandle, WatchNotice, apply_preset_to_options, delete_preset_in_dir,
    export_presets_to_file, filter_watched_candidates, import_presets_into_dir, load_user_presets,
    parse_size_mb, preset_from_options, same_media_path, save_user_preset_in_dir,
    shorten_watch_folder, trim_output_manual,
};
use crate::storage::{
    AppSettings, PlaybackHistory, PlayerQueueStore, SETTINGS_FILE, app_data_dir, now_unix_ms,
};
use crate::update_ui::{UpdateController, UpdatePhase};
use gpui::{
    AnyElement, Bounds, ClickEvent, ClipboardItem, ElementInputHandler, EntityInputHandler,
    ExternalPaths, FocusHandle, FontWeight, ImageSource, KeyDownEvent, MouseButton, MouseDownEvent,
    MouseMoveEvent, MouseUpEvent, ObjectFit, PathPromptOptions, Pixels, Render, RenderImage, Role,
    ScrollDelta, ScrollEvent, SharedString, UTF16Selection, Window, WindowAppearance, canvas, div,
    img, prelude::*, px,
};
use image::{Frame, RgbaImage};
use recorder_windows::{
    MagnifierSharedState, MiniSharedState, PrompterSharedState, SketchSharedState,
    sync_prompter_to_settings,
};
use smallvec::smallvec;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use vidshrink_core::engine::filters::{DeinterlaceMode, DenoiseFilter, SharpenMode, TransposeMode};
use vidshrink_core::engine::options::FillPolicy;
use vidshrink_core::engine::plan::{
    AudioChannelOverride, EncodePriority, EncoderPathOverride, HdrPolicy, Intent,
};
use vidshrink_core::engine::presets::ConversionPreset;
use vidshrink_core::engine::retry::TrimSide;
use vidshrink_core::engine::strategy::SpeedMode;
use vidshrink_core::engine::streams::OutputContainer;
use vidshrink_core::{PlaybackFocus, SurfaceId};
use vidshrink_ffmpeg::attempts::OvershootChoice;
use vidshrink_ffmpeg::tools::{Cancel, Tools};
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
pub(crate) struct PlayerSurfaceState {
    pub(crate) current_image: Option<Arc<RenderImage>>,
    retired_image: Option<Arc<RenderImage>>,
    pub(crate) last_serial: u64,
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

    fn label(self) -> String {
        match self {
            Self::Picture => crate::i18n::tr("rust.ui.app.drawer_picture"),
            Self::Sound => crate::i18n::tr("rust.ui.app.drawer_sound"),
            Self::SubtitlesChapters => crate::i18n::tr("rust.ui.app.drawer_subtitles"),
            Self::QueueHistory => crate::i18n::tr("rust.ui.app.drawer_queue"),
        }
    }
}

pub struct VidShrinkApp {
    pub(crate) focus_handle: FocusHandle,
    active_tab: AppTab,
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
    editor: EditorWorkspace,
    mpv_status: String,
    mpv_initializing: bool,
    mpv_engine: Option<MpvEngine>,
    surface: PlayerSurfaceState,
    current_media_path: Option<PathBuf>,
    current_media_name: Option<String>,
    pending_open: Option<String>,
    status_line: String,
    bench: Option<BenchRecorder>,
    shrink_queue: Vec<PathBuf>,
    shell_shrink_pending: Vec<(i32, PathBuf)>,
    shrink_shell_batch: bool,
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
    manual_trim_cancel: Option<Cancel>,
    shrink_size_editing: bool,
    shrink_size_text: String,
    shrink_watch_folder: Option<PathBuf>,
    shrink_watch_handle: Option<ShrinkWatchHandle>,
    shrink_watch_notice: Option<String>,
    shrink_watch_completed: Vec<PathBuf>,
    shrink_watch_waiting: Vec<PathBuf>,
    user_presets: Vec<vidshrink_core::engine::presets::PresetProfile>,
    shrink_preset_name_editing: bool,
    shrink_preset_name_text: String,
    shrink_preset_overwrite_asked: Option<String>,
    shrink_deleted_preset: Option<vidshrink_core::engine::presets::PresetProfile>,
    shrink_preset_notice: Option<String>,
    short_preview_handle: Option<ShortPreviewHandle>,
    short_preview_status: ShortPreviewStatus,
    short_preview_start_sec: f64,
    short_preview_clip: Option<Arc<vidshrink_ffmpeg::preview::PreviewClip>>,
    quality_measure_handle: Option<QualityMeasureHandle>,
    quality_measure_status: Option<QualityMeasureStatus>,
    quality_search_handle: Option<QualitySearchHandle>,
    quality_search_status: Option<QualitySearchStatus>,
    quality_search_target: Option<f64>,
    share_targets: vidshrink_core::share_targets::ShareTargetTable,
    selected_share_target: String,
    color_match_reference: Option<(vidshrink_core::edit::color_match::ColorStats, usize)>,
    color_match_handle: Option<ColorMatchHandle>,
    color_match_status: Option<String>,
    hardware_verdict: Option<vidshrink_core::engine::hardware_verdict::HardwareVerdict>,
    perf_probe_handle: Option<PerformanceProbeHandle>,
    perf_probe_status: Option<PerformanceProbeStatus>,
    ai_plan_session: AiPlanSession,
    remux_rows: Vec<RemuxTrackRow>,
    remux_cover: Option<PathBuf>,
    remux_handle: Option<RemuxHandle>,
    remux_status: Option<RemuxStatus>,
    convert_input: Option<PathBuf>,
    convert_source: Option<ConvertSourceInfo>,
    convert_probe_error: Option<String>,
    convert_probing: bool,
    convert_options: ConvertUiOptions,
    convert_handle: Option<ConvertHandle>,
    convert_last_progress: Option<ConvertProgressSnapshot>,
    convert_last_outcome: Option<ConvertOutcome>,
    convert_queue: ConvertQueueManager,
    convert_presets: Vec<ConversionPreset>,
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
    settings_file: PathBuf,
    storage_dir: PathBuf,
    window_dir: PathBuf,
    window_handle: gpui::AnyWindowHandle,
    instance_bridge: Option<InstanceBridge>,
    mpris_bridge: Option<MprisBridge>,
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
    app_version: String,
    pub(crate) strings: UiStrings,
    update_ui: UpdateController,
    applied_update_notice: Option<vidshrink_update::applied_notice::AppliedUpdateNotice>,
    applied_notice_consumed: bool,
    applied_notice_hovered: bool,
    support_log_visible: bool,
    support_log_text: String,
    support_status: Option<String>,
    userdata_locked: bool,
    userdata_busy: bool,
    userdata_notice: Option<String>,
    userdata_confirm_reset: bool,
    userdata_confirm_import: Option<PathBuf>,
    output_name_editing: bool,
    output_name_text: String,
    recorder_recent: Vec<vidshrink_userdata::history::Recording>,
    named_playlists: crate::playlists_ui::NamedPlaylistsState,
    subtitle_extract_handle: Option<crate::subtitles_ui::SubtitleExtractHandle>,
    subtitle_extract_media: Option<PathBuf>,
    subtitle_extract_notice: Option<String>,
    embedded_subtitles: Vec<crate::subtitles_ui::EmbeddedSubtitleTrack>,
    selected_subtitle_ordinal: usize,
    subtitles_online: crate::subtitles_ui::SubtitlesOnlineState,
    pub(crate) keymap: vidshrink_userdata::keymap::Keymap,
    pub(crate) shortcuts_ui: crate::shortcuts_ui::ShortcutsUiState,
    recorder_settings: RecorderSettings,
    recorder_worker: RecorderWorker,
    recorder_screens: Vec<vidshrink_recorder::ScreenBounds>,
    recorder_windows: Vec<String>,
    recorder_countdown_until: Option<Instant>,
    recorder_pending_start: bool,
    recorder_region_pick: Arc<std::sync::Mutex<Option<vidshrink_recorder::RecorderRegion>>>,
    recorder_hotkeys: HotkeyController,
    recorder_hotkey_editing: Option<vidshrink_recorder::hotkeys::Action>,
    recorder_hotkey_error: Option<String>,
    recorder_ptt: PushToTalkState,
    recorder_input_hooks: InputHookController,
    recorder_overlay_state: Arc<std::sync::Mutex<InputOverlayState>>,
    recorder_overlay_close: Arc<std::sync::atomic::AtomicBool>,
    recorder_mini_state: Arc<std::sync::Mutex<MiniSharedState>>,
    recorder_prompter_state: Arc<std::sync::Mutex<PrompterSharedState>>,
    recorder_sketch_state: Arc<std::sync::Mutex<SketchSharedState>>,
    recorder_magnifier_state: Arc<std::sync::Mutex<MagnifierSharedState>>,
    recorder_schedule_time_editing: bool,
    recorder_last_scheduled_ticks: Option<i64>,
    recorder_level_key: Option<(bool, Option<String>, Option<String>, usize)>,
    window_was_active: bool,
    app_started_at: Instant,
}

impl VidShrinkApp {
    pub fn new(
        initial_targets: Vec<String>,
        bench_config: Option<BenchConfig>,
        instance_bridge: Option<InstanceBridge>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let focus_handle = cx.focus_handle();
        window.focus(&focus_handle, cx);

        let is_bench = bench_config.is_some();
        let (storage_dir, window_dir, settings_file) = match &instance_bridge {
            Some(bridge) => (
                bridge.storage_dir().to_path_buf(),
                bridge.window_dir().to_path_buf(),
                bridge.settings_file().to_path_buf(),
            ),
            None => {
                let dir = app_data_dir();
                let sf = dir.join(SETTINGS_FILE);
                (dir.clone(), dir, sf)
            }
        };
        let userdata_notice = if is_bench {
            None
        } else {
            crate::core_bridges::recover_userdata_on_startup(&settings_file)
        };
        let settings = if is_bench {
            AppSettings::default()
        } else {
            AppSettings::load_from_file(&settings_file)
        };
        let history = if is_bench {
            PlaybackHistory::default()
        } else {
            PlaybackHistory::load_from(&window_dir)
        };
        let mut queue_store = if is_bench {
            PlayerQueueStore::default()
        } else {
            PlayerQueueStore::load_from(&window_dir)
        };
        if !is_bench
            && initial_targets.len() > 1
            && crate::instance::parse_shell_shrink_request(&initial_targets).is_none()
        {
            let extra: Vec<PathBuf> = initial_targets
                .iter()
                .skip(1)
                .filter(|t| !vidshrink_core::media_address::is_address(t))
                .map(PathBuf::from)
                .collect();
            if !extra.is_empty() {
                queue_store.add_paths(&extra);
            }
        }

        let hwdec = bench_config
            .as_ref()
            .map(|c| c.hwdec)
            .unwrap_or(if settings.hwdec_auto_copy {
                HardwareDecoding::AutoCopy
            } else {
                HardwareDecoding::No
            });
        let shell_shrink = if is_bench {
            None
        } else {
            crate::instance::parse_shell_shrink_request(&initial_targets)
        };
        let pending_open = if shell_shrink.is_some() {
            None
        } else {
            bench_config
                .as_ref()
                .map(|c| c.video_path.to_string_lossy().into_owned())
                .or_else(|| initial_targets.into_iter().next())
        };
        let active_tab = if shell_shrink.is_some() {
            AppTab::Shrink
        } else {
            AppTab::Player
        };

        let bench = bench_config.map(BenchRecorder::new);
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
        let output_name_text = settings.output_name_pattern.clone();
        let subtitles_online = crate::subtitles_ui::SubtitlesOnlineState {
            api_key_text: settings.opensubtitles_api_key.clone(),
            username_text: settings.opensubtitles_username.clone(),
            languages_text: settings.subtitle_search_languages.clone(),
            ..Default::default()
        };
        let keymap = if is_bench {
            vidshrink_userdata::keymap::Keymap::default()
        } else {
            crate::shortcuts_ui::load_keymap_or_default(&window_dir)
        };
        let shrink_options = ShrinkUiOptions {
            target_mb: settings.shrink_target_mb,
            codec: initial_codec,
            locked_audio_kbps: settings.shrink_audio_kbps,
            output_name_pattern: settings.output_name_pattern.clone(),
            speed_mode: if settings.fast_gpu == Some(true) {
                SpeedMode::Fast
            } else {
                SpeedMode::Quality
            },
            keep_source_dates: settings.keep_source_dates,
            ..ShrinkUiOptions::default()
        };
        let convert_queue = ConvertQueueManager::new(&storage_dir);
        let convert_presets = load_conversion_presets(&storage_dir);
        if bench.is_none() {
            convert_queue.restore_orphans();
        }
        let app_version = app_version();
        let strings = UiStrings::load_for(settings.language.as_deref());
        crate::i18n::set_active(&strings);
        let share_targets = if is_bench {
            vidshrink_core::share_targets::ShareTargetTable::fallback()
        } else {
            crate::core_bridges::load_share_targets(&settings_file)
        };
        let selected_share_target = settings
            .share_target
            .as_deref()
            .and_then(|id| share_targets.find(id))
            .or_else(|| share_targets.default_target())
            .map(|t| t.id.clone())
            .unwrap_or_default();
        recorder_windows::set_shared_ui_scale(settings.ui_scale);
        let update_ui = UpdateController::default();
        let applied_update_notice = if is_bench {
            None
        } else {
            std::env::current_exe()
                .ok()
                .and_then(|p| p.parent().map(Path::to_path_buf))
                .and_then(|dir| crate::update_ui::load_applied_update_notice(&dir))
        };
        let is_extra_window = instance_bridge
            .as_ref()
            .is_some_and(InstanceBridge::is_extra_window);
        if bench.is_none() {
            update_ui.discard_macos_leftovers_on_startup(is_extra_window);
            update_ui.start_silent_auto_update(
                settings.auto_update,
                is_extra_window,
                app_version.clone(),
                settings_file.clone(),
            );
        }
        let mpris_env = std::env::var(MPRIS_ENV).ok();
        let mpris_bridge =
            if should_start_mpris(is_bench, settings.media_controls, mpris_env.as_deref()) {
                MprisBridge::start(is_extra_window)
            } else {
                None
            };
        let recorder_settings = if is_bench {
            RecorderSettings::default()
        } else {
            RecorderSettings::load_from(&window_dir)
        };
        let mut recorder_hotkeys = HotkeyController::from_stored(&recorder_settings.hotkeys);
        let recorder_worker = RecorderWorker::spawn_ffmpeg();
        let (recorder_screens, recorder_windows) = if is_bench {
            (Vec::new(), Vec::new())
        } else {
            if let Some(icon_state) = vidshrink_recorder::desktop::icon_state_path(&settings_file) {
                let _ = vidshrink_recorder::desktop::recover_icons(&icon_state);
            }
            recorder_hotkeys.register_now();
            recorder_worker.refresh_devices(false, recorder_settings.system_audio_name.clone());
            recorder_worker.scan_orphans(recorder_settings.resolved_output_dir(&storage_dir));
            (enumerate_screens(), enumerate_window_titles())
        };
        let prompter_shared = Arc::new(std::sync::Mutex::new(PrompterSharedState {
            text: recorder_settings.prompter_text.clone(),
            step: recorder_settings.prompter_step,
            size_idx: recorder_settings.prompter_size,
            mirror: recorder_settings.prompter_mirror,
            line_visible: recorder_settings.prompter_line,
            playing: false,
            dirty: false,
            should_close: false,
        }));
        let now = Instant::now();

        let (user_presets, shrink_preset_notice) = match load_user_presets(&storage_dir) {
            Ok(list) => (list, None),
            Err(err) => (Vec::new(), Some(err)),
        };

        let mut app = Self {
            focus_handle,
            active_tab,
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
            editor: EditorWorkspace::default(),
            mpv_status: crate::i18n::tr("rust.ui.app.initializing"),
            mpv_initializing: true,
            mpv_engine: None,
            surface: PlayerSurfaceState::default(),
            current_media_path: None,
            current_media_name: None,
            pending_open,
            status_line: crate::i18n::tr("rust.ui.app.engine_preparing"),
            bench,
            shrink_queue: Vec::new(),
            shell_shrink_pending: Vec::new(),
            shrink_shell_batch: false,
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
            manual_trim_cancel: None,
            shrink_size_editing: false,
            shrink_size_text: format!("{:.0}", settings.shrink_target_mb),
            shrink_watch_folder: None,
            shrink_watch_handle: None,
            shrink_watch_notice: None,
            shrink_watch_completed: Vec::new(),
            shrink_watch_waiting: Vec::new(),
            user_presets,
            shrink_preset_name_editing: false,
            shrink_preset_name_text: String::new(),
            shrink_preset_overwrite_asked: None,
            shrink_deleted_preset: None,
            shrink_preset_notice,
            short_preview_handle: None,
            short_preview_status: ShortPreviewStatus::Idle,
            short_preview_start_sec: 0.0,
            short_preview_clip: None,
            quality_measure_handle: None,
            quality_measure_status: None,
            quality_search_handle: None,
            quality_search_status: None,
            quality_search_target: None,
            share_targets,
            selected_share_target,
            color_match_reference: None,
            color_match_handle: None,
            color_match_status: None,
            hardware_verdict: None,
            perf_probe_handle: None,
            perf_probe_status: None,
            ai_plan_session: AiPlanSession::default(),
            remux_rows: Vec::new(),
            remux_cover: None,
            remux_handle: None,
            remux_status: None,
            convert_input: None,
            convert_source: None,
            convert_probe_error: None,
            convert_probing: false,
            convert_options: ConvertUiOptions::default(),
            convert_handle: None,
            convert_last_progress: None,
            convert_last_outcome: None,
            convert_queue,
            convert_presets,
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
            ffmpeg_status: crate::i18n::tr("rust.ui.app.checking"),
            ffprobe_status: crate::i18n::tr("rust.ui.app.checking"),
            vulkan_available: false,
            compare: None,
            settings,
            settings_file,
            storage_dir,
            window_dir,
            window_handle: window.window_handle(),
            instance_bridge,
            mpris_bridge,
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
            app_version,
            strings,
            update_ui,
            applied_update_notice,
            applied_notice_consumed: false,
            applied_notice_hovered: false,
            support_log_visible: false,
            support_log_text: String::new(),
            support_status: None,
            userdata_locked: false,
            userdata_busy: false,
            userdata_notice: userdata_notice.clone(),
            userdata_confirm_reset: false,
            userdata_confirm_import: None,
            output_name_editing: false,
            output_name_text,
            recorder_recent: Vec::new(),
            named_playlists: crate::playlists_ui::NamedPlaylistsState::default(),
            subtitle_extract_handle: None,
            subtitle_extract_media: None,
            subtitle_extract_notice: None,
            embedded_subtitles: Vec::new(),
            selected_subtitle_ordinal: 0,
            subtitles_online,
            keymap,
            shortcuts_ui: crate::shortcuts_ui::ShortcutsUiState::default(),
            recorder_settings,
            recorder_worker,
            recorder_screens,
            recorder_windows,
            recorder_countdown_until: None,
            recorder_pending_start: false,
            recorder_region_pick: Arc::new(std::sync::Mutex::new(None)),
            recorder_hotkeys,
            recorder_hotkey_editing: None,
            recorder_hotkey_error: None,
            recorder_ptt: PushToTalkState::default(),
            recorder_input_hooks: InputHookController::default(),
            recorder_overlay_state: Arc::new(std::sync::Mutex::new(InputOverlayState::default())),
            recorder_overlay_close: Arc::new(std::sync::atomic::AtomicBool::new(true)),
            recorder_mini_state: Arc::new(std::sync::Mutex::new(MiniSharedState::default())),
            recorder_prompter_state: prompter_shared,
            recorder_sketch_state: Arc::new(std::sync::Mutex::new(SketchSharedState::default())),
            recorder_magnifier_state: Arc::new(std::sync::Mutex::new(
                MagnifierSharedState::default(),
            )),
            recorder_schedule_time_editing: false,
            recorder_last_scheduled_ticks: None,
            recorder_level_key: None,
            window_was_active: true,
            app_started_at: now,
        };

        app.apply_active_theme(window);
        if let Some(ref notice) = userdata_notice {
            app.status_line = notice.clone();
        }
        if !is_bench {
            app.restore_shrink_watch(cx);
            app.refresh_recorder_recent(cx);
            app.refresh_named_playlists(cx);
        }
        if let Some(req_res) = shell_shrink {
            app.apply_shell_shrink_request(req_res, cx);
        }
        app.init_engine_async(cx);
        Self::watch_recorder(cx);
        if app.instance_bridge.is_some() || app.mpris_bridge.is_some() {
            cx.spawn(async move |this, cx| {
                loop {
                    cx.background_executor()
                        .timer(Duration::from_millis(100))
                        .await;
                    let keep_going = this
                        .update(cx, |app, cx| {
                            app.poll_instance_commands(cx);
                            app.instance_bridge.is_some() || app.mpris_bridge.is_some()
                        })
                        .unwrap_or(false);
                    if !keep_going {
                        break;
                    }
                }
            })
            .detach();
        }
        app
    }

    fn poll_instance_commands(&mut self, cx: &mut Context<Self>) {
        self.pump_shell_shrink(cx);
        let mut pending = Vec::new();
        if let Some(ref bridge) = self.instance_bridge {
            while let Some(cmd) = bridge.try_recv() {
                pending.push(cmd);
            }
        }
        for cmd in pending {
            match cmd {
                InstanceCommand::OpenPaths(paths) => {
                    let handle = self.window_handle;
                    cx.defer(move |cx| {
                        let _ = handle.update(cx, |_, window, _| window.activate_window());
                    });
                    if let Some(req_res) = crate::instance::parse_shell_shrink_request(&paths) {
                        self.apply_shell_shrink_request(req_res, cx);
                        continue;
                    }
                    let mut iter = paths.into_iter().filter(|p| !p.trim().is_empty());
                    if let Some(first) = iter.next() {
                        let rest: Vec<PathBuf> = iter
                            .filter(|t| !vidshrink_core::media_address::is_address(t))
                            .map(PathBuf::from)
                            .collect();
                        if !rest.is_empty() {
                            self.queue_store.add_paths(&rest);
                            self.persist_queue();
                        }
                        self.open_target_string(first, cx);
                    }
                }
                InstanceCommand::Control { command, reply } => {
                    let mut host = AppControlHost { app: self, cx };
                    let resp = vidshrink_instance::control::run(&mut host, &command, |p| {
                        Path::new(p).is_file()
                    });
                    let _ = reply.send(resp);
                }
            }
        }
        let mut mpris_pending = Vec::new();
        if let Some(ref mpris) = self.mpris_bridge {
            while let Some(cmd) = mpris.try_recv() {
                mpris_pending.push(cmd);
            }
        }
        for cmd in mpris_pending {
            match cmd {
                MprisCommand::Control { command, reply } => {
                    let mut host = AppControlHost { app: self, cx };
                    let resp = vidshrink_instance::control::run(&mut host, &command, |p| {
                        Path::new(p).is_file()
                    });
                    reply.send(resp);
                }
                MprisCommand::Raise => {
                    let handle = self.window_handle;
                    cx.defer(move |cx| {
                        let _ = handle.update(cx, |_, window, _| window.activate_window());
                    });
                }
            }
        }
    }

    fn apply_shell_shrink_request(
        &mut self,
        req_res: Result<crate::instance::ShellShrink, String>,
        cx: &mut Context<Self>,
    ) {
        self.active_tab = AppTab::Shrink;
        match req_res {
            Ok(req) => {
                for path in req.paths {
                    let entry = (req.target_megabytes, path);
                    if !self.shell_shrink_pending.contains(&entry) {
                        self.shell_shrink_pending.push(entry);
                    }
                }
                if !req.missing.is_empty() {
                    self.show_osd(crate::i18n::tr_fmt(
                        "main.shrink-job.missing-paths",
                        &[&req.missing.len().to_string(), &req.missing.join(", ")],
                    ));
                }
                self.pump_shell_shrink(cx);
            }
            Err(msg) => {
                self.shrink_preview_error = Some(msg.clone());
                self.show_osd(msg);
                cx.notify();
            }
        }
    }

    fn pump_shell_shrink(&mut self, cx: &mut Context<Self>) {
        let Some(&(target, _)) = self.shell_shrink_pending.first() else {
            return;
        };
        if self.shrink_handle.as_ref().is_some_and(|h| h.snapshot().0) {
            return;
        }
        let (batch, rest): (Vec<_>, Vec<_>) = std::mem::take(&mut self.shell_shrink_pending)
            .into_iter()
            .partition(|(t, _)| *t == target);
        self.shell_shrink_pending = rest;
        let options = ShrinkUiOptions {
            target_mb: f64::from(target),
            ..ShrinkUiOptions::default()
        };
        let paths = batch.into_iter().map(|(_, path)| path).collect();
        self.start_shrink_with(paths, options, None, None, cx);
        self.shrink_shell_batch = true;
    }

    fn show_osd(&mut self, msg: impl Into<String>) {
        let text = msg.into();
        self.status_line = text.clone();
        self.osd = Some((text, Instant::now() + Duration::from_millis(1800)));
    }

    fn persist_settings(&self) {
        if self.bench.is_none() && !self.userdata_locked {
            let _ = self.settings.save_to_file(&self.settings_file);
        }
    }

    fn persist_history(&self) {
        if self.bench.is_none() && !self.userdata_locked {
            let _ = self.history.save_to(&self.window_dir);
        }
    }

    fn persist_queue(&self) {
        if self.bench.is_none() && !self.userdata_locked {
            let _ = self.queue_store.save_to(&self.window_dir);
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

    fn switch_tab(&mut self, tab: AppTab, _window: &mut Window, cx: &mut Context<Self>) {
        if tab != AppTab::Shrink {
            self.pause_compare_internal();
            self.shrink_size_editing = false;
            self.shrink_preset_name_editing = false;
        }
        if tab != AppTab::Editor {
            self.pause_editor_internal();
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
        (self.active_tab == AppTab::Shrink
            && (self.shrink_size_editing || self.shrink_preset_name_editing))
            || (self.active_tab == AppTab::Settings
                && (self.output_name_editing
                    || self.subtitles_online.api_key_editing
                    || self.subtitles_online.username_editing
                    || self.subtitles_online.password_editing
                    || self.subtitles_online.languages_editing))
            || (self.active_tab == AppTab::Player && self.named_playlists.name_editing)
            || (self.active_tab == AppTab::Recorder && self.recorder_schedule_time_editing)
            || self.player_prompt.is_some()
            || self.history_filter_editing
    }

    fn active_text_mut(&mut self) -> Option<(&mut String, usize)> {
        if self.active_tab == AppTab::Shrink && self.shrink_size_editing {
            return Some((&mut self.shrink_size_text, 12));
        }
        if self.active_tab == AppTab::Shrink && self.shrink_preset_name_editing {
            return Some((&mut self.shrink_preset_name_text, 64));
        }
        if self.active_tab == AppTab::Settings && self.output_name_editing {
            return Some((&mut self.output_name_text, 120));
        }
        if self.active_tab == AppTab::Settings && self.subtitles_online.api_key_editing {
            return Some((&mut self.subtitles_online.api_key_text, 128));
        }
        if self.active_tab == AppTab::Settings && self.subtitles_online.username_editing {
            return Some((&mut self.subtitles_online.username_text, 96));
        }
        if self.active_tab == AppTab::Settings && self.subtitles_online.password_editing {
            return Some((&mut self.subtitles_online.password_text, 128));
        }
        if self.active_tab == AppTab::Settings && self.subtitles_online.languages_editing {
            return Some((&mut self.subtitles_online.languages_text, 48));
        }
        if self.active_tab == AppTab::Player && self.named_playlists.name_editing {
            return Some((&mut self.named_playlists.name_input, 64));
        }
        if self.active_tab == AppTab::Recorder && self.recorder_schedule_time_editing {
            return Some((&mut self.recorder_settings.schedule_time, 5));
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
        if self.active_tab == AppTab::Shrink && self.shrink_preset_name_editing {
            return Some(&self.shrink_preset_name_text);
        }
        if self.active_tab == AppTab::Settings && self.output_name_editing {
            return Some(&self.output_name_text);
        }
        if self.active_tab == AppTab::Settings && self.subtitles_online.api_key_editing {
            return Some(&self.subtitles_online.api_key_text);
        }
        if self.active_tab == AppTab::Settings && self.subtitles_online.username_editing {
            return Some(&self.subtitles_online.username_text);
        }
        if self.active_tab == AppTab::Settings && self.subtitles_online.password_editing {
            return Some(&self.subtitles_online.password_text);
        }
        if self.active_tab == AppTab::Settings && self.subtitles_online.languages_editing {
            return Some(&self.subtitles_online.languages_text);
        }
        if self.active_tab == AppTab::Player && self.named_playlists.name_editing {
            return Some(&self.named_playlists.name_input);
        }
        if self.active_tab == AppTab::Recorder && self.recorder_schedule_time_editing {
            return Some(&self.recorder_settings.schedule_time);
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

        if let Some((cap_map, cap_id)) = self.shortcuts_ui.capturing.clone() {
            if key == "escape" {
                self.shortcuts_ui.capturing = None;
                cx.notify();
                return;
            }
            if let Some(input) = crate::shortcuts_ui::gpui_keystroke_to_input(&ev.keystroke) {
                self.shortcuts_ui.capturing = None;
                self.assign_shortcut(cap_map, &cap_id, input, cx);
                return;
            }
            return;
        }

        if let Some(action) = self.recorder_hotkey_editing {
            if key == "escape" {
                self.recorder_hotkey_editing = None;
                self.recorder_hotkey_error = None;
                cx.notify();
                return;
            }
            if let Some(vk) = gpui_key_to_vk(key) {
                let mut mods = 0u8;
                if ctrl {
                    mods |= vidshrink_recorder::hotkeys::CONTROL;
                }
                if alt {
                    mods |= vidshrink_recorder::hotkeys::ALT;
                }
                if ev.keystroke.modifiers.shift {
                    mods |= vidshrink_recorder::hotkeys::SHIFT;
                }
                match self.recorder_hotkeys.update_binding(action, vk, mods) {
                    Ok(()) => {
                        self.recorder_settings.hotkeys = self.recorder_hotkeys.serialize();
                        self.recorder_hotkey_editing = None;
                        self.recorder_hotkey_error = None;
                        self.persist_recorder_settings();
                    }
                    Err(err) => {
                        self.recorder_hotkey_error = Some(err);
                    }
                }
                cx.notify();
                return;
            }
            return;
        }

        if self.active_tab == AppTab::Recorder && self.recorder_schedule_time_editing {
            match key {
                "enter" | "escape" => {
                    self.recorder_schedule_time_editing = false;
                    self.marked_ime_text = None;
                    self.rearm_recorder_schedule();
                }
                "backspace" => {
                    self.recorder_settings.schedule_time.pop();
                }
                _ => {}
            }
            cx.notify();
            return;
        }

        if self.active_tab == AppTab::Shrink && self.shrink_size_editing {
            match key {
                "enter" => {
                    if let Some(mb) = parse_size_mb(&self.shrink_size_text) {
                        self.shrink_options.set_target(mb);
                        self.refresh_shrink_preview();
                        self.status_line = crate::i18n::tr_fmt(
                            "rust.ui.app.target_size_set",
                            &[&format!("{mb:.1}")],
                        );
                    } else {
                        self.status_line = crate::i18n::tr("rust.ui.app.invalid_size");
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

        if self.active_tab == AppTab::Shrink && self.shrink_preset_name_editing {
            match key {
                "enter" => {
                    self.marked_ime_text = None;
                    let name = self.shrink_preset_name_text.clone();
                    self.save_shrink_user_preset(&name, cx);
                }
                "escape" => {
                    self.shrink_preset_name_editing = false;
                    self.shrink_preset_overwrite_asked = None;
                    self.marked_ime_text = None;
                }
                "backspace" => {
                    self.shrink_preset_name_text.pop();
                    self.shrink_preset_overwrite_asked = None;
                }
                _ => {}
            }
            cx.notify();
            return;
        }

        if self.active_tab == AppTab::Settings && self.output_name_editing {
            match key {
                "enter" => {
                    self.marked_ime_text = None;
                    self.save_output_name_pattern(cx);
                }
                "escape" => {
                    self.output_name_editing = false;
                    self.output_name_text = self.settings.output_name_pattern.clone();
                    self.marked_ime_text = None;
                }
                "backspace" => {
                    self.output_name_text.pop();
                }
                _ => {}
            }
            cx.notify();
            return;
        }

        if self.active_tab == AppTab::Settings
            && (self.subtitles_online.api_key_editing
                || self.subtitles_online.username_editing
                || self.subtitles_online.password_editing
                || self.subtitles_online.languages_editing)
        {
            match key {
                "enter" => {
                    self.marked_ime_text = None;
                    if self.subtitles_online.password_editing {
                        self.sign_in_opensubtitles(cx);
                    } else {
                        self.save_opensubtitles_settings(cx);
                    }
                }
                "escape" => {
                    self.subtitles_online.api_key_editing = false;
                    self.subtitles_online.username_editing = false;
                    self.subtitles_online.password_editing = false;
                    self.subtitles_online.languages_editing = false;
                    self.marked_ime_text = None;
                }
                "backspace" => {
                    if self.subtitles_online.api_key_editing {
                        self.subtitles_online.api_key_text.pop();
                    } else if self.subtitles_online.username_editing {
                        self.subtitles_online.username_text.pop();
                    } else if self.subtitles_online.password_editing {
                        self.subtitles_online.password_text.pop();
                    } else if self.subtitles_online.languages_editing {
                        self.subtitles_online.languages_text.pop();
                    }
                }
                _ => {}
            }
            cx.notify();
            return;
        }

        if self.active_tab == AppTab::Player && self.named_playlists.name_editing {
            match key {
                "enter" => {
                    self.marked_ime_text = None;
                    self.save_current_queue_as_named_playlist(cx);
                }
                "escape" => {
                    self.named_playlists.name_editing = false;
                    self.marked_ime_text = None;
                }
                "backspace" => {
                    self.named_playlists.name_input.pop();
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

        if let Some(input) = crate::shortcuts_ui::gpui_keystroke_to_input(&ev.keystroke) {
            if let Some(binding) = crate::shortcuts_ui::lookup_binding(
                &self.keymap,
                vidshrink_userdata::keymap::Map::Shell,
                &input,
            ) && self.dispatch_shell_command(binding.command.as_str(), window, cx)
            {
                return;
            }
            if self.active_tab == AppTab::Player
                && let Some(binding) = crate::shortcuts_ui::lookup_binding(
                    &self.keymap,
                    vidshrink_userdata::keymap::Map::Player,
                    &input,
                )
                && self.dispatch_player_command(binding, window, cx)
            {
                return;
            }
            if self.active_tab == AppTab::Editor
                && let Some(binding) = crate::shortcuts_ui::lookup_binding(
                    &self.keymap,
                    vidshrink_userdata::keymap::Map::Editor,
                    &input,
                )
                && self.dispatch_editor_command(binding.command.as_str(), cx)
            {
                return;
            }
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
            let labels: Vec<String> = if self.active_tab == AppTab::Shrink {
                vec![
                    crate::i18n::tr("rust.ui.app.kbd_add_file"),
                    crate::i18n::tr("rust.ui.app.kbd_target_size"),
                    crate::i18n::tr("rust.ui.app.kbd_change_codec"),
                    crate::i18n::tr("rust.ui.app.kbd_change_intent"),
                    crate::i18n::tr("rust.ui.app.kbd_change_speed"),
                    crate::i18n::tr("rust.ui.app.kbd_toggle_measure"),
                    crate::i18n::tr("rust.ui.app.kbd_start_shrink"),
                    crate::i18n::tr("rust.ui.app.kbd_cancel"),
                ]
            } else {
                vec![
                    crate::i18n::tr("rust.ui.app.kbd_hwdec"),
                    crate::i18n::tr("rust.ui.app.kbd_hdr"),
                    crate::i18n::tr("rust.ui.app.kbd_reduced_motion"),
                    crate::i18n::tr("rust.ui.app.kbd_media_keys"),
                    crate::i18n::tr("rust.ui.app.kbd_auto_resume"),
                    crate::i18n::tr("rust.ui.app.kbd_follow_sys_theme"),
                    crate::i18n::tr("rust.ui.app.kbd_next_theme"),
                    crate::i18n::tr("rust.ui.app.kbd_reset_defaults"),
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
                self.status_line = crate::i18n::tr_fmt("rust.ui.app.kbd_focus", &[&labels[next]]);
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
                            self.set_fast_mode(
                                self.shrink_options.speed_mode == SpeedMode::Quality,
                            );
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
                        let state_text = if vis {
                            crate::i18n::tr("rust.ui.app.visible_on")
                        } else {
                            crate::i18n::tr("rust.ui.app.visible_hidden")
                        };
                        self.status_line =
                            crate::i18n::tr_fmt("rust.ui.app.sub_visibility", &[&state_text]);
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

    pub(crate) fn assign_shortcut(
        &mut self,
        map: vidshrink_userdata::keymap::Map,
        id: &str,
        input: vidshrink_userdata::keymap::Input,
        cx: &mut Context<Self>,
    ) {
        match crate::shortcuts_ui::assign_with_notice(&mut self.keymap, map, id, input) {
            Ok(conflict_notice) => {
                if self.bench.is_none()
                    && !self.userdata_locked
                    && let Err(err) = self.keymap.save(&self.window_dir)
                {
                    let msg =
                        crate::i18n::tr_fmt("rust.ui.shortcuts.save_err", &[&err.to_string()]);
                    self.shortcuts_ui.notice = Some(msg.clone());
                    self.show_osd(msg);
                } else {
                    self.shortcuts_ui.notice = conflict_notice.clone();
                    if let Some(msg) = conflict_notice {
                        self.show_osd(msg);
                    }
                }
            }
            Err(err) => {
                self.shortcuts_ui.notice = Some(err.clone());
                self.show_osd(err);
            }
        }
        cx.notify();
    }

    pub(crate) fn unbind_shortcut(
        &mut self,
        map: vidshrink_userdata::keymap::Map,
        id: &str,
        cx: &mut Context<Self>,
    ) {
        if self.keymap.unbind(map, id).is_ok() {
            if self.bench.is_none()
                && !self.userdata_locked
                && let Err(err) = self.keymap.save(&self.window_dir)
            {
                let msg = crate::i18n::tr_fmt("rust.ui.shortcuts.save_err", &[&err.to_string()]);
                self.shortcuts_ui.notice = Some(msg.clone());
                self.show_osd(msg);
            } else {
                self.shortcuts_ui.notice = None;
            }
        }
        cx.notify();
    }

    pub(crate) fn reset_shortcuts_map(
        &mut self,
        map: vidshrink_userdata::keymap::Map,
        cx: &mut Context<Self>,
    ) {
        self.keymap.reset(map);
        if self.bench.is_none()
            && !self.userdata_locked
            && let Err(err) = self.keymap.save(&self.window_dir)
        {
            let msg = crate::i18n::tr_fmt("rust.ui.shortcuts.save_err", &[&err.to_string()]);
            self.shortcuts_ui.notice = Some(msg.clone());
            self.show_osd(msg);
        } else {
            let msg = crate::i18n::tr("rust.ui.shortcuts.reset_done");
            self.shortcuts_ui.notice = Some(msg.clone());
            self.show_osd(msg);
        }
        cx.notify();
    }

    fn dispatch_shell_command(
        &mut self,
        command: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        match command {
            "TabPlayer" => self.switch_tab(AppTab::Player, window, cx),
            "TabEditor" => self.switch_tab(AppTab::Editor, window, cx),
            "TabShrink" => self.switch_tab(AppTab::Shrink, window, cx),
            "TabConvert" => self.switch_tab(AppTab::Convert, window, cx),
            "TabRecorder" => self.switch_tab(AppTab::Recorder, window, cx),
            "TabSettings" => self.switch_tab(AppTab::Settings, window, cx),
            "OpenFile" => match self.active_tab {
                AppTab::Shrink => self.open_shrink_dialog(cx),
                AppTab::Editor => self.open_editor_dialog(cx),
                _ => self.open_media_dialog(cx),
            },
            "Help" => {
                self.show_shortcuts_help = !self.show_shortcuts_help;
                cx.notify();
            }
            "NextRegion" | "PreviousRegion" => {
                let cur = AppTab::ALL
                    .iter()
                    .position(|t| *t == self.active_tab)
                    .unwrap_or(0);
                let len = AppTab::ALL.len();
                let next = if command == "PreviousRegion" {
                    (cur + len - 1) % len
                } else {
                    (cur + 1) % len
                };
                self.switch_tab(AppTab::ALL[next], window, cx);
            }
            _ => return false,
        }
        true
    }

    fn dispatch_player_command(
        &mut self,
        binding: &vidshrink_userdata::keymap::Binding,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let amt = binding.amount.unwrap_or(0.0);
        match binding.command.as_str() {
            "TogglePlay" => self.toggle_player_play(cx),
            "Stop" => {
                if let Some(e) = &self.mpv_engine {
                    let _ = e.pause();
                    let _ = e.seek(0.0, SeekPrecision::Exact);
                }
                self.player_playing = false;
                cx.notify();
            }
            "GoToStart" => {
                if let Some(e) = &self.mpv_engine {
                    let _ = e.seek(0.0, SeekPrecision::Exact);
                }
                cx.notify();
            }
            "GoToTime" => {
                self.player_prompt = Some(PlayerPrompt::GoToTime(String::new()));
                cx.notify();
            }
            "ToggleFullscreen" => window.toggle_fullscreen(),
            "LeaveFullscreen" => {
                if window.is_fullscreen() {
                    window.toggle_fullscreen();
                } else {
                    return false;
                }
            }
            "Seek" => self.seek_relative(amt, cx),
            "Volume" => self.adjust_volume(amt, cx),
            "ToggleMute" => self.toggle_mute(cx),
            "Speed" => {
                let cur = self
                    .mpv_engine
                    .as_ref()
                    .map(MpvEngine::speed)
                    .unwrap_or(1.0);
                self.adjust_speed(cur + amt, cx);
            }
            "SpeedReset" => self.adjust_speed(1.0, cx),
            "ToggleSilenceSkip" => {
                self.silence_skip = !self.silence_skip;
                self.settings.silence_skip = self.silence_skip;
                if let Some(e) = &self.mpv_engine {
                    let _ = e.set_silence_skip(SilenceSkipConfig {
                        enabled: self.silence_skip,
                        ..SilenceSkipConfig::default()
                    });
                }
                self.persist_settings();
                cx.notify();
            }
            "FrameStep" => {
                if let Some(e) = &self.mpv_engine {
                    let _ = e.step_frame(amt < 0.0);
                }
            }
            "LoopStart" | "LoopEnd" | "LoopClear" => self.cycle_ab_loop(cx),
            "AspectCycle" => self.cycle_aspect_ratio(cx),
            "Rotate" => self.rotate_90(cx),
            "ToggleInfo" => {
                self.show_media_info = !self.show_media_info;
                cx.notify();
            }
            "Screenshot" => self.take_screenshot(cx),
            "Edit" => {
                if let Some(path) = self.current_media_path.clone() {
                    self.switch_tab(AppTab::Editor, window, cx);
                    self.open_editor_source(path, cx);
                }
            }
            "FileStep" => self.open_folder_neighbor(amt < 0.0, cx),
            "BookmarkAdd" => self.toggle_bookmark(cx),
            "BookmarkNext" => self.jump_bookmark(amt < 0.0, cx),
            "BookmarkList" => {
                self.player_drawer_tab = PlayerDrawerTab::QueueHistory;
                if !self.player_drawer.is_open() {
                    self.player_drawer.set_open(true);
                }
                self.last_frame = Instant::now();
                cx.notify();
            }
            "ChapterStep" => {
                if let Some(e) = &self.mpv_engine {
                    let _ = e.step_chapter(amt < 0.0);
                }
            }
            "AudioCycle" => self.cycle_track(PlaybackTrackKind::Audio, cx),
            "SubtitleCycle" => self.cycle_track(PlaybackTrackKind::Subtitle, cx),
            "SubtitleDelay" => self.adjust_sub_delay(amt, false, cx),
            "SubtitleVisibility" => {
                if let Some(e) = &self.mpv_engine {
                    let vis = !e.subtitle_visible();
                    let _ = e.set_subtitle_visible(vis);
                    let state_text = if vis {
                        crate::i18n::tr("rust.ui.app.visible_on")
                    } else {
                        crate::i18n::tr("rust.ui.app.visible_hidden")
                    };
                    self.status_line =
                        crate::i18n::tr_fmt("rust.ui.app.sub_visibility", &[&state_text]);
                    cx.notify();
                }
            }
            "SubtitleLine" => {
                if let Some(e) = &self.mpv_engine {
                    let _ = e.seek_subtitle(amt < 0.0);
                }
            }
            "AudioDelay" => self.adjust_audio_delay(amt, false, cx),
            "OpenUrl" => {
                self.player_prompt = Some(PlayerPrompt::OpenUrl(String::new()));
                cx.notify();
            }
            "PasteUrl" => {
                if let Some(item) = cx.read_from_clipboard()
                    && let Some(text) = item.text()
                    && !text.trim().is_empty()
                {
                    self.open_target_string(text.trim().to_string(), cx);
                }
            }
            _ => return false,
        }
        true
    }

    fn dispatch_editor_command(&mut self, command: &str, cx: &mut Context<Self>) -> bool {
        match command {
            "PlayPause" => self.toggle_editor_play(cx),
            "ShuttleStop" => {
                self.pause_editor_internal();
                cx.notify();
            }
            "Split" => self.split_at_playhead(cx),
            "DeleteSelected" => self.delete_selected_clip(cx),
            "Undo" => self.undo(cx),
            "Redo" => self.redo(cx),
            "Export" => self.start_editor_export(cx),
            _ => return false,
        }
        true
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
}

impl Drop for VidShrinkApp {
    fn drop(&mut self) {
        if self.recorder_ptt.reset().is_some() {
            self.recorder_worker.set_microphone(false);
        }
        self.recorder_hotkeys.unregister();
        self.recorder_input_hooks.stop();
        self.recorder_overlay_close
            .store(true, std::sync::atomic::Ordering::Release);
        self.recorder_mini_state
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .should_close = true;
        if sync_prompter_to_settings(&self.recorder_prompter_state, &mut self.recorder_settings) {
            self.persist_recorder_settings();
        }
        self.recorder_prompter_state
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .should_close = true;
        self.recorder_sketch_state
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .close_and_clear();
        self.recorder_magnifier_state
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .should_close = true;
        if let Some(h) = self.short_preview_handle.take() {
            h.cancel();
        }
        if let Some(h) = self.quality_measure_handle.take() {
            h.cancel();
        }
        if let Some(h) = self.shrink_watch_handle.take() {
            h.stop();
        }
        if let Some(h) = self.quality_search_handle.take() {
            h.cancel();
        }
        if let Some(h) = self.color_match_handle.take() {
            h.cancel();
        }
        if let Some(h) = self.perf_probe_handle.take() {
            h.cancel();
        }
        if let Some(h) = self.remux_handle.take() {
            h.cancel();
        }
        if let Some(h) = self.subtitle_extract_handle.take() {
            h.cancel();
        }
        self.subtitles_online
            .cancel
            .store(true, std::sync::atomic::Ordering::Release);
        self.subtitles_online.password_text.clear();
        self.recorder_worker.set_level_monitoring(false, None, None);
        self.recorder_worker.shutdown();
        if let Some(mut mpris) = self.mpris_bridge.take() {
            mpris.shutdown();
        }
        self.editor.flush_autosave(&self.storage_dir);
        self.update_ui.install_on_exit();
    }
}

struct AppControlHost<'a, 'b> {
    app: &'a mut VidShrinkApp,
    cx: &'a mut Context<'b, VidShrinkApp>,
}

impl vidshrink_instance::control::ControlHost for AppControlHost<'_, '_> {
    fn status(&self) -> vidshrink_instance::control::Status {
        let (position_seconds, duration_seconds) = self
            .app
            .mpv_engine
            .as_ref()
            .map(|e| {
                let dur = e.duration();
                (e.position(), (dur > 0.0).then_some(dur))
            })
            .unwrap_or((0.0, None));
        let encoding = self
            .app
            .shrink_handle
            .as_ref()
            .is_some_and(|h| h.snapshot().0)
            || self
                .app
                .convert_handle
                .as_ref()
                .is_some_and(|h| h.snapshot().0)
            || self.app.convert_queue.has_active()
            || self
                .app
                .editor
                .export_handle
                .as_ref()
                .is_some_and(|h| h.snapshot().0);
        let rec_snap = self.app.recorder_worker.snapshot();
        let recorder = if self.app.recorder_countdown_until.is_some() {
            vidshrink_instance::control::RecorderState::Countdown
        } else {
            match rec_snap.phase {
                RecorderPhase::Idle => vidshrink_instance::control::RecorderState::Idle,
                RecorderPhase::Running | RecorderPhase::Finishing | RecorderPhase::Undelivered => {
                    vidshrink_instance::control::RecorderState::Running
                }
                RecorderPhase::Paused => vidshrink_instance::control::RecorderState::Paused,
            }
        };
        let last_recording_path = rec_snap
            .last_result
            .as_ref()
            .and_then(|r| r.files.first())
            .map(|p| p.to_string_lossy().into_owned());
        vidshrink_instance::control::Status {
            recorder,
            last_recording_path,
            player_path: self
                .app
                .current_media_path
                .as_ref()
                .map(|p| p.to_string_lossy().into_owned()),
            playing: self.app.player_playing,
            position_seconds,
            encoding,
            duration_seconds,
            title: self.app.current_media_name.clone(),
        }
    }

    fn play(&mut self) -> bool {
        if self.app.mpv_engine.is_none() || self.app.current_media_name.is_none() {
            return false;
        }
        self.app.start_player(self.cx);
        true
    }

    fn pause(&mut self) -> bool {
        if self.app.mpv_engine.is_none() || self.app.current_media_name.is_none() {
            return false;
        }
        self.app.pause_player(self.cx);
        true
    }

    fn seek(&mut self, seconds: f64) -> bool {
        let Some(ref engine) = self.app.mpv_engine else {
            return false;
        };
        if self.app.current_media_name.is_none() {
            return false;
        }
        engine.seek(seconds, SeekPrecision::Exact).is_ok()
    }

    fn open(&mut self, path: &str) -> vidshrink_instance::control::Reply {
        self.app.open_target_string(path.to_string(), self.cx);
        vidshrink_instance::control::Reply::success(self.status())
    }

    fn start_recording(&mut self) -> vidshrink_instance::control::Reply {
        let snap = self.app.recorder_worker.snapshot();
        if snap.phase != RecorderPhase::Idle || self.app.recorder_countdown_until.is_some() {
            return vidshrink_instance::control::Reply::failure(
                vidshrink_instance::control::errors::BUSY,
                Some("AlreadyRecording"),
            );
        }
        match self.app.start_recorder_now_for_control(self.cx) {
            Ok(()) => vidshrink_instance::control::Reply::success(self.status()),
            Err(err) => vidshrink_instance::control::Reply::failure(
                vidshrink_instance::control::errors::FAILED,
                Some(&err),
            ),
        }
    }

    fn stop_recording(&mut self) -> vidshrink_instance::control::Reply {
        if self.app.recorder_countdown_until.is_some() {
            self.app.cancel_recorder_countdown(self.cx);
            return vidshrink_instance::control::Reply::success(self.status());
        }
        let snap = self.app.recorder_worker.snapshot();
        if snap.phase == RecorderPhase::Idle {
            return vidshrink_instance::control::Reply::failure(
                vidshrink_instance::control::errors::NOT_READY,
                Some("NotRecording"),
            );
        }
        self.app.recorder_worker.finish();
        self.cx.notify();
        vidshrink_instance::control::Reply::success(self.status())
    }

    fn submit_shrink(&mut self, path: &str, target_mb: u32) -> bool {
        let options = ShrinkUiOptions {
            target_mb: f64::from(target_mb),
            ..ShrinkUiOptions::default()
        };
        self.app
            .start_shrink_with(vec![PathBuf::from(path)], options, None, None, self.cx)
    }
}

impl Render for VidShrinkApp {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let active_now = window.is_window_active();
        if self.window_was_active && !active_now && self.recorder_ptt.window_focus_lost().is_some()
        {
            self.recorder_worker.set_microphone(false);
        }
        self.window_was_active = active_now;
        self.poll_instance_commands(cx);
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
                    self.status_line = crate::i18n::tr("rust.ui.app.playback_done");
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
        let convert_queue_dirty = self.convert_queue.poll_events();
        let convert_running = self.convert_handle.as_ref().is_some_and(|h| h.snapshot().0)
            || self.convert_queue.has_active();
        let editor_export_running = self
            .editor
            .export_handle
            .as_ref()
            .is_some_and(|h| h.snapshot().0);
        let editor_autosave_pending = self.editor.autosave_dirty_since.is_some();
        if self.active_tab == AppTab::Editor || editor_autosave_pending {
            self.tick_editor_autosave(cx);
        }
        let editor_thumb_updated = self.editor.poll_ready_thumbnails();
        let mut editor_eof = false;
        if let Some(ref engine) = self.editor.preview_engine {
            let vp = window.viewport_size();
            let scale = window.scale_factor();
            let phys_w = (f32::from(vp.width) * scale * 0.7).round().max(320.0) as u32;
            let phys_h = (f32::from(vp.height) * scale * 0.45).round().max(180.0) as u32;
            engine.set_viewport_size(phys_w, phys_h);
            if let Some(frame) =
                engine.take_frame_if_newer(&mut self.editor.preview_surface.last_serial)
            {
                self.editor.preview_surface.upload_frame(
                    window,
                    frame.width,
                    frame.height,
                    frame.bgra,
                    frame.is_new_frame,
                );
            }
            if self.editor_playing {
                editor_eof = engine.eof_reached();
            }
        }
        if self.editor_playing {
            self.editor.sync_playhead_from_engine();
            if editor_eof {
                self.editor_playing = false;
                self.focus.release(SurfaceId::Editor);
                self.status_line = crate::i18n::tr("rust.ui.app.editor_preview_done");
            }
        }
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

        let recorder_active = self.tick_recorder(cx);
        if self.bench.is_none() {
            self.sleep_blocker
                .set_active(SleepOwner::Player, self.player_playing);
            self.sleep_blocker
                .set_active(SleepOwner::Comparison, compare_active);
            self.sleep_blocker
                .set_active(SleepOwner::Shrink, shrink_running);
            self.sleep_blocker
                .set_active(SleepOwner::Convert, convert_running);
            self.sleep_blocker.set_active(
                SleepOwner::Editor,
                self.editor_playing || editor_export_running,
            );
            self.sleep_blocker
                .set_active(SleepOwner::Recorder, recorder_active);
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

        let update_busy = self.update_ui.is_busy();
        let needs_next_frame = self.player_playing
            || self.seeking
            || self.left_gesture.is_down()
            || self.inspector.is_animating()
            || self.player_drawer.is_animating()
            || self.chrome.is_animating()
            || self.mpv_initializing
            || shrink_running
            || convert_running
            || convert_queue_dirty
            || editor_export_running
            || editor_autosave_pending
            || editor_thumb_updated
            || self.editor_playing
            || self.editor.loading
            || self.convert_probing
            || measure_running
            || compare_active
            || osd_active
            || pointer_timer_active
            || update_busy
            || self.bench.is_some();
        if needs_next_frame {
            window.request_animation_frame();
        }

        let floating_player = self.active_tab == AppTab::Player;
        let tab_label_owned = self.strings.tab_labels();
        let tab_labels = [
            tab_label_owned[0].as_str(),
            tab_label_owned[1].as_str(),
            tab_label_owned[2].as_str(),
            tab_label_owned[3].as_str(),
            tab_label_owned[4].as_str(),
            tab_label_owned[5].as_str(),
        ];
        let win_label_owned = self.strings.window_labels();
        let window_labels = [
            win_label_owned[0].as_str(),
            win_label_owned[1].as_str(),
            win_label_owned[2].as_str(),
        ];
        let update_snap = self.update_ui.snapshot();
        if update_snap.should_quit {
            self.instance_bridge = None;
            cx.quit();
        }
        let update_badge_owned = match update_snap.phase {
            UpdatePhase::Checking => Some(self.strings.t("main.update.checking")),
            UpdatePhase::Downloading => Some(self.strings.t("main.update.downloading")),
            UpdatePhase::Ready => Some(self.strings.t("main.update.ready")),
            UpdatePhase::ReadyOnExit => Some(self.strings.t("main.update.ready-on-exit")),
            UpdatePhase::Installing => Some(self.strings.t("main.update.starting")),
            UpdatePhase::UpToDate => Some(self.strings.t("main.update.current")),
            UpdatePhase::Offline => Some(self.strings.t("main.update.offline")),
            UpdatePhase::Idle
            | UpdatePhase::LockBusy
            | UpdatePhase::NotInstalled
            | UpdatePhase::ManualDownload
            | UpdatePhase::Failed => None,
        };
        let title_bar = render_title_bar(
            TitleBarProps {
                active_tab: self.active_tab,
                version: &self.app_version,
                tab_labels,
                window_labels,
                rtl: self.strings.is_rtl(),
                update_badge: update_badge_owned.as_deref(),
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
            |this, _window, cx| {
                this.trigger_update_action(cx);
            },
            cx,
        );

        let body = match self.active_tab {
            AppTab::Player => self.render_player_tab(window, cx),
            AppTab::Editor => self.render_editor_tab(cx),
            AppTab::Shrink => self.render_shrink_tab(cx),
            AppTab::Convert => self.render_convert_tab(cx),
            AppTab::Recorder => self.render_recorder_tab(cx),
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
                (
                    crate::i18n::tr("rust.ui.app.sc_space_k"),
                    crate::i18n::tr("rust.ui.app.sc_space_v"),
                ),
                (
                    crate::i18n::tr("rust.ui.app.sc_dbl_k"),
                    crate::i18n::tr("rust.ui.app.sc_dbl_v"),
                ),
                (
                    crate::i18n::tr("rust.ui.app.sc_hold_k"),
                    crate::i18n::tr("rust.ui.app.sc_hold_v"),
                ),
                (
                    crate::i18n::tr("rust.ui.app.sc_wheel_k"),
                    crate::i18n::tr("rust.ui.app.sc_wheel_v"),
                ),
                (
                    crate::i18n::tr("rust.ui.app.sc_zoom_k"),
                    crate::i18n::tr("rust.ui.app.sc_zoom_v"),
                ),
                (
                    crate::i18n::tr("rust.ui.app.sc_seek_k"),
                    crate::i18n::tr("rust.ui.app.sc_seek_v"),
                ),
                (
                    crate::i18n::tr("rust.ui.app.sc_goto_k"),
                    crate::i18n::tr("rust.ui.app.sc_goto_v"),
                ),
                (
                    crate::i18n::tr("rust.ui.app.sc_bm_k"),
                    crate::i18n::tr("rust.ui.app.sc_bm_v"),
                ),
                (
                    crate::i18n::tr("rust.ui.app.sc_arl_k"),
                    crate::i18n::tr("rust.ui.app.sc_arl_v"),
                ),
                (
                    crate::i18n::tr("rust.ui.app.sc_gpi_k"),
                    crate::i18n::tr("rust.ui.app.sc_gpi_v"),
                ),
                (
                    crate::i18n::tr("rust.ui.app.sc_scale_k"),
                    crate::i18n::tr("rust.ui.app.sc_scale_v"),
                ),
                (
                    crate::i18n::tr("rust.ui.app.sc_ab_k"),
                    crate::i18n::tr("rust.ui.app.sc_ab_v"),
                ),
                (
                    crate::i18n::tr("rust.ui.app.sc_help_k"),
                    crate::i18n::tr("rust.ui.app.sc_help_v"),
                ),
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
            let help_title = crate::i18n::tr("rust.ui.app.shortcuts_title");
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
                            .aria_label(SharedString::from(help_title.clone()))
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
                                            .child(help_title),
                                    )
                                    .child(action_button(
                                        "btn-help-close",
                                        crate::i18n::tr("rust.ui.common.close"),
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

        if let Some(ref notice) = self.applied_update_notice
            && let Some(ver) = notice.version().map(str::to_owned)
        {
            if !self.applied_notice_consumed {
                self.applied_notice_consumed = true;
                notice.shown();
                cx.spawn(async move |this, cx| {
                    let step = Duration::from_millis(100);
                    let mut left = Duration::from_secs(5);
                    while !left.is_zero() {
                        cx.background_executor().timer(step).await;
                        match this.read_with(cx, |app, _| app.applied_notice_hovered) {
                            Ok(true) => {}
                            Ok(false) => left = left.saturating_sub(step),
                            Err(_) => return,
                        }
                    }
                    let _ = this.update(cx, |app, cx| {
                        app.applied_update_notice = None;
                        cx.notify();
                    });
                })
                .detach();
            }
            let ver_notes = ver.clone();
            root = root.child(
                div()
                    .id("applied-update-notice")
                    .on_hover(cx.listener(|this, over: &bool, _, _| {
                        this.applied_notice_hovered = *over;
                    }))
                    .absolute()
                    .top(px(44.0))
                    .left(px(16.0))
                    .p(px(tema::SPACE_2))
                    .rounded(px(tema::RADIUS))
                    .bg(pal.panel.to_hsla())
                    .border_1()
                    .border_color(pal.renk_1.to_hsla())
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(tema::SPACE_2))
                    .child(
                        div()
                            .text_size(sp(tema::FONT_SIZE_1 - 1.0))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(pal.text_body.to_hsla())
                            .child(SharedString::from(format!(
                                "{} (v{ver})",
                                crate::i18n::tr("main.update.applied")
                            ))),
                    )
                    .child(action_button(
                        "btn-applied-whats-new",
                        crate::i18n::tr("main.update.whats-new"),
                        false,
                        cx.listener(move |_, _, _, _| {
                            let url = vidshrink_core::support::release_notes(&ver_notes);
                            let _ = crate::core_bridges::open_url_in_browser(&url);
                        }),
                    ))
                    .child(action_button(
                        "btn-applied-close",
                        crate::i18n::tr("rust.ui.common.close"),
                        false,
                        cx.listener(|this, _, _, cx| {
                            this.applied_update_notice = None;
                            cx.notify();
                        }),
                    )),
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
    let (inc_id, dec_key, inc_key) = match id_prefix {
        "pic-br" => (
            "pic-br-inc",
            "rust.ui.app.aria_br_dec",
            "rust.ui.app.aria_br_inc",
        ),
        "pic-ct" => (
            "pic-ct-inc",
            "rust.ui.app.aria_ct_dec",
            "rust.ui.app.aria_ct_inc",
        ),
        "pic-sat" => (
            "pic-sat-inc",
            "rust.ui.app.aria_sat_dec",
            "rust.ui.app.aria_sat_inc",
        ),
        "pic-sh" => (
            "pic-sh-inc",
            "rust.ui.app.aria_sh_dec",
            "rust.ui.app.aria_sh_inc",
        ),
        "pic-crop" => (
            "pic-crop-inc",
            "rust.ui.app.aria_crop_dec",
            "rust.ui.app.aria_crop_inc",
        ),
        "snd-delay" => (
            "snd-delay-inc",
            "rust.ui.app.aria_snd_dec",
            "rust.ui.app.aria_snd_inc",
        ),
        "sub-delay" => (
            "sub-delay-inc",
            "rust.ui.app.aria_sub_dec",
            "rust.ui.app.aria_sub_inc",
        ),
        "sub-scale" => (
            "sub-scale-inc",
            "rust.ui.app.aria_scale_dec",
            "rust.ui.app.aria_scale_inc",
        ),
        _ => (
            "step-inc",
            "rust.ui.app.aria_val_dec",
            "rust.ui.app.aria_val_inc",
        ),
    };
    let dec_aria = crate::i18n::tr(dec_key);
    let inc_aria = crate::i18n::tr(inc_key);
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
                .child(action_button_aria(id_prefix, "−", dec_aria, false, on_dec))
                .child(action_button_aria(inc_id, "+", inc_aria, false, on_inc)),
        )
        .into_any_element()
}

pub(crate) fn action_button(
    id: impl Into<gpui::ElementId>,
    label: impl Into<SharedString>,
    primary: bool,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut gpui::App) + 'static,
) -> AnyElement {
    let text: SharedString = label.into();
    action_button_aria(id, text.clone(), text, primary, on_click)
}

fn action_button_aria(
    id: impl Into<gpui::ElementId>,
    label: impl Into<SharedString>,
    aria_label: impl Into<SharedString>,
    primary: bool,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut gpui::App) + 'static,
) -> AnyElement {
    let pal = palette();
    let label_str: SharedString = label.into();
    let aria_str: SharedString = aria_label.into();
    div()
        .id(id)
        .role(Role::Button)
        .aria_label(aria_str)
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
        .child(label_str)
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

    #[test]
    fn rtl_arabic_german_and_light_dark_themes_switch_cleanly() {
        let ar = UiStrings::load_for(Some("ar"));
        assert!(ar.is_rtl());
        assert!(ar.tab_labels().iter().all(|l| !l.trim().is_empty()));
        assert!(ar.window_labels().iter().all(|l| !l.trim().is_empty()));

        let de = UiStrings::load_for(Some("de"));
        assert!(!de.is_rtl());
        assert!(de.tab_labels().iter().all(|l| !l.trim().is_empty()));
        assert!(de.window_labels().iter().all(|l| !l.trim().is_empty()));

        let all = palettes();
        let light = all.iter().find(|p| p.light).expect("light palette");
        let dark = all.iter().find(|p| !p.light).expect("dark palette");
        use_palette(light.name);
        assert!(palette().light);
        use_palette(dark.name);
        assert!(!palette().light);
    }
}
