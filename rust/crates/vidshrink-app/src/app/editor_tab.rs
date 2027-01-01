use super::*;
use crate::editor::{
    EditorExportHandle, EditorExportStatus, editor_output_base, format_ticks, load_editor_peaks,
    load_editor_source, mode_label, save_editor_project, step_ticks, unique_editor_output,
};
use vidshrink_core::edit::export::ExportMode;
use vidshrink_core::edit::{EditError, EditTimeline, seconds};
use vidshrink_ffmpeg::edit_projects::AUTOSAVE_DELAY;

impl VidShrinkApp {
    pub(super) fn open_editor_dialog(&mut self, cx: &mut Context<Self>) {
        let rx = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some(crate::i18n::tr("rust.ui.editor_tab.t272").into()),
        });
        cx.spawn(async move |this, cx| {
            if let Ok(Ok(Some(paths))) = rx.await
                && let Some(first) = paths.into_iter().next()
            {
                let _ = this.update(cx, |app, cx| {
                    app.open_editor_source(first, cx);
                });
            }
        })
        .detach();
    }

    pub(super) fn open_player_clip_in_empty_editor(&mut self, cx: &mut Context<Self>) {
        if self.active_tab == AppTab::Editor
            && self.editor.source_path.is_none()
            && !self.editor.loading
            && let Some(path) = self
                .current_media_path
                .clone()
                .filter(|path| path.is_file())
        {
            self.open_editor_source(path, cx);
        }
    }

    pub(super) fn open_editor_source(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        if self.editor.loading {
            return;
        }
        if self
            .editor
            .export_handle
            .as_ref()
            .is_some_and(|h| h.snapshot().0)
        {
            self.status_line = crate::i18n::tr("rust.ui.editor_tab.t273");
            cx.notify();
            return;
        }
        if let Some(prev) = self.editor.peaks_cancel.take() {
            prev.cancel();
        }
        if let Some(prev) = self.color_match_handle.take() {
            prev.cancel();
        }
        self.editor.media_panel.cancel();
        self.editor.slide_panel.cancel();
        self.editor.proxy_panel.cancel();
        self.editor.color_panel.cancel();
        self.editor.cut_panel.cancel();
        self.editor.audio_panel.cancel();
        self.editor.silence_panel.cancel();
        self.color_match_reference = None;
        self.color_match_status = None;
        self.editor.flush_autosave(&self.storage_dir);
        self.editor_playing = false;
        self.focus.release(SurfaceId::Editor);
        self.editor.loading = true;
        self.editor.load_error = None;
        self.editor.peaks = None;
        self.editor.thumb_images.clear();
        self.editor.export_last_outcome = None;
        self.editor.export_last_progress = None;
        self.status_line = crate::i18n::tr("rust.ui.editor_tab.t274");
        cx.notify();

        let storage_dir = self.storage_dir.clone();
        let target = path.clone();
        let task = cx
            .background_executor()
            .spawn(async move { load_editor_source(&target, &storage_dir) });
        cx.spawn(async move |this, cx| {
            let res = task.await;
            let _ = this.update(cx, |app, cx| {
                app.editor.loading = false;
                match res {
                    Ok(loaded) => app.install_editor_source(loaded, cx),
                    Err(err) => {
                        app.editor.load_error = Some(err.clone());
                        app.status_line =
                            crate::i18n::tr_fmt("rust.ui.editor_tab.t259", &[&err.to_string()]);
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(super) fn install_editor_source(
        &mut self,
        loaded: crate::editor::EditorLoadedSource,
        cx: &mut Context<Self>,
    ) {
        let source_str = loaded.source_str.clone();
        self.remux_rows = crate::core_bridges::remux_rows_from_info(&loaded.info, None);
        self.remux_cover = None;
        if let Some(prev) = self.remux_handle.take() {
            prev.cancel();
        }
        self.remux_status = None;
        self.editor.source_path = Some(loaded.source_path);
        self.editor.source_info = Some(loaded.info);
        self.editor.sources = loaded.sources;
        self.editor.timeline = loaded.timeline;
        self.editor.audio_panel = Default::default();
        self.editor.silence_panel = Default::default();
        self.editor.color_panel = Default::default();
        self.editor.cut_panel = Default::default();
        self.editor.clip_panel = Default::default();
        self.editor.text_panel = Default::default();
        self.editor.media_panel = Default::default();
        self.editor.slide_panel = Default::default();
        self.editor.proxy_panel = Default::default();
        self.editor.export_mode = loaded.mode;
        self.editor.audio_track = loaded.audio_track;
        self.editor.selected_clip = 0;
        self.editor.playhead_ticks = 0;
        self.editor.autosave_dirty_since = None;
        self.editor.last_autosave_note = if loaded.restored_from_autosave {
            Some(crate::i18n::tr("rust.ui.editor_tab.t275"))
        } else {
            None
        };
        self.editor.ensure_thumb_queue();
        self.editor.thumb_source = None;
        self.editor.thumb_images.clear();
        if let Err(err) = self.editor.rebuild_preview(false) {
            self.editor.load_error = Some(err);
        }
        self.start_editor_peaks(source_str, cx);
        self.discover_editor_proxies(cx);
        self.status_line = if loaded.restored_from_autosave {
            crate::i18n::tr("rust.ui.editor_tab.t276")
        } else {
            crate::i18n::tr("rust.ui.editor_tab.t277")
        };
    }

    fn start_editor_peaks(&mut self, source: String, cx: &mut Context<Self>) {
        if let Some(prev) = self.editor.peaks_cancel.take() {
            prev.cancel();
        }
        let cancel = Cancel::default();
        self.editor.peaks_cancel = Some(cancel.clone());
        let expected_source = source.clone();
        let task = cx
            .background_executor()
            .spawn(async move { load_editor_peaks(&source, &cancel) });
        cx.spawn(async move |this, cx| {
            let res = task.await;
            let _ = this.update(cx, |app, cx| {
                if app.editor.sources.first().map(String::as_str) != Some(expected_source.as_str())
                {
                    return;
                }
                app.editor.peaks_cancel = None;
                if let Ok(peaks) = res {
                    app.editor.peaks = Some(peaks);
                    cx.notify();
                }
            });
        })
        .detach();
    }

    pub(super) fn tick_editor_autosave(&mut self, cx: &mut Context<Self>) {
        let Some(since) = self.editor.autosave_dirty_since else {
            return;
        };
        if since.elapsed() < AUTOSAVE_DELAY {
            return;
        }
        self.editor.autosave_dirty_since = None;
        let Ok(project) = self.editor.build_project() else {
            return;
        };
        let storage_dir = self.storage_dir.clone();
        let task = cx
            .background_executor()
            .spawn(async move { save_editor_project(&storage_dir, &project) });
        cx.spawn(async move |this, cx| {
            let res = task.await;
            let _ = this.update(cx, |app, cx| {
                match res {
                    Ok(()) => {
                        app.editor.last_autosave_note =
                            Some(crate::i18n::tr("rust.ui.editor.autosaved"));
                    }
                    Err(err) => {
                        app.editor.last_autosave_note = Some(crate::i18n::tr_fmt(
                            "rust.ui.editor_tab.t260",
                            &[&err.to_string()],
                        ));
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(super) fn pause_editor_internal(&mut self) {
        if self.editor_playing {
            self.editor_playing = false;
            self.focus.release(SurfaceId::Editor);
        }
        if let Some(ref engine) = self.editor.preview_engine {
            let _ = engine.pause();
        }
    }

    pub(super) fn toggle_editor_play(&mut self, cx: &mut Context<Self>) {
        if self.editor.timeline.clips().is_empty() {
            self.status_line = crate::i18n::tr("rust.ui.editor_tab.t278");
            cx.notify();
            return;
        }
        if self.editor_playing {
            self.pause_editor_internal();
            self.status_line = crate::i18n::tr("rust.ui.editor_tab.t279");
        } else {
            let claim = self.focus.claim(SurfaceId::Editor);
            self.player_playing = false;
            self.pause_compare_internal();
            if let Some(engine) = &self.mpv_engine {
                let _ = engine.pause();
            }
            if let Some(ref engine) = self.editor.preview_engine {
                let _ = engine.play();
            }
            self.editor_playing = true;
            self.status_line = match claim.paused_previous {
                Some(prev) => crate::i18n::tr_fmt("rust.ui.editor_tab.t261", &[prev.label()]),
                None => crate::i18n::tr("rust.ui.editor_tab.t280"),
            };
        }
        cx.notify();
    }

    pub(super) fn editor_edit_allowed(&self) -> bool {
        !self.editor.loading
            && self.editor.source_path.is_some()
            && !self
                .editor
                .export_handle
                .as_ref()
                .is_some_and(|handle| handle.snapshot().0)
    }

    pub(super) fn apply_timeline_edit(
        &mut self,
        cx: &mut Context<Self>,
        edit: impl FnOnce(&mut EditTimeline) -> Result<bool, EditError>,
    ) {
        if !self.editor_edit_allowed() {
            return;
        }
        match edit(&mut self.editor.timeline) {
            Ok(true) => self
                .after_editor_timeline_change(crate::i18n::tr("rust.ui.editor.clip_updated"), cx),
            Ok(false) => {}
            Err(error) => self.editor_edit_error(&error.to_string(), cx),
        }
    }

    pub(super) fn editor_edit_error(&mut self, error: &str, cx: &mut Context<Self>) {
        self.status_line = crate::i18n::tr_fmt("rust.ui.editor.edit_error", &[error]);
        cx.notify();
    }

    pub(super) fn after_editor_timeline_change(&mut self, msg: String, cx: &mut Context<Self>) {
        let count = self.editor.timeline.clips().len();
        self.editor.selected_clip = self.editor.selected_clip.min(count.saturating_sub(1));
        self.editor.playhead_ticks = self
            .editor
            .playhead_ticks
            .clamp(0, self.editor.timeline.duration());
        self.editor.mark_dirty();
        let was_playing = self.editor_playing;
        if let Err(err) = self.editor.rebuild_preview(was_playing) {
            self.status_line = crate::i18n::tr_fmt("rust.ui.editor_tab.t262", &[&err.to_string()]);
        } else {
            self.status_line = msg;
        }
        cx.notify();
    }

    pub(super) fn split_at_playhead(&mut self, cx: &mut Context<Self>) {
        match self.editor.timeline.split(self.editor.playhead_ticks) {
            Ok(true) => {
                if let Some(idx) = self
                    .editor
                    .timeline
                    .clip_index_at(self.editor.playhead_ticks)
                {
                    self.editor.selected_clip = idx;
                }
                let tc = format_ticks(self.editor.playhead_ticks);
                self.after_editor_timeline_change(
                    crate::i18n::tr_fmt("rust.ui.editor_tab.t263", &[&tc.to_string()]),
                    cx,
                );
            }
            Ok(false) => {
                self.status_line = crate::i18n::tr("rust.ui.editor_tab.t281");
                cx.notify();
            }
            Err(err) => {
                self.status_line =
                    crate::i18n::tr_fmt("rust.ui.editor_tab.t264", &[&format!("{err}")]);
                cx.notify();
            }
        }
    }

    pub(super) fn delete_selected_clip(&mut self, cx: &mut Context<Self>) {
        if self.editor.timeline.clips().len() <= 1 {
            self.status_line = crate::i18n::tr("rust.ui.editor_tab.t282");
            cx.notify();
            return;
        }
        match self.editor.timeline.delete(self.editor.selected_clip) {
            Ok(()) => {
                self.after_editor_timeline_change(crate::i18n::tr("rust.ui.editor_tab.t283"), cx);
            }
            Err(err) => {
                self.status_line = format!("Silinemedi: {err}");
                cx.notify();
            }
        }
    }

    pub(super) fn trim_selected_clip(
        &mut self,
        head: bool,
        delta_secs: f64,
        cx: &mut Context<Self>,
    ) {
        let idx = self.editor.selected_clip;
        let Some(clip) = self.editor.timeline.clips().get(idx).cloned() else {
            return;
        };
        let Ok(range) = self.editor.timeline.trim_edge_range(idx, head) else {
            return;
        };
        let current = if head {
            clip.source_start()
        } else {
            clip.source_end()
        };
        let next = (current + step_ticks(delta_secs)).clamp(range.0, range.1);
        match self.editor.timeline.trim_edge(idx, head, next) {
            Ok(true) => {
                let side = if head {
                    crate::i18n::tr("rust.ui.editor_tab.t284")
                } else {
                    "Sonu".to_string()
                };
                self.after_editor_timeline_change(
                    crate::i18n::tr_fmt("rust.ui.editor_tab.t265", &[&side.to_string()]),
                    cx,
                );
            }
            Ok(false) => {
                self.status_line = crate::i18n::tr("rust.ui.editor_tab.t285");
                cx.notify();
            }
            Err(err) => {
                self.status_line =
                    crate::i18n::tr_fmt("recorder.output.quick-trim-failed", &[&format!("{err}")]);
                cx.notify();
            }
        }
    }

    pub(super) fn move_selected_clip(&mut self, delta: isize, cx: &mut Context<Self>) {
        let count = self.editor.timeline.clips().len();
        if count < 2 {
            return;
        }
        let from = self.editor.selected_clip;
        let to = (from as isize + delta).clamp(0, (count - 1) as isize) as usize;
        match self.editor.timeline.move_clip(from, to) {
            Ok(true) => {
                self.editor.selected_clip = to;
                self.after_editor_timeline_change(
                    crate::i18n::tr_fmt("rust.ui.editor_tab.t266", &[&format!("{}", to + 1)]),
                    cx,
                );
            }
            Ok(false) => {}
            Err(err) => {
                self.status_line =
                    crate::i18n::tr_fmt("rust.ui.editor_tab.t267", &[&format!("{err}")]);
                cx.notify();
            }
        }
    }

    pub(super) fn undo(&mut self, cx: &mut Context<Self>) {
        if self.editor.timeline.undo() {
            self.after_editor_timeline_change(crate::i18n::tr("rust.ui.editor_tab.t286"), cx);
        }
    }

    pub(super) fn redo(&mut self, cx: &mut Context<Self>) {
        if self.editor.timeline.redo() {
            self.after_editor_timeline_change(crate::i18n::tr("rust.ui.editor_tab.t287"), cx);
        }
    }

    pub(super) fn start_editor_export(&mut self, cx: &mut Context<Self>) {
        if self
            .editor
            .export_handle
            .as_ref()
            .is_some_and(|h| h.snapshot().0)
        {
            return;
        }
        let Some(source) = self.editor.source_path.clone() else {
            self.status_line = crate::i18n::tr("rust.ui.editor_tab.t288");
            cx.notify();
            return;
        };
        let job = match self.editor.build_export_job() {
            Ok(j) => j,
            Err(err) => {
                self.status_line = err;
                cx.notify();
                return;
            }
        };
        if let Ok(project) = self.editor.build_project() {
            let _ = save_editor_project(&self.storage_dir, &project);
            self.editor.autosave_dirty_since = None;
        }
        let videos = crate::recorder::default_output_folder(&self.storage_dir);
        let base = editor_output_base(&source, &videos);
        if base != source
            && let Err(err) = std::fs::create_dir_all(&videos)
        {
            self.status_line = err.to_string();
            cx.notify();
            return;
        }
        let output_path = unique_editor_output(&base);
        self.editor.export_last_outcome = None;
        self.editor.export_last_progress = None;
        self.editor.export_handle = Some(EditorExportHandle::start(job, output_path));
        self.status_line = crate::i18n::tr("rust.ui.editor_tab.t289");
        cx.notify();
    }

    pub(super) fn cancel_editor_export(&mut self, cx: &mut Context<Self>) {
        if let Some(ref handle) = self.editor.export_handle {
            handle.cancel();
            self.status_line = crate::i18n::tr("rust.ui.editor_tab.t290");
            cx.notify();
        }
    }

    pub(super) fn render_editor_tab(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let pal = palette();
        let (export_running, export_progress, export_outcome) =
            if let Some(ref handle) = self.editor.export_handle {
                let snap = handle.snapshot();
                self.editor.export_last_progress = snap.1.clone();
                if snap.2.is_some() {
                    self.editor.export_last_outcome = snap.2.clone();
                }
                snap
            } else {
                (
                    false,
                    self.editor.export_last_progress.clone(),
                    self.editor.export_last_outcome.clone(),
                )
            };
        if !export_running && self.editor.export_handle.is_some() {
            self.editor.export_handle = None;
            if let Some(ref out) = export_outcome {
                self.status_line = match out.status {
                    EditorExportStatus::Completed => crate::i18n::tr_fmt(
                        "rust.ui.editor_tab.t268",
                        &[&format!("{:.2}", out.output_mb)],
                    ),
                    EditorExportStatus::Canceled => crate::i18n::tr("rust.ui.editor_tab.t291"),
                    EditorExportStatus::Failed => out
                        .message
                        .clone()
                        .unwrap_or_else(|| crate::i18n::tr("rust.ui.editor_tab.t292")),
                };
            }
        }

        let playing = self.editor_playing;
        let has_source = self.editor.source_path.is_some();
        let selected_clip = self
            .editor
            .timeline
            .clips()
            .get(self.editor.selected_clip)
            .cloned();
        let total_ticks = self.editor.timeline.duration();
        let playhead_ticks = self.editor.playhead_ticks;

        let preview_box = if let Some(image) = self.editor.preview_surface.current_image.clone() {
            div()
                .flex_1()
                .min_h(px(260.0))
                .rounded(px(tema::RADIUS))
                .bg(pal.app_bg.to_hsla())
                .border_1()
                .border_color(pal.border_default.to_hsla())
                .overflow_hidden()
                .flex()
                .items_center()
                .justify_center()
                .child(
                    img(ImageSource::Render(image))
                        .size_full()
                        .object_fit(ObjectFit::Contain),
                )
        } else {
            let msg = if self.editor.loading {
                crate::i18n::tr("rust.ui.editor_tab.t293")
            } else if let Some(ref err) = self.editor.load_error {
                err.clone()
            } else if has_source {
                crate::i18n::tr("rust.ui.editor_tab.t294")
            } else {
                crate::i18n::tr("rust.ui.editor_tab.t295")
            };
            div()
                .flex_1()
                .min_h(px(260.0))
                .rounded(px(tema::RADIUS))
                .bg(pal.app_bg.to_hsla())
                .border_1()
                .border_color(pal.border_default.to_hsla())
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap(px(tema::SPACE_2))
                .child(
                    div()
                        .text_size(sp(tema::FONT_SIZE_3))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(pal.text_body.to_hsla())
                        .child(crate::i18n::tr("rust.ui.editor_tab.t296")),
                )
                .child(
                    div()
                        .text_size(sp(tema::FONT_SIZE_1 - 1.0))
                        .text_color(pal.text_muted.to_hsla())
                        .child(SharedString::from(msg.to_string())),
                )
        };

        let mut mode_row = div().flex().flex_row().flex_wrap().gap(px(tema::SPACE_1));
        for mode in [ExportMode::Smart, ExportMode::Fast, ExportMode::Full] {
            let active = self.editor.export_mode == mode;
            let btn_id = match mode {
                ExportMode::Smart => "btn-ed-mode-smart",
                ExportMode::Fast => "btn-ed-mode-fast",
                ExportMode::Full => "btn-ed-mode-full",
            };
            mode_row = mode_row.child(action_button(
                btn_id,
                mode_label(mode),
                active,
                cx.listener(move |this, _, _, cx| {
                    if !export_running {
                        this.editor.export_mode = mode;
                        this.editor.mark_dirty();
                        cx.notify();
                    }
                }),
            ));
        }

        let transport = div()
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
                    .flex_wrap()
                    .items_center()
                    .gap(px(tema::SPACE_1))
                    .child(action_button(
                        "btn-ed-open",
                        crate::i18n::tr("rust.ui.player.t077"),
                        !has_source,
                        cx.listener(|this, _, _, cx| this.open_editor_dialog(cx)),
                    ))
                    .child(action_button(
                        "btn-ed-play",
                        if playing { "Duraklat" } else { "Oynat" },
                        has_source,
                        cx.listener(|this, _, _, cx| this.toggle_editor_play(cx)),
                    ))
                    .child(action_button(
                        "btn-ed-seek-back",
                        "-1 sn",
                        false,
                        cx.listener(|this, _, _, cx| {
                            let target = this.editor.playhead_ticks - step_ticks(1.0);
                            this.editor.seek_timeline(target);
                            cx.notify();
                        }),
                    ))
                    .child(action_button(
                        "btn-ed-seek-fwd",
                        "+1 sn",
                        false,
                        cx.listener(|this, _, _, cx| {
                            let target = this.editor.playhead_ticks + step_ticks(1.0);
                            this.editor.seek_timeline(target);
                            cx.notify();
                        }),
                    ))
                    .child(
                        div()
                            .px(px(tema::SPACE_2))
                            .text_size(sp(tema::FONT_SIZE_1 - 1.0))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(pal.renk_1.to_hsla())
                            .child(SharedString::from(format!(
                                "{} / {}",
                                format_ticks(playhead_ticks),
                                format_ticks(total_ticks)
                            ))),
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
                        "btn-ed-split",
                        crate::i18n::tr("rust.ui.editor_tab.t297"),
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
                        "btn-ed-trim-head-in",
                        crate::i18n::tr("rust.ui.editor_tab.t298"),
                        false,
                        cx.listener(|this, _, _, cx| this.trim_selected_clip(true, 0.5, cx)),
                    ))
                    .child(action_button(
                        "btn-ed-trim-head-out",
                        crate::i18n::tr("rust.ui.editor_tab.t299"),
                        false,
                        cx.listener(|this, _, _, cx| this.trim_selected_clip(true, -0.5, cx)),
                    ))
                    .child(action_button(
                        "btn-ed-trim-tail-in",
                        "Son -0.5s",
                        false,
                        cx.listener(|this, _, _, cx| this.trim_selected_clip(false, -0.5, cx)),
                    ))
                    .child(action_button(
                        "btn-ed-trim-tail-out",
                        "Son +0.5s",
                        false,
                        cx.listener(|this, _, _, cx| this.trim_selected_clip(false, 0.5, cx)),
                    ))
                    .child(action_button(
                        "btn-ed-move-left",
                        crate::i18n::tr("rust.ui.editor_tab.t300"),
                        false,
                        cx.listener(|this, _, _, cx| this.move_selected_clip(-1, cx)),
                    ))
                    .child(action_button(
                        "btn-ed-move-right",
                        crate::i18n::tr("rust.ui.editor_tab.t301"),
                        false,
                        cx.listener(|this, _, _, cx| this.move_selected_clip(1, cx)),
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
            );

        let mut export_bar = div()
            .flex()
            .flex_row()
            .flex_wrap()
            .items_center()
            .justify_between()
            .gap(px(tema::SPACE_2))
            .p(px(tema::SPACE_2))
            .rounded(px(tema::RADIUS))
            .bg(pal.panel.to_hsla())
            .border_1()
            .border_color(pal.border_default.to_hsla())
            .child(
                div()
                    .flex()
                    .flex_row()
                    .flex_wrap()
                    .items_center()
                    .gap(px(tema::SPACE_2))
                    .child(
                        div()
                            .text_size(sp(tema::FONT_SIZE_1 - 1.0))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(pal.text_muted.to_hsla())
                            .child(crate::i18n::tr("rust.ui.editor_tab.t302")),
                    )
                    .child(mode_row)
                    .when_some(self.editor.last_autosave_note.clone(), |el, note| {
                        el.child(
                            div()
                                .text_size(sp(tema::FONT_SIZE_1 - 2.0))
                                .text_color(pal.text_muted.to_hsla())
                                .child(SharedString::from(note)),
                        )
                    }),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .gap(px(tema::SPACE_2))
                    .when(!export_running, |el| {
                        el.child(action_button(
                            "btn-ed-export",
                            crate::i18n::tr("rust.ui.editor_tab.t303"),
                            has_source,
                            cx.listener(|this, _, _, cx| this.start_editor_export(cx)),
                        ))
                    })
                    .when(export_running, |el| {
                        el.child(action_button(
                            "btn-ed-export-cancel",
                            crate::i18n::tr("main.action.cancel"),
                            true,
                            cx.listener(|this, _, _, cx| this.cancel_editor_export(cx)),
                        ))
                    }),
            );

        if let Some(ref prog) = export_progress {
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
            export_bar = export_bar.child(
                div()
                    .w_full()
                    .text_size(sp(tema::FONT_SIZE_1 - 2.0))
                    .text_color(pal.renk_1.to_hsla())
                    .child(SharedString::from(format!(
                        "{}: %{pct:.0}{eta}{written}",
                        prog.stage
                    ))),
            );
        }

        if let Some(ref out) = export_outcome {
            let accent = match out.status {
                EditorExportStatus::Completed => pal.success.to_hsla(),
                EditorExportStatus::Canceled => pal.warning.to_hsla(),
                EditorExportStatus::Failed => pal.danger.to_hsla(),
            };
            let text = match (&out.output_path, &out.message) {
                (Some(p), _) => crate::i18n::tr_fmt(
                    "rust.ui.editor_tab.t269",
                    &[
                        &format!("{:.2}", out.output_mb),
                        &format!("{}", p.display()),
                    ],
                ),
                (None, Some(m)) => m.clone(),
                (None, None) => crate::i18n::tr("rust.ui.convert_tab.t248"),
            };
            let mut out_row = div()
                .w_full()
                .flex()
                .flex_row()
                .flex_wrap()
                .items_center()
                .justify_between()
                .gap(px(tema::SPACE_2))
                .child(
                    div()
                        .text_size(sp(tema::FONT_SIZE_1 - 2.0))
                        .text_color(accent)
                        .child(SharedString::from(text)),
                );
            if let Some(ref p) = out.output_path {
                let reveal = p.clone();
                let play = p.clone();
                out_row = out_row.child(
                    div()
                        .flex()
                        .flex_row()
                        .gap(px(tema::SPACE_1))
                        .child(action_button(
                            "btn-ed-out-reveal",
                            crate::i18n::tr("rust.ui.convert_tab.t249"),
                            false,
                            cx.listener(move |this, _, _, _| this.reveal_in_folder(&reveal)),
                        ))
                        .child(action_button(
                            "btn-ed-out-play",
                            crate::i18n::tr("rust.ui.convert_tab.t250"),
                            true,
                            cx.listener(move |this, _, window, cx| {
                                this.switch_tab(AppTab::Player, window, cx);
                                this.open_media_path(play.clone(), true, cx);
                            }),
                        )),
                );
            }
            export_bar = export_bar.child(out_row);
        }

        let mut clip_strip = div()
            .flex()
            .flex_row()
            .items_center()
            .gap(px(tema::SPACE_1))
            .w_full()
            .h(px(76.0))
            .p(px(tema::SPACE_1))
            .rounded(px(tema::RADIUS))
            .bg(pal.app_bg.to_hsla())
            .border_1()
            .border_color(pal.border_default.to_hsla());

        let total_secs = seconds(total_ticks).max(0.1);
        for (i, clip) in self.editor.timeline.clips().iter().enumerate() {
            let selected = i == self.editor.selected_clip;
            let start_t = self.editor.timeline.clip_start(i).unwrap_or(0);
            let dur_t = clip.timeline_length();
            let mid_t = start_t + dur_t / 2;
            let thumb_tick = clip.source_start() + clip.source_length() / 2;
            let thumb = self
                .editor
                .thumb_images
                .get(&(clip.source, thumb_tick))
                .cloned();
            let frac = (seconds(dur_t) / total_secs).clamp(0.08, 1.0) as f32;

            let mut item = div()
                .id(("ed-clip", i))
                .cursor_pointer()
                .h_full()
                .flex_1()
                .w(px(frac * 640.0))
                .px(px(tema::SPACE_2))
                .py(px(tema::SPACE_1))
                .rounded(px(tema::RADIUS - 2.0))
                .bg(if selected {
                    pal.renk_1.to_hsla()
                } else {
                    pal.panel.to_hsla()
                })
                .border_1()
                .border_color(if selected {
                    pal.renk_2.to_hsla()
                } else {
                    pal.border_decorative.to_hsla()
                })
                .flex()
                .flex_row()
                .items_center()
                .gap(px(tema::SPACE_2))
                .overflow_hidden()
                .role(Role::Button)
                .aria_label(SharedString::from(format!("#{}", i + 1)))
                .aria_selected(selected)
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.editor.selected_clip = i;
                    this.editor.seek_timeline(mid_t);
                    cx.notify();
                }));

            if let Some(img_arc) = thumb {
                item = item.child(
                    img(ImageSource::Render(img_arc))
                        .h(px(48.0))
                        .w(px(72.0))
                        .rounded(px(4.0))
                        .object_fit(ObjectFit::Cover),
                );
            }

            item = item.child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(2.0))
                    .child(
                        div()
                            .text_size(sp(tema::FONT_SIZE_1 - 2.0))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(if selected {
                                pal.on_renk_1.to_hsla()
                            } else {
                                pal.text_body.to_hsla()
                            })
                            .child(SharedString::from(format!("Klip {}", i + 1))),
                    )
                    .child(
                        div()
                            .text_size(sp(tema::FONT_SIZE_1 - 3.0))
                            .text_color(if selected {
                                pal.on_renk_1.to_hsla()
                            } else {
                                pal.text_muted.to_hsla()
                            })
                            .child(SharedString::from(format!(
                                "{} – {} ({:.1} sn)",
                                format_ticks(clip.source_start()),
                                format_ticks(clip.source_end()),
                                seconds(dur_t)
                            ))),
                    ),
            );
            clip_strip = clip_strip.child(item);
        }

        let mut waveform_bar = div()
            .w_full()
            .h(px(36.0))
            .px(px(tema::SPACE_2))
            .rounded(px(tema::RADIUS - 2.0))
            .bg(pal.app_bg.to_hsla())
            .border_1()
            .border_color(pal.border_decorative.to_hsla())
            .flex()
            .flex_row()
            .items_center()
            .gap(px(2.0));

        if let Some(ref peaks) = self.editor.peaks
            && !peaks.is_empty()
            && let Some(clip) = selected_clip.as_ref()
            && let Ok(buckets) =
                peaks.slice(clip.source_start(), clip.source_end(), clip.reversed(), 64)
        {
            let loudest = peaks.loudest().max(1) as f32;
            for b in buckets {
                let amp = (i32::from(b.max).abs().max(i32::from(b.min).abs()) as f32 / loudest)
                    .clamp(0.08, 1.0);
                waveform_bar = waveform_bar.child(
                    div()
                        .flex_1()
                        .h(px(amp * 28.0))
                        .rounded(px(1.0))
                        .bg(pal.renk_2.to_hsla()),
                );
            }
        } else {
            waveform_bar = waveform_bar.child(
                div()
                    .text_size(sp(tema::FONT_SIZE_1 - 3.0))
                    .text_color(pal.text_muted.to_hsla())
                    .child(if has_source {
                        crate::i18n::tr("rust.ui.editor_tab.t304")
                    } else {
                        crate::i18n::tr("rust.ui.editor_tab.t305")
                    }),
            );
        }

        let timeline_dock = div()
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
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .text_size(sp(tema::FONT_SIZE_1 - 1.0))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(pal.text_body.to_hsla())
                            .child(SharedString::from(crate::i18n::tr_fmt(
                                "rust.ui.editor_tab.t270",
                                &[
                                    &format!("{}", self.editor.timeline.clips().len()),
                                    &format_ticks(total_ticks).to_string(),
                                ],
                            ))),
                    )
                    .when_some(selected_clip.as_ref(), |el, clip| {
                        el.child(
                            div()
                                .text_size(sp(tema::FONT_SIZE_1 - 2.0))
                                .text_color(pal.text_muted.to_hsla())
                                .child(SharedString::from(crate::i18n::tr_fmt(
                                    "rust.ui.editor_tab.t271",
                                    &[
                                        &format_ticks(clip.source_start()).to_string(),
                                        &format_ticks(clip.source_end()).to_string(),
                                    ],
                                ))),
                        )
                    }),
            )
            .child(clip_strip)
            .child(waveform_bar);

        div()
            .id("editor-tab-root")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .p(px(tema::SPACE_3))
            .gap(px(tema::SPACE_2))
            .on_drop(cx.listener(|this, paths: &ExternalPaths, _, cx| {
                let dropped = collect_media_paths(paths.paths());
                if let Some(first) = dropped.into_iter().next() {
                    this.open_editor_source(first, cx);
                }
            }))
            .child(preview_box)
            .when(super::editor::unrendered(&self.editor.timeline), |col| {
                col.child(
                    div()
                        .text_size(sp(tema::FONT_SIZE_1))
                        .text_color(pal.text_muted.to_hsla())
                        .child(crate::i18n::tr("rust.ui.editor.preview_clip_limit")),
                )
            })
            .when(
                self.editor.timeline.music().is_some()
                    || !self.editor.timeline.audio_clips().is_empty(),
                |col| {
                    col.child(
                        div()
                            .text_size(sp(tema::FONT_SIZE_1))
                            .text_color(pal.text_muted.to_hsla())
                            .child(crate::i18n::tr("rust.ui.editor.preview_audio_limit")),
                    )
                },
            )
            .child(transport)
            .child(export_bar)
            .child(timeline_dock)
            .child(self.render_slide_panel(cx))
            .when_some(selected_clip.as_ref(), |col, clip| {
                col.child(self.render_clip_panel(clip, cx))
                    .child(self.render_color_panel(clip, cx))
            })
            .when(!self.editor.timeline.clips().is_empty(), |col| {
                col.child(self.render_text_panel(cx))
                    .child(self.render_media_panel(cx))
                    .child(self.render_audio_panel(cx))
                    .child(self.render_silence_panel(cx))
                    .child(self.render_cut_panel(cx))
                    .child(self.render_delivery_panel(cx))
                    .child(self.render_proxy_controls(cx))
                    .child(self.render_color_match_bar(cx))
            })
            .when(!self.remux_rows.is_empty(), |col| {
                col.child(self.render_remux_dock(cx))
            })
            .into_any_element()
    }

    fn poll_color_match_worker(&mut self, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(120))
                    .await;
                let keep = this
                    .update(cx, |app, cx| {
                        let status = app.color_match_handle.as_ref().map(|h| h.snapshot());
                        if let Some(st) = status {
                            let running = matches!(st, ColorMatchStatus::Running);
                            match st {
                                ColorMatchStatus::Running => {}
                                ColorMatchStatus::Done(res) => match *res {
                                    ColorMatchResult::Reference { clip_index, stats } => {
                                        app.color_match_reference = Some((stats, clip_index + 1));
                                        app.color_match_status = Some(crate::i18n::tr_fmt(
                                            "editor.clip.match.ready",
                                            &[&(clip_index + 1).to_string()],
                                        ));
                                    }
                                    ColorMatchResult::Matched {
                                        clip_index,
                                        clip,
                                        reference,
                                        stats,
                                    } => {
                                        let ref_num =
                                            app.color_match_reference.map_or(1, |(_, n)| n);
                                        let target = crate::core_bridges::find_measured_clip(
                                            app.editor.timeline.clips(),
                                            clip_index,
                                            &clip,
                                        );
                                        app.color_match_status = None;
                                        if let Some(target) = target
                                            && app
                                                .editor
                                                .timeline
                                                .set_effects(&[target], |now| {
                                                    vidshrink_core::edit::color_match::matched(
                                                        now, &reference, &stats,
                                                    )
                                                })
                                                .unwrap_or(false)
                                        {
                                            app.editor.mark_dirty();
                                            let _ = app.editor.rebuild_preview(false);
                                            app.color_match_status = Some(crate::i18n::tr_fmt(
                                                "editor.clip.match.done",
                                                &["1", &ref_num.to_string()],
                                            ));
                                        }
                                    }
                                },
                                ColorMatchStatus::Failed => {
                                    app.color_match_status =
                                        Some(crate::i18n::tr("editor.clip.match.failed"));
                                }
                                ColorMatchStatus::Canceled => {}
                            }
                            if !running {
                                app.color_match_handle = None;
                            }
                            cx.notify();
                            running
                        } else {
                            false
                        }
                    })
                    .unwrap_or(false);
                if !keep {
                    break;
                }
            }
        })
        .detach();
    }

    fn render_color_match_bar(&self, cx: &mut Context<Self>) -> AnyElement {
        let pal = palette();
        let busy = self.color_match_handle.is_some();
        let has_ref = self.color_match_reference.is_some();
        let has_match = self
            .editor
            .timeline
            .clips()
            .get(self.editor.selected_clip)
            .is_some_and(|c| c.effects.has_match());

        let mut bar = div()
            .p(px(tema::SPACE_2))
            .rounded(px(tema::RADIUS))
            .bg(pal.panel.to_hsla())
            .border_1()
            .border_color(pal.border_default.to_hsla())
            .flex()
            .flex_row()
            .flex_wrap()
            .items_center()
            .gap(px(tema::SPACE_2))
            .child(action_button(
                "ed-match-ref",
                crate::i18n::tr("editor.clip.match.reference"),
                has_ref,
                cx.listener(|this, _, _, cx| {
                    if this.color_match_handle.is_some() {
                        return;
                    }
                    let idx = this.editor.selected_clip;
                    if let Some(clip) = this.editor.timeline.clips().get(idx).cloned() {
                        if let Some(prev) = this.color_match_handle.take() {
                            prev.cancel();
                        }
                        this.color_match_handle = Some(ColorMatchHandle::start_reference(
                            this.editor.sources.clone(),
                            clip,
                            idx,
                        ));
                        this.poll_color_match_worker(cx);
                        cx.notify();
                    }
                }),
            ))
            .when(has_ref && !busy, |row| {
                row.child(action_button(
                    "ed-match-apply",
                    crate::i18n::tr("editor.clip.match.apply"),
                    true,
                    cx.listener(|this, _, _, cx| {
                        let idx = this.editor.selected_clip;
                        if let (Some(clip), Some((reference, _))) = (
                            this.editor.timeline.clips().get(idx).cloned(),
                            this.color_match_reference,
                        ) {
                            if let Some(prev) = this.color_match_handle.take() {
                                prev.cancel();
                            }
                            this.color_match_handle = Some(ColorMatchHandle::start_match(
                                this.editor.sources.clone(),
                                clip,
                                idx,
                                reference,
                            ));
                            this.poll_color_match_worker(cx);
                            cx.notify();
                        }
                    }),
                ))
            })
            .when(has_match, |row| {
                row.child(action_button(
                    "ed-match-clear",
                    crate::i18n::tr("editor.clip.match.clear"),
                    false,
                    cx.listener(|this, _, _, cx| {
                        let idx = this.editor.selected_clip;
                        if this
                            .editor
                            .timeline
                            .set_effects(&[idx], |e| e.without_match())
                            .unwrap_or(false)
                        {
                            this.editor.mark_dirty();
                            let _ = this.editor.rebuild_preview(false);
                            cx.notify();
                        }
                    }),
                ))
            });
        if let Some(ref msg) = self.color_match_status {
            bar = bar.child(
                div()
                    .text_size(sp(tema::FONT_SIZE_1 - 2.0))
                    .text_color(pal.text_muted.to_hsla())
                    .child(SharedString::from(msg.clone())),
            );
        }
        bar.into_any_element()
    }

    fn poll_remux_worker(&mut self, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(120))
                    .await;
                let keep = this
                    .update(cx, |app, cx| {
                        let status = app.remux_handle.as_ref().map(|h| h.snapshot());
                        if let Some(st) = status {
                            let running = matches!(st, RemuxStatus::Running(_));
                            app.remux_status = Some(st);
                            if !running {
                                app.remux_handle = None;
                            }
                            cx.notify();
                            running
                        } else {
                            false
                        }
                    })
                    .unwrap_or(false);
                if !keep {
                    break;
                }
            }
        })
        .detach();
    }

    pub(super) fn run_editor_remux(&mut self, cx: &mut Context<Self>) {
        let (Some(src), Some(info)) = (&self.editor.source_path, &self.editor.source_info) else {
            return;
        };
        let out = crate::core_bridges::default_remux_output_path(src);
        let src_str = src.to_string_lossy().into_owned();
        let out_str = out.to_string_lossy().into_owned();
        let cover_str = self
            .remux_cover
            .as_ref()
            .map(|p| p.to_string_lossy().into_owned());
        match crate::core_bridges::build_remux_request(
            &src_str,
            &out_str,
            &self.remux_rows,
            cover_str.as_deref(),
        ) {
            Ok(req) => {
                if let Some(prev) = self.remux_handle.take() {
                    prev.cancel();
                }
                self.remux_handle = Some(RemuxHandle::start_remux(req, info.duration_seconds));
                self.remux_status = Some(RemuxStatus::Running(0.0));
                self.poll_remux_worker(cx);
            }
            Err(err) => {
                self.remux_status = Some(RemuxStatus::Failed(err));
            }
        }
        cx.notify();
    }

    pub(super) fn extract_editor_track(&mut self, idx: usize, cx: &mut Context<Self>) {
        let (Some(src), Some(info), Some(row)) = (
            &self.editor.source_path,
            &self.editor.source_info,
            self.remux_rows.get(idx),
        ) else {
            return;
        };
        let out = crate::core_bridges::default_extract_path(src, row);
        let src_str = src.to_string_lossy().into_owned();
        if let Some(prev) = self.remux_handle.take() {
            prev.cancel();
        }
        self.remux_handle = Some(RemuxHandle::start_extract(
            src_str,
            row.track.clone(),
            out,
            info.duration_seconds,
        ));
        self.remux_status = Some(RemuxStatus::Running(0.0));
        self.poll_remux_worker(cx);
        cx.notify();
    }

    pub(super) fn add_external_remux_track(&mut self, cx: &mut Context<Self>) {
        let rx = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some(crate::i18n::tr("editor.remux.add-title").into()),
        });
        cx.spawn(async move |this, cx| {
            if let Ok(Ok(Some(paths))) = rx.await
                && let Some(path) = paths.into_iter().next()
            {
                let probed = cx
                    .background_executor()
                    .spawn(async move {
                        let tools = Tools::locate(None).map_err(|e| e.to_string())?;
                        let cancel = Cancel::default();
                        let info = vidshrink_ffmpeg::probe_media(&tools, &path, false, &cancel)
                            .map_err(|e| e.to_string())?;
                        Ok::<_, String>((path, info))
                    })
                    .await;
                let _ = this.update(cx, |app, cx| {
                    match probed {
                        Ok((p, info)) => {
                            let ext_str = p.to_string_lossy().into_owned();
                            let added =
                                crate::core_bridges::remux_rows_from_info(&info, Some(ext_str));
                            app.remux_rows.extend(added);
                        }
                        Err(err) => {
                            app.remux_status = Some(RemuxStatus::Failed(err));
                        }
                    }
                    cx.notify();
                });
            }
        })
        .detach();
    }

    pub(super) fn pick_remux_cover(&mut self, cx: &mut Context<Self>) {
        let rx = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some(crate::i18n::tr("editor.remux.cover-title").into()),
        });
        cx.spawn(async move |this, cx| {
            if let Ok(Ok(Some(paths))) = rx.await
                && let Some(path) = paths.into_iter().next()
            {
                let _ = this.update(cx, |app, cx| {
                    app.remux_cover = Some(path);
                    cx.notify();
                });
            }
        })
        .detach();
    }

    fn render_remux_dock(&self, cx: &mut Context<Self>) -> AnyElement {
        let pal = palette();
        let remux_running = matches!(self.remux_status, Some(RemuxStatus::Running(_)));
        let mut tracks_col = div().flex().flex_col().gap(px(tema::SPACE_1));
        for (idx, row) in self.remux_rows.iter().enumerate() {
            let kind_str = crate::core_bridges::remux_kind_label(row.track.kind);
            let rot_label = match row.track.rotation {
                Some(deg) => format!("{deg}°"),
                None => crate::i18n::tr("editor.remux.rotation.keep"),
            };
            let title = format!(
                "#{} {} · {}{}",
                row.track.index,
                kind_str,
                row.codec,
                row.track
                    .language
                    .as_deref()
                    .map(|l| format!(" ({l})"))
                    .unwrap_or_default()
            );
            tracks_col = tracks_col.child(
                div()
                    .flex()
                    .flex_row()
                    .flex_wrap()
                    .items_center()
                    .justify_between()
                    .gap(px(tema::SPACE_1))
                    .child(
                        div()
                            .text_size(sp(tema::FONT_SIZE_1 - 2.0))
                            .text_color(if row.include {
                                pal.text_body.to_hsla()
                            } else {
                                pal.text_muted.to_hsla()
                            })
                            .child(SharedString::from(title)),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .flex_wrap()
                            .gap(px(tema::SPACE_1))
                            .child(action_button(
                                ("remux-inc", idx),
                                crate::i18n::tr("editor.remux.include"),
                                row.include,
                                cx.listener(move |this, _, _, cx| {
                                    if let Some(r) = this.remux_rows.get_mut(idx) {
                                        r.include = !r.include;
                                        cx.notify();
                                    }
                                }),
                            ))
                            .child(action_button(
                                ("remux-def", idx),
                                crate::i18n::tr("editor.remux.default"),
                                row.track.is_default,
                                cx.listener(move |this, _, _, cx| {
                                    if let Some(r) = this.remux_rows.get_mut(idx) {
                                        r.track.is_default = !r.track.is_default;
                                        cx.notify();
                                    }
                                }),
                            ))
                            .when(
                                row.track.kind == vidshrink_core::media::StreamKind::Video,
                                |el| {
                                    el.child(action_button(
                                        ("remux-rot", idx),
                                        rot_label,
                                        row.track.rotation.is_some(),
                                        cx.listener(move |this, _, _, cx| {
                                            if let Some(r) = this.remux_rows.get_mut(idx) {
                                                r.track.rotation = match r.track.rotation {
                                                    None => Some(90),
                                                    Some(90) => Some(180),
                                                    Some(180) => Some(270),
                                                    _ => None,
                                                };
                                                cx.notify();
                                            }
                                        }),
                                    ))
                                },
                            )
                            .child(action_button(
                                ("remux-ext", idx),
                                crate::i18n::tr("editor.remux.extract"),
                                false,
                                cx.listener(move |this, _, _, cx| {
                                    if !remux_running {
                                        this.extract_editor_track(idx, cx);
                                    }
                                }),
                            )),
                    ),
            );
        }

        let mut dock = div()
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
                    .items_center()
                    .justify_between()
                    .gap(px(tema::SPACE_2))
                    .child(
                        div()
                            .text_size(sp(tema::FONT_SIZE_1 - 1.0))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(pal.text_body.to_hsla())
                            .child(crate::i18n::tr("rust.ui.remux.title")),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .flex_wrap()
                            .gap(px(tema::SPACE_1))
                            .child(action_button(
                                "remux-add-track",
                                crate::i18n::tr("editor.remux.add"),
                                false,
                                cx.listener(|this, _, _, cx| this.add_external_remux_track(cx)),
                            ))
                            .child(action_button(
                                "remux-pick-cover",
                                crate::i18n::tr("editor.remux.cover"),
                                self.remux_cover.is_some(),
                                cx.listener(|this, _, _, cx| this.pick_remux_cover(cx)),
                            ))
                            .when(self.remux_cover.is_some(), |row| {
                                row.child(action_button(
                                    "remux-clear-cover",
                                    crate::i18n::tr("rust.ui.remux.clear_cover"),
                                    false,
                                    cx.listener(|this, _, _, cx| {
                                        this.remux_cover = None;
                                        cx.notify();
                                    }),
                                ))
                            })
                            .child(if remux_running {
                                action_button(
                                    "remux-cancel",
                                    crate::i18n::tr("rust.ui.remux.cancel"),
                                    false,
                                    cx.listener(|this, _, _, cx| {
                                        if let Some(h) = this.remux_handle.take() {
                                            h.cancel();
                                        }
                                        this.remux_status = Some(RemuxStatus::Canceled);
                                        cx.notify();
                                    }),
                                )
                            } else {
                                action_button(
                                    "remux-run",
                                    crate::i18n::tr("editor.remux.run"),
                                    true,
                                    cx.listener(|this, _, _, cx| this.run_editor_remux(cx)),
                                )
                            }),
                    ),
            )
            .child(tracks_col);

        if let Some(ref st) = self.remux_status {
            let msg = match st {
                RemuxStatus::Running(f) => {
                    crate::i18n::tr_fmt("rust.ui.remux.running", &[&format!("{:.0}", f * 100.0)])
                }
                RemuxStatus::Done(path) => crate::i18n::tr_fmt(
                    "rust.ui.remux.done",
                    &[path
                        .file_name()
                        .and_then(|n| n.to_str())
                        .unwrap_or("output")],
                ),
                RemuxStatus::Canceled => crate::i18n::tr("rust.ui.remux.canceled"),
                RemuxStatus::Failed(err) => err.clone(),
            };
            dock = dock.child(
                div()
                    .text_size(sp(tema::FONT_SIZE_1 - 2.0))
                    .text_color(pal.renk_1.to_hsla())
                    .child(SharedString::from(msg)),
            );
        }
        dock.into_any_element()
    }
}
