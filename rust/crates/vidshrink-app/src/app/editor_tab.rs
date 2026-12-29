use super::*;

impl VidShrinkApp {
    pub(super) fn toggle_editor_play(&mut self, cx: &mut Context<Self>) {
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

    pub(super) fn toggle_inspector(&mut self, cx: &mut Context<Self>) {
        self.inspector.toggle();
        self.last_frame = Instant::now();
        cx.notify();
    }

    pub(super) fn split_at_playhead(&mut self, cx: &mut Context<Self>) {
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

    pub(super) fn delete_selected_clip(&mut self, cx: &mut Context<Self>) {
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

    pub(super) fn undo(&mut self, cx: &mut Context<Self>) {
        if self.timeline.undo() {
            self.selected_clip = self
                .selected_clip
                .min(self.timeline.clips().len().saturating_sub(1));
            self.status_line = "Son işlem geri alındı.".to_string();
            cx.notify();
        }
    }

    pub(super) fn redo(&mut self, cx: &mut Context<Self>) {
        if self.timeline.redo() {
            self.selected_clip = self
                .selected_clip
                .min(self.timeline.clips().len().saturating_sub(1));
            self.status_line = "İşlem yinelendi.".to_string();
            cx.notify();
        }
    }

    pub(super) fn render_editor_tab(&mut self, cx: &mut Context<Self>) -> AnyElement {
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
}
