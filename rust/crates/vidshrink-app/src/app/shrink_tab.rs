use super::*;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum QueueRemoveEffect {
    OutOfBounds,
    ClearedAll,
    HeadChanged(PathBuf),
    TailRemoved,
}

pub(super) fn remove_shrink_queue_entry(queue: &mut Vec<PathBuf>, idx: usize) -> QueueRemoveEffect {
    if idx >= queue.len() {
        return QueueRemoveEffect::OutOfBounds;
    }
    queue.remove(idx);
    if queue.is_empty() {
        QueueRemoveEffect::ClearedAll
    } else if idx == 0 {
        QueueRemoveEffect::HeadChanged(queue[0].clone())
    } else {
        QueueRemoveEffect::TailRemoved
    }
}

pub(super) fn should_apply_probe_result(
    current_head: Option<&PathBuf>,
    probed_input: &Path,
) -> bool {
    current_head.map(PathBuf::as_path) == Some(probed_input)
}

impl VidShrinkApp {
    pub(super) fn open_shrink_dialog(&mut self, cx: &mut Context<Self>) {
        let rx = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: true,
            prompt: Some(crate::i18n::tr("rust.ui.shrink_tab.t135").into()),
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

    pub(super) fn add_shrink_files(&mut self, paths: Vec<PathBuf>, cx: &mut Context<Self>) {
        let is_running = self.shrink_handle.as_ref().is_some_and(|h| h.snapshot().0);
        let mut added = 0usize;
        for p in paths {
            if !self.shrink_queue.contains(&p) {
                self.shrink_queue.push(p);
                added += 1;
            }
        }
        if added > 0 {
            if !is_running {
                self.shrink_handle = None;
                self.shrink_last_items.clear();
            }
            self.shrink_last_outcome = None;
            self.status_line = crate::i18n::tr_fmt(
                "rust.ui.shrink_tab.t114",
                &[&format!("{added}"), &format!("{}", self.shrink_queue.len())],
            );
            if !is_running && let Some(first) = self.shrink_queue.first().cloned() {
                self.probe_shrink_preview(first, cx);
            }
        }
        cx.notify();
    }

    pub(super) fn pick_shrink_watch_folder(&mut self, cx: &mut Context<Self>) {
        let rx = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some(crate::i18n::tr("rust.ui.watch.prompt").into()),
        });
        cx.spawn(async move |this, cx| {
            if let Ok(Ok(Some(paths))) = rx.await
                && let Some(dir) = paths.into_iter().next()
            {
                let _ = this.update(cx, |app, cx| {
                    app.start_shrink_watch(dir, cx);
                });
            }
        })
        .detach();
    }

    pub(super) fn restore_shrink_watch(&mut self, cx: &mut Context<Self>) {
        let Some(dir_str) = self
            .settings
            .watch_directory
            .as_deref()
            .filter(|s| !s.is_empty())
        else {
            return;
        };
        let folder = PathBuf::from(dir_str);
        self.shrink_watch_folder = Some(folder.clone());
        if self.settings.watch_enabled && folder.is_dir() {
            self.start_shrink_watch_internal(folder, false, cx);
        }
    }

    pub(super) fn start_shrink_watch(&mut self, folder: PathBuf, cx: &mut Context<Self>) {
        self.start_shrink_watch_internal(folder, true, cx);
    }

    fn start_shrink_watch_internal(
        &mut self,
        folder: PathBuf,
        persist: bool,
        cx: &mut Context<Self>,
    ) {
        if let Some(prev) = self.shrink_watch_handle.take() {
            prev.stop();
        }
        match ShrinkWatchHandle::start(folder.clone()) {
            Ok(handle) => {
                let short = handle.short_folder();
                let watched_dir = handle.folder().to_path_buf();
                self.shrink_watch_folder = Some(watched_dir.clone());
                self.shrink_watch_handle = Some(handle);
                self.shrink_watch_notice = None;
                if persist {
                    self.settings.watch_directory =
                        Some(watched_dir.to_string_lossy().into_owned());
                    self.settings.watch_enabled = true;
                    self.persist_settings();
                }
                self.status_line = crate::i18n::tr_fmt("rust.ui.watch.active", &[&short]);
                cx.spawn(async move |this, cx| {
                    loop {
                        cx.background_executor()
                            .timer(Duration::from_millis(250))
                            .await;
                        let keep_going = this
                            .update(cx, |app, cx| {
                                app.poll_shrink_watch(cx);
                                app.shrink_watch_handle.is_some()
                            })
                            .unwrap_or(false);
                        if !keep_going {
                            break;
                        }
                    }
                })
                .detach();
            }
            Err(err) => {
                self.shrink_watch_folder = Some(folder);
                self.shrink_watch_notice =
                    Some(crate::i18n::tr_fmt("rust.ui.watch.error", &[&err]));
                self.status_line = self.shrink_watch_notice.clone().unwrap_or_default();
            }
        }
        cx.notify();
    }

    pub(super) fn stop_shrink_watch(&mut self, cx: &mut Context<Self>) {
        if let Some(handle) = self.shrink_watch_handle.take() {
            let short = handle.short_folder();
            handle.stop();
            self.settings.watch_enabled = false;
            self.persist_settings();
            self.status_line = crate::i18n::tr_fmt("rust.ui.watch.stopped", &[&short]);
            cx.notify();
        }
    }

    pub(super) fn poll_shrink_watch(&mut self, cx: &mut Context<Self>) {
        let notices = match &self.shrink_watch_handle {
            Some(handle) => handle.drain(),
            None => return,
        };
        if notices.is_empty() && self.shrink_watch_waiting.is_empty() {
            return;
        }
        let mut found_paths = std::mem::take(&mut self.shrink_watch_waiting);
        let mut lost_folder = None;
        for notice in notices {
            match notice {
                WatchNotice::Found(path) => found_paths.push(path),
                WatchNotice::Lost(dir) => lost_folder = Some(dir),
            }
        }
        if !found_paths.is_empty() {
            self.accept_watched_files(found_paths, cx);
        }
        if let Some(dir) = lost_folder {
            if let Some(handle) = self.shrink_watch_handle.take() {
                handle.stop();
            }
            let short = shorten_watch_folder(&dir);
            let msg = crate::i18n::tr_fmt("rust.ui.watch.lost", &[&short]);
            self.shrink_watch_notice = Some(msg.clone());
            self.status_line = msg;
            cx.notify();
        }
    }

    fn accept_watched_files(&mut self, found_paths: Vec<PathBuf>, cx: &mut Context<Self>) {
        let mut completed = self.shrink_watch_completed.clone();
        for item in &self.shrink_last_items {
            if matches!(
                item.status,
                ShrinkStatus::InBand | ShrinkStatus::UnderBand | ShrinkStatus::CeilingExceeded
            ) && !completed
                .iter()
                .any(|p| same_media_path(p, &item.input_path))
            {
                completed.push(item.input_path.clone());
            }
        }
        let candidates = filter_watched_candidates(found_paths, &completed);
        if candidates.is_empty() {
            return;
        }

        let mut appended = 0usize;
        let mut to_start = Vec::new();
        for path in candidates {
            if let Some(ref handle) = self.shrink_handle {
                match handle.try_enqueue(path.clone()) {
                    EnqueueResult::Appended => {
                        if !self.shrink_queue.iter().any(|p| same_media_path(p, &path)) {
                            self.shrink_queue.push(path.clone());
                        }
                        if !self
                            .shrink_watch_completed
                            .iter()
                            .any(|p| same_media_path(p, &path))
                        {
                            self.shrink_watch_completed.push(path);
                        }
                        appended += 1;
                    }
                    EnqueueResult::Duplicate => {}
                    EnqueueResult::NotRunning if handle.snapshot().0 => {
                        self.shrink_watch_waiting.push(path);
                    }
                    EnqueueResult::NotRunning => {
                        to_start.push(path);
                    }
                }
            } else {
                to_start.push(path);
            }
        }

        let started_count = to_start.len();
        if !to_start.is_empty() {
            for path in &to_start {
                if !self.shrink_queue.iter().any(|p| same_media_path(p, path)) {
                    self.shrink_queue.push(path.clone());
                }
                if !self
                    .shrink_watch_completed
                    .iter()
                    .any(|p| same_media_path(p, path))
                {
                    self.shrink_watch_completed.push(path.clone());
                }
            }
            self.start_shrink_with(to_start, self.shrink_options.clone(), None, None, cx);
        }

        let total = appended + started_count;
        if total > 0 {
            self.status_line = crate::i18n::tr_fmt("rust.ui.watch.queued", &[&total.to_string()]);
            cx.notify();
        }
    }

    pub(super) fn save_shrink_user_preset(&mut self, name: &str, cx: &mut Context<Self>) {
        let trimmed = name.trim();
        if trimmed.is_empty() {
            self.shrink_preset_notice = Some(crate::i18n::tr("main.preset.name-empty"));
            cx.notify();
            return;
        }
        let exists = self
            .user_presets
            .iter()
            .any(|p| p.id.eq_ignore_ascii_case(trimmed));
        let confirmed = self
            .shrink_preset_overwrite_asked
            .as_deref()
            .is_some_and(|asked| asked.eq_ignore_ascii_case(trimmed));
        if exists && !confirmed {
            self.shrink_preset_overwrite_asked = Some(trimmed.to_string());
            self.shrink_preset_notice =
                Some(crate::i18n::tr_fmt("main.preset.overwrite", &[trimmed]));
            cx.notify();
            return;
        }
        let profile = preset_from_options(trimmed, &self.shrink_options);
        match save_user_preset_in_dir(&self.storage_dir, profile) {
            Ok(list) => {
                self.user_presets = list;
                self.shrink_preset_overwrite_asked = None;
                self.shrink_preset_name_text.clear();
                self.shrink_preset_name_editing = false;
                let msg = crate::i18n::tr_fmt("rust.ui.preset.saved", &[trimmed]);
                self.shrink_preset_notice = Some(msg.clone());
                self.status_line = msg;
            }
            Err(err) => {
                self.shrink_preset_notice = Some(err);
            }
        }
        cx.notify();
    }

    pub(super) fn apply_shrink_user_preset(
        &mut self,
        preset: vidshrink_core::engine::presets::PresetProfile,
        cx: &mut Context<Self>,
    ) {
        let label = preset.name.clone().unwrap_or_else(|| preset.id.clone());
        let source_mb = self
            .shrink_probe_cache
            .as_ref()
            .map(|cache| cache.info.file_size_mb());
        apply_preset_to_options(&preset, &mut self.shrink_options, source_mb);
        self.settings.shrink_target_mb = self.shrink_options.target_mb;
        self.settings.shrink_audio_kbps = self.shrink_options.locked_audio_kbps;
        self.shrink_size_text = format!("{:.0}", self.shrink_options.target_mb);
        self.persist_settings();
        self.refresh_shrink_preview();
        self.shrink_preset_notice = None;
        self.status_line = crate::i18n::tr_fmt("rust.ui.preset.applied", &[&label]);
        cx.notify();
    }

    pub(super) fn delete_shrink_user_preset(
        &mut self,
        preset: vidshrink_core::engine::presets::PresetProfile,
        cx: &mut Context<Self>,
    ) {
        let label = preset.name.clone().unwrap_or_else(|| preset.id.clone());
        match delete_preset_in_dir(&self.storage_dir, &preset.id) {
            Ok(remaining) => {
                self.user_presets = remaining;
                self.shrink_deleted_preset = Some(preset);
                self.shrink_preset_notice =
                    Some(crate::i18n::tr_fmt("main.preset.deleted", &[&label]));
            }
            Err(err) => {
                self.shrink_preset_notice = Some(err);
            }
        }
        cx.notify();
    }

    pub(super) fn undo_delete_shrink_user_preset(&mut self, cx: &mut Context<Self>) {
        let Some(preset) = self.shrink_deleted_preset.take() else {
            return;
        };
        let label = preset.name.clone().unwrap_or_else(|| preset.id.clone());
        match save_user_preset_in_dir(&self.storage_dir, preset) {
            Ok(list) => {
                self.user_presets = list;
                self.shrink_preset_notice =
                    Some(crate::i18n::tr_fmt("rust.ui.preset.saved", &[&label]));
            }
            Err(err) => {
                self.shrink_preset_notice = Some(err);
            }
        }
        cx.notify();
    }

    pub(super) fn pick_import_user_presets(&mut self, cx: &mut Context<Self>) {
        let rx = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some(crate::i18n::tr("main.preset.import").into()),
        });
        cx.spawn(async move |this, cx| {
            if let Ok(Ok(Some(paths))) = rx.await
                && let Some(path) = paths.into_iter().next()
            {
                let _ = this.update(cx, |app, cx| {
                    match import_presets_into_dir(&path, &app.storage_dir) {
                        Ok(report) => {
                            app.user_presets = report.stored;
                            let notice = report.lines.join("\n");
                            app.shrink_preset_notice = Some(notice);
                            app.status_line = crate::i18n::tr_fmt(
                                "main.preset.imported",
                                &[&report.imported_count.to_string()],
                            );
                        }
                        Err(err) => {
                            app.shrink_preset_notice = Some(err);
                        }
                    }
                    cx.notify();
                });
            }
        })
        .detach();
    }

    pub(super) fn pick_export_user_presets(&mut self, cx: &mut Context<Self>) {
        if self.user_presets.is_empty() {
            self.shrink_preset_notice = Some(crate::i18n::tr("main.preset.export-empty"));
            cx.notify();
            return;
        }
        let rx = cx.prompt_for_new_path(&self.storage_dir, Some("vidshrink-presets.json"));
        cx.spawn(async move |this, cx| {
            if let Ok(Ok(Some(path))) = rx.await {
                let _ = this.update(cx, |app, cx| {
                    match export_presets_to_file(&path, &app.user_presets) {
                        Ok(count) => {
                            let msg =
                                crate::i18n::tr_fmt("main.preset.exported", &[&count.to_string()]);
                            app.shrink_preset_notice = Some(msg.clone());
                            app.status_line = msg;
                        }
                        Err(err) => {
                            app.shrink_preset_notice = Some(err);
                        }
                    }
                    cx.notify();
                });
            }
        })
        .detach();
    }

    pub(super) fn probe_shrink_preview(&mut self, input: PathBuf, cx: &mut Context<Self>) {
        if let Some(prev) = self.shrink_measure_handle.take() {
            prev.cancel();
        }
        if let Some(prev) = self.short_preview_handle.take() {
            prev.cancel();
        }
        self.reset_quality_search();
        self.short_preview_status = ShortPreviewStatus::Idle;
        self.short_preview_start_sec = 0.0;
        self.shrink_measure_stage = Some(crate::i18n::tr("rust.ui.shrink_tab.probing_file"));
        self.shrink_measured = None;
        self.shrink_preview = None;
        self.shrink_preview_error = None;
        let fp = self.shrink_ai_fingerprint(Some(&input));
        self.ai_plan_session.invalidate_if_stale(&fp);
        let opts = self.shrink_options.clone();
        let expected_input = input.clone();
        let task = cx
            .background_executor()
            .spawn(async move { ProbeCache::load(&input).map(Arc::new) });
        cx.spawn(async move |this, cx| {
            let res = task.await;
            let _ = this.update(cx, |app, cx| {
                if !should_apply_probe_result(app.shrink_queue.first(), &expected_input) {
                    return;
                }
                match res {
                    Ok(cache) => {
                        app.shrink_probe_cache = Some(Arc::clone(&cache));
                        app.probe_hardware(Arc::clone(&cache), cx);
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

    pub(super) fn remove_shrink_queue_item(&mut self, idx: usize, cx: &mut Context<Self>) {
        match remove_shrink_queue_entry(&mut self.shrink_queue, idx) {
            QueueRemoveEffect::OutOfBounds => return,
            QueueRemoveEffect::ClearedAll => {
                if let Some(prev) = self.shrink_measure_handle.take() {
                    prev.cancel();
                }
                if let Some(prev) = self.short_preview_handle.take() {
                    prev.cancel();
                }
                self.reset_quality_search();
                self.short_preview_status = ShortPreviewStatus::Idle;
                self.shrink_probe_cache = None;
                self.shrink_measure_stage = None;
                self.shrink_measured = None;
                self.shrink_preview = None;
                self.shrink_preview_error = None;
                let fp = self.shrink_ai_fingerprint(None);
                self.ai_plan_session.invalidate_if_stale(&fp);
            }
            QueueRemoveEffect::HeadChanged(next_first) => {
                self.shrink_probe_cache = None;
                self.probe_shrink_preview(next_first, cx);
            }
            QueueRemoveEffect::TailRemoved => {}
        }
        cx.notify();
    }

    fn probe_hardware(&mut self, cache: Arc<ProbeCache>, cx: &mut Context<Self>) {
        if self.hardware_verdict.is_some() {
            return;
        }
        self.hardware_verdict =
            Some(vidshrink_core::engine::hardware_verdict::HardwareVerdict::not_probed());
        let task = cx.background_executor().spawn(async move {
            crate::core_bridges::measure_hardware_verdict(&cache.capabilities)
        });
        cx.spawn(async move |this, cx| {
            let verdict = task.await;
            let _ = this.update(cx, |app, cx| {
                let reprobe = std::env::var("VIDSHRINK_REPROBE_GPU").ok();
                if crate::core_bridges::apply_hardware_verdict(
                    &verdict,
                    &mut app.settings.fast_gpu,
                    reprobe.as_deref(),
                ) {
                    app.persist_settings();
                }
                let fast = app.settings.fast_gpu == Some(true)
                    && crate::core_bridges::hardware_available(&verdict);
                app.hardware_verdict = Some(verdict);
                app.apply_speed_mode(fast);
                cx.notify();
            });
        })
        .detach();
    }

    fn apply_speed_mode(&mut self, fast: bool) {
        let next = if fast {
            SpeedMode::Fast
        } else {
            SpeedMode::Quality
        };
        if self.shrink_options.speed_mode != next {
            self.shrink_options.speed_mode = next;
            self.refresh_shrink_preview();
        }
    }

    pub(super) fn set_fast_mode(&mut self, fast: bool) {
        self.settings.fast_gpu = Some(fast);
        self.persist_settings();
        self.apply_speed_mode(fast);
    }

    pub(super) fn refresh_shrink_preview(&mut self) {
        if let Some(prev) = self.shrink_measure_handle.take() {
            prev.cancel();
        }
        if let Some(prev) = self.short_preview_handle.take() {
            prev.cancel();
        }
        self.reset_quality_search();
        self.short_preview_status = ShortPreviewStatus::Idle;
        let fp = self.shrink_ai_fingerprint(self.shrink_queue.first().map(PathBuf::as_path));
        self.ai_plan_session.invalidate_if_stale(&fp);
        self.shrink_measured = None;
        if let Some(ref cache) = self.shrink_probe_cache {
            self.shrink_measure_stage = Some(crate::i18n::tr("rust.ui.shrink_tab.t136"));
            self.shrink_preview_error = None;
            self.shrink_measure_handle = Some(PreviewMeasureHandle::start(
                Arc::clone(cache),
                self.shrink_options.clone(),
            ));
        }
    }

    pub(super) fn pick_shrink_output_dir(&mut self, cx: &mut Context<Self>) {
        let rx = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some(crate::i18n::tr("rust.ui.shrink_tab.t137").into()),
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

    pub(super) fn run_manual_trim(
        &mut self,
        source: PathBuf,
        target_mb: f64,
        cx: &mut Context<Self>,
    ) {
        if let Some(prev) = self.manual_trim_cancel.take() {
            prev.cancel();
        }
        let cancel = Cancel::default();
        self.manual_trim_cancel = Some(cancel.clone());
        self.show_osd(crate::i18n::tr("rust.ui.shrink_tab.t138"));
        cx.notify();
        let task = cx
            .background_executor()
            .spawn(async move { trim_output_manual(&source, target_mb, TrimSide::End, &cancel) });
        cx.spawn(async move |this, cx| {
            let res = task.await;
            let _ = this.update(cx, |app, cx| {
                app.manual_trim_cancel = None;
                match res {
                    Ok((out_path, mb)) => {
                        app.show_osd(crate::i18n::tr_fmt(
                            "rust.ui.shrink_tab.t115",
                            &[
                                &format!("{:.2}", mb),
                                &out_path
                                    .file_name()
                                    .and_then(|s| s.to_str())
                                    .map(str::to_string)
                                    .unwrap_or_else(|| crate::i18n::tr("rust.ui.shrink_tab.t139"))
                                    .to_string(),
                            ],
                        ));
                    }
                    Err(err) => app.show_osd(crate::i18n::tr_fmt(
                        "rust.ui.shrink_tab.t116",
                        &[&err.to_string()],
                    )),
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(super) fn cancel_manual_trim(&mut self, cx: &mut Context<Self>) {
        if let Some(cancel) = self.manual_trim_cancel.take() {
            cancel.cancel();
            self.show_osd(crate::i18n::tr("rust.ui.shrink_tab.t140"));
            cx.notify();
        }
    }

    pub(super) fn start_shrink(&mut self, cx: &mut Context<Self>) {
        if self.shrink_handle.as_ref().is_some_and(|h| h.snapshot().0) {
            return;
        }
        if self.shrink_queue.is_empty() {
            self.status_line = crate::i18n::tr("rust.ui.shrink_tab.t141");
            cx.notify();
            return;
        }
        let fp = self.shrink_ai_fingerprint(self.shrink_queue.first().map(PathBuf::as_path));
        self.ai_plan_session.invalidate_if_stale(&fp);
        self.start_shrink_with(
            self.shrink_queue.clone(),
            self.shrink_options.clone(),
            self.shrink_measured.clone(),
            self.ai_plan_session.accepted_plan.clone(),
            cx,
        );
    }

    pub(super) fn start_shrink_with(
        &mut self,
        inputs: Vec<PathBuf>,
        options: ShrinkUiOptions,
        measured: Option<Arc<MeasuredPlanEntry>>,
        ai_override: Option<vidshrink_core::engine::plan::EncodePlan>,
        cx: &mut Context<Self>,
    ) -> bool {
        if self.shrink_handle.as_ref().is_some_and(|h| h.snapshot().0) {
            return false;
        }
        self.shrink_shell_batch = false;
        let count = inputs.len();
        if let Some(prev) = self.shrink_measure_handle.take() {
            prev.cancel();
            self.shrink_measure_stage = None;
        }
        self.shrink_last_outcome = None;
        self.shrink_last_progress = None;
        self.shrink_last_overshoot = None;
        self.shrink_last_items.clear();
        if let Some(prev) = self.quality_measure_handle.take() {
            prev.cancel();
        }
        self.quality_measure_status = None;
        let log_folder = Some(vidshrink_ffmpeg::diagnostic_log::folder(
            &self.settings_file,
        ));
        self.shrink_handle = Some(ShrinkBatchHandle::start_with_override(
            inputs,
            options,
            measured,
            ai_override,
            log_folder,
        ));
        self.status_line = crate::i18n::tr_fmt("rust.ui.shrink_tab.t117", &[&count.to_string()]);
        cx.notify();
        true
    }

    pub(super) fn cancel_shrink(&mut self, cx: &mut Context<Self>) {
        if let Some(handle) = &self.shrink_handle {
            handle.cancel();
            self.shell_shrink_pending.clear();
            self.status_line = crate::i18n::tr("rust.ui.shrink_tab.t142");
            cx.notify();
        }
    }

    pub(super) fn toggle_pause_shrink(&mut self, cx: &mut Context<Self>) {
        if let Some(handle) = &self.shrink_handle {
            if handle.is_paused() {
                handle.resume();
                self.status_line = crate::i18n::tr("rust.ui.shrink_tab.resumed");
            } else {
                handle.pause();
                self.status_line = crate::i18n::tr("rust.ui.shrink_tab.paused");
            }
            cx.notify();
        }
    }

    pub(super) fn open_compare_panel(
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
                self.status_line =
                    crate::i18n::tr_fmt("rust.ui.shrink_tab.t118", &[&format!("{err}")]);
                cx.notify();
                return;
            }
        };
        let target = output_path.to_string_lossy().to_string();
        if let Err(err) = engine.open_blocking(&target, Duration::from_secs(10)) {
            self.status_line = crate::i18n::tr_fmt("rust.ui.shrink_tab.t119", &[&format!("{err}")]);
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
        self.status_line = crate::i18n::tr("rust.ui.shrink_tab.t143");
        cx.notify();
    }

    pub(super) fn close_compare_panel(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(mut cmp) = self.compare.take() {
            self.focus.release(SurfaceId::Comparison);
            let _ = cmp.engine.pause();
            cmp.surface.clear(window);
        }
        cx.notify();
    }

    pub(super) fn toggle_compare_play(&mut self, cx: &mut Context<Self>) {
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
                self.status_line =
                    crate::i18n::tr_fmt("rust.ui.shrink_tab.t120", &[&format!("{err}")]);
                cx.notify();
                return;
            }
            cmp.playing = true;
        }
        cx.notify();
    }

    pub(super) fn toggle_compare_source(&mut self, cx: &mut Context<Self>) {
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
            self.status_line = crate::i18n::tr_fmt("rust.ui.shrink_tab.t121", &[&format!("{err}")]);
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
            crate::i18n::tr("rust.ui.shrink_tab.t144")
        } else {
            crate::i18n::tr("rust.ui.shrink_tab.t145")
        };
        cx.notify();
    }

    pub(super) fn shrink_ai_fingerprint(&self, input: Option<&Path>) -> String {
        crate::core_bridges::ai_plan_fingerprint(input, &self.shrink_options)
    }

    fn reset_quality_search(&mut self) {
        if let Some(prev) = self.quality_search_handle.take() {
            prev.cancel();
        }
        self.quality_search_status = None;
    }

    fn requested_quality(&self) -> Option<f64> {
        let measured = self.shrink_measured.as_ref()?;
        Some(
            self.quality_search_target
                .unwrap_or(measured.decided.predicted_quality)
                .round()
                .clamp(1.0, 100.0),
        )
    }

    fn step_requested_quality(&mut self, step: f64) {
        if let Some(now) = self.requested_quality() {
            self.reset_quality_search();
            self.quality_search_target = Some((now + step).clamp(1.0, 100.0));
        }
    }

    pub(super) fn start_quality_search(&mut self, cx: &mut Context<Self>) {
        let (Some(cache), Some(measured), Some(requested_quality)) = (
            self.shrink_probe_cache.clone(),
            self.shrink_measured.clone(),
            self.requested_quality(),
        ) else {
            return;
        };
        self.reset_quality_search();
        let mut plan_opts = self.shrink_options.to_plan_options(&cache.info);
        plan_opts.filters.crop = measured.preview.detected_crop;
        let start_mb = plan_opts.target_mb;
        let scratch = self.storage_dir.join("qsearch");
        self.quality_search_handle = Some(QualitySearchHandle::start(
            cache,
            measured,
            plan_opts,
            requested_quality,
            self.ai_plan_session.accepted_plan.is_some(),
            scratch,
        ));
        self.quality_search_status = Some(QualitySearchStatus::Running {
            round: 1,
            target_mb: start_mb,
        });
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(180))
                    .await;
                let keep = this
                    .update(cx, |app, cx| {
                        let status = app.quality_search_handle.as_ref().map(|h| h.snapshot());
                        if let Some(st) = status {
                            let running = matches!(st, QualitySearchStatus::Running { .. });
                            if let QualitySearchStatus::Done { target_mb, .. } = st {
                                app.shrink_options.set_target(target_mb);
                                app.shrink_size_text = format!("{target_mb:.1}");
                                app.settings.shrink_target_mb = target_mb;
                                app.persist_settings();
                                app.refresh_shrink_preview();
                            }
                            app.quality_search_status = Some(st);
                            if !running {
                                app.quality_search_handle = None;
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
        cx.notify();
    }

    pub(super) fn start_short_preview(&mut self, cx: &mut Context<Self>) {
        let (Some(cache), Some(measured)) = (
            self.shrink_probe_cache.clone(),
            self.shrink_measured.clone(),
        ) else {
            return;
        };
        if let Some(prev) = self.short_preview_handle.take() {
            prev.cancel();
        }
        let override_plan = self.ai_plan_session.accepted_plan.clone();
        let start_sec =
            crate::core_bridges::clamp_preview_start(&cache.info, self.short_preview_start_sec);
        self.short_preview_start_sec = start_sec;
        self.short_preview_handle = Some(ShortPreviewHandle::start(
            cache,
            measured,
            override_plan,
            start_sec,
        ));
        self.short_preview_status = ShortPreviewStatus::Running;
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(120))
                    .await;
                let keep = this
                    .update(cx, |app, cx| {
                        let status = app.short_preview_handle.as_ref().map(|h| h.snapshot());
                        if let Some(st) = status {
                            let running = matches!(st, ShortPreviewStatus::Running);
                            if let ShortPreviewStatus::Ready(ref ready) = st {
                                let src = ready.clip.source().to_path_buf();
                                let enc = ready.clip.encoded().to_path_buf();
                                let in_mb = std::fs::metadata(&src)
                                    .map(|m| vidshrink_core::engine::retry::megabytes(m.len()))
                                    .unwrap_or(0.0);
                                let out_mb = std::fs::metadata(&enc)
                                    .map(|m| vidshrink_core::engine::retry::megabytes(m.len()))
                                    .unwrap_or(0.0);
                                app.short_preview_clip = Some(Arc::clone(&ready.clip));
                                app.open_compare_panel(src, enc, in_mb, out_mb, cx);
                            }
                            app.short_preview_status = st;
                            if !running {
                                app.short_preview_handle = None;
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
        cx.notify();
    }

    pub(super) fn start_output_quality_measure(
        &mut self,
        reference: PathBuf,
        encoded: PathBuf,
        cx: &mut Context<Self>,
    ) {
        if let Some(prev) = self.quality_measure_handle.take() {
            prev.cancel();
        }
        self.quality_measure_handle = Some(QualityMeasureHandle::start(reference, encoded));
        self.quality_measure_status = Some(QualityMeasureStatus::Running(0.0));
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(150))
                    .await;
                let keep = this
                    .update(cx, |app, cx| {
                        let status = app.quality_measure_handle.as_ref().map(|h| h.snapshot());
                        if let Some(st) = status {
                            let running = matches!(st, QualityMeasureStatus::Running(_));
                            app.quality_measure_status = Some(st);
                            if !running {
                                app.quality_measure_handle = None;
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
        cx.notify();
    }

    pub(super) fn copy_ai_plan_prompt(&mut self, cx: &mut Context<Self>) {
        let (Some(cache), Some(measured)) = (&self.shrink_probe_cache, &self.shrink_measured)
        else {
            self.ai_plan_session.status_message = Some(crate::i18n::tr("main.ai.load-first"));
            cx.notify();
            return;
        };
        let opts = self.shrink_options.to_plan_options(&cache.info);
        let text = AiPlanSession::build_prompt(&cache.info, &measured.decided.plan, &opts);
        cx.write_to_clipboard(ClipboardItem::new_string(text));
        self.ai_plan_session.status_message = Some(crate::i18n::tr("main.ai.prompt-copied"));
        cx.notify();
    }

    pub(super) fn paste_ai_plan_json(&mut self, cx: &mut Context<Self>) {
        let (Some(cache), Some(measured)) = (
            self.shrink_probe_cache.clone(),
            self.shrink_measured.clone(),
        ) else {
            self.ai_plan_session.status_message = Some(crate::i18n::tr("main.ai.load-first"));
            cx.notify();
            return;
        };
        let Some(raw) = cx.read_from_clipboard().and_then(|c| c.text()) else {
            self.ai_plan_session.status_message = Some(crate::i18n::tr("main.ai.clipboard-failed"));
            cx.notify();
            return;
        };
        let opts = self.shrink_options.to_plan_options(&cache.info);
        let fp = self.shrink_ai_fingerprint(Some(&cache.input_path));
        self.ai_plan_session
            .evaluate_paste(&raw, &cache.info, &measured.decided.plan, &opts, fp);
        cx.notify();
    }

    pub(super) fn render_shrink_tab(&mut self, cx: &mut Context<Self>) -> AnyElement {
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
            let active = self.shrink_options.size_capped
                && (self.shrink_options.target_mb - preset).abs() < 0.01;
            let id = SharedString::from(format!("shrink-preset-{preset:.0}"));
            target_row = target_row.child(
                div()
                    .id(id)
                    .role(Role::Button)
                    .aria_label(label)
                    .aria_selected(active)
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
                            this.shrink_options.set_target(preset);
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
                        this.shrink_options
                            .set_target(this.shrink_options.target_mb + delta);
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
            let codec_label = codec.label();
            codec_row = codec_row.child(
                div()
                    .id(id)
                    .role(Role::Button)
                    .aria_label(SharedString::from(codec_label.clone()))
                    .aria_selected(active)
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
                    Intent::Sharing => crate::i18n::tr("rust.ui.shrink_tab.t146"),
                    Intent::Archive => crate::i18n::tr("rust.ui.shrink_tab.t147"),
                    Intent::SocialMedia => crate::i18n::tr("rust.ui.shrink_tab.t148"),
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
                    SpeedMode::Quality => crate::i18n::tr("rust.ui.shrink_tab.t149"),
                    SpeedMode::Fast => crate::i18n::tr("rust.ui.shrink_tab.t150"),
                },
                false,
                cx.listener(|this, _, _, cx| {
                    this.set_fast_mode(this.shrink_options.speed_mode == SpeedMode::Quality);
                    cx.notify();
                }),
            ))
            .child(action_button(
                "opt-encpath",
                match o.encoder_path {
                    EncoderPathOverride::Auto => "Yol: Oto".to_string(),
                    EncoderPathOverride::Software => crate::i18n::tr("rust.ui.shrink_tab.t151"),
                    EncoderPathOverride::Hardware => crate::i18n::tr("rust.ui.shrink_tab.t152"),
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
                    FillPolicy::FillTarget => crate::i18n::tr("rust.ui.shrink_tab.fill_target"),
                    FillPolicy::QualityCeiling => {
                        crate::i18n::tr("rust.ui.shrink_tab.fill_ceiling")
                    }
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
                "opt-audio-kbps",
                match o.locked_audio_kbps {
                    None => crate::i18n::tr("rust.ui.shrink.audio_kbps_auto"),
                    Some(kbps) => {
                        crate::i18n::tr_fmt("rust.ui.shrink.audio_kbps_val", &[&kbps.to_string()])
                    }
                },
                o.locked_audio_kbps.is_some(),
                cx.listener(|this, _, _, cx| {
                    this.shrink_options.locked_audio_kbps =
                        match this.shrink_options.locked_audio_kbps {
                            None => Some(AUDIO_KBPS_STEPS[0]),
                            Some(cur) => AUDIO_KBPS_STEPS
                                .iter()
                                .position(|&v| v == cur)
                                .and_then(|i| AUDIO_KBPS_STEPS.get(i + 1).copied()),
                        };
                    this.settings.shrink_audio_kbps = this.shrink_options.locked_audio_kbps;
                    this.persist_settings();
                    this.refresh_shrink_preview();
                    cx.notify();
                }),
            ))
            .child(action_button(
                "opt-fixed-res",
                match o.fixed_resolution {
                    None => crate::i18n::tr("rust.ui.shrink.fixed_res_auto"),
                    Some(edge) => {
                        crate::i18n::tr_fmt("rust.ui.shrink.fixed_res_val", &[&edge.to_string()])
                    }
                },
                o.fixed_resolution.is_some(),
                cx.listener(|this, _, _, cx| {
                    this.shrink_options.fixed_resolution =
                        match this.shrink_options.fixed_resolution {
                            None => Some(FIXED_RES_STEPS[0]),
                            Some(cur) => FIXED_RES_STEPS
                                .iter()
                                .position(|&v| v == cur)
                                .and_then(|i| FIXED_RES_STEPS.get(i + 1).copied()),
                        };
                    if this.shrink_options.fixed_resolution.is_some() {
                        this.shrink_options.allow_resolution_drop = false;
                    }
                    this.refresh_shrink_preview();
                    cx.notify();
                }),
            ))
            .child(action_button(
                "opt-res-drop",
                if o.allow_resolution_drop {
                    crate::i18n::tr("rust.ui.shrink_tab.t153")
                } else {
                    crate::i18n::tr("rust.ui.shrink_tab.t154")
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
                    crate::i18n::tr("rust.ui.shrink_tab.t155")
                } else {
                    "FPS Sabit".to_string()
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
                    crate::i18n::tr("rust.ui.shrink_tab.t156")
                } else {
                    crate::i18n::tr("rust.ui.shrink_tab.t157")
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
                    crate::i18n::tr("rust.ui.shrink_tab.t158")
                } else {
                    crate::i18n::tr("rust.ui.shrink_tab.t159")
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
                    TransposeMode::None => crate::i18n::tr("rust.ui.shrink_tab.t160"),
                    TransposeMode::Clockwise => crate::i18n::tr("rust.ui.shrink_tab.t161"),
                    TransposeMode::CounterClockwise => crate::i18n::tr("rust.ui.shrink_tab.t162"),
                    TransposeMode::UpsideDown => crate::i18n::tr("rust.ui.shrink_tab.t163"),
                    TransposeMode::FlipHorizontal => crate::i18n::tr("rust.ui.shrink_tab.t164"),
                    TransposeMode::FlipVertical => crate::i18n::tr("rust.ui.shrink_tab.t165"),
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
                    DenoiseFilter::Off => crate::i18n::tr("rust.ui.shrink_tab.t166"),
                    DenoiseFilter::Hqdn3d => crate::i18n::tr("rust.ui.shrink_tab.t167"),
                    DenoiseFilter::NlMeans => crate::i18n::tr("rust.ui.shrink_tab.t168"),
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
                    SharpenMode::Off => "Keskinlik: Yok".to_string(),
                    SharpenMode::Light => "Keskinlik: Hafif".to_string(),
                    SharpenMode::Medium => "Keskinlik: Orta".to_string(),
                    SharpenMode::Strong => crate::i18n::tr("rust.ui.shrink_tab.t169"),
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
                    DeinterlaceMode::Auto => crate::i18n::tr("rust.ui.shrink_tab.t170"),
                    DeinterlaceMode::Off => crate::i18n::tr("rust.ui.shrink_tab.t171"),
                    DeinterlaceMode::On => crate::i18n::tr("rust.ui.shrink_tab.t172"),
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
                crate::i18n::tr("rust.ui.shrink_tab.t173"),
                false,
                cx.listener(|this, _, _, cx| {
                    if let (Some(a), Some(b)) = (this.ab_loop_a, this.ab_loop_b)
                        && b > a + 0.1
                    {
                        this.shrink_options.trim_start_sec = Some(a);
                        this.shrink_options.trim_end_sec = Some(b);
                        this.refresh_shrink_preview();
                        this.show_osd(crate::i18n::tr_fmt(
                            "rust.ui.shrink_tab.t122",
                            &[
                                &format_seconds(a).to_string(),
                                &format_seconds(b).to_string(),
                            ],
                        ));
                    } else {
                        this.show_osd(crate::i18n::tr("rust.ui.shrink_tab.t174"));
                    }
                    cx.notify();
                }),
            ))
            .children(
                (o.trim_start_sec.is_some() || o.trim_end_sec.is_some()).then(|| {
                    action_button(
                        "flt-ab-clear",
                        crate::i18n::tr("rust.ui.shrink_tab.t175"),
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
                    crate::i18n::tr("rust.ui.shrink_tab.t176")
                } else {
                    crate::i18n::tr("rust.ui.shrink_tab.t177")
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
                    crate::i18n::tr("rust.ui.shrink_tab.t178")
                } else {
                    crate::i18n::tr("rust.ui.shrink_tab.t179")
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
                    EncodePriority::Normal => crate::i18n::tr("rust.ui.shrink_tab.t180"),
                    EncodePriority::BelowNormal => crate::i18n::tr("rust.ui.shrink_tab.t181"),
                    EncodePriority::Low => crate::i18n::tr("rust.ui.shrink_tab.t182"),
                    EncodePriority::AboveNormal => crate::i18n::tr("rust.ui.shrink_tab.t183"),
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
                    crate::i18n::tr("rust.ui.shrink_tab.t184")
                } else {
                    crate::i18n::tr("rust.ui.shrink_tab.t185")
                },
                false,
                cx.listener(|this, _, _, cx| this.pick_shrink_output_dir(cx)),
            ))
            .children(o.output_dir.is_some().then(|| {
                action_button(
                    "flt-outdir-reset",
                    crate::i18n::tr("rust.ui.shrink_tab.t186"),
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
                    .child(SharedString::from(crate::i18n::tr_fmt(
                        "rust.ui.shrink_tab.t123",
                        &[&stage.to_string()],
                    )))
                    .child(action_button(
                        "btn-measure-cancel",
                        crate::i18n::tr("rust.ui.shrink_tab.t187"),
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
                    crate::i18n::tr_fmt(
                        "rust.ui.shrink_tab.t124",
                        &[&format!("{}", pv.scene_count)],
                    )
                } else {
                    crate::i18n::tr_fmt(
                        "rust.ui.shrink_tab.t125",
                        &[&format!("{}", pv.scene_count)],
                    )
                }
            } else {
                crate::i18n::tr("rust.ui.shrink_tab.t188")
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
                .child(SharedString::from(crate::i18n::tr_fmt(
                    "rust.ui.shrink_tab.t126",
                    &[
                        &pv.regime_label.to_string(),
                        &measure_tag.to_string(),
                        &pv.source_codec.to_string(),
                        &format!("{}", pv.source_width),
                        &format!("{}", pv.source_height),
                        &format!("{:.1}", pv.source_fps),
                        &format_seconds(pv.source_duration).to_string(),
                        &format!("{:.2}", pv.source_mb),
                        &pv.plan_codec.to_string(),
                        &pv.plan_mode.to_string(),
                        &format!("{}", pv.plan_width),
                        &format!("{}", pv.plan_height),
                        &format!("{:.1}", pv.plan_fps),
                        &format!("{}", pv.video_bitrate_k),
                        &format!("{}", pv.audio_bitrate_k),
                        &format!("{:.0}", pv.predicted_quality),
                    ],
                )));
            if let Some(crop) = pv.detected_crop {
                box_el = box_el.child(div().text_color(pal.renk_1.to_hsla()).child(
                    SharedString::from(crate::i18n::tr_fmt(
                        "rust.ui.shrink_tab.t127",
                        &[&format!("{crop}")],
                    )),
                ));
            }
            if let (Some(a), Some(b)) = (o.trim_start_sec, o.trim_end_sec) {
                box_el = box_el.child(div().text_color(pal.renk_1.to_hsla()).child(
                    SharedString::from(crate::i18n::tr_fmt(
                        "rust.ui.shrink_tab.t128",
                        &[
                            &format_seconds(a).to_string(),
                            &format_seconds(b).to_string(),
                        ],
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
                    .child(SharedString::from(crate::i18n::tr_fmt(
                        "rust.ui.shrink_tab.t129",
                        &[&err.to_string()],
                    )))
            })
        };

        let mut queue_block = div().flex().flex_col().gap(px(tema::SPACE_1));
        if self.shrink_queue.is_empty() && !self.shrink_shell_batch {
            queue_block = queue_block.child(
                div()
                    .text_size(sp(tema::FONT_SIZE_1 - 2.0))
                    .text_color(pal.text_muted.to_hsla())
                    .child(crate::i18n::tr("rust.ui.shrink_tab.t189")),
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
                            crate::i18n::tr("rust.ui.shrink_tab.t190"),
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
                                .role(Role::Button)
                                .aria_label(crate::i18n::tr("player.list.item.remove"))
                                .cursor_pointer()
                                .px(px(tema::SPACE_2))
                                .text_color(pal.text_muted.to_hsla())
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.remove_shrink_queue_item(idx, cx);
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
                    TrimSide::End => crate::i18n::tr_fmt(
                        "rust.ui.shrink_tab.t130",
                        &[&format_seconds(tp.kept_seconds()).to_string()],
                    ),
                    TrimSide::Start => crate::i18n::tr_fmt(
                        "rust.ui.shrink_tab.t131",
                        &[&format_seconds(tp.kept_seconds()).to_string()],
                    ),
                    TrimSide::Both => crate::i18n::tr_fmt(
                        "rust.ui.shrink_tab.t132",
                        &[&format_seconds(tp.kept_seconds()).to_string()],
                    ),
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
                    crate::i18n::tr("rust.ui.shrink_tab.t191"),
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
                    crate::i18n::tr("rust.ui.shrink_tab.t192"),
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
                        .child(SharedString::from(crate::i18n::tr_fmt(
                            "rust.ui.shrink_tab.t133",
                            &[
                                &ov.file_name.to_string(),
                                &format!("{}", ov.attempt),
                                &format!("{}", ov.max_attempts),
                                &format!("{:.2}", ov.actual_mb),
                                &format!("{:.2}", ov.target_mb),
                            ],
                        ))),
                )
                .child(btns)
        });

        let outcome_block = outcome
            .filter(|res| !matches!(res.status, ShrinkStatus::Pending | ShrinkStatus::Running))
            .map(|res| {
                let summary = if let Some(path) = &res.output_path {
                    crate::i18n::tr_fmt(
                        "rust.ui.shrink_tab.t134",
                        &[
                            &res.status.label(),
                            &format!("{:.2}", res.input_mb),
                            &format!("{:.2}", res.output_mb),
                            &format!("{:.1}", res.target_mb),
                            &format!("{}", path.display()),
                        ],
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
                    let p_qual_src = src_path.clone();
                    let p_qual_out = out_path.clone();
                    let p_trim = out_path;
                    let target_mb = res.target_mb;
                    let show_trim = res.status == ShrinkStatus::CeilingExceeded;
                    let in_mb = res.input_mb;
                    let out_mb = res.output_mb;
                    let qual_running = matches!(
                        self.quality_measure_status,
                        Some(QualityMeasureStatus::Running(_))
                    );
                    let mut action_row = div()
                        .flex()
                        .flex_row()
                        .flex_wrap()
                        .gap(px(tema::SPACE_2))
                        .child(action_button(
                            "btn-shrink-open-player",
                            crate::i18n::tr("rust.ui.shrink_tab.t193"),
                            false,
                            cx.listener(move |this, _, _, cx| {
                                this.pause_compare_internal();
                                this.open_media_path(p_open.clone(), true, cx);
                            }),
                        ))
                        .child(action_button(
                            "btn-shrink-compare",
                            crate::i18n::tr("rust.ui.shrink_tab.t194"),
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
                        ))
                        .child(if qual_running {
                            action_button(
                                "btn-shrink-quality-cancel",
                                crate::i18n::tr("rust.ui.quality.cancel"),
                                false,
                                cx.listener(|this, _, _, cx| {
                                    if let Some(h) = this.quality_measure_handle.take() {
                                        h.cancel();
                                    }
                                    this.quality_measure_status =
                                        Some(QualityMeasureStatus::Canceled);
                                    cx.notify();
                                }),
                            )
                        } else {
                            action_button(
                                "btn-shrink-quality",
                                crate::i18n::tr("rust.ui.quality.measure_btn"),
                                false,
                                cx.listener(move |this, _, _, cx| {
                                    this.start_output_quality_measure(
                                        p_qual_src.clone(),
                                        p_qual_out.clone(),
                                        cx,
                                    );
                                }),
                            )
                        });
                    if show_trim {
                        if self.manual_trim_cancel.is_some() {
                            action_row = action_row.child(action_button(
                                "btn-shrink-trim-cancel",
                                crate::i18n::tr("rust.ui.shrink_tab.t195"),
                                true,
                                cx.listener(|this, _, _, cx| this.cancel_manual_trim(cx)),
                            ));
                        } else {
                            action_row = action_row.child(action_button(
                                "btn-shrink-manual-trim",
                                crate::i18n::tr("rust.ui.shrink_tab.t196"),
                                false,
                                cx.listener(move |this, _, _, cx| {
                                    this.run_manual_trim(p_trim.clone(), target_mb, cx);
                                }),
                            ));
                        }
                    }
                    box_el = box_el.child(action_row);
                    if let Some(ref q_st) = self.quality_measure_status {
                        let q_text = match q_st {
                            QualityMeasureStatus::Running(frac) => crate::i18n::tr_fmt(
                                "rust.ui.quality.measuring",
                                &[&format!("{:.0}", frac * 100.0)],
                            ),
                            QualityMeasureStatus::Done(Some(q)) => {
                                crate::core_bridges::format_output_quality(*q)
                            }
                            QualityMeasureStatus::Done(None) => {
                                crate::i18n::tr("rust.ui.quality.unavailable")
                            }
                            QualityMeasureStatus::Canceled => {
                                crate::i18n::tr("rust.ui.shrink.canceled_dot")
                            }
                            QualityMeasureStatus::Failed(err) => err.clone(),
                        };
                        box_el = box_el.child(
                            div()
                                .text_size(sp(tema::FONT_SIZE_1 - 2.0))
                                .text_color(pal.renk_1.to_hsla())
                                .child(SharedString::from(q_text)),
                        );
                    }
                }
                box_el
            });

        let watch_block = (self.shrink_watch_handle.is_some()
            || self.shrink_watch_folder.is_some()
            || self.shrink_watch_notice.is_some())
        .then(|| {
            let watching = self.shrink_watch_handle.is_some();
            let folder_text = if let Some(ref handle) = self.shrink_watch_handle {
                crate::i18n::tr_fmt("rust.ui.watch.active", &[&handle.short_folder()])
            } else if let Some(ref dir) = self.shrink_watch_folder {
                crate::i18n::tr_fmt("rust.ui.watch.stopped", &[&shorten_watch_folder(dir)])
            } else {
                String::new()
            };
            let restart_dir = self.shrink_watch_folder.clone();
            let mut box_el = div()
                .p(px(tema::SPACE_2))
                .rounded(px(tema::RADIUS))
                .bg(pal.surface.to_hsla())
                .border_1()
                .border_color(if watching {
                    pal.renk_1.to_hsla()
                } else {
                    pal.border_decorative.to_hsla()
                })
                .flex()
                .flex_col()
                .gap(px(tema::SPACE_1));
            if !folder_text.is_empty() {
                let mut bar = div()
                    .flex()
                    .flex_row()
                    .flex_wrap()
                    .justify_between()
                    .items_center()
                    .gap(px(tema::SPACE_2))
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.0))
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .text_ellipsis()
                            .text_size(sp(tema::FONT_SIZE_1 - 2.0))
                            .text_color(if watching {
                                pal.renk_1.to_hsla()
                            } else {
                                pal.text_muted.to_hsla()
                            })
                            .child(SharedString::from(folder_text)),
                    );
                let mut btns = div().flex().flex_row().gap(px(tema::SPACE_1));
                if watching {
                    btns = btns.child(action_button(
                        "btn-watch-stop-bar",
                        crate::i18n::tr("rust.ui.watch.stop"),
                        true,
                        cx.listener(|this, _, _, cx| this.stop_shrink_watch(cx)),
                    ));
                } else if let Some(dir) = restart_dir {
                    btns = btns.child(action_button(
                        "btn-watch-start-bar",
                        crate::i18n::tr("rust.ui.watch.start"),
                        false,
                        cx.listener(move |this, _, _, cx| {
                            this.start_shrink_watch(dir.clone(), cx);
                        }),
                    ));
                }
                btns = btns.child(action_button(
                    "btn-watch-change-bar",
                    crate::i18n::tr("rust.ui.watch.change"),
                    false,
                    cx.listener(|this, _, _, cx| this.pick_shrink_watch_folder(cx)),
                ));
                bar = bar.child(btns);
                box_el = box_el.child(bar);
            }
            if let Some(ref notice) = self.shrink_watch_notice {
                box_el = box_el.child(
                    div()
                        .text_size(sp(tema::FONT_SIZE_1 - 2.0))
                        .text_color(pal.text_body.to_hsla())
                        .child(SharedString::from(notice.clone())),
                );
            }
            box_el
        });

        let mut user_chips_row = div()
            .flex()
            .flex_row()
            .flex_wrap()
            .items_center()
            .gap(px(tema::SPACE_1));
        for (idx, preset) in self.user_presets.iter().enumerate() {
            let label = preset.name.clone().unwrap_or_else(|| preset.id.clone());
            let preset_apply = preset.clone();
            let preset_del = preset.clone();
            let apply_id = SharedString::from(format!("shrink-user-preset-{idx}"));
            let del_id = SharedString::from(format!("shrink-user-preset-del-{idx}"));
            user_chips_row = user_chips_row.child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .rounded(px(tema::RADIUS))
                    .bg(pal.surface.to_hsla())
                    .border_1()
                    .border_color(pal.border_decorative.to_hsla())
                    .child(
                        div()
                            .id(apply_id)
                            .role(Role::Button)
                            .aria_label(SharedString::from(label.clone()))
                            .cursor_pointer()
                            .px(px(tema::SPACE_2))
                            .py(px(tema::SPACE_1 * 0.5))
                            .text_size(sp(tema::FONT_SIZE_1 - 2.0))
                            .text_color(pal.text_body.to_hsla())
                            .on_click(cx.listener(move |this, _, _, cx| {
                                if !running {
                                    this.apply_shrink_user_preset(preset_apply.clone(), cx);
                                }
                            }))
                            .child(SharedString::from(label.clone())),
                    )
                    .child(
                        div()
                            .id(del_id)
                            .role(Role::Button)
                            .aria_label(SharedString::from(crate::i18n::tr_fmt(
                                "main.preset.delete.name",
                                &[&label],
                            )))
                            .cursor_pointer()
                            .px(px(tema::SPACE_1 + 2.0))
                            .py(px(tema::SPACE_1 * 0.5))
                            .text_size(sp(tema::FONT_SIZE_1 - 2.0))
                            .text_color(pal.text_muted.to_hsla())
                            .on_click(cx.listener(move |this, _, _, cx| {
                                if !running {
                                    this.delete_shrink_user_preset(preset_del.clone(), cx);
                                }
                            }))
                            .child("×"),
                    ),
            );
        }

        let mut presets_block = div().flex().flex_col().gap(px(tema::SPACE_1)).child(
            div()
                .flex()
                .flex_row()
                .flex_wrap()
                .items_center()
                .gap(px(tema::SPACE_2))
                .child(
                    div()
                        .text_size(sp(tema::FONT_SIZE_1 - 2.0))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(pal.text_label.to_hsla())
                        .child(crate::i18n::tr("rust.ui.preset.section")),
                )
                .child(
                    div()
                        .id("shrink-preset-name-input")
                        .role(Role::TextInput)
                        .aria_label(crate::i18n::tr("main.preset.name.label"))
                        .cursor_pointer()
                        .min_w(px(140.0))
                        .px(px(tema::SPACE_2))
                        .py(px(tema::SPACE_1 * 0.5))
                        .rounded(px(tema::RADIUS))
                        .bg(pal.surface.to_hsla())
                        .border_1()
                        .border_color(if self.shrink_preset_name_editing {
                            pal.renk_1.to_hsla()
                        } else {
                            pal.border_decorative.to_hsla()
                        })
                        .text_size(sp(tema::FONT_SIZE_1 - 2.0))
                        .text_color(
                            if self.shrink_preset_name_text.is_empty()
                                && !self.shrink_preset_name_editing
                            {
                                pal.text_muted.to_hsla()
                            } else {
                                pal.text_body.to_hsla()
                            },
                        )
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.shrink_size_editing = false;
                            this.shrink_preset_name_editing = true;
                            cx.notify();
                        }))
                        .child(SharedString::from(if self.shrink_preset_name_editing {
                            format!("{}|", self.shrink_preset_name_text)
                        } else if !self.shrink_preset_name_text.is_empty() {
                            self.shrink_preset_name_text.clone()
                        } else {
                            crate::i18n::tr("rust.ui.preset.save_placeholder")
                        })),
                )
                .child(action_button(
                    "btn-preset-save",
                    crate::i18n::tr("main.preset.save"),
                    false,
                    cx.listener(|this, _, _, cx| {
                        let name = this.shrink_preset_name_text.clone();
                        this.save_shrink_user_preset(&name, cx);
                    }),
                ))
                .child(action_button(
                    "btn-preset-import",
                    crate::i18n::tr("main.preset.import"),
                    false,
                    cx.listener(|this, _, _, cx| this.pick_import_user_presets(cx)),
                ))
                .child(action_button(
                    "btn-preset-export",
                    crate::i18n::tr("main.preset.export"),
                    false,
                    cx.listener(|this, _, _, cx| this.pick_export_user_presets(cx)),
                )),
        );

        if !self.user_presets.is_empty() {
            presets_block = presets_block.child(user_chips_row);
        }

        if let Some(ref deleted) = self.shrink_deleted_preset {
            let del_name = deleted.name.clone().unwrap_or_else(|| deleted.id.clone());
            presets_block = presets_block.child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(tema::SPACE_2))
                    .text_size(sp(tema::FONT_SIZE_1 - 2.0))
                    .text_color(pal.text_muted.to_hsla())
                    .child(SharedString::from(crate::i18n::tr_fmt(
                        "main.preset.deleted",
                        &[&del_name],
                    )))
                    .child(action_button(
                        "btn-preset-undo",
                        crate::i18n::tr("main.preset.undo"),
                        false,
                        cx.listener(|this, _, _, cx| this.undo_delete_shrink_user_preset(cx)),
                    )),
            );
        }

        if let Some(ref notice) = self.shrink_preset_notice {
            presets_block = presets_block.child(
                div()
                    .p(px(tema::SPACE_2))
                    .rounded(px(tema::RADIUS))
                    .bg(pal.surface.to_hsla())
                    .border_1()
                    .border_color(pal.border_decorative.to_hsla())
                    .flex()
                    .flex_row()
                    .justify_between()
                    .items_start()
                    .gap(px(tema::SPACE_2))
                    .child(
                        div()
                            .flex_1()
                            .text_size(sp(tema::FONT_SIZE_1 - 2.0))
                            .text_color(pal.text_body.to_hsla())
                            .child(SharedString::from(notice.clone())),
                    )
                    .child(
                        div()
                            .id("btn-preset-notice-dismiss")
                            .role(Role::Button)
                            .aria_label(crate::i18n::tr("rust.ui.recorder.dismiss"))
                            .cursor_pointer()
                            .px(px(tema::SPACE_1))
                            .text_size(sp(tema::FONT_SIZE_1 - 2.0))
                            .text_color(pal.text_muted.to_hsla())
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.shrink_preset_notice = None;
                                cx.notify();
                            }))
                            .child("×"),
                    ),
            );
        }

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
                    .flex_wrap()
                    .justify_between()
                    .items_center()
                    .gap(px(tema::SPACE_2))
                    .child(
                        div()
                            .text_size(sp(tema::FONT_SIZE_3))
                            .font_weight(FontWeight::BOLD)
                            .text_color(pal.renk_1.to_hsla())
                            .child(crate::i18n::tr("rust.ui.shrink_tab.t197")),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .flex_wrap()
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
                                "btn-shrink-watch",
                                if self.shrink_watch_handle.is_some() {
                                    crate::i18n::tr("rust.ui.watch.stop")
                                } else {
                                    crate::i18n::tr("rust.ui.watch.pick")
                                },
                                self.shrink_watch_handle.is_some(),
                                cx.listener(|this, _, _, cx| {
                                    if this.shrink_watch_handle.is_some() {
                                        this.stop_shrink_watch(cx);
                                    } else {
                                        this.pick_shrink_watch_folder(cx);
                                    }
                                }),
                            ))
                            .child(action_button(
                                "btn-shrink-clear",
                                crate::i18n::tr("rust.ui.shrink_tab.t198"),
                                false,
                                cx.listener(|this, _, _, cx| {
                                    if !this.shrink_handle.as_ref().is_some_and(|h| h.snapshot().0)
                                    {
                                        this.shrink_queue.clear();
                                        this.shrink_shell_batch = false;
                                        this.shrink_last_items.clear();
                                        this.reset_quality_search();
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
            .when_some(watch_block, |el, block| el.child(block))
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
                                    .child(SharedString::from(
                                        if self.shrink_options.size_capped {
                                            crate::i18n::tr_fmt(
                                                "main.derivation.size",
                                                &[&format!("{:.1}", self.shrink_options.target_mb)],
                                            )
                                        } else {
                                            crate::i18n::tr("main.derivation.no-cap")
                                        },
                                    )),
                            )
                            .child(
                                div()
                                    .id("shrink-size-input")
                                    .role(Role::TextInput)
                                    .aria_label(crate::i18n::tr("rust.ui.shrink_tab.t199"))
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
                                        this.shrink_preset_name_editing = false;
                                        this.shrink_size_editing = true;
                                        this.shrink_size_text =
                                            format!("{:.0}", this.shrink_options.target_mb);
                                        cx.notify();
                                    }))
                                    .child(SharedString::from(if self.shrink_size_editing {
                                        format!("{}|", self.shrink_size_text)
                                    } else {
                                        crate::i18n::tr("rust.ui.shrink_tab.t200")
                                    })),
                            ),
                    )
                    .child(target_row)
                    .child(presets_block),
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
                        crate::i18n::tr("rust.ui.shrink_tab.t201")
                    } else {
                        crate::i18n::tr("rust.ui.shrink_tab.t202")
                    },
                    true,
                    cx.listener(|this, _, _, cx| this.start_shrink(cx)),
                ))
                .when(running, |row| {
                    let is_paused = self
                        .shrink_handle
                        .as_ref()
                        .is_some_and(ShrinkBatchHandle::is_paused);
                    row.child(action_button(
                        "btn-shrink-pause",
                        if is_paused {
                            crate::i18n::tr("rust.ui.shrink_tab.resume")
                        } else {
                            crate::i18n::tr("rust.ui.shrink_tab.pause")
                        },
                        is_paused,
                        cx.listener(|this, _, _, cx| this.toggle_pause_shrink(cx)),
                    ))
                })
                .child(action_button(
                    "btn-shrink-cancel",
                    crate::i18n::tr("rust.ui.shrink_tab.t203"),
                    false,
                    cx.listener(|this, _, _, cx| this.cancel_shrink(cx)),
                ))
                .child(action_button(
                    "btn-shrink-keep-dates",
                    crate::i18n::tr("settings-tab.keep-dates.label"),
                    self.shrink_options.keep_source_dates,
                    cx.listener(|this, _, _, cx| {
                        this.shrink_options.keep_source_dates =
                            !this.shrink_options.keep_source_dates;
                        this.settings.keep_source_dates = this.shrink_options.keep_source_dates;
                        this.persist_settings();
                        cx.notify();
                    }),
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

        if self.shrink_measured.is_some() {
            let preview_running = matches!(self.short_preview_status, ShortPreviewStatus::Running);
            let mut preview_bar = div()
                .p(px(tema::SPACE_2))
                .rounded(px(tema::RADIUS))
                .bg(pal.surface.to_hsla())
                .border_1()
                .border_color(pal.border_default.to_hsla())
                .flex()
                .flex_col()
                .gap(px(tema::SPACE_1))
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .flex_wrap()
                        .items_center()
                        .gap(px(tema::SPACE_2))
                        .child(action_button(
                            "btn-short-prev-dec",
                            "-5s",
                            false,
                            cx.listener(|this, _, _, cx| {
                                this.short_preview_start_sec =
                                    (this.short_preview_start_sec - 5.0).max(0.0);
                                cx.notify();
                            }),
                        ))
                        .child(
                            div()
                                .text_size(sp(tema::FONT_SIZE_1 - 2.0))
                                .text_color(pal.text_body.to_hsla())
                                .child(SharedString::from(crate::i18n::tr_fmt(
                                    "rust.ui.preview.short_at",
                                    &[&format!("{:.0}", self.short_preview_start_sec)],
                                ))),
                        )
                        .child(action_button(
                            "btn-short-prev-inc",
                            "+5s",
                            false,
                            cx.listener(|this, _, _, cx| {
                                let max_s = this
                                    .shrink_probe_cache
                                    .as_ref()
                                    .map(|c| c.info.duration_seconds)
                                    .unwrap_or(0.0);
                                this.short_preview_start_sec =
                                    (this.short_preview_start_sec + 5.0).min(max_s.max(0.0));
                                cx.notify();
                            }),
                        ))
                        .child(if preview_running {
                            action_button(
                                "btn-short-prev-cancel",
                                crate::i18n::tr("rust.ui.preview.short_cancel"),
                                false,
                                cx.listener(|this, _, _, cx| {
                                    if let Some(h) = this.short_preview_handle.take() {
                                        h.cancel();
                                    }
                                    this.short_preview_status = ShortPreviewStatus::Canceled;
                                    cx.notify();
                                }),
                            )
                        } else {
                            action_button(
                                "btn-short-prev-run",
                                crate::i18n::tr("rust.ui.preview.short_run"),
                                false,
                                cx.listener(|this, _, _, cx| this.start_short_preview(cx)),
                            )
                        }),
                );
            match &self.short_preview_status {
                ShortPreviewStatus::Running => {
                    preview_bar = preview_bar.child(
                        div()
                            .text_size(sp(tema::FONT_SIZE_1 - 2.0))
                            .text_color(pal.text_muted.to_hsla())
                            .child(crate::i18n::tr("rust.ui.preview.short_running")),
                    );
                }
                ShortPreviewStatus::Ready(ready) => {
                    for note in &ready.notes {
                        preview_bar = preview_bar.child(
                            div()
                                .text_size(sp(tema::FONT_SIZE_1 - 2.0))
                                .text_color(pal.renk_1.to_hsla())
                                .child(SharedString::from(note.clone())),
                        );
                    }
                }
                ShortPreviewStatus::Failed(err) => {
                    preview_bar = preview_bar.child(
                        div()
                            .text_size(sp(tema::FONT_SIZE_1 - 2.0))
                            .text_color(pal.renk_1.to_hsla())
                            .child(SharedString::from(err.clone())),
                    );
                }
                _ => {}
            }
            card = card.child(preview_bar);

            let qsearch_running = matches!(
                self.quality_search_status,
                Some(QualitySearchStatus::Running { .. })
            );
            let mut qsearch_box = div()
                .p(px(tema::SPACE_2))
                .rounded(px(tema::RADIUS))
                .bg(pal.surface.to_hsla())
                .border_1()
                .border_color(pal.border_default.to_hsla())
                .flex()
                .flex_row()
                .flex_wrap()
                .items_center()
                .gap(px(tema::SPACE_2))
                .child(if qsearch_running {
                    action_button(
                        "btn-qsearch-cancel",
                        crate::i18n::tr("rust.ui.qsearch.cancel"),
                        false,
                        cx.listener(|this, _, _, cx| {
                            if let Some(h) = this.quality_search_handle.take() {
                                h.cancel();
                            }
                            this.quality_search_status = Some(QualitySearchStatus::Canceled);
                            cx.notify();
                        }),
                    )
                } else {
                    action_button(
                        "btn-qsearch-run",
                        crate::i18n::tr("rust.ui.qsearch.run"),
                        false,
                        cx.listener(|this, _, _, cx| this.start_quality_search(cx)),
                    )
                });
            if let (false, Some(quality)) = (qsearch_running, self.requested_quality()) {
                let step = |id: &'static str, label: &'static str, by: f64| {
                    action_button(
                        id,
                        label,
                        false,
                        cx.listener(move |this, _, _, cx| {
                            this.step_requested_quality(by);
                            cx.notify();
                        }),
                    )
                };
                qsearch_box = qsearch_box
                    .child(step("btn-qsearch-down5", "−5", -5.0))
                    .child(step("btn-qsearch-down1", "−1", -1.0))
                    .child(
                        div()
                            .text_size(sp(tema::FONT_SIZE_1))
                            .text_color(pal.text_body.to_hsla())
                            .child(SharedString::from(format!(
                                "{} {quality:.0}/100",
                                crate::i18n::tr("main.quality.title")
                            ))),
                    )
                    .child(step("btn-qsearch-up1", "+1", 1.0))
                    .child(step("btn-qsearch-up5", "+5", 5.0));
            }
            if let Some(ref st) = self.quality_search_status {
                let text = match st {
                    QualitySearchStatus::Running { round, target_mb } => crate::i18n::tr_fmt(
                        "rust.ui.qsearch.running",
                        &[&round.to_string(), &format!("{target_mb:.1}")],
                    ),
                    QualitySearchStatus::Done {
                        target_mb,
                        measured,
                    } => crate::i18n::tr_fmt(
                        "rust.ui.qsearch.done",
                        &[&format!("{target_mb:.1}"), &format!("{measured:.1}")],
                    ),
                    QualitySearchStatus::Skipped => crate::i18n::tr("rust.ui.qsearch.skipped"),
                    QualitySearchStatus::Canceled => crate::i18n::tr("rust.ui.shrink.canceled_dot"),
                    QualitySearchStatus::Failed(err) => err.clone(),
                };
                qsearch_box = qsearch_box.child(
                    div()
                        .text_size(sp(tema::FONT_SIZE_1 - 2.0))
                        .text_color(pal.text_muted.to_hsla())
                        .child(SharedString::from(text)),
                );
            }
            card = card.child(qsearch_box);
        }

        if let Some(ref verdict) = self.hardware_verdict {
            let gpu_on = self.shrink_options.speed_mode == SpeedMode::Fast;
            let summary = crate::core_bridges::hardware_verdict_summary(verdict, gpu_on);
            card = card.child(
                div()
                    .p(px(tema::SPACE_2))
                    .rounded(px(tema::RADIUS))
                    .bg(pal.surface.to_hsla())
                    .border_1()
                    .border_color(pal.border_default.to_hsla())
                    .flex()
                    .flex_col()
                    .gap(px(tema::SPACE_1))
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(tema::SPACE_2))
                            .child(action_button(
                                "btn-fast-gpu-toggle",
                                crate::i18n::tr("main.fast-gpu"),
                                gpu_on,
                                cx.listener(move |this, _, _, cx| {
                                    this.set_fast_mode(!gpu_on);
                                    cx.notify();
                                }),
                            )),
                    )
                    .child(
                        div()
                            .text_size(sp(tema::FONT_SIZE_1 - 2.0))
                            .text_color(pal.text_muted.to_hsla())
                            .child(SharedString::from(summary)),
                    ),
            );
        }

        let ai_has_valid = self
            .ai_plan_session
            .parsed
            .as_ref()
            .is_some_and(|p| p.plan.is_some());
        let ai_accepted = self.ai_plan_session.accepted_plan.is_some();
        let mut ai_card = div()
            .p(px(tema::SPACE_2))
            .rounded(px(tema::RADIUS))
            .bg(pal.surface.to_hsla())
            .border_1()
            .border_color(if ai_accepted {
                pal.renk_1.to_hsla()
            } else {
                pal.border_default.to_hsla()
            })
            .flex()
            .flex_col()
            .gap(px(tema::SPACE_1))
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
                            .text_color(pal.text_body.to_hsla())
                            .child(crate::i18n::tr("main.ai.title")),
                    )
                    .child(action_button(
                        "btn-ai-copy",
                        crate::i18n::tr("main.ai.copy-prompt"),
                        false,
                        cx.listener(|this, _, _, cx| this.copy_ai_plan_prompt(cx)),
                    ))
                    .child(action_button(
                        "btn-ai-paste",
                        crate::i18n::tr("main.ai.apply-json"),
                        false,
                        cx.listener(|this, _, _, cx| this.paste_ai_plan_json(cx)),
                    ))
                    .when(ai_has_valid && !ai_accepted, |row| {
                        row.child(action_button(
                            "btn-ai-accept",
                            crate::i18n::tr("rust.ui.ai.accept"),
                            true,
                            cx.listener(|this, _, _, cx| {
                                this.ai_plan_session.accept();
                                cx.notify();
                            }),
                        ))
                    })
                    .when(ai_has_valid || ai_accepted, |row| {
                        row.child(action_button(
                            "btn-ai-revert",
                            crate::i18n::tr("main.ai.revert"),
                            false,
                            cx.listener(|this, _, _, cx| {
                                this.ai_plan_session.revert();
                                cx.notify();
                            }),
                        ))
                    }),
            );
        if let Some(ref msg) = self.ai_plan_session.status_message {
            ai_card = ai_card.child(
                div()
                    .text_size(sp(tema::FONT_SIZE_1 - 2.0))
                    .text_color(pal.text_muted.to_hsla())
                    .child(SharedString::from(msg.clone())),
            );
        }
        card = card.child(ai_card);

        if !self.share_targets.targets.is_empty() {
            let mut share_row = div()
                .flex()
                .flex_row()
                .flex_wrap()
                .items_center()
                .gap(px(tema::SPACE_1))
                .child(
                    div()
                        .text_size(sp(tema::FONT_SIZE_1 - 2.0))
                        .text_color(pal.text_label.to_hsla())
                        .child(crate::i18n::tr("settings.share.title")),
                );
            for (idx, target) in self.share_targets.targets.iter().enumerate() {
                let id_str = target.id.clone();
                let active = self.selected_share_target.eq_ignore_ascii_case(&id_str);
                share_row = share_row.child(action_button(
                    ("shrink-share-target", idx),
                    target.display_name.clone(),
                    active,
                    cx.listener(move |this, _, _, cx| {
                        this.selected_share_target = id_str.clone();
                        this.settings.share_target = Some(id_str.clone());
                        this.persist_settings();
                        cx.notify();
                    }),
                ));
            }
            let selected_target = self
                .share_targets
                .find(&self.selected_share_target)
                .or_else(|| self.share_targets.default_target());
            let share_lines = selected_target
                .map(crate::core_bridges::format_share_target_summary)
                .into_iter()
                .chain(selected_target.and_then(crate::core_bridges::share_no_delete_note));
            let mut share_card = div()
                .p(px(tema::SPACE_2))
                .rounded(px(tema::RADIUS))
                .bg(pal.surface.to_hsla())
                .border_1()
                .border_color(pal.border_default.to_hsla())
                .flex()
                .flex_col()
                .gap(px(tema::SPACE_1))
                .child(share_row);
            for summary in share_lines {
                share_card = share_card.child(
                    div()
                        .text_size(sp(tema::FONT_SIZE_1 - 2.0))
                        .text_color(pal.text_muted.to_hsla())
                        .child(SharedString::from(summary)),
                );
            }
            card = card.child(share_card);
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
                                        crate::i18n::tr("rust.ui.shrink_tab.t204")
                                    } else {
                                        "KAYNAK (A)".to_string()
                                    },
                                    cmp.input_mb,
                                    cmp.output_mb
                                ))),
                        )
                        .child(action_button(
                            "btn-cmp-close",
                            crate::i18n::tr("rust.ui.shrink_tab.t205"),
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
                        .aria_label(crate::i18n::tr("rust.ui.shrink_tab.t206"))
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
                                .child(action_button_aria(
                                    "btn-cmp-step-back",
                                    "◀|",
                                    crate::i18n::tr("rust.ui.shrink_tab.t207"),
                                    false,
                                    cx.listener(|this, _, _, _cx| {
                                        if let Some(ref cmp) = this.compare {
                                            let _ = cmp.engine.step_frame(true);
                                        }
                                    }),
                                ))
                                .child(action_button_aria(
                                    "btn-cmp-step-fwd",
                                    "|▶",
                                    crate::i18n::tr("rust.ui.shrink_tab.t208"),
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
                                        crate::i18n::tr("rust.ui.shrink_tab.t209")
                                    } else {
                                        crate::i18n::tr("rust.ui.shrink_tab.t210")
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
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn removing_first_shrink_queue_item_reprobes_new_head_and_rejects_stale_probe() {
        let first = PathBuf::from("clip-a.mp4");
        let second = PathBuf::from("clip-b.mp4");
        let third = PathBuf::from("clip-c.mp4");
        let mut queue = vec![first.clone(), second.clone(), third.clone()];

        assert_eq!(
            remove_shrink_queue_entry(&mut queue, 2),
            QueueRemoveEffect::TailRemoved
        );
        assert_eq!(queue, vec![first.clone(), second.clone()]);
        assert!(should_apply_probe_result(queue.first(), &first));

        assert_eq!(
            remove_shrink_queue_entry(&mut queue, 0),
            QueueRemoveEffect::HeadChanged(second.clone())
        );
        assert_eq!(queue, vec![second.clone()]);
        assert!(!should_apply_probe_result(queue.first(), &first));
        assert!(should_apply_probe_result(queue.first(), &second));

        assert_eq!(
            remove_shrink_queue_entry(&mut queue, 0),
            QueueRemoveEffect::ClearedAll
        );
        assert!(queue.is_empty());
        assert!(!should_apply_probe_result(queue.first(), &second));
        assert_eq!(
            remove_shrink_queue_entry(&mut queue, 0),
            QueueRemoveEffect::OutOfBounds
        );
    }
}
