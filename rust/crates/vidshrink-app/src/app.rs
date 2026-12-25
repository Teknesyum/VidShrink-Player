use crate::bench::{BenchConfig, BenchRecorder};
use crate::shrink::{
    ShrinkCodec, ShrinkHandle, ShrinkOutcome, ShrinkProgressSnapshot, parse_size_mb,
};
use gpui::{
    AnyElement, ClickEvent, ExternalPaths, FocusHandle, FontWeight, ImageSource, KeyDownEvent,
    MouseDownEvent, MouseMoveEvent, ObjectFit, PathPromptOptions, Render, RenderImage,
    SharedString, Window, div, img, prelude::*, px,
};
use image::{Frame, RgbaImage};
use smallvec::smallvec;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use vidshrink_core::{EditTime, EditTimeline, PlaybackFocus, SurfaceId};
use vidshrink_mpv::{HardwareDecoding, MpvEngine, PlaybackTrackKind, SeekPrecision};
use vidshrink_ui::{
    drawer::InspectorDrawer,
    palette,
    shell::{AppTab, ChromeAutoHide, ChromeAutoHideInput, TitleBarProps, render_title_bar},
    tema,
};

const TOP_REVEAL_ZONE_PX: f32 = 48.0;
const BOTTOM_REVEAL_ZONE_PX: f32 = 88.0;

#[derive(Default)]
struct PlayerSurfaceState {
    current_image: Option<Arc<RenderImage>>,
    retired_image: Option<Arc<RenderImage>>,
    last_serial: u64,
    frames_uploaded: u64,
}

impl PlayerSurfaceState {
    fn upload_frame(
        &mut self,
        window: &mut Window,
        width: u32,
        height: u32,
        bgra: Vec<u8>,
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
        self.frames_uploaded = self.frames_uploaded.saturating_add(1);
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
    shrink_input: Option<PathBuf>,
    shrink_target_mb: f64,
    shrink_codec: ShrinkCodec,
    shrink_handle: Option<ShrinkHandle>,
    shrink_last_progress: Option<ShrinkProgressSnapshot>,
    shrink_last_outcome: Option<ShrinkOutcome>,
    shrink_size_editing: bool,
    shrink_size_text: String,
    show_media_info: bool,
    ab_loop_a: Option<f64>,
    ab_loop_b: Option<f64>,
    cached_speed: f64,
    cached_repeat: bool,
    cached_rotation: i32,
    cached_tone_mapping: bool,
    compare: Option<ComparisonState>,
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

        let hwdec = bench_config
            .as_ref()
            .map(|c| c.hwdec)
            .unwrap_or(HardwareDecoding::No);
        let pending_open = bench_config
            .as_ref()
            .map(|c| c.video_path.clone())
            .or(initial_media);
        let active_tab = AppTab::Player;

        let bench = bench_config.map(BenchRecorder::new);

        let timeline = EditTimeline::from_source("", "Ana Klip", EditTime::from_seconds(0.0));

        let mut app = Self {
            focus_handle,
            active_tab,
            inspector_tab: InspectorTab::Clip,
            inspector: InspectorDrawer::with_bounds(340.0, 0.0, 460.0, true),
            chrome: ChromeAutoHide::new(),
            last_frame: Instant::now(),
            focus: PlaybackFocus::new(),
            player_playing: false,
            editor_playing: false,
            pointer_in_top_zone: false,
            pointer_in_bottom_zone: false,
            pointer_on_bar: false,
            volume: 80.0,
            muted: false,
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
            shrink_input: None,
            shrink_target_mb: 25.0,
            shrink_codec: ShrinkCodec::Auto,
            shrink_handle: None,
            shrink_last_progress: None,
            shrink_last_outcome: None,
            shrink_size_editing: false,
            shrink_size_text: "25".to_string(),
            show_media_info: false,
            ab_loop_a: None,
            ab_loop_b: None,
            cached_speed: 1.0,
            cached_repeat: false,
            cached_rotation: 0,
            cached_tone_mapping: true,
            compare: None,
        };

        app.init_engine_async(cx);
        app
    }

    fn init_engine_async(&mut self, cx: &mut Context<Self>) {
        let hwdec = self.hwdec;
        let task = cx
            .background_executor()
            .spawn(async move { MpvEngine::new_with_options(hwdec) });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |app, cx| {
                app.mpv_initializing = false;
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

    fn open_media_path(&mut self, path: PathBuf, auto_play: bool, cx: &mut Context<Self>) {
        let Some(engine) = self.mpv_engine.clone() else {
            self.pending_open = Some(path);
            self.status_line =
                "Motor henüz hazır değil; açılacak dosya kuyruğa alındı.".to_string();
            cx.notify();
            return;
        };

        let display_name = path
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("video")
            .to_string();
        let path_str = path.to_string_lossy().to_string();

        self.active_tab = AppTab::Player;
        self.current_media_path = Some(path.clone());
        self.current_media_name = Some(display_name.clone());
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
                        if auto_play {
                            app.start_player(cx);
                        }
                        if let (Some(bench), Some(engine)) = (&mut app.bench, &app.mpv_engine) {
                            let stats = engine.stats();
                            bench.mark_started(&stats, app.surface.frames_uploaded);
                        }
                    }
                    Err(err) => {
                        app.status_line = format!("Açılamadı ({display_name}): {err}");
                        if let Some(ref mut bench) = app.bench
                            && let Some(ref engine) = app.mpv_engine
                        {
                            let stats = engine.stats();
                            bench.write_report(&stats, app.surface.frames_uploaded);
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
        if let Some(engine) = &self.mpv_engine
            && let Err(err) = engine.set_muted(self.muted)
        {
            self.status_line = format!("Sessiz durumu değiştirilemedi: {err}");
        }
        cx.notify();
    }

    fn toggle_hwdec(&mut self, cx: &mut Context<Self>) {
        let next = match self.hwdec {
            HardwareDecoding::No => HardwareDecoding::AutoCopy,
            HardwareDecoding::AutoCopy => HardwareDecoding::No,
        };
        self.hwdec = next;
        if let Some(engine) = &self.mpv_engine {
            match engine.set_hardware_decoding(next) {
                Ok(()) => {
                    self.status_line = format!(
                        "Donanım çözme: {}",
                        if next == HardwareDecoding::No {
                            "Yazılım"
                        } else {
                            "Otomatik Kopya"
                        }
                    );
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
        self.active_tab = tab;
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
        self.volume = (self.volume + delta).clamp(0.0, 100.0);
        if let Some(engine) = &self.mpv_engine
            && let Err(err) = engine.set_volume(self.volume)
        {
            self.status_line = format!("Ses ayarı başarısız: {err}");
        }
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
            self.status_line = format!("HDR ton eşleme: {}", if next { "Açık" } else { "Kapalı" });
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

    fn on_key_down(&mut self, ev: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let key = ev.keystroke.key.as_str();
        if self.active_tab == AppTab::Shrink && self.shrink_size_editing {
            match key {
                "enter" => {
                    if let Some(mb) = parse_size_mb(&self.shrink_size_text) {
                        self.shrink_target_mb = mb;
                        self.status_line = format!("Hedef boyut: {mb:.1} MB");
                    } else {
                        self.status_line = "Geçersiz boyut (örn: 25, 25MB, 1.5GB).".to_string();
                    }
                    self.shrink_size_editing = false;
                }
                "escape" => {
                    self.shrink_size_editing = false;
                }
                "backspace" => {
                    self.shrink_size_text.pop();
                }
                _ => {
                    if let Some(ch) = ev.keystroke.key_char.as_deref()
                        && ch.len() == 1
                        && ch
                            .bytes()
                            .all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b',')
                        && self.shrink_size_text.len() < 12
                    {
                        self.shrink_size_text.push_str(ch);
                    }
                }
            }
            cx.notify();
            return;
        }

        if self.active_tab == AppTab::Shrink && key == "tab" && self.compare.is_some() {
            self.toggle_compare_source(cx);
            return;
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
                    let s = self
                        .mpv_engine
                        .as_ref()
                        .map(MpvEngine::speed)
                        .unwrap_or(1.0);
                    self.adjust_speed(s - 0.25, cx);
                }
                "]" => {
                    let s = self
                        .mpv_engine
                        .as_ref()
                        .map(MpvEngine::speed)
                        .unwrap_or(1.0);
                    self.adjust_speed(s + 0.25, cx);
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
            if let Some(ref mut bench) = self.bench {
                bench.write_report(&stats, uploaded);
            }
            self.surface.clear(window);
            if let Some(engine) = &self.mpv_engine {
                let _ = engine.pause();
            }
            cx.quit();
        }
    }

    fn render_player_tab(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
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
            || self.seeking;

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
                        .text_size(px(tema::FONT_SIZE_3))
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
                        .text_size(px(tema::FONT_SIZE_1))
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
                .relative()
                .w_full()
                .h(px(tema::SPACE_3))
                .flex()
                .items_center()
                .cursor_pointer()
                .on_mouse_down(
                    gpui::MouseButton::Left,
                    cx.listener(move |this, ev: &MouseDownEvent, _window, cx| {
                        this.seeking = true;
                        let frac = ((f32::from(ev.position.x) - tema::SPACE_4)
                            / (f32::from(_window.viewport_size().width) - tema::SPACE_4 * 2.0)
                                .max(1.0))
                        .clamp(0.0, 1.0);
                        if let Some(engine) = &this.mpv_engine {
                            let target = frac as f64 * engine.duration();
                            if let Err(err) = engine.seek(target, SeekPrecision::Keyframe) {
                                this.status_line = format!("Konuma gidilemedi: {err}");
                            }
                        }
                        cx.notify();
                    }),
                )
                .on_mouse_up(
                    gpui::MouseButton::Left,
                    cx.listener(move |this, ev: &gpui::MouseUpEvent, window, cx| {
                        if this.seeking {
                            this.seeking = false;
                            let frac = ((f32::from(ev.position.x) - tema::SPACE_4)
                                / (f32::from(window.viewport_size().width) - tema::SPACE_4 * 2.0)
                                    .max(1.0))
                            .clamp(0.0, 1.0);
                            if let Some(engine) = &this.mpv_engine {
                                let target = frac as f64 * engine.duration();
                                if let Err(err) = engine.seek(target, SeekPrecision::Exact) {
                                    this.status_line = format!("Konuma gidilemedi: {err}");
                                }
                            }
                            cx.notify();
                        }
                    }),
                )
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
                .child(seek_track)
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
                                    "btn-player-open",
                                    "Aç",
                                    false,
                                    cx.listener(|this, _, _, cx| this.open_media_dialog(cx)),
                                ))
                                .child(
                                    div()
                                        .px(px(tema::SPACE_2))
                                        .text_size(px(tema::FONT_SIZE_1 - 2.0))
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
                                        .text_size(px(tema::FONT_SIZE_1 - 2.0))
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
                                        .text_size(px(tema::FONT_SIZE_1 - 2.0))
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
                                        .text_size(px(tema::FONT_SIZE_1 - 2.0))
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

        let mut root = div()
            .id("player-surface")
            .relative()
            .flex_1()
            .size_full()
            .bg(pal.app_bg.to_hsla())
            .on_drop(cx.listener(|this, paths: &ExternalPaths, _window, cx| {
                if let Some(first) = paths.paths().first() {
                    this.open_media_path(first.clone(), true, cx);
                }
            }))
            .on_click(cx.listener(|_this, ev: &ClickEvent, window, _cx| {
                if ev.click_count() == 2 {
                    window.toggle_fullscreen();
                }
            }))
            .child(video_layer);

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
                .text_size(px(tema::FONT_SIZE_1 - 2.0))
                .text_color(pal.text_body.to_hsla());
            for line in lines {
                hud = hud.child(SharedString::from(line));
            }
            root = root.child(hud);
        }

        if let Some(bar) = controls_overlay {
            root = root.child(bar);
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
                            .text_size(px(tema::FONT_SIZE_3))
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
                            .text_size(px(tema::FONT_SIZE_1))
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
                        .text_size(px(tema::FONT_SIZE_1 - 1.0))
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
                            .text_size(px(tema::FONT_SIZE_2))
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
                            .text_size(px(tema::FONT_SIZE_1))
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
                            .text_size(px(tema::FONT_SIZE_1))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(pal.text_body.to_hsla())
                            .child(SharedString::from(clip.label.clone())),
                    )
                    .child(
                        div()
                            .text_size(px(tema::FONT_SIZE_1 - 2.0))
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
                            .text_size(px(tema::FONT_SIZE_1))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(pal.text_label.to_hsla())
                            .child("Zaman Çizelgesi"),
                    )
                    .child(
                        div()
                            .text_size(px(tema::FONT_SIZE_1 - 1.0))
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

    fn render_settings_tab(&self) -> AnyElement {
        let pal = palette();
        let hw_mode = if self.hwdec == HardwareDecoding::No {
            "Yazılım"
        } else {
            "Otomatik Kopya"
        };
        let rows = [
            ("libmpv Durumu", self.mpv_status.as_str()),
            ("Donanım Çözme", hw_mode),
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
                    .child(
                        div()
                            .text_color(pal.text_label.to_hsla())
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(k),
                    )
                    .child(
                        div()
                            .text_color(pal.text_body.to_hsla())
                            .child(SharedString::from(v.to_string())),
                    ),
            );
        }

        div()
            .flex_1()
            .p(px(tema::SPACE_4))
            .flex()
            .flex_col()
            .gap(px(tema::SPACE_3))
            .child(
                div()
                    .text_size(px(tema::FONT_SIZE_3))
                    .font_weight(FontWeight::BOLD)
                    .text_color(pal.renk_1.to_hsla())
                    .child("Ayarlar ve Sistem Durumu"),
            )
            .child(list)
            .into_any_element()
    }

    fn open_shrink_dialog(&mut self, cx: &mut Context<Self>) {
        let rx = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("Küçültülecek video dosyasını seçin".into()),
        });
        cx.spawn(async move |this, cx| {
            if let Ok(Ok(Some(paths))) = rx.await
                && let Some(path) = paths.into_iter().next()
            {
                let _ = this.update(cx, |app, cx| {
                    app.shrink_input = Some(path);
                    app.shrink_last_outcome = None;
                    app.status_line = "Küçültülecek dosya seçildi.".to_string();
                    cx.notify();
                });
            }
        })
        .detach();
    }

    fn start_shrink(&mut self, cx: &mut Context<Self>) {
        if self.shrink_handle.as_ref().is_some_and(|h| h.snapshot().0) {
            return;
        }
        let Some(input) = self.shrink_input.clone() else {
            self.status_line = "Önce bir video dosyası seçin.".to_string();
            cx.notify();
            return;
        };
        self.shrink_last_outcome = None;
        self.shrink_last_progress = None;
        self.shrink_handle = Some(ShrinkHandle::start(
            input,
            self.shrink_target_mb,
            self.shrink_codec,
        ));
        self.status_line = "Küçültme işlemi başlatıldı...".to_string();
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
        output_path: PathBuf,
        input_mb: f64,
        output_mb: f64,
        cx: &mut Context<Self>,
    ) {
        let Some(source_path) = self.shrink_input.clone() else {
            return;
        };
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
        let (running, progress, outcome) = if let Some(handle) = &self.shrink_handle {
            let snap = handle.snapshot();
            self.shrink_last_progress = snap.1.clone();
            if snap.2.is_some() {
                self.shrink_last_outcome = snap.2.clone();
            }
            snap
        } else {
            (
                false,
                self.shrink_last_progress.clone(),
                self.shrink_last_outcome.clone(),
            )
        };

        let file_info = match &self.shrink_input {
            Some(path) => {
                let mb = std::fs::metadata(path)
                    .map(|m| m.len() as f64 / (1024.0 * 1024.0))
                    .unwrap_or(0.0);
                format!("{} ({mb:.2} MB)", path.display())
            }
            None => "Henüz dosya seçilmedi. Seçin veya buraya sürükleyin.".to_string(),
        };

        let mut target_row = div()
            .flex()
            .flex_row()
            .flex_wrap()
            .items_center()
            .gap(px(tema::SPACE_2));
        for preset in [8.0_f64, 25.0, 50.0, 100.0] {
            let active = (self.shrink_target_mb - preset).abs() < 0.01;
            let id = SharedString::from(format!("shrink-preset-{preset:.0}"));
            target_row = target_row.child(
                div()
                    .id(id)
                    .cursor_pointer()
                    .px(px(tema::SPACE_3))
                    .py(px(tema::SPACE_1 + 2.0))
                    .rounded(px(tema::RADIUS))
                    .text_size(px(tema::FONT_SIZE_1 - 1.0))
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
                            this.shrink_target_mb = preset;
                            cx.notify();
                        }
                    }))
                    .child(SharedString::from(format!("{preset:.0} MB"))),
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
                        this.shrink_target_mb = (this.shrink_target_mb + delta).clamp(1.0, 4096.0);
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
            let active = self.shrink_codec == codec;
            let id = SharedString::from(format!("shrink-codec-{}", codec.label()));
            codec_row = codec_row.child(
                div()
                    .id(id)
                    .cursor_pointer()
                    .px(px(tema::SPACE_3))
                    .py(px(tema::SPACE_1 + 2.0))
                    .rounded(px(tema::RADIUS))
                    .text_size(px(tema::FONT_SIZE_1 - 1.0))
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
                            this.shrink_codec = codec;
                            cx.notify();
                        }
                    }))
                    .child(codec.label()),
            );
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
                        .text_size(px(tema::FONT_SIZE_1 - 1.0))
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

        let outcome_block = outcome.map(|res| {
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
                .text_size(px(tema::FONT_SIZE_1 - 1.0))
                .text_color(pal.text_body.to_hsla())
                .child(SharedString::from(summary));

            if let Some(out_path) = res.output_path.clone() {
                let p_open = out_path.clone();
                let p_cmp = out_path;
                let in_mb = res.input_mb;
                let out_mb = res.output_mb;
                box_el = box_el.child(
                    div()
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
                                this.open_compare_panel(p_cmp.clone(), in_mb, out_mb, cx);
                            }),
                        )),
                );
            }
            box_el
        });

        let mut card = div()
            .w_full()
            .max_w(px(720.0))
            .p(px(tema::SPACE_5))
            .rounded(px(tema::RADIUS))
            .bg(pal.panel.to_hsla())
            .border_1()
            .border_color(pal.border_default.to_hsla())
            .flex()
            .flex_col()
            .gap(px(tema::SPACE_3))
            .child(
                div()
                    .text_size(px(tema::FONT_SIZE_3))
                    .font_weight(FontWeight::BOLD)
                    .text_color(pal.renk_1.to_hsla())
                    .child("Videoyu Hedef Boyuta Küçült"),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .gap(px(tema::SPACE_3))
                    .p(px(tema::SPACE_3))
                    .rounded(px(tema::RADIUS))
                    .bg(pal.surface.to_hsla())
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.0))
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .text_ellipsis()
                            .text_size(px(tema::FONT_SIZE_1 - 1.0))
                            .text_color(pal.text_body.to_hsla())
                            .child(SharedString::from(file_info)),
                    )
                    .child(action_button(
                        "btn-shrink-pick",
                        "Dosya Seç",
                        false,
                        cx.listener(|this, _, _, cx| {
                            if !this.shrink_handle.as_ref().is_some_and(|h| h.snapshot().0) {
                                this.open_shrink_dialog(cx);
                            }
                        }),
                    )),
            )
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
                                    .text_size(px(tema::FONT_SIZE_1 - 1.0))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(pal.text_label.to_hsla())
                                    .child(SharedString::from(format!(
                                        "Hedef Boyut: {:.1} MB",
                                        self.shrink_target_mb
                                    ))),
                            )
                            .child(
                                div()
                                    .id("shrink-size-input")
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
                                    .text_size(px(tema::FONT_SIZE_1 - 2.0))
                                    .text_color(pal.text_body.to_hsla())
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.shrink_size_editing = true;
                                        this.shrink_size_text =
                                            format!("{:.0}", this.shrink_target_mb);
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
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(tema::SPACE_1))
                    .child(
                        div()
                            .text_size(px(tema::FONT_SIZE_1 - 1.0))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(pal.text_label.to_hsla())
                            .child("Kodek"),
                    )
                    .child(codec_row),
            )
            .child(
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
                .max_w(px(720.0))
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
                                .text_size(px(tema::FONT_SIZE_1 - 1.0))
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
                        .h(px(280.0))
                        .rounded(px(tema::RADIUS))
                        .bg(pal.app_bg.to_hsla())
                        .overflow_hidden()
                        .child(preview),
                )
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
                                .text_size(px(tema::FONT_SIZE_1 - 2.0))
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
                if !this.shrink_handle.as_ref().is_some_and(|h| h.snapshot().0)
                    && let Some(first) = paths.paths().first()
                {
                    this.shrink_input = Some(first.clone());
                    this.shrink_last_outcome = None;
                    this.status_line = "Küçültülecek dosya bırakıldı.".to_string();
                    cx.notify();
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
                            .text_size(px(tema::FONT_SIZE_3))
                            .font_weight(FontWeight::BOLD)
                            .text_color(pal.renk_1.to_hsla())
                            .child(SharedString::from(title.to_string())),
                    )
                    .child(
                        div()
                            .text_size(px(tema::FONT_SIZE_1))
                            .text_color(pal.text_body.to_hsla())
                            .child(SharedString::from(detail.to_string())),
                    ),
            )
            .into_any_element()
    }
}

impl Render for VidShrinkApp {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let pal = palette();
        let now = Instant::now();
        let dt = now.duration_since(self.last_frame).as_secs_f64();
        self.last_frame = now;

        self.update_chrome_target();
        if self.inspector.is_animating() {
            self.inspector.tick(dt);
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
                let (w_ms, d_ms) =
                    self.surface
                        .upload_frame(window, frame.width, frame.height, frame.bgra);
                wrap_ms = w_ms;
                drop_ms = d_ms;
            }
            if engine.eof_reached() && self.player_playing && self.bench.is_none() {
                self.player_playing = false;
                self.focus.release(SurfaceId::Player);
                self.status_line = "Oynatma tamamlandı.".to_string();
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
                cmp.surface
                    .upload_frame(window, frame.width, frame.height, frame.bgra);
            }
            if cmp.engine.eof_reached() && cmp.playing {
                cmp.playing = false;
                self.focus.release(SurfaceId::Comparison);
            }
            compare_active = cmp.playing || cmp.seeking;
        }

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
            || self.inspector.is_animating()
            || self.chrome.is_animating()
            || self.mpv_initializing
            || shrink_running
            || compare_active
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
            AppTab::Settings => self.render_settings_tab(),
        };

        let mut root = div()
            .id("vidshrink-root")
            .track_focus(&self.focus_handle)
            .on_key_down(cx.listener(Self::on_key_down))
            .on_mouse_move(cx.listener(|this, ev: &MouseMoveEvent, window, cx| {
                let y = f32::from(ev.position.y);
                let h = f32::from(window.viewport_size().height);
                let in_top = y <= TOP_REVEAL_ZONE_PX;
                let in_bottom = y >= (h - BOTTOM_REVEAL_ZONE_PX).max(0.0);
                let changed =
                    in_top != this.pointer_in_top_zone || in_bottom != this.pointer_in_bottom_zone;
                if changed {
                    this.pointer_in_top_zone = in_top;
                    this.pointer_in_bottom_zone = in_bottom;
                    if !in_top {
                        this.pointer_on_bar = false;
                    }
                    this.update_chrome_target();
                    cx.notify();
                }
            }))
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
                .text_size(px(tema::FONT_SIZE_1 - 2.0))
                .child(
                    div()
                        .text_color(pal.text_body.to_hsla())
                        .child(SharedString::from(self.status_line.clone())),
                );
            root = root.child(title_bar).child(body).child(status_bar);
        }

        if let Some(ref mut bench) = self.bench {
            bench.record_stage_timings(
                take_ms,
                wrap_ms,
                drop_ms,
                render_start.elapsed().as_secs_f64() * 1000.0,
            );
        }

        root
    }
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
        .cursor_pointer()
        .px(px(tema::SPACE_3))
        .py(px(tema::SPACE_1 + 2.0))
        .rounded(px(tema::RADIUS))
        .text_size(px(tema::FONT_SIZE_1 - 1.0))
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
