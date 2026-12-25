use crate::bench::{BenchConfig, BenchRecorder};
use gpui::{
    AnyElement, ClickEvent, ExternalPaths, FocusHandle, FontWeight, ImageSource, KeyDownEvent,
    MouseDownEvent, MouseMoveEvent, ObjectFit, PathPromptOptions, Render, RenderImage,
    SharedString, Window, div, img, prelude::*, px,
};
use image::{Frame, RgbaImage};
use smallvec::smallvec;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};
use vidshrink_core::{EditTime, EditTimeline, PlaybackFocus, SurfaceId};
use vidshrink_mpv::{HardwareDecoding, MpvEngine, SeekPrecision};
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
    fn upload_frame(&mut self, window: &mut Window, width: u32, height: u32, bgra: Vec<u8>) {
        let Some(buffer) = RgbaImage::from_raw(width, height, bgra) else {
            return;
        };
        if let Some(old) = self.retired_image.take() {
            let _ = window.drop_image(old);
        }
        self.retired_image = self.current_image.take();
        let next = Arc::new(RenderImage::new(smallvec![Frame::new(buffer)]));
        self.current_image = Some(next);
        self.frames_uploaded = self.frames_uploaded.saturating_add(1);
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
                            bench.mark_started(&stats);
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
        self.active_tab = tab;
        self.update_chrome_target();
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
        match ev.keystroke.key.as_str() {
            "space" if self.active_tab == AppTab::Player => {
                self.toggle_player_play(cx);
            }
            "m" if self.active_tab == AppTab::Player => {
                self.toggle_mute(cx);
            }
            "f11" => {
                window.toggle_fullscreen();
            }
            "escape" if window.is_fullscreen() => {
                window.toggle_fullscreen();
            }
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
                        .items_center()
                        .justify_between()
                        .child(
                            div()
                                .flex()
                                .flex_row()
                                .items_center()
                                .gap(px(tema::SPACE_2))
                                .child(action_button(
                                    "btn-player-play",
                                    if playing { "Duraklat" } else { "Oynat" },
                                    true,
                                    cx.listener(|this, _, _, cx| this.toggle_player_play(cx)),
                                ))
                                .child(action_button(
                                    "btn-player-open",
                                    "Aç",
                                    false,
                                    cx.listener(|this, _, _, cx| this.open_media_dialog(cx)),
                                ))
                                .child(
                                    div()
                                        .text_size(px(tema::FONT_SIZE_1 - 1.0))
                                        .text_color(pal.text_body.to_hsla())
                                        .child(SharedString::from(timecode)),
                                ),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_row()
                                .items_center()
                                .gap(px(tema::SPACE_2))
                                .child(action_button(
                                    "btn-player-hwdec",
                                    hwdec_label,
                                    false,
                                    cx.listener(|this, _, _, cx| this.toggle_hwdec(cx)),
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
                                    cx.listener(|this, _, _, cx| {
                                        this.volume = (this.volume - 10.0).max(0.0);
                                        if let Some(e) = &this.mpv_engine
                                            && let Err(err) = e.set_volume(this.volume)
                                        {
                                            this.status_line =
                                                format!("Ses ayarı başarısız: {err}");
                                        }
                                        cx.notify();
                                    }),
                                ))
                                .child(
                                    div()
                                        .text_size(px(tema::FONT_SIZE_1 - 1.0))
                                        .text_color(pal.text_body.to_hsla())
                                        .child(SharedString::from(format!("{vol:.0}%"))),
                                )
                                .child(action_button(
                                    "btn-vol-up",
                                    "+",
                                    false,
                                    cx.listener(|this, _, _, cx| {
                                        this.volume = (this.volume + 10.0).min(100.0);
                                        if let Some(e) = &this.mpv_engine
                                            && let Err(err) = e.set_volume(this.volume)
                                        {
                                            this.status_line =
                                                format!("Ses ayarı başarısız: {err}");
                                        }
                                        cx.notify();
                                    }),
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

        if let Some(ref engine) = self.mpv_engine {
            let vp = window.viewport_size();
            let scale = window.scale_factor();
            let phys_w = (f32::from(vp.width) * scale).round().max(2.0) as u32;
            let phys_h = (f32::from(vp.height) * scale).round().max(2.0) as u32;
            engine.set_viewport_size(phys_w, phys_h);

            if let Some(frame) = engine.take_frame_if_newer(&mut self.surface.last_serial) {
                self.surface
                    .upload_frame(window, frame.width, frame.height, frame.bgra);
            }
            if engine.eof_reached() && self.player_playing && self.bench.is_none() {
                self.player_playing = false;
                self.focus.release(SurfaceId::Player);
                self.status_line = "Oynatma tamamlandı.".to_string();
            }
        }

        if let Some(ref mut bench) = self.bench {
            bench.record_frame(dt);
        }
        self.tick_bench_probes(window, cx);

        let needs_next_frame = self.player_playing
            || self.seeking
            || self.inspector.is_animating()
            || self.chrome.is_animating()
            || self.mpv_initializing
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
            AppTab::Shrink => self.render_placeholder_tab(
                "Küçült",
                "Hedef boyuta sıkıştırma motoru çekirdek geçişi tamamlanınca bağlanacak.",
            ),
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
