use gpui::{AnyElement, FontWeight, Render, SharedString, Window, div, prelude::*, px};
use std::time::Instant;
use vidshrink_core::{EditTime, EditTimeline, PlaybackFocus, SurfaceId};
use vidshrink_mpv::{MpvEngine, locate_libmpv};
use vidshrink_ui::{
    drawer::InspectorDrawer,
    rgb_hex, rgba_hex,
    shell::{AppTab, render_title_bar},
    tema,
};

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
    active_tab: AppTab,
    inspector_tab: InspectorTab,
    inspector: InspectorDrawer,
    last_frame: Instant,
    focus: PlaybackFocus,
    player_playing: bool,
    editor_playing: bool,
    volume: f64,
    timeline: EditTimeline,
    selected_clip: usize,
    playhead: EditTime,
    mpv_status: String,
    mpv_engine: Option<MpvEngine>,
    status_line: String,
}

impl VidShrinkApp {
    pub fn new(_cx: &mut Context<Self>) -> Self {
        let focus = PlaybackFocus::new();
        let (mpv_engine, mpv_status) = match locate_libmpv() {
            Ok(path) => match MpvEngine::from_path(&path) {
                Ok(engine) => (Some(engine), format!("Hazır ({})", path.display())),
                Err(err) => (None, format!("Yüklenemedi: {err}")),
            },
            Err(err) => (None, format!("Bulunamadı: {err}")),
        };

        let mut timeline =
            EditTimeline::from_source("ornek.mp4", "Ana Klip", EditTime::from_seconds(64.0));
        let _ = timeline.split(EditTime::from_seconds(22.0));
        let _ = timeline.split(EditTime::from_seconds(46.0));
        if let Some(c) = timeline.clips_mut().get_mut(0) {
            c.label = "Giriş".to_string();
        }
        if let Some(c) = timeline.clips_mut().get_mut(1) {
            c.label = "Ana Sahne".to_string();
        }
        if let Some(c) = timeline.clips_mut().get_mut(2) {
            c.label = "Kapanış".to_string();
        }

        Self {
            active_tab: AppTab::Editor,
            inspector_tab: InspectorTab::Clip,
            inspector: InspectorDrawer::new(340.0, true),
            last_frame: Instant::now(),
            focus,
            player_playing: false,
            editor_playing: false,
            volume: 80.0,
            timeline,
            selected_clip: 1,
            playhead: EditTime::from_seconds(22.0),
            mpv_status,
            mpv_engine,
            status_line: "VidShrink Player v2 — Rust + GPUI + Teknesyum-UI (Faz 1)".to_string(),
        }
    }

    fn switch_tab(&mut self, tab: AppTab, _window: &mut Window, cx: &mut Context<Self>) {
        self.active_tab = tab;
        cx.notify();
    }

    fn toggle_player_play(&mut self, cx: &mut Context<Self>) {
        if self.player_playing {
            self.player_playing = false;
            self.focus.release(SurfaceId::Player);
            if let Some(engine) = &self.mpv_engine {
                let _ = engine.pause();
            }
            self.status_line = "Oynatıcı duraklatıldı.".to_string();
        } else {
            let claim = self.focus.claim(SurfaceId::Player);
            self.editor_playing = false;
            self.player_playing = true;
            if let Some(engine) = &self.mpv_engine {
                let _ = engine.play();
            }
            self.status_line = match claim.paused_previous {
                Some(prev) => format!(
                    "Oynatıcı başlatıldı (önceki yüzey duraklatıldı: {}, nesil #{}).",
                    prev.label(),
                    claim.generation
                ),
                None => format!("Oynatıcı başlatıldı (nesil #{}).", claim.generation),
            };
        }
        cx.notify();
    }

    fn toggle_editor_play(&mut self, cx: &mut Context<Self>) {
        if self.editor_playing {
            self.editor_playing = false;
            self.focus.release(SurfaceId::Editor);
            self.status_line = "Düzenleyici önizleme duraklatıldı.".to_string();
        } else {
            let claim = self.focus.claim(SurfaceId::Editor);
            self.player_playing = false;
            if let Some(engine) = &self.mpv_engine {
                let _ = engine.pause();
            }
            self.editor_playing = true;
            self.status_line = match claim.paused_previous {
                Some(prev) => format!(
                    "Düzenleyici önizleme başlatıldı (duraklatıldı: {}, nesil #{}).",
                    prev.label(),
                    claim.generation
                ),
                None => format!(
                    "Düzenleyici önizleme başlatıldı (nesil #{}).",
                    claim.generation
                ),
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

    fn render_player_tab(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let playing = self.player_playing;
        let vol = self.volume;
        let mpv_status = self.mpv_status.clone();

        div()
            .flex_1()
            .flex()
            .flex_col()
            .p(px(tema::SPACE_4))
            .gap(px(tema::SPACE_3))
            .child(
                div()
                    .flex_1()
                    .rounded(px(tema::RADIUS))
                    .bg(rgb_hex(tema::APP_BG))
                    .border_1()
                    .border_color(rgba_hex(tema::BORDER_DEFAULT))
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .gap(px(tema::SPACE_2))
                    .child(
                        div()
                            .text_size(px(tema::FONT_SIZE_3))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(rgb_hex(tema::TEXT_BODY))
                            .child(if playing {
                                "Oynatma Etkin (Tek Yüzey Odağı: Oynatıcı)"
                            } else {
                                "Video Yüzeyi Hazır (libmpv)"
                            }),
                    )
                    .child(
                        div()
                            .text_size(px(tema::FONT_SIZE_1))
                            .text_color(rgb_hex(tema::TEXT_MUTED))
                            .child(SharedString::from(format!("libmpv: {mpv_status}"))),
                    ),
            )
            .child(
                div()
                    .h(px(56.0))
                    .px(px(tema::SPACE_4))
                    .rounded(px(tema::RADIUS))
                    .bg(rgba_hex(tema::PANEL))
                    .border_1()
                    .border_color(rgba_hex(tema::BORDER_DEFAULT))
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
                            .child(
                                action_button("btn-player-play", if playing { "Duraklat" } else { "Oynat" }, true, cx.listener(|this, _, _, cx| {
                                    this.toggle_player_play(cx);
                                })),
                            )
                            .child(
                                div()
                                    .text_size(px(tema::FONT_SIZE_1))
                                    .text_color(rgb_hex(tema::TEXT_MUTED))
                                    .child("Merkezi PlaybackFocus aktif — diğer yüzeyler otomatik duraklar."),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(tema::SPACE_2))
                            .child(
                                action_button("btn-vol-down", "−", false, cx.listener(|this, _, _, cx| {
                                    this.volume = (this.volume - 10.0).max(0.0);
                                    if let Some(e) = &this.mpv_engine {
                                        let _ = e.set_volume(this.volume);
                                    }
                                    cx.notify();
                                })),
                            )
                            .child(
                                div()
                                    .text_size(px(tema::FONT_SIZE_1))
                                    .text_color(rgb_hex(tema::TEXT_BODY))
                                    .child(SharedString::from(format!("Ses: {vol:.0}%"))),
                            )
                            .child(
                                action_button("btn-vol-up", "+", false, cx.listener(|this, _, _, cx| {
                                    this.volume = (this.volume + 10.0).min(100.0);
                                    if let Some(e) = &this.mpv_engine {
                                        let _ = e.set_volume(this.volume);
                                    }
                                    cx.notify();
                                })),
                            ),
                    ),
            )
            .into_any_element()
    }

    fn render_editor_tab(&mut self, cx: &mut Context<Self>) -> AnyElement {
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
                    .bg(rgb_hex(tema::APP_BG))
                    .border_1()
                    .border_color(rgba_hex(tema::BORDER_DEFAULT))
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .gap(px(tema::SPACE_1))
                    .child(
                        div()
                            .text_size(px(tema::FONT_SIZE_3))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(rgb_hex(tema::TEXT_BODY))
                            .child(if playing {
                                "Kurgu Önizleme Oynuyor"
                            } else {
                                "Kurgu Monitörü"
                            }),
                    )
                    .child(
                        div()
                            .text_size(px(tema::FONT_SIZE_1))
                            .text_color(rgb_hex(tema::RENK_1))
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
                    .bg(rgba_hex(tema::PANEL))
                    .border_1()
                    .border_color(rgba_hex(tema::BORDER_DEFAULT))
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
                        .py(px(4.0))
                        .rounded(px(tema::RADIUS))
                        .text_size(px(tema::FONT_SIZE_1 - 1.0))
                        .font_weight(if active {
                            FontWeight::SEMIBOLD
                        } else {
                            FontWeight::NORMAL
                        })
                        .bg(if active {
                            rgb_hex(tema::RENK_1)
                        } else {
                            rgba_hex(0xFFFFFF10)
                        })
                        .text_color(if active {
                            rgb_hex(tema::ON_RENK_1)
                        } else {
                            rgb_hex(tema::TEXT_BODY)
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
                (InspectorTab::Text, _) => {
                    "Metin katmanı ve animasyon ayarları (Faz 2).".to_string()
                }
                (InspectorTab::Export, _) => {
                    "Akıllı / Hızlı / Tam kodlama dışa aktarımı (Faz 2).".to_string()
                }
                (_, None) => "Zaman çizelgesinden bir klip seçin.".to_string(),
            };

            Some(
                div()
                    .w(px(drawer_width))
                    .overflow_hidden()
                    .rounded(px(tema::RADIUS))
                    .bg(rgba_hex(tema::PANEL))
                    .border_1()
                    .border_color(rgba_hex(tema::BORDER_DEFAULT))
                    .p(px(tema::SPACE_3))
                    .flex()
                    .flex_col()
                    .gap(px(tema::SPACE_3))
                    .child(
                        div()
                            .text_size(px(tema::FONT_SIZE_2))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(rgb_hex(tema::TEXT_LABEL))
                            .child("Denetçi (Yaylı Çekmece)"),
                    )
                    .child(subtabs)
                    .child(
                        div()
                            .flex_1()
                            .p(px(tema::SPACE_3))
                            .rounded(px(tema::RADIUS))
                            .bg(rgb_hex(tema::SURFACE))
                            .text_size(px(tema::FONT_SIZE_1))
                            .text_color(rgb_hex(tema::TEXT_BODY))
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
            let weight = (clip.timeline_duration().to_seconds() as f32).max(1.0);
            timeline_clips = timeline_clips.child(
                div()
                    .id(SharedString::from(format!("clip-{}", clip.id)))
                    .flex_grow(1.0)
                    .h(px(64.0))
                    .min_w(px(60.0 + weight * 2.0))
                    .px(px(tema::SPACE_3))
                    .rounded(px(tema::RADIUS))
                    .cursor_pointer()
                    .bg(if selected {
                        rgba_hex((tema::RENK_1 << 8) | 0x38)
                    } else {
                        rgba_hex((tema::RENK_3 << 8) | 0x26)
                    })
                    .border_1()
                    .border_color(if selected {
                        rgb_hex(tema::RENK_1)
                    } else {
                        rgba_hex(tema::BORDER_DEFAULT)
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
                            .text_color(rgb_hex(tema::TEXT_BODY))
                            .child(SharedString::from(clip.label.clone())),
                    )
                    .child(
                        div()
                            .text_size(px(tema::FONT_SIZE_1 - 2.0))
                            .text_color(rgb_hex(tema::TEXT_MUTED))
                            .child(SharedString::from(clip.timeline_duration().format_tc())),
                    ),
            );
        }

        let timeline_dock = div()
            .h(px(140.0))
            .p(px(tema::SPACE_3))
            .rounded(px(tema::RADIUS))
            .bg(rgba_hex(tema::PANEL))
            .border_1()
            .border_color(rgba_hex(tema::BORDER_DEFAULT))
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
                            .text_color(rgb_hex(tema::TEXT_LABEL))
                            .child("Zaman Çizelgesi (Sabit Alt Alan — Hiçbir Panel İtemez)"),
                    )
                    .child(
                        div()
                            .text_size(px(tema::FONT_SIZE_1 - 1.0))
                            .text_color(rgb_hex(tema::TEXT_MUTED))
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
        let rows = [
            ("Teknesyum-UI Tema Kaynağı", "tema.rs (generate.js çıktısı)"),
            ("Hareket Motoru", "yay.rs (kesilebilir kapalı form yay)"),
            ("libmpv Durumu", &self.mpv_status),
            (
                "Aktif Oynatma Odağı",
                self.focus.owner().map(SurfaceId::label).unwrap_or("Boş"),
            ),
            ("Oynatma Nesil Sayacı", "Aktif (yarış koşulu korumalı)"),
        ];

        let mut list = div().flex().flex_col().gap(px(tema::SPACE_2));
        for (k, v) in rows {
            list = list.child(
                div()
                    .p(px(tema::SPACE_3))
                    .rounded(px(tema::RADIUS))
                    .bg(rgba_hex(tema::PANEL))
                    .border_1()
                    .border_color(rgba_hex(tema::BORDER_DEFAULT))
                    .flex()
                    .flex_row()
                    .justify_between()
                    .child(
                        div()
                            .text_color(rgb_hex(tema::TEXT_LABEL))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(k),
                    )
                    .child(
                        div()
                            .text_color(rgb_hex(tema::TEXT_BODY))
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
                    .text_color(rgb_hex(tema::RENK_1))
                    .child("Ayarlar ve Sistem Durumu"),
            )
            .child(list)
            .into_any_element()
    }

    fn render_placeholder_tab(&self, title: &str, detail: &str) -> AnyElement {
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
                    .bg(rgba_hex(tema::PANEL))
                    .border_1()
                    .border_color(rgba_hex(tema::BORDER_DEFAULT))
                    .flex()
                    .flex_col()
                    .gap(px(tema::SPACE_2))
                    .child(
                        div()
                            .text_size(px(tema::FONT_SIZE_3))
                            .font_weight(FontWeight::BOLD)
                            .text_color(rgb_hex(tema::RENK_1))
                            .child(SharedString::from(title.to_string())),
                    )
                    .child(
                        div()
                            .text_size(px(tema::FONT_SIZE_1))
                            .text_color(rgb_hex(tema::TEXT_BODY))
                            .child(SharedString::from(detail.to_string())),
                    ),
            )
            .into_any_element()
    }
}

impl Render for VidShrinkApp {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let now = Instant::now();
        let dt = now.duration_since(self.last_frame).as_secs_f64();
        self.last_frame = now;
        if self.inspector.is_animating() {
            self.inspector.tick(dt);
            window.request_animation_frame();
        }

        let title_bar = render_title_bar(self.active_tab, "v2.0-alpha", Self::switch_tab, cx);

        let body = match self.active_tab {
            AppTab::Player => self.render_player_tab(cx),
            AppTab::Editor => self.render_editor_tab(cx),
            AppTab::Shrink => self.render_placeholder_tab(
                "Küçült (Faz 2)",
                "Hedef boyuta sıkıştırma motoru (VidShrink.Core planlayıcısı) Faz 2'de Rust'a portlanacak. Tek yüzey oynatma odağı A/B karşılaştırmaya hazır.",
            ),
            AppTab::Convert => self.render_placeholder_tab(
                "Dönüştür (Faz 2)",
                "MP4 / MKV / WebM / ProRes / DNxHR / GIF dönüştürme arayüzü ve ffmpeg komut önizlemesi Faz 2'de eklenecek.",
            ),
            AppTab::Recorder => self.render_placeholder_tab(
                "Kaydedici (Faz 2)",
                "Ekran / pencere / bölge kaydedici sekme içi kompakt düzenle Faz 2'de eklenecek; ana pencere boyutu artık zorla küçültülmeyecek.",
            ),
            AppTab::Settings => self.render_settings_tab(),
        };

        let status_bar = div()
            .h(px(28.0))
            .px(px(tema::SPACE_3))
            .bg(rgb_hex(tema::APP_BG))
            .border_t_1()
            .border_color(rgba_hex(tema::BORDER_DECORATIVE))
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .text_size(px(tema::FONT_SIZE_1 - 2.0))
            .child(
                div()
                    .text_color(rgb_hex(tema::TEXT_BODY))
                    .child(SharedString::from(self.status_line.clone())),
            )
            .child(
                div()
                    .text_color(rgb_hex(tema::TEXT_MUTED))
                    .child("Teknesyum-UI tema.rs + yay.rs"),
            );

        div()
            .size_full()
            .flex()
            .flex_col()
            .bg(rgb_hex(tema::SURFACE))
            .text_color(rgb_hex(tema::TEXT_BODY))
            .child(title_bar)
            .child(body)
            .child(status_bar)
    }
}

fn action_button(
    id: &'static str,
    label: &'static str,
    primary: bool,
    on_click: impl Fn(&gpui::ClickEvent, &mut Window, &mut gpui::App) + 'static,
) -> AnyElement {
    div()
        .id(id)
        .cursor_pointer()
        .px(px(tema::SPACE_3))
        .py(px(6.0))
        .rounded(px(tema::RADIUS))
        .text_size(px(tema::FONT_SIZE_1))
        .font_weight(FontWeight::SEMIBOLD)
        .bg(if primary {
            rgb_hex(tema::RENK_1)
        } else {
            rgba_hex(0xFFFFFF12)
        })
        .text_color(if primary {
            rgb_hex(tema::ON_RENK_1)
        } else {
            rgb_hex(tema::TEXT_BODY)
        })
        .border_1()
        .border_color(if primary {
            rgb_hex(tema::RENK_1)
        } else {
            rgba_hex(tema::BORDER_DEFAULT)
        })
        .hover(|s| {
            s.bg(if primary {
                rgba_hex((tema::RENK_1 << 8) | 0xDD)
            } else {
                rgba_hex((tema::RENK_1 << 8) | 0x24)
            })
        })
        .on_click(on_click)
        .child(label)
        .into_any_element()
}
