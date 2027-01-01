use super::*;
use crate::convert::{
    BURN_COLORS, BURN_SIZES, CONVERT_AUDIO_CODECS, CONVERT_CONTAINERS, CONVERT_VIDEO_CODECS,
    ConvertHandle, ConvertStatus, ConvertUiOptions, delete_conversion_preset, probe_convert_source,
    save_conversion_preset, subtitle_choices,
};
use vidshrink_core::engine::conversion::{self, default_audio_codec};
use vidshrink_core::engine::filters::BURN_FONT_CHOICES;

impl VidShrinkApp {
    pub(super) fn open_convert_dialog(&mut self, cx: &mut Context<Self>) {
        let rx = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: true,
            prompt: Some(crate::i18n::tr("rust.ui.convert_tab.t221").into()),
        });
        cx.spawn(async move |this, cx| {
            if let Ok(Ok(Some(paths))) = rx.await
                && !paths.is_empty()
            {
                let _ = this.update(cx, |app, cx| {
                    if paths.len() == 1 {
                        if let Some(first) = paths.into_iter().next() {
                            app.set_convert_source(first, cx);
                        }
                    } else {
                        let options = app.convert_options.without_source_choices();
                        for p in paths {
                            app.convert_queue.enqueue(p, options.clone());
                        }
                        app.status_line = crate::i18n::tr("rust.ui.convert_tab.t222");
                        cx.notify();
                    }
                });
            }
        })
        .detach();
    }

    pub(super) fn enqueue_current_convert(&mut self, cx: &mut Context<Self>) {
        let Some(input) = self.convert_input.clone() else {
            self.status_line = crate::i18n::tr("rust.ui.convert_tab.t223");
            cx.notify();
            return;
        };
        self.convert_queue
            .enqueue(input, self.convert_options.clone());
        self.status_line = crate::i18n::tr("rust.ui.convert_tab.t224");
        cx.notify();
    }

    pub(super) fn save_current_convert_preset(&mut self, cx: &mut Context<Self>) {
        let id = format!(
            "user-{}-{}-{}",
            self.convert_options.container,
            self.convert_options.video_codec_id.replace(':', "-"),
            self.convert_options.crf
        );
        let name = format!(
            "{} · {} (CRF {})",
            self.convert_options.container.to_uppercase(),
            self.convert_options.video_codec_id,
            self.convert_options.crf
        );
        let preset = self.convert_options.to_preset(id, name.clone());
        match save_conversion_preset(&self.storage_dir, preset) {
            Ok(list) => {
                self.convert_presets = list;
                self.status_line =
                    crate::i18n::tr_fmt("rust.ui.convert_tab.t211", &[&name.to_string()]);
            }
            Err(err) => {
                self.status_line =
                    crate::i18n::tr_fmt("rust.ui.convert_tab.t212", &[&err.to_string()]);
            }
        }
        cx.notify();
    }

    pub(super) fn remove_convert_preset(&mut self, id: &str, cx: &mut Context<Self>) {
        match delete_conversion_preset(&self.storage_dir, id) {
            Ok(list) => {
                self.convert_presets = list;
                self.status_line = crate::i18n::tr("rust.ui.convert_tab.t225");
            }
            Err(err) => {
                self.status_line =
                    crate::i18n::tr_fmt("rust.ui.convert_tab.t213", &[&err.to_string()]);
            }
        }
        cx.notify();
    }

    pub(super) fn set_convert_source(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        if self.convert_handle.as_ref().is_some_and(|h| h.snapshot().0) {
            self.status_line = crate::i18n::tr("rust.ui.convert_tab.t226");
            cx.notify();
            return;
        }
        self.convert_options = self.convert_options.without_source_choices();
        self.convert_input = Some(path.clone());
        self.convert_source = None;
        self.convert_probe_error = None;
        self.convert_last_outcome = None;
        self.convert_last_progress = None;
        self.convert_probing = true;
        self.status_line = crate::i18n::tr("rust.ui.convert_tab.t227");
        cx.notify();

        let target = path.clone();
        let task = cx
            .background_executor()
            .spawn(async move { probe_convert_source(&target) });
        cx.spawn(async move |this, cx| {
            let res = task.await;
            let _ = this.update(cx, |app, cx| {
                if app.convert_input.as_deref() != Some(path.as_path()) {
                    return;
                }
                app.convert_probing = false;
                match res {
                    Ok(src) => {
                        app.status_line = crate::i18n::tr_fmt(
                            "rust.ui.convert_tab.t214",
                            &[
                                path.file_name().and_then(|s| s.to_str()).unwrap_or("dosya"),
                                &format!("{:.2}", src.size_mb),
                            ],
                        );
                        app.convert_source = Some(src);
                        app.convert_probe_error = None;
                    }
                    Err(err) => {
                        app.convert_source = None;
                        app.convert_probe_error = Some(err.clone());
                        app.status_line =
                            crate::i18n::tr_fmt("rust.ui.convert_tab.t215", &[&err.to_string()]);
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(super) fn start_convert(&mut self, cx: &mut Context<Self>) {
        if self.convert_handle.as_ref().is_some_and(|h| h.snapshot().0) {
            return;
        }
        let Some(input) = self.convert_input.clone() else {
            self.status_line = crate::i18n::tr("rust.ui.convert_tab.t228");
            cx.notify();
            return;
        };
        self.convert_last_outcome = None;
        self.convert_last_progress = None;
        let handle = ConvertHandle::start(input, self.convert_options.clone());
        self.convert_handle = Some(handle);
        self.status_line = crate::i18n::tr("rust.ui.convert_tab.t229");
        cx.notify();
    }

    pub(super) fn cancel_convert(&mut self, cx: &mut Context<Self>) {
        if let Some(ref handle) = self.convert_handle {
            handle.cancel();
            self.status_line = crate::i18n::tr("rust.ui.convert_tab.t230");
            cx.notify();
        }
    }

    fn render_convert_subtitles(
        &self,
        plan: &conversion::ConversionPlan,
        running: bool,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let source = self.convert_source.as_ref()?;
        let choices = subtitle_choices(&source.info, source.text_burn);
        if choices.is_empty() {
            return None;
        }
        let pal = palette();
        let count = choices.len() as i32;
        let options = &self.convert_options;
        let heading = |key: &str| {
            div()
                .text_size(sp(tema::FONT_SIZE_1 - 1.0))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(pal.text_muted.to_hsla())
                .child(crate::i18n::tr(key))
        };
        let row = || div().flex().flex_row().flex_wrap().gap(px(tema::SPACE_1));
        let group = |key: &str, content: gpui::Div| {
            div()
                .flex()
                .flex_col()
                .gap(px(tema::SPACE_1))
                .child(heading(key))
                .child(content)
        };
        let app = cx.entity();
        let set = |change: Box<dyn Fn(&mut ConvertUiOptions)>| {
            let app = app.clone();
            move |_: &ClickEvent, _: &mut Window, cx: &mut gpui::App| {
                if !running {
                    app.update(cx, |this, cx| {
                        change(&mut this.convert_options);
                        cx.notify();
                    });
                }
            }
        };

        let mut section = div().flex().flex_col().gap(px(tema::SPACE_2));
        if conversion::subtitle_container(plan).is_some() {
            let mut tracks = row();
            for choice in &choices {
                let ordinal = choice.ordinal;
                tracks = tracks.child(action_button(
                    ("conv-sub-track", ordinal as usize),
                    choice.label.clone(),
                    options.carries_subtitle(ordinal),
                    set(Box::new(move |o| o.toggle_subtitle(ordinal, count))),
                ));
            }
            section = section.child(group("main.convert.subtitles", tracks));
        }

        let mut burn = row().child(action_button(
            "conv-burn-off",
            crate::i18n::tr("main.subtitles.burn.off"),
            options.burn_subtitle.is_none(),
            set(Box::new(|o| o.burn_subtitle = None)),
        ));
        for choice in choices.iter().filter(|c| c.burnable) {
            let (ordinal, text) = (choice.ordinal, choice.text);
            burn = burn.child(action_button(
                ("conv-burn", ordinal as usize),
                choice.label.clone(),
                options.burn_subtitle == Some(ordinal),
                set(Box::new(move |o| {
                    o.burn_subtitle = Some(ordinal);
                    if !text {
                        o.burn_font = None;
                        o.burn_font_size = None;
                        o.burn_color = None;
                        o.burn_box = false;
                    }
                })),
            ));
        }
        section = section.child(group("main.subtitles.burn", burn));

        let burns_text = choices
            .iter()
            .any(|c| c.text && options.burn_subtitle == Some(c.ordinal));
        if burns_text {
            let default = || crate::i18n::tr("main.subtitles.style.default");
            let mut fonts = row().child(action_button(
                "conv-burn-font-default",
                default(),
                options.burn_font.is_none(),
                set(Box::new(|o| o.burn_font = None)),
            ));
            for (idx, font) in BURN_FONT_CHOICES.into_iter().enumerate() {
                fonts = fonts.child(action_button(
                    ("conv-burn-font", idx),
                    font,
                    options.burn_font.as_deref() == Some(font),
                    set(Box::new(move |o| o.burn_font = Some(font.to_string()))),
                ));
            }
            let mut sizes = row().child(action_button(
                "conv-burn-size-default",
                default(),
                options.burn_font_size.is_none(),
                set(Box::new(|o| o.burn_font_size = None)),
            ));
            for (idx, size) in BURN_SIZES.into_iter().enumerate() {
                sizes = sizes.child(action_button(
                    ("conv-burn-size", idx),
                    size.to_string(),
                    options.burn_font_size == Some(size),
                    set(Box::new(move |o| o.burn_font_size = Some(size))),
                ));
            }
            let mut colors = row().child(action_button(
                "conv-burn-color-default",
                default(),
                options.burn_color.is_none(),
                set(Box::new(|o| o.burn_color = None)),
            ));
            for (idx, (color, key)) in BURN_COLORS.into_iter().enumerate() {
                colors = colors.child(action_button(
                    ("conv-burn-color", idx),
                    crate::i18n::tr(key),
                    options.burn_color.as_deref() == Some(color),
                    set(Box::new(move |o| o.burn_color = Some(color.to_string()))),
                ));
            }
            section = section
                .child(group("main.subtitles.style.font", fonts))
                .child(group("main.subtitles.style.size", sizes))
                .child(group("main.subtitles.style.color", colors))
                .child(row().child(action_button(
                    "conv-burn-box",
                    crate::i18n::tr("main.subtitles.style.box"),
                    options.burn_box,
                    set(Box::new(|o| o.burn_box = !o.burn_box)),
                )));
        }
        Some(section.into_any_element())
    }

    pub(super) fn render_convert_tab(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let pal = palette();
        let (running, progress, outcome) = if let Some(ref handle) = self.convert_handle {
            let snap = handle.snapshot();
            self.convert_last_progress = snap.1.clone();
            if snap.2.is_some() {
                self.convert_last_outcome = snap.2.clone();
            }
            snap
        } else {
            (
                false,
                self.convert_last_progress.clone(),
                self.convert_last_outcome.clone(),
            )
        };
        if !running && self.convert_handle.is_some() {
            self.convert_handle = None;
            if let Some(ref out) = outcome {
                self.status_line = match out.status {
                    ConvertStatus::Completed => crate::i18n::tr_fmt(
                        "rust.ui.convert_tab.t216",
                        &[
                            &format!("{:.2}", out.input_mb),
                            &format!("{:.2}", out.output_mb),
                        ],
                    ),
                    ConvertStatus::Canceled => crate::i18n::tr("rust.ui.convert_tab.t231"),
                    ConvertStatus::Failed => out
                        .message
                        .clone()
                        .unwrap_or_else(|| crate::i18n::tr("rust.ui.convert_tab.t232")),
                };
            }
        }

        let plan = self.convert_options.to_plan();
        let validation_errors: Vec<String> = self
            .convert_source
            .as_ref()
            .map(|src| conversion::validate(&src.info, &plan))
            .unwrap_or_default();

        let source_summary = if self.convert_probing {
            "Dosya inceleniyor...".to_string()
        } else if let Some(ref err) = self.convert_probe_error {
            crate::i18n::tr_fmt("rust.ui.convert_tab.t217", &[&err.to_string()])
        } else if let Some(ref src) = self.convert_source {
            let name = src
                .path
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("dosya");
            if src.info.is_audio_only {
                format!(
                    "{name} · Ses · {} · {:.2} MB · {}",
                    src.info.audio_codec.as_deref().unwrap_or("—"),
                    src.size_mb,
                    format_seconds(src.info.duration_seconds)
                )
            } else {
                format!(
                    "{name} · {}×{} @ {:.2} fps · {} · {:.2} MB · {}",
                    src.info.width,
                    src.info.height,
                    src.info.fps,
                    src.info.video_codec,
                    src.size_mb,
                    format_seconds(src.info.duration_seconds)
                )
            }
        } else {
            crate::i18n::tr("rust.ui.convert_tab.t233").to_string()
        };

        let mut container_row = div().flex().flex_row().flex_wrap().gap(px(tema::SPACE_1));
        for (id, label) in CONVERT_CONTAINERS {
            let active = self.convert_options.container == id;
            let btn_id: &'static str = match id {
                "mp4" => "conv-cont-mp4",
                "mkv" => "conv-cont-mkv",
                "webm" => "conv-cont-webm",
                "mov" => "conv-cont-mov",
                "avi" => "conv-cont-avi",
                "gif" => "conv-cont-gif",
                "webp" => "conv-cont-webp",
                "mp3" => "conv-cont-mp3",
                "m4a" => "conv-cont-m4a",
                "wav" => "conv-cont-wav",
                "flac" => "conv-cont-flac",
                "opus" => "conv-cont-opus",
                "png" => "conv-cont-png",
                _ => "conv-cont-jpg",
            };
            container_row = container_row.child(action_button(
                btn_id,
                label,
                active,
                cx.listener(move |this, _, _, cx| {
                    if !running {
                        this.convert_options.select_container(id);
                        cx.notify();
                    }
                }),
            ));
        }

        let mut video_codec_row = div().flex().flex_row().flex_wrap().gap(px(tema::SPACE_1));
        for (id, label) in CONVERT_VIDEO_CODECS {
            let active = self.convert_options.video_codec_id == id;
            let btn_id: &'static str = match id {
                "libx264" => "conv-vcodec-h264",
                "libx265" => "conv-vcodec-h265",
                "libvpx-vp9" => "conv-vcodec-vp9",
                "libsvtav1" => "conv-vcodec-av1",
                "copy" => "conv-vcodec-copy",
                "prores_ks:standard" => "conv-vcodec-prores",
                _ => "conv-vcodec-dnxhr",
            };
            let display_label = if label.starts_with("rust.ui.") {
                crate::i18n::tr(label)
            } else {
                label.to_string()
            };
            video_codec_row = video_codec_row.child(action_button(
                btn_id,
                display_label,
                active,
                cx.listener(move |this, _, _, cx| {
                    if !running {
                        this.convert_options.select_video_codec(id);
                        cx.notify();
                    }
                }),
            ));
        }

        let mut audio_codec_row = div().flex().flex_row().flex_wrap().gap(px(tema::SPACE_1));
        for (codec_opt, label) in CONVERT_AUDIO_CODECS {
            let active = self.convert_options.audio_codec.as_deref() == codec_opt;
            let btn_id: &'static str = match codec_opt {
                Some("aac") => "conv-acodec-aac",
                Some("libopus") => "conv-acodec-opus",
                Some("libmp3lame") => "conv-acodec-mp3",
                Some("pcm_s16le") => "conv-acodec-pcm",
                Some("flac") => "conv-acodec-flac",
                Some("copy") => "conv-acodec-copy",
                _ => "conv-acodec-none",
            };
            let display_label = if label.starts_with("rust.ui.") {
                crate::i18n::tr(label)
            } else {
                label.to_string()
            };
            audio_codec_row = audio_codec_row.child(action_button(
                btn_id,
                display_label,
                active,
                cx.listener(move |this, _, _, cx| {
                    if !running {
                        this.convert_options.audio_codec = codec_opt.map(str::to_string);
                        cx.notify();
                    }
                }),
            ));
        }

        let show_video_section = !plan.audio_only()
            && !plan.gif()
            && !plan.animated_image()
            && !plan.image_sequence_output();
        let show_audio_section =
            plan.carries_audio() && default_audio_codec(&plan.container).is_none();
        let show_crf = show_video_section && self.convert_options.video_codec_id != "copy";
        let (crf_min, crf_max) = self.convert_options.crf_bounds();
        let crf_val = self.convert_options.crf;

        let mut preset_row = div().flex().flex_row().flex_wrap().gap(px(tema::SPACE_1));
        for (idx, preset) in self.convert_presets.iter().enumerate() {
            let p_apply = preset.clone();
            let p_del = preset.id.clone();
            let title = preset
                .name
                .clone()
                .unwrap_or_else(|| preset.container.to_uppercase());
            preset_row = preset_row.child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(4.0))
                    .px(px(tema::SPACE_2))
                    .py(px(4.0))
                    .rounded(px(tema::RADIUS))
                    .bg(pal.surface.to_hsla())
                    .border_1()
                    .border_color(pal.border_decorative.to_hsla())
                    .child(
                        div()
                            .id(("conv-preset-apply", idx))
                            .role(Role::Button)
                            .cursor_pointer()
                            .text_size(sp(tema::FONT_SIZE_1 - 2.0))
                            .text_color(pal.text_body.to_hsla())
                            .on_click(cx.listener(move |this, _, _, cx| {
                                if !running {
                                    this.convert_options.apply_preset(&p_apply);
                                    this.status_line = crate::i18n::tr_fmt(
                                        "rust.ui.convert_tab.t218",
                                        &[p_apply.name.as_deref().unwrap_or(&p_apply.container)],
                                    );
                                    cx.notify();
                                }
                            }))
                            .child(SharedString::from(title)),
                    )
                    .child(
                        div()
                            .id(("conv-preset-del", idx))
                            .role(Role::Button)
                            .aria_label(crate::i18n::tr("rust.ui.convert_tab.t234"))
                            .cursor_pointer()
                            .px(px(4.0))
                            .text_size(sp(tema::FONT_SIZE_1 - 2.0))
                            .text_color(pal.text_muted.to_hsla())
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.remove_convert_preset(&p_del, cx);
                            }))
                            .child("×"),
                    ),
            );
        }

        let mut card = div()
            .w_full()
            .max_w(px(900.0))
            .p(px(tema::SPACE_4))
            .rounded(px(tema::RADIUS))
            .bg(pal.panel.to_hsla())
            .border_1()
            .border_color(pal.border_default.to_hsla())
            .flex()
            .flex_col()
            .gap(px(tema::SPACE_3))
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
                            .flex_col()
                            .gap(px(2.0))
                            .child(
                                div()
                                    .text_size(sp(tema::FONT_SIZE_3))
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(pal.renk_1.to_hsla())
                                    .child(crate::i18n::tr("main.tab.convert")),
                            )
                            .child(
                                div()
                                    .text_size(sp(tema::FONT_SIZE_1 - 2.0))
                                    .text_color(pal.text_muted.to_hsla())
                                    .child(crate::i18n::tr("rust.ui.convert_tab.t235")),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .flex_wrap()
                            .gap(px(tema::SPACE_2))
                            .child(action_button(
                                "btn-convert-pick",
                                crate::i18n::tr("rust.ui.convert_tab.t236"),
                                self.convert_input.is_none(),
                                cx.listener(|this, _, _, cx| this.open_convert_dialog(cx)),
                            ))
                            .child(action_button(
                                "btn-convert-enqueue",
                                crate::i18n::tr("rust.ui.convert_tab.t237"),
                                false,
                                cx.listener(|this, _, _, cx| this.enqueue_current_convert(cx)),
                            ))
                            .child(action_button(
                                "btn-convert-save-preset",
                                crate::i18n::tr("rust.ui.convert_tab.t238"),
                                false,
                                cx.listener(|this, _, _, cx| this.save_current_convert_preset(cx)),
                            ))
                            .when(!running, |el| {
                                el.child(action_button(
                                    "btn-convert-start",
                                    crate::i18n::tr("main.tab.convert"),
                                    self.convert_input.is_some() && validation_errors.is_empty(),
                                    cx.listener(|this, _, _, cx| this.start_convert(cx)),
                                ))
                            })
                            .when(running, |el| {
                                el.child(action_button(
                                    "btn-convert-cancel",
                                    crate::i18n::tr("main.action.cancel"),
                                    true,
                                    cx.listener(|this, _, _, cx| this.cancel_convert(cx)),
                                ))
                            }),
                    ),
            )
            .child(
                div()
                    .p(px(tema::SPACE_3))
                    .rounded(px(tema::RADIUS))
                    .bg(pal.surface.to_hsla())
                    .border_1()
                    .border_color(pal.border_decorative.to_hsla())
                    .text_size(sp(tema::FONT_SIZE_1 - 1.0))
                    .text_color(pal.text_body.to_hsla())
                    .child(SharedString::from(source_summary)),
            );

        if !self.convert_presets.is_empty() {
            card = card.child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(tema::SPACE_1))
                    .child(
                        div()
                            .text_size(sp(tema::FONT_SIZE_1 - 1.0))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(pal.text_muted.to_hsla())
                            .child(crate::i18n::tr("rust.ui.convert_tab.t239")),
                    )
                    .child(preset_row),
            );
        }

        card = card.child(
            div()
                .flex()
                .flex_col()
                .gap(px(tema::SPACE_1))
                .child(
                    div()
                        .text_size(sp(tema::FONT_SIZE_1 - 1.0))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(pal.text_muted.to_hsla())
                        .child(crate::i18n::tr("rust.ui.convert_tab.t240")),
                )
                .child(container_row),
        );

        if show_video_section {
            card = card.child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(tema::SPACE_1))
                    .child(
                        div()
                            .text_size(sp(tema::FONT_SIZE_1 - 1.0))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(pal.text_muted.to_hsla())
                            .child(crate::i18n::tr("rust.ui.convert_tab.t241")),
                    )
                    .child(video_codec_row),
            );
        }

        if show_crf {
            card = card.child(
                div()
                    .flex()
                    .flex_row()
                    .flex_wrap()
                    .items_center()
                    .justify_between()
                    .gap(px(tema::SPACE_2))
                    .child(
                        div()
                            .text_size(sp(tema::FONT_SIZE_1 - 1.0))
                            .text_color(pal.text_body.to_hsla())
                            .child(SharedString::from(crate::i18n::tr_fmt(
                                "rust.ui.convert_tab.t219",
                                &[
                                    &format!("{crf_val}"),
                                    &format!("{crf_min}"),
                                    &format!("{crf_max}"),
                                ],
                            ))),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .gap(px(tema::SPACE_1))
                            .child(action_button_aria(
                                "btn-conv-crf-dec",
                                "−",
                                crate::i18n::tr("rust.ui.convert_tab.t242"),
                                false,
                                cx.listener(move |this, _, _, cx| {
                                    if !running {
                                        this.convert_options.crf =
                                            (this.convert_options.crf - 1).clamp(crf_min, crf_max);
                                        cx.notify();
                                    }
                                }),
                            ))
                            .child(action_button_aria(
                                "btn-conv-crf-inc",
                                "+",
                                crate::i18n::tr("rust.ui.convert_tab.t243"),
                                false,
                                cx.listener(move |this, _, _, cx| {
                                    if !running {
                                        this.convert_options.crf =
                                            (this.convert_options.crf + 1).clamp(crf_min, crf_max);
                                        cx.notify();
                                    }
                                }),
                            )),
                    ),
            );
        }

        if show_audio_section {
            card = card.child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(tema::SPACE_1))
                    .child(
                        div()
                            .text_size(sp(tema::FONT_SIZE_1 - 1.0))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(pal.text_muted.to_hsla())
                            .child(crate::i18n::tr("rust.ui.convert_tab.t244")),
                    )
                    .child(audio_codec_row),
            );
        }

        if !plan.audio_only()
            && let Some(section) = self.render_convert_subtitles(&plan, running, cx)
        {
            card = card.child(section);
        }

        if !validation_errors.is_empty() {
            card = card.child(
                div()
                    .p(px(tema::SPACE_2))
                    .rounded(px(tema::RADIUS))
                    .bg(pal.surface.to_hsla())
                    .border_1()
                    .border_color(pal.warning.to_hsla())
                    .text_size(sp(tema::FONT_SIZE_1 - 2.0))
                    .text_color(pal.warning.to_hsla())
                    .child(SharedString::from(validation_errors.join(" "))),
            );
        }

        if let Some(ref prog) = progress {
            let pct = (prog.fraction * 100.0).clamp(0.0, 100.0);
            let eta = prog
                .remaining
                .map(|d| format!(" · kalan {} sn", d.as_secs()))
                .unwrap_or_default();
            let written = if prog.output_mb > 0.01 {
                format!(" · {:.2} MB", prog.output_mb)
            } else {
                String::new()
            };
            let bar_w = (pct / 100.0 * 780.0).clamp(4.0, 780.0) as f32;
            card = card.child(
                div()
                    .p(px(tema::SPACE_3))
                    .rounded(px(tema::RADIUS))
                    .bg(pal.surface.to_hsla())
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
                            .text_size(sp(tema::FONT_SIZE_1 - 1.0))
                            .child(SharedString::from(format!("{}{eta}{written}", prog.stage)))
                            .child(SharedString::from(format!("%{pct:.0}"))),
                    )
                    .child(
                        div()
                            .h(px(8.0))
                            .w_full()
                            .rounded(px(4.0))
                            .bg(pal.border_decorative.to_hsla())
                            .child(
                                div()
                                    .h_full()
                                    .w(px(bar_w))
                                    .rounded(px(4.0))
                                    .bg(pal.renk_1.to_hsla()),
                            ),
                    ),
            );
        }

        if let Some(ref out) = outcome {
            let (title, accent) = match out.status {
                ConvertStatus::Completed => (
                    crate::i18n::tr("rust.ui.convert_tab.t245"),
                    pal.success.to_hsla(),
                ),
                ConvertStatus::Canceled => (
                    crate::i18n::tr("rust.ui.convert_tab.t246"),
                    pal.warning.to_hsla(),
                ),
                ConvertStatus::Failed => (
                    crate::i18n::tr("rust.ui.convert_tab.t247"),
                    pal.danger.to_hsla(),
                ),
            };
            let detail = match (&out.output_path, &out.message) {
                (Some(path), _) => format!(
                    "{:.2} MB → {:.2} MB · {}",
                    out.input_mb,
                    out.output_mb,
                    path.display()
                ),
                (None, Some(msg)) => msg.clone(),
                (None, None) => crate::i18n::tr("rust.ui.convert_tab.t248"),
            };
            let mut result_box = div()
                .p(px(tema::SPACE_3))
                .rounded(px(tema::RADIUS))
                .bg(pal.surface.to_hsla())
                .border_1()
                .border_color(accent)
                .flex()
                .flex_col()
                .gap(px(tema::SPACE_2))
                .child(
                    div()
                        .text_size(sp(tema::FONT_SIZE_2))
                        .font_weight(FontWeight::BOLD)
                        .text_color(accent)
                        .child(title),
                )
                .child(
                    div()
                        .text_size(sp(tema::FONT_SIZE_1 - 1.0))
                        .text_color(pal.text_body.to_hsla())
                        .child(SharedString::from(detail)),
                );
            if let Some(ref out_path) = out.output_path {
                let reveal_path = out_path.clone();
                let play_path = out_path.clone();
                let is_file = out_path.is_file();
                let mut actions = div()
                    .flex()
                    .flex_row()
                    .flex_wrap()
                    .gap(px(tema::SPACE_2))
                    .child(action_button(
                        "btn-conv-reveal",
                        crate::i18n::tr("rust.ui.convert_tab.t249"),
                        false,
                        cx.listener(move |this, _, _, _| this.reveal_in_folder(&reveal_path)),
                    ));
                if is_file {
                    actions = actions.child(action_button(
                        "btn-conv-play",
                        crate::i18n::tr("rust.ui.convert_tab.t250"),
                        true,
                        cx.listener(move |this, _, window, cx| {
                            this.switch_tab(AppTab::Player, window, cx);
                            this.open_media_path(play_path.clone(), true, cx);
                        }),
                    ));
                }
                result_box = result_box.child(actions);
            }
            card = card.child(result_box);
        }

        let q_running = self.convert_queue.running();
        let q_pending = self.convert_queue.pending();
        let q_finished = self.convert_queue.finished();
        if !q_running.is_empty() || !q_pending.is_empty() || !q_finished.is_empty() {
            let paused = self.convert_queue.paused();
            let par = self.convert_queue.parallel_limit();
            let max_par = self.convert_queue.max_parallel();
            let mut queue_box = div()
                .p(px(tema::SPACE_3))
                .rounded(px(tema::RADIUS))
                .bg(pal.surface.to_hsla())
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
                        .items_center()
                        .justify_between()
                        .gap(px(tema::SPACE_2))
                        .child(
                            div()
                                .text_size(sp(tema::FONT_SIZE_1))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(pal.renk_1.to_hsla())
                                .child(SharedString::from(crate::i18n::tr_fmt(
                                    "rust.ui.convert_tab.t220",
                                    &[
                                        &format!("{}", q_running.len()),
                                        &format!("{}", q_pending.len()),
                                        &format!("{}", q_finished.len()),
                                        &format!("{par}"),
                                        &format!("{max_par}"),
                                    ],
                                ))),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_row()
                                .flex_wrap()
                                .gap(px(tema::SPACE_1))
                                .child(action_button(
                                    "btn-cq-pause",
                                    if paused {
                                        crate::i18n::tr("main.action.resume-run")
                                    } else {
                                        crate::i18n::tr("main.action.pause")
                                    },
                                    false,
                                    cx.listener(move |this, _, _, cx| {
                                        this.convert_queue.set_paused(!paused);
                                        cx.notify();
                                    }),
                                ))
                                .child(action_button_aria(
                                    "btn-cq-par-dec",
                                    "−",
                                    crate::i18n::tr("rust.ui.convert_tab.t251"),
                                    false,
                                    cx.listener(move |this, _, _, cx| {
                                        this.convert_queue
                                            .set_parallel_limit(par.saturating_sub(1));
                                        cx.notify();
                                    }),
                                ))
                                .child(action_button_aria(
                                    "btn-cq-par-inc",
                                    "+",
                                    crate::i18n::tr("rust.ui.convert_tab.t252"),
                                    false,
                                    cx.listener(move |this, _, _, cx| {
                                        this.convert_queue.set_parallel_limit(par + 1);
                                        cx.notify();
                                    }),
                                ))
                                .when(!q_finished.is_empty(), |el| {
                                    el.child(action_button(
                                        "btn-cq-clear-done",
                                        "Bitenleri Temizle",
                                        false,
                                        cx.listener(|this, _, _, cx| {
                                            this.convert_queue.clear_finished();
                                            cx.notify();
                                        }),
                                    ))
                                })
                                .when(!q_running.is_empty() || !q_pending.is_empty(), |el| {
                                    el.child(action_button(
                                        "btn-cq-cancel-all",
                                        crate::i18n::tr("rust.ui.convert_tab.t253"),
                                        false,
                                        cx.listener(|this, _, _, cx| {
                                            this.convert_queue.cancel_all();
                                            cx.notify();
                                        }),
                                    ))
                                }),
                        ),
                );

            for job in &q_running {
                let (_, prog, _) = job.snapshot();
                let pct = prog
                    .as_ref()
                    .map_or(0.0, |p| (p.fraction * 100.0).clamp(0.0, 100.0));
                let name = job
                    .input_path
                    .file_name()
                    .and_then(|s| s.to_str())
                    .unwrap_or("dosya")
                    .to_string();
                let j_cancel = Arc::clone(job);
                queue_box = queue_box.child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .justify_between()
                        .gap(px(tema::SPACE_2))
                        .text_size(sp(tema::FONT_SIZE_1 - 2.0))
                        .child(SharedString::from(format!(
                            "▶ {name} ({}) · %{pct:.0}",
                            job.options.container.to_uppercase()
                        )))
                        .child(
                            div()
                                .id(("cq-cancel-run", job.id as usize))
                                .role(Role::Button)
                                .cursor_pointer()
                                .text_color(pal.warning.to_hsla())
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.convert_queue.cancel_job(&j_cancel);
                                    cx.notify();
                                }))
                                .child(crate::i18n::tr("main.action.cancel")),
                        ),
                );
            }

            for job in &q_pending {
                let name = job
                    .input_path
                    .file_name()
                    .and_then(|s| s.to_str())
                    .unwrap_or("dosya")
                    .to_string();
                let j_up = Arc::clone(job);
                let j_dn = Arc::clone(job);
                let j_rm = Arc::clone(job);
                queue_box = queue_box.child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .justify_between()
                        .gap(px(tema::SPACE_2))
                        .text_size(sp(tema::FONT_SIZE_1 - 2.0))
                        .child(SharedString::from(format!(
                            "• {name} ({})",
                            job.options.container.to_uppercase()
                        )))
                        .child(
                            div()
                                .flex()
                                .flex_row()
                                .gap(px(tema::SPACE_1))
                                .child(
                                    div()
                                        .id(("cq-up", job.id as usize))
                                        .role(Role::Button)
                                        .aria_label(crate::i18n::tr("rust.ui.convert_tab.t254"))
                                        .cursor_pointer()
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.convert_queue.move_pending(&j_up, -1);
                                            cx.notify();
                                        }))
                                        .child("↑"),
                                )
                                .child(
                                    div()
                                        .id(("cq-dn", job.id as usize))
                                        .role(Role::Button)
                                        .aria_label(crate::i18n::tr("rust.ui.convert_tab.t255"))
                                        .cursor_pointer()
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.convert_queue.move_pending(&j_dn, 1);
                                            cx.notify();
                                        }))
                                        .child("↓"),
                                )
                                .child(
                                    div()
                                        .id(("cq-rm", job.id as usize))
                                        .role(Role::Button)
                                        .aria_label(crate::i18n::tr("rust.ui.convert_tab.t256"))
                                        .cursor_pointer()
                                        .text_color(pal.danger.to_hsla())
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.convert_queue.remove_pending(&j_rm);
                                            cx.notify();
                                        }))
                                        .child(crate::i18n::tr("rust.ui.convert_tab.t257")),
                                ),
                        ),
                );
            }

            for job in &q_finished {
                let (_, _, out_opt) = job.snapshot();
                let name = job
                    .input_path
                    .file_name()
                    .and_then(|s| s.to_str())
                    .unwrap_or("dosya")
                    .to_string();
                let (tag, color) = match out_opt.as_ref().map(|o| &o.status) {
                    Some(ConvertStatus::Completed) => ("✓", pal.success.to_hsla()),
                    Some(ConvertStatus::Canceled) => ("⊘", pal.warning.to_hsla()),
                    _ => ("✕", pal.danger.to_hsla()),
                };
                queue_box = queue_box.child(
                    div()
                        .text_size(sp(tema::FONT_SIZE_1 - 2.0))
                        .text_color(color)
                        .child(SharedString::from(format!(
                            "{tag} {name} ({})",
                            job.options.container.to_uppercase()
                        ))),
                );
            }

            card = card.child(queue_box);
        }

        div()
            .id("convert-tab-root")
            .flex_1()
            .overflow_y_scroll()
            .p(px(tema::SPACE_4))
            .flex()
            .flex_col()
            .items_center()
            .on_drop(cx.listener(|this, paths: &ExternalPaths, _, cx| {
                let dropped = collect_media_paths(paths.paths());
                if dropped.len() == 1 {
                    if let Some(first) = dropped.into_iter().next() {
                        this.set_convert_source(first, cx);
                    }
                } else if !dropped.is_empty() {
                    let options = this.convert_options.without_source_choices();
                    for p in dropped {
                        this.convert_queue.enqueue(p, options.clone());
                    }
                    this.status_line = crate::i18n::tr("rust.ui.convert_tab.t258");
                    cx.notify();
                }
            }))
            .child(card)
            .into_any_element()
    }
}
