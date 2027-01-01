use super::*;

impl VidShrinkApp {
    pub(super) fn init_engine_async(&mut self, cx: &mut Context<Self>) {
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
                        app.ffmpeg_status =
                            crate::i18n::tr_fmt("rust.ui.player.t001", &[&err.to_string()]);
                        app.ffprobe_status =
                            crate::i18n::tr_fmt("rust.ui.player.t001", &[&err.to_string()]);
                    }
                }
                match result {
                    Ok(engine) => {
                        let lib_name = engine
                            .lib_path()
                            .file_name()
                            .and_then(|s| s.to_str())
                            .unwrap_or("libmpv");
                        app.mpv_status = crate::i18n::tr_fmt("rust.ui.player.t002", &[lib_name]);
                        if let Err(err) = engine.set_volume(app.volume) {
                            app.status_line =
                                crate::i18n::tr_fmt("rust.ui.player.t003", &[&format!("{err}")]);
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
                        app.status_line = crate::i18n::tr("rust.ui.player.t053");
                        if let Some(target) = app.pending_open.take() {
                            if app.bench.is_some() {
                                app.open_media_path(PathBuf::from(target), true, cx);
                            } else {
                                app.open_target_string(target, cx);
                            }
                        }
                    }
                    Err(err) => {
                        app.mpv_status =
                            crate::i18n::tr_fmt("rust.ui.player.t004", &[&format!("{err}")]);
                        app.status_line =
                            crate::i18n::tr_fmt("rust.ui.player.t005", &[&format!("{err}")]);
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(super) fn open_media_dialog(&mut self, cx: &mut Context<Self>) {
        let rx = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some(crate::i18n::tr("rust.ui.player.t054").into()),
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

    pub(super) fn open_target_string(&mut self, raw: String, cx: &mut Context<Self>) {
        let trimmed = raw.trim().to_string();
        if trimmed.is_empty() {
            return;
        }
        if vidshrink_core::media_address::is_address(&trimmed) {
            let Some(engine) = self.mpv_engine.clone() else {
                self.show_osd(crate::i18n::tr("rust.ui.player.t055"));
                cx.notify();
                return;
            };
            let display_name = vidshrink_core::media_address::name(&trimmed);
            let safe_addr = vidshrink_core::media_address::without_query(&trimmed);
            self.record_current_history();
            self.persist_history();
            self.active_tab = AppTab::Player;
            self.current_media_path = None;
            self.current_media_name = Some(display_name);
            self.show_osd(crate::i18n::tr_fmt("rust.ui.player.t006", &[&safe_addr]));
            cx.notify();
            let target = trimmed.clone();
            let safe_done = safe_addr;
            let task = cx
                .background_executor()
                .spawn(async move { engine.open_blocking(&target, Duration::from_secs(15)) });
            cx.spawn(async move |this, cx| {
                let res = task.await;
                let _ = this.update(cx, |app, cx| {
                    match res {
                        Ok(()) => {
                            app.show_osd(crate::i18n::tr_fmt("rust.ui.player.t007", &[&safe_done]));
                            app.start_player(cx);
                        }
                        Err(err) => {
                            app.show_osd(crate::i18n::tr_fmt(
                                "rust.ui.player.t008",
                                &[&format!("{err}")],
                            ));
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

    pub(super) fn open_media_path(
        &mut self,
        path: PathBuf,
        auto_play: bool,
        cx: &mut Context<Self>,
    ) {
        let Some(engine) = self.mpv_engine.clone() else {
            self.pending_open = Some(path.to_string_lossy().into_owned());
            self.status_line = crate::i18n::tr("rust.ui.player.t056");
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
        self.embedded_subtitles.clear();
        self.selected_subtitle_ordinal = 0;
        self.subtitle_extract_notice = None;
        self.refresh_embedded_subtitles(cx);
        self.ab_loop_a = None;
        self.ab_loop_b = None;
        self.status_line = crate::i18n::tr_fmt("rust.ui.player.t009", &[&display_name.to_string()]);
        cx.notify();

        let task = cx
            .background_executor()
            .spawn(async move { engine.open_blocking(&path_str, Duration::from_secs(15)) });
        cx.spawn(async move |this, cx| {
            let res = task.await;
            let _ = this.update(cx, |app, cx| {
                match res {
                    Ok(()) => {
                        app.status_line = crate::i18n::tr_fmt(
                            "rust.ui.player.t010",
                            &[&display_name.to_string()],
                        );
                        if app.bench.is_none()
                            && app.settings.auto_resume
                            && let Some(ref eng) = app.mpv_engine
                            && let Some(resume) = app.history.resume_position(&path, eng.duration())
                        {
                            let _ = eng.seek(resume, SeekPrecision::Exact);
                            app.show_osd(crate::i18n::tr_fmt(
                                "rust.ui.player.t011",
                                &[&format_seconds(resume).to_string()],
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
                        app.status_line = crate::i18n::tr_fmt(
                            "rust.ui.player.t012",
                            &[&display_name.to_string(), &format!("{err}")],
                        );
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

    pub(super) fn start_player(&mut self, cx: &mut Context<Self>) {
        if let Some(engine) = &self.mpv_engine {
            if let Err(err) = engine.play() {
                self.status_line = crate::i18n::tr_fmt("rust.ui.player.t013", &[&format!("{err}")]);
                cx.notify();
                return;
            }
            let claim = self.focus.claim(SurfaceId::Player);
            self.editor_playing = false;
            self.pause_compare_internal();
            self.player_playing = true;
            self.status_line = match claim.paused_previous {
                Some(prev) => crate::i18n::tr_fmt("rust.ui.player.t014", &[prev.label()]),
                None => crate::i18n::tr("rust.ui.player.t057"),
            };
        } else {
            self.status_line = crate::i18n::tr("rust.ui.player.t058");
        }
        cx.notify();
    }

    pub(super) fn pause_player(&mut self, cx: &mut Context<Self>) {
        self.player_playing = false;
        self.focus.release(SurfaceId::Player);
        if let Some(engine) = &self.mpv_engine
            && let Err(err) = engine.pause()
        {
            self.status_line = crate::i18n::tr_fmt("rust.ui.player.t015", &[&format!("{err}")]);
        } else {
            self.status_line = crate::i18n::tr("rust.ui.player.t059");
        }
        self.record_current_history();
        self.persist_history();
        cx.notify();
    }

    pub(super) fn toggle_player_play(&mut self, cx: &mut Context<Self>) {
        if self.player_playing {
            self.pause_player(cx);
        } else if self.current_media_path.is_some() {
            self.start_player(cx);
        } else {
            self.open_media_dialog(cx);
        }
    }

    pub(super) fn toggle_mute(&mut self, cx: &mut Context<Self>) {
        self.muted = !self.muted;
        self.settings.muted = self.muted;
        self.persist_settings();
        if let Some(engine) = &self.mpv_engine
            && let Err(err) = engine.set_muted(self.muted)
        {
            self.status_line = crate::i18n::tr_fmt("rust.ui.player.t016", &[&format!("{err}")]);
        } else {
            self.show_osd(if self.muted {
                crate::i18n::tr("rust.ui.player.t060")
            } else {
                crate::i18n::tr("rust.ui.player.t061")
            });
        }
        cx.notify();
    }

    pub(super) fn toggle_hwdec(&mut self, cx: &mut Context<Self>) {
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
                    self.show_osd(crate::i18n::tr_fmt(
                        "rust.ui.player.t017",
                        &[&(if next == HardwareDecoding::No {
                            crate::i18n::tr("main.advanced.encoder-path.software")
                        } else {
                            crate::i18n::tr("rust.ui.common.auto_copy")
                        })
                        .to_string()],
                    ));
                }
                Err(err) => {
                    self.status_line =
                        crate::i18n::tr_fmt("rust.ui.player.t018", &[&format!("{err}")]);
                }
            }
        }
        cx.notify();
    }

    pub(super) fn seek_relative(&mut self, delta_secs: f64, cx: &mut Context<Self>) {
        if let Some(engine) = &self.mpv_engine {
            let target = (engine.position() + delta_secs).clamp(0.0, engine.duration().max(0.0));
            if let Err(err) = engine.seek(target, SeekPrecision::Exact) {
                self.status_line = format!("Konuma gidilemedi: {err}");
            }
            cx.notify();
        }
    }

    pub(super) fn adjust_volume(&mut self, delta: f64, cx: &mut Context<Self>) {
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
            self.status_line = crate::i18n::tr_fmt("rust.ui.player.t019", &[&format!("{err}")]);
        } else {
            self.show_osd(format!("Ses: %{:.0}", self.volume));
        }
        cx.notify();
    }

    pub(super) fn cycle_aspect_ratio(&mut self, cx: &mut Context<Self>) {
        self.cached_aspect = self.cached_aspect.next();
        if let Some(engine) = &self.mpv_engine
            && let Err(err) = engine.set_aspect_override(self.cached_aspect)
        {
            self.status_line = crate::i18n::tr_fmt("rust.ui.player.t020", &[&format!("{err}")]);
        } else {
            self.show_osd(crate::i18n::tr_fmt(
                "rust.ui.player.t021",
                &[self.cached_aspect.label()],
            ));
        }
        cx.notify();
    }

    pub(super) fn reset_video_view(&mut self, cx: &mut Context<Self>) {
        self.cached_zoom = 0.0;
        self.cached_pan = (0.0, 0.0);
        if let Some(engine) = &self.mpv_engine {
            let _ = engine.reset_video_view();
        }
        self.show_osd(crate::i18n::tr("rust.ui.player.t062"));
        cx.notify();
    }

    pub(super) fn cycle_secondary_subtitle(&mut self, cx: &mut Context<Self>) {
        let Some(engine) = &self.mpv_engine else {
            return;
        };
        let tracks: Vec<_> = engine
            .tracks()
            .into_iter()
            .filter(|t| t.kind == PlaybackTrackKind::Subtitle)
            .collect();
        if tracks.is_empty() {
            self.show_osd(crate::i18n::tr("rust.ui.player.t063"));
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
                Some(id) => self.show_osd(crate::i18n::tr_fmt(
                    "rust.ui.player.t022",
                    &[&format!("{id}")],
                )),
                None => self.show_osd(crate::i18n::tr("rust.ui.player.t064")),
            },
            Err(err) => self.show_osd(crate::i18n::tr_fmt(
                "rust.ui.player.t023",
                &[&format!("{err}")],
            )),
        }
        cx.notify();
    }

    pub(super) fn toggle_bookmark(&mut self, cx: &mut Context<Self>) {
        let (Some(path), Some(engine)) = (self.current_media_path.clone(), &self.mpv_engine) else {
            return;
        };
        let pos = engine.position();
        let added = self.history.toggle_bookmark(&path, pos);
        self.persist_history();
        self.show_osd(if added {
            format!("Yer imi eklendi: {}", format_seconds(pos))
        } else {
            crate::i18n::tr_fmt("rust.ui.player.t024", &[&format_seconds(pos).to_string()])
        });
        cx.notify();
    }

    pub(super) fn jump_bookmark(&mut self, backward: bool, cx: &mut Context<Self>) {
        let (Some(path), Some(engine)) = (self.current_media_path.clone(), &self.mpv_engine) else {
            return;
        };
        let cur = engine.position();
        if let Some(target) = self.history.neighbor_bookmark(&path, cur, backward) {
            let _ = engine.seek(target, SeekPrecision::Exact);
            self.show_osd(format!("Yer imi: {}", format_seconds(target)));
        } else {
            self.show_osd(if backward {
                crate::i18n::tr("rust.ui.player.t065")
            } else {
                "Sonraki yer imi yok".to_string()
            });
        }
        cx.notify();
    }

    pub(super) fn toggle_favorite(&mut self, cx: &mut Context<Self>) {
        let Some(path) = self.current_media_path.clone() else {
            return;
        };
        let fav = self.history.toggle_favorite(&path);
        self.persist_history();
        self.show_osd(if fav {
            "Favorilere eklendi ★".to_string()
        } else {
            crate::i18n::tr("rust.ui.player.t066")
        });
        cx.notify();
    }

    pub(super) fn open_playlist_dialog(&mut self, cx: &mut Context<Self>) {
        let rx = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some(crate::i18n::tr("rust.ui.player.t067").into()),
        });
        cx.spawn(async move |this, cx| {
            if let Ok(Ok(Some(paths))) = rx.await
                && let Some(file) = paths.into_iter().next()
                && let Ok(entries) = crate::playlist::read_playlist_file(&file)
            {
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

    pub(super) fn save_playlist_dialog(&mut self, cx: &mut Context<Self>) {
        if self.queue_store.items.is_empty() {
            self.show_osd(crate::i18n::tr("rust.ui.player.t068"));
            cx.notify();
            return;
        }
        let target = self.storage_dir.join("vidshrink-liste.m3u8");
        match crate::playlist::write_m3u8_file(&target, &self.queue_store.items) {
            Ok(()) => self.show_osd(format!("Liste kaydedildi: {}", target.display())),
            Err(err) => self.show_osd(format!("Liste kaydedilemedi: {err}")),
        }
        cx.notify();
    }

    pub(super) fn submit_player_prompt(&mut self, cx: &mut Context<Self>) {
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
                    self.show_osd(crate::i18n::tr_fmt(
                        "rust.ui.player.t025",
                        &[&text.to_string()],
                    ));
                }
            }
            PlayerPrompt::OpenUrl(url) => {
                self.open_target_string(url, cx);
            }
        }
        cx.notify();
    }

    pub(super) fn open_folder_neighbor(&mut self, backward: bool, cx: &mut Context<Self>) {
        if self.queue_store.items.len() > 1
            && let Some(ref current) = self.current_media_path
            && let Some(pos) = self.queue_store.items.iter().position(|p| p == current)
        {
            let total = self.queue_store.items.len();
            let mut step = 1usize;
            while step < total {
                let candidate_idx = if backward {
                    if pos < step {
                        break;
                    }
                    pos - step
                } else {
                    if pos + step >= total {
                        break;
                    }
                    pos + step
                };
                let candidate = self.queue_store.items[candidate_idx].clone();
                if crate::playlists_ui::is_entry_playable(&candidate) {
                    self.open_target_string(candidate.to_string_lossy().into_owned(), cx);
                    return;
                }
                step += 1;
            }
        }
        let Some(ref current) = self.current_media_path else {
            return;
        };
        if let Some(next) = find_folder_neighbor(current, backward) {
            self.open_media_path(next, true, cx);
        } else {
            self.status_line = if backward {
                crate::i18n::tr("rust.ui.player.t069")
            } else {
                crate::i18n::tr("rust.ui.player.t070")
            };
            cx.notify();
        }
    }

    pub(super) fn apply_picture_adjust(&mut self, adj: PictureAdjust, cx: &mut Context<Self>) {
        self.picture_adjust = adj.clamped();
        if let Some(engine) = &self.mpv_engine
            && let Err(err) = engine.set_picture(self.picture_adjust)
        {
            self.status_line = crate::i18n::tr_fmt("rust.ui.player.t026", &[&format!("{err}")]);
        }
        cx.notify();
    }

    pub(super) fn apply_sound_adjust(&mut self, adj: SoundAdjust, cx: &mut Context<Self>) {
        self.sound_adjust = adj;
        if !adj.boost_200 && self.volume > 100.0 {
            self.volume = 100.0;
        }
        if let Some(engine) = &self.mpv_engine
            && let Err(err) = engine.set_sound(adj)
        {
            self.status_line = crate::i18n::tr_fmt("rust.ui.player.t003", &[&format!("{err}")]);
        }
        cx.notify();
    }

    pub(super) fn adjust_sub_delay(&mut self, delta: f64, reset: bool, cx: &mut Context<Self>) {
        self.sub_delay_sec = if reset {
            0.0
        } else {
            (self.sub_delay_sec + delta).clamp(-60.0, 60.0)
        };
        if let Some(engine) = &self.mpv_engine
            && let Err(err) = engine.set_subtitle_delay(self.sub_delay_sec)
        {
            self.status_line = crate::i18n::tr_fmt("rust.ui.player.t027", &[&format!("{err}")]);
        } else {
            self.status_line = crate::i18n::tr_fmt(
                "rust.ui.player.t028",
                &[&format!("{:+.1}", self.sub_delay_sec)],
            );
        }
        cx.notify();
    }

    pub(super) fn adjust_audio_delay(&mut self, delta: f64, reset: bool, cx: &mut Context<Self>) {
        self.audio_delay_sec = if reset {
            0.0
        } else {
            (self.audio_delay_sec + delta).clamp(-60.0, 60.0)
        };
        if let Some(engine) = &self.mpv_engine
            && let Err(err) = engine.set_audio_delay(self.audio_delay_sec)
        {
            self.status_line = crate::i18n::tr_fmt("rust.ui.player.t029", &[&format!("{err}")]);
        } else {
            self.status_line = format!("Ses gecikmesi: {:+.1} s", self.audio_delay_sec);
        }
        cx.notify();
    }

    pub(super) fn adjust_speed(&mut self, next: f64, cx: &mut Context<Self>) {
        let clamped = next.clamp(0.25, 4.0);
        if let Some(engine) = &self.mpv_engine {
            match engine.set_speed(clamped) {
                Ok(()) => {
                    self.cached_speed = clamped;
                    self.status_line =
                        crate::i18n::tr_fmt("rust.ui.player.t030", &[&format!("{clamped:.2}")]);
                }
                Err(err) => {
                    self.status_line =
                        crate::i18n::tr_fmt("rust.ui.player.t031", &[&format!("{err}")])
                }
            }
        }
        cx.notify();
    }

    pub(super) fn cycle_speed(&mut self, cx: &mut Context<Self>) {
        let current = self.cached_speed;
        let steps = [0.5_f64, 1.0, 1.25, 1.5, 2.0];
        let next = steps
            .iter()
            .copied()
            .find(|&s| s > current + 0.05)
            .unwrap_or(steps[0]);
        self.adjust_speed(next, cx);
    }

    pub(super) fn rotate_90(&mut self, cx: &mut Context<Self>) {
        if let Some(engine) = &self.mpv_engine {
            let next = (self.cached_rotation + 90) % 360;
            match engine.set_rotation(next) {
                Ok(()) => {
                    self.cached_rotation = next;
                    self.status_line =
                        crate::i18n::tr_fmt("rust.ui.player.t032", &[&format!("{next}")]);
                }
                Err(err) => {
                    self.status_line =
                        crate::i18n::tr_fmt("rust.ui.player.t033", &[&format!("{err}")])
                }
            }
        }
        cx.notify();
    }

    pub(super) fn mark_ab_loop(&mut self, command: &str, cx: &mut Context<Self>) {
        let Some(engine) = &self.mpv_engine else {
            return;
        };
        let Some((a, b)) =
            ab_loop_after(command, engine.position(), (self.ab_loop_a, self.ab_loop_b))
        else {
            return;
        };
        self.ab_loop_a = a;
        self.ab_loop_b = b;
        let _ = engine.set_ab_loop(a, b);
        self.status_line = match (a, b) {
            (Some(a), Some(b)) => crate::i18n::tr_fmt(
                "rust.ui.player.t035",
                &[&format_seconds(a), &format_seconds(b)],
            ),
            (Some(a), None) => crate::i18n::tr_fmt("rust.ui.player.t034", &[&format_seconds(a)]),
            _ => crate::i18n::tr("rust.ui.player.t071"),
        };
        cx.notify();
    }

    pub(super) fn cycle_ab_loop(&mut self, cx: &mut Context<Self>) {
        let Some(engine) = &self.mpv_engine else {
            return;
        };
        let pos = engine.position();
        match (self.ab_loop_a, self.ab_loop_b) {
            (None, _) => {
                self.ab_loop_a = Some(pos);
                self.ab_loop_b = None;
                let _ = engine.set_ab_loop(Some(pos), None);
                self.status_line =
                    crate::i18n::tr_fmt("rust.ui.player.t034", &[&format_seconds(pos).to_string()]);
            }
            (Some(a), None) if pos > a + 0.1 => {
                self.ab_loop_b = Some(pos);
                let _ = engine.set_ab_loop(Some(a), Some(pos));
                self.status_line = crate::i18n::tr_fmt(
                    "rust.ui.player.t035",
                    &[
                        &format_seconds(a).to_string(),
                        &format_seconds(pos).to_string(),
                    ],
                );
            }
            _ => {
                self.ab_loop_a = None;
                self.ab_loop_b = None;
                let _ = engine.set_ab_loop(None, None);
                self.status_line = crate::i18n::tr("rust.ui.player.t071");
            }
        }
        cx.notify();
    }

    pub(super) fn cycle_track(&mut self, kind: PlaybackTrackKind, cx: &mut Context<Self>) {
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
                PlaybackTrackKind::Audio => crate::i18n::tr("rust.ui.player.t072"),
                _ => crate::i18n::tr("rust.ui.player.t073"),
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
                    self.status_line =
                        crate::i18n::tr_fmt("rust.ui.player.t036", &[&format!("{err}")]);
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
                    self.status_line =
                        crate::i18n::tr_fmt("rust.ui.player.t037", &[&format!("{err}")]);
                } else if next_id == 0 {
                    self.status_line = crate::i18n::tr("rust.ui.player.t074");
                } else {
                    self.status_line =
                        crate::i18n::tr_fmt("rust.ui.player.t038", &[&format!("{next_id}")]);
                }
            }
            PlaybackTrackKind::Video => {}
        }
        cx.notify();
    }

    pub(super) fn open_subtitle_dialog(&mut self, cx: &mut Context<Self>) {
        let rx = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some(crate::i18n::tr("rust.ui.player.t075").into()),
        });
        cx.spawn(async move |this, cx| {
            if let Ok(Ok(Some(paths))) = rx.await
                && let Some(path) = paths.into_iter().next()
            {
                let _ = this.update(cx, |app, cx| {
                    if let Some(engine) = &app.mpv_engine {
                        match engine.add_subtitle(&path) {
                            Ok(()) => {
                                app.status_line = crate::i18n::tr_fmt(
                                    "rust.ui.player.t039",
                                    &[&format!("{}", path.display())],
                                );
                            }
                            Err(err) => {
                                app.status_line = crate::i18n::tr_fmt(
                                    "rust.ui.player.t040",
                                    &[&format!("{err}")],
                                );
                            }
                        }
                    }
                    cx.notify();
                });
            }
        })
        .detach();
    }

    pub(super) fn take_screenshot(&mut self, cx: &mut Context<Self>) {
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
            Ok(()) => {
                self.status_line =
                    crate::i18n::tr_fmt("rust.ui.player.t041", &[&format!("{}", file.display())])
            }
            Err(err) => {
                self.status_line = crate::i18n::tr_fmt("rust.ui.player.t042", &[&format!("{err}")])
            }
        }
        cx.notify();
    }

    pub(super) fn toggle_tone_mapping(&mut self, cx: &mut Context<Self>) {
        if let Some(engine) = &self.mpv_engine {
            let next = !self.cached_tone_mapping;
            engine.set_tone_mapping(next);
            self.cached_tone_mapping = next;
            self.settings.hdr_tone_mapping = next;
            self.persist_settings();
            self.show_osd(crate::i18n::tr_fmt(
                "rust.ui.player.t043",
                &[&(if next {
                    crate::i18n::tr("main.advanced.filters.on")
                } else {
                    crate::i18n::tr("main.advanced.filters.off")
                })
                .to_string()],
            ));
        }
        cx.notify();
    }

    pub(super) fn render_player_tab(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        if self.bench.is_none() && self.settings.theme_follow_system {
            self.apply_active_theme(window);
        }
        let pal = palette();
        let playing = self.player_playing;
        let vol = self.volume;
        let muted = self.muted;
        let hwdec_label = if self.hwdec == HardwareDecoding::No {
            crate::i18n::tr("main.advanced.encoder-path.software")
        } else {
            crate::i18n::tr("rust.ui.common.auto_copy")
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
                            "Video karesi bekleniyor...".to_string()
                        } else {
                            crate::i18n::tr("rust.ui.player.t076")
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
                    crate::i18n::tr("rust.ui.player.t077"),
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
                                .child(action_button_aria(
                                    "btn-player-step-back",
                                    "◀|",
                                    crate::i18n::tr("rust.ui.player.step_back"),
                                    false,
                                    cx.listener(|this, _, _, _cx| {
                                        if let Some(e) = &this.mpv_engine {
                                            let _ = e.step_frame(true);
                                        }
                                    }),
                                ))
                                .child(action_button_aria(
                                    "btn-player-step-fwd",
                                    "|▶",
                                    crate::i18n::tr("rust.ui.player.step_fwd"),
                                    false,
                                    cx.listener(|this, _, _, _cx| {
                                        if let Some(e) = &this.mpv_engine {
                                            let _ = e.step_frame(false);
                                        }
                                    }),
                                ))
                                .child(action_button(
                                    "btn-player-prev-file",
                                    crate::i18n::tr("rust.ui.player.t078"),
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
                                    crate::i18n::tr("player.history.open"),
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
                                    crate::i18n::tr("rust.ui.player.t079"),
                                    false,
                                    cx.listener(|this, _, _, cx| {
                                        this.cycle_track(PlaybackTrackKind::Audio, cx);
                                    }),
                                ))
                                .child(action_button(
                                    "btn-player-sub-track",
                                    crate::i18n::tr("editor.remux.kind.subtitle"),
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
                                        crate::i18n::tr("rust.ui.player.t080")
                                    } else {
                                        crate::i18n::tr("player.advanced.menu")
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
                                    if muted {
                                        crate::i18n::tr("rust.ui.player.t081")
                                    } else {
                                        "Sustur".to_string()
                                    },
                                    false,
                                    cx.listener(|this, _, _, cx| this.toggle_mute(cx)),
                                ))
                                .child(action_button_aria(
                                    "btn-vol-down",
                                    "−",
                                    crate::i18n::tr("rust.ui.player.vol_down"),
                                    false,
                                    cx.listener(|this, _, _, cx| this.adjust_volume(-5.0, cx)),
                                ))
                                .child(
                                    div()
                                        .text_size(sp(tema::FONT_SIZE_1 - 2.0))
                                        .text_color(pal.text_body.to_hsla())
                                        .child(SharedString::from(format!("{vol:.0}%"))),
                                )
                                .child(action_button_aria(
                                    "btn-vol-up",
                                    "+",
                                    crate::i18n::tr("rust.ui.player.t082"),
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
                    this.show_osd(crate::i18n::tr_fmt(
                        "rust.ui.player.t044",
                        &[&format!("{:.0}", 2.0_f64.powf(next) * 100.0)],
                    ));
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
                            .child(crate::i18n::tr("rust.ui.player.t083")),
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
                    "Zamana Git (Ctrl+G)".to_string(),
                    s.clone(),
                    crate::i18n::tr("rust.ui.player.t084"),
                ),
                PlayerPrompt::OpenUrl(s) => (
                    crate::i18n::tr("rust.ui.player.t085"),
                    s.clone(),
                    crate::i18n::tr("rust.ui.player.t086"),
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
                "Etkin".to_string()
            } else if engine.tone_mapping_refused() {
                crate::i18n::tr("rust.ui.player.t087")
            } else if engine.tone_mapping_enabled() {
                "Beklemede".to_string()
            } else {
                crate::i18n::tr("main.advanced.filters.off")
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
                crate::i18n::tr_fmt(
                    "rust.ui.player.t045",
                    &[
                        &s.hwdec_current.to_string(),
                        &format!("{}", s.frames_rendered),
                        &format!("{}", s.vo_dropped_frames),
                        &format!("{}", s.decoder_dropped_frames),
                        &av_text.to_string(),
                    ],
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
                            crate::i18n::tr_fmt(
                                "rust.ui.player.t046",
                                &[&format!("{:+}", p.brightness)],
                            ),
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
                            crate::i18n::tr_fmt(
                                "rust.ui.player.t047",
                                &[&format!("{}", p.crop_percent)],
                            ),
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
                                        crate::i18n::tr("rust.ui.player.t088")
                                    } else {
                                        crate::i18n::tr("rust.ui.player.t089")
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
                                    if mirrored {
                                        crate::i18n::tr("rust.ui.player.t090")
                                    } else {
                                        "Aynala".to_string()
                                    },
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
                                    crate::i18n::tr("rust.ui.player.t091"),
                                    false,
                                    cx.listener(|this, _, _, cx| this.reset_video_view(cx)),
                                ))
                                .child(action_button(
                                    "pic-reset",
                                    crate::i18n::tr("editor.clip.reset"),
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
                                crate::i18n::tr("rust.ui.player.t092")
                            } else {
                                crate::i18n::tr("rust.ui.player.t093")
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
                                crate::i18n::tr("rust.ui.player.t094")
                            } else {
                                crate::i18n::tr("rust.ui.player.t095")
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
                                crate::i18n::tr("rust.ui.player.t096")
                            } else {
                                crate::i18n::tr("rust.ui.player.t097")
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
                            crate::i18n::tr("rust.ui.player.t098"),
                            false,
                            cx.listener(|this, _, _, cx| this.adjust_audio_delay(0.0, true, cx)),
                        ))
                        .child(
                            div()
                                .text_size(sp(tema::FONT_SIZE_1 - 2.0))
                                .text_color(pal.text_muted.to_hsla())
                                .child(SharedString::from(crate::i18n::tr_fmt(
                                    "rust.ui.player.t048",
                                    &[&cur_dev.to_string()],
                                ))),
                        )
                        .child(action_button(
                            "snd-dev-cycle",
                            crate::i18n::tr("rust.ui.player.t099"),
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
                                        this.status_line = crate::i18n::tr_fmt(
                                            "rust.ui.player.t049",
                                            &[&chosen.description.to_string()],
                                        );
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
                                .child(crate::i18n::tr("rust.ui.player.t100")),
                        );
                    } else {
                        for ch in chapters {
                            let t = ch.time_seconds;
                            let label = if ch.title.is_empty() {
                                crate::i18n::tr_fmt(
                                    "rust.ui.player.t050",
                                    &[&format!("{}", ch.index + 1), &format_seconds(t).to_string()],
                                )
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
                            crate::i18n::tr_fmt(
                                "rust.ui.player.t051",
                                &[&format!("{:+.1}", self.sub_delay_sec)],
                            ),
                            cx.listener(|this, _, _, cx| this.adjust_sub_delay(-0.1, false, cx)),
                            cx.listener(|this, _, _, cx| this.adjust_sub_delay(0.1, false, cx)),
                        ))
                        .child(slider_step_row(
                            "sub-scale",
                            crate::i18n::tr_fmt(
                                "rust.ui.player.t052",
                                &[&format!("{:.2}", self.sub_scale)],
                            ),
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
                                    crate::i18n::tr("rust.ui.player.t101"),
                                    false,
                                    cx.listener(|this, _, _, _cx| {
                                        if let Some(e) = &this.mpv_engine {
                                            let _ = e.seek_subtitle(true);
                                        }
                                    }),
                                ))
                                .child(action_button(
                                    "sub-next-line",
                                    crate::i18n::tr("rust.ui.player.t102"),
                                    false,
                                    cx.listener(|this, _, _, _cx| {
                                        if let Some(e) = &this.mpv_engine {
                                            let _ = e.seek_subtitle(false);
                                        }
                                    }),
                                ))
                                .child(action_button(
                                    "sub-secondary-cycle",
                                    crate::i18n::tr("rust.ui.player.t103"),
                                    false,
                                    cx.listener(|this, _, _, cx| this.cycle_secondary_subtitle(cx)),
                                )),
                        )
                        .child(self.render_subtitle_extract_section(cx))
                        .child(self.render_subtitle_online_section(cx))
                        .child(
                            div()
                                .text_size(sp(tema::FONT_SIZE_1 - 2.0))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(pal.text_label.to_hsla())
                                .child(crate::i18n::tr("main.player.menu.chapters")),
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
                                    crate::i18n::tr("rust.ui.player.t104"),
                                    false,
                                    cx.listener(|this, _, _, cx| this.toggle_bookmark(cx)),
                                ))
                                .child(action_button(
                                    "bm-prev",
                                    crate::i18n::tr("rust.ui.player.t105"),
                                    false,
                                    cx.listener(|this, _, _, cx| this.jump_bookmark(true, cx)),
                                ))
                                .child(action_button(
                                    "bm-next",
                                    crate::i18n::tr("rust.ui.player.t106"),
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
                                    crate::i18n::tr("rust.ui.player.t107"),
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
                        .child(self.render_named_playlists_section(cx))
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
                                        .child(crate::i18n::tr("rust.ui.player.t108")),
                                )
                                .child(action_button(
                                    "hist-clear",
                                    crate::i18n::tr("rust.ui.player.t109"),
                                    false,
                                    cx.listener(|this, _, _, cx| {
                                        this.history.clear_history_keep_pins();
                                        this.persist_history();
                                        this.show_osd(crate::i18n::tr("rust.ui.player.t110"));
                                        cx.notify();
                                    }),
                                )),
                        )
                        .child(
                            div()
                                .id("hist-filter-input")
                                .role(Role::TextInput)
                                .aria_label(crate::i18n::tr("rust.ui.player.t111"))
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
                                    crate::i18n::tr("rust.ui.player.t112")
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
                                .child(crate::i18n::tr("rust.ui.player.t113")),
                        )
                        .child(action_button(
                            "btn-pdrawer-close",
                            crate::i18n::tr("rust.ui.common.close"),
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

    pub(super) fn refresh_named_playlists(&mut self, cx: &mut Context<Self>) {
        let storage_dir = self.storage_dir.clone();
        let prev_selected = self.named_playlists.selected.clone();
        let task = cx.background_executor().spawn(async move {
            let store = crate::playlists_ui::store_for(&storage_dir);
            let lists = store.list();
            let entries = prev_selected
                .as_deref()
                .and_then(|sel| lists.iter().find(|l| l.name == sel))
                .and_then(|l| store.entries(&l.file).ok())
                .unwrap_or_default();
            (lists, entries)
        });
        cx.spawn(async move |this, cx| {
            let (lists, entries) = task.await;
            let _ = this.update(cx, |app, cx| {
                if let Some(ref sel) = app.named_playlists.selected
                    && !lists.iter().any(|l| &l.name == sel)
                {
                    app.named_playlists.selected = None;
                    app.named_playlists.selected_entries.clear();
                } else {
                    app.named_playlists.selected_entries = entries;
                }
                app.named_playlists.lists = lists;
                cx.notify();
            });
        })
        .detach();
    }

    fn select_named_playlist(&mut self, name: String, file: PathBuf, cx: &mut Context<Self>) {
        self.named_playlists.selected = Some(name.clone());
        self.named_playlists.name_input = name;
        self.named_playlists.confirm_delete = None;
        let storage_dir = self.storage_dir.clone();
        let task = cx.background_executor().spawn(async move {
            crate::playlists_ui::store_for(&storage_dir)
                .entries(&file)
                .unwrap_or_default()
        });
        cx.spawn(async move |this, cx| {
            let entries = task.await;
            let _ = this.update(cx, |app, cx| {
                app.named_playlists.selected_entries = entries;
                cx.notify();
            });
        })
        .detach();
    }

    pub(super) fn save_current_queue_as_named_playlist(&mut self, cx: &mut Context<Self>) {
        let name = self.named_playlists.name_input.trim().to_string();
        let entries = crate::playlists_ui::queue_to_playlist_entries(&self.queue_store.items);
        let storage_dir = self.storage_dir.clone();
        let task = cx.background_executor().spawn(async move {
            crate::playlists_ui::store_for(&storage_dir)
                .save(&name, &entries)
                .map_err(|e| crate::playlists_ui::localize_playlist_error(&e))
        });
        cx.spawn(async move |this, cx| {
            let res = task.await;
            let _ = this.update(cx, |app, cx| {
                match res {
                    Ok(saved) => {
                        app.named_playlists.selected = Some(saved.clone());
                        app.named_playlists.name_editing = false;
                        let msg = crate::i18n::tr_fmt("player.list.saved", &[&saved]);
                        app.named_playlists.notice = Some(msg.clone());
                        app.show_osd(msg);
                        app.refresh_named_playlists(cx);
                    }
                    Err(err) => {
                        app.named_playlists.notice = Some(err.clone());
                        app.show_osd(err);
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn open_named_playlist(&mut self, cx: &mut Context<Self>) {
        let targets = crate::playlists_ui::playable_targets(&self.named_playlists.selected_entries);
        let Some(first) = targets.first().cloned() else {
            let msg = crate::i18n::tr("player.list.missing");
            self.named_playlists.notice = Some(msg.clone());
            self.show_osd(msg);
            cx.notify();
            return;
        };
        let queue_paths: Vec<PathBuf> = targets.iter().map(PathBuf::from).collect();
        self.queue_store.clear();
        self.queue_store.add_paths(&queue_paths);
        self.persist_queue();
        self.open_target_string(first, cx);
        cx.notify();
    }

    fn rename_named_playlist(&mut self, cx: &mut Context<Self>) {
        let Some(current) = self.named_playlists.selected.clone() else {
            return;
        };
        let new_name = self.named_playlists.name_input.trim().to_string();
        let storage_dir = self.storage_dir.clone();
        let task = cx.background_executor().spawn(async move {
            crate::playlists_ui::store_for(&storage_dir)
                .rename(&current, &new_name)
                .map_err(|e| crate::playlists_ui::localize_playlist_error(&e))
        });
        cx.spawn(async move |this, cx| {
            let res = task.await;
            let _ = this.update(cx, |app, cx| {
                match res {
                    Ok(renamed) => {
                        app.named_playlists.selected = Some(renamed.clone());
                        app.named_playlists.name_input = renamed.clone();
                        app.named_playlists.name_editing = false;
                        let msg = crate::i18n::tr_fmt("rust.ui.playlists.renamed", &[&renamed]);
                        app.named_playlists.notice = Some(msg.clone());
                        app.show_osd(msg);
                        app.refresh_named_playlists(cx);
                    }
                    Err(err) => {
                        app.named_playlists.notice = Some(err.clone());
                        app.show_osd(err);
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn delete_named_playlist(&mut self, name: String, cx: &mut Context<Self>) {
        self.named_playlists.confirm_delete = None;
        let storage_dir = self.storage_dir.clone();
        let name_for_bg = name.clone();
        let task = cx.background_executor().spawn(async move {
            crate::playlists_ui::store_for(&storage_dir)
                .delete(&name_for_bg)
                .map_err(|e| crate::playlists_ui::localize_playlist_error(&e))
        });
        cx.spawn(async move |this, cx| {
            let res = task.await;
            let _ = this.update(cx, |app, cx| {
                match res {
                    Ok(()) => {
                        app.named_playlists.selected = None;
                        app.named_playlists.selected_entries.clear();
                        let msg = crate::i18n::tr_fmt("rust.ui.playlists.deleted", &[&name]);
                        app.named_playlists.notice = Some(msg.clone());
                        app.show_osd(msg);
                        app.refresh_named_playlists(cx);
                    }
                    Err(err) => {
                        app.named_playlists.notice = Some(err.clone());
                        app.show_osd(err);
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn import_named_playlist_dialog(&mut self, cx: &mut Context<Self>) {
        let rx = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some(crate::i18n::tr("player.playlists.import").into()),
        });
        cx.spawn(async move |this, cx| {
            if let Ok(Ok(Some(paths))) = rx.await
                && let Some(src) = paths.into_iter().next()
            {
                let _ = this.update(cx, |app, cx| {
                    let storage_dir = app.storage_dir.clone();
                    let task = cx.background_executor().spawn(async move {
                        crate::playlists_ui::store_for(&storage_dir)
                            .import(&src)
                            .map_err(|e| crate::playlists_ui::localize_playlist_error(&e))
                    });
                    cx.spawn(async move |this, cx| {
                        let res = task.await;
                        let _ = this.update(cx, |app, cx| {
                            match res {
                                Ok(name) => {
                                    app.named_playlists.selected = Some(name.clone());
                                    let msg =
                                        crate::i18n::tr_fmt("rust.ui.playlists.imported", &[&name]);
                                    app.named_playlists.notice = Some(msg.clone());
                                    app.show_osd(msg);
                                    app.refresh_named_playlists(cx);
                                }
                                Err(err) => {
                                    app.named_playlists.notice = Some(err.clone());
                                    app.show_osd(err);
                                }
                            }
                            cx.notify();
                        });
                    })
                    .detach();
                });
            }
        })
        .detach();
    }

    fn export_named_playlist_dialog(&mut self, cx: &mut Context<Self>) {
        let Some(name) = self.named_playlists.selected.clone() else {
            return;
        };
        let default_name = format!("{name}.m3u8");
        let default_dir = self.storage_dir.clone();
        let rx = cx.prompt_for_new_path(&default_dir, Some(&default_name));
        cx.spawn(async move |this, cx| {
            if let Ok(Ok(Some(target))) = rx.await {
                let _ = this.update(cx, |app, cx| {
                    let storage_dir = app.storage_dir.clone();
                    let name_bg = name.clone();
                    let task = cx.background_executor().spawn(async move {
                        crate::playlists_ui::store_for(&storage_dir)
                            .export(&name_bg, &target)
                            .map_err(|e| crate::playlists_ui::localize_playlist_error(&e))
                    });
                    cx.spawn(async move |this, cx| {
                        let res = task.await;
                        let _ = this.update(cx, |app, cx| {
                            let msg = match res {
                                Ok(()) => {
                                    crate::i18n::tr_fmt("rust.ui.playlists.exported", &[&name])
                                }
                                Err(err) => err,
                            };
                            app.named_playlists.notice = Some(msg.clone());
                            app.show_osd(msg);
                            cx.notify();
                        });
                    })
                    .detach();
                });
            }
        })
        .detach();
    }

    fn render_named_playlists_section(&self, cx: &mut Context<Self>) -> AnyElement {
        let pal = palette();
        let mut display_input =
            if self.named_playlists.name_input.is_empty() && !self.named_playlists.name_editing {
                self.strings.t("player.playlists.name")
            } else {
                self.named_playlists.name_input.clone()
            };
        if self.named_playlists.name_editing {
            if let Some(ref ime) = self.marked_ime_text {
                display_input.push_str(ime);
            }
            display_input.push('|');
        }

        let mut card = div()
            .p(px(tema::SPACE_2))
            .rounded(px(tema::RADIUS))
            .bg(pal.surface.to_hsla())
            .border_1()
            .border_color(pal.border_default.to_hsla())
            .flex()
            .flex_col()
            .gap(px(tema::SPACE_2))
            .child(
                div()
                    .text_size(sp(tema::FONT_SIZE_1 - 2.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(pal.text_label.to_hsla())
                    .child(SharedString::from(self.strings.t("player.playlists.title"))),
            )
            .child(
                div()
                    .id("named-pl-input")
                    .role(Role::TextInput)
                    .aria_label(self.strings.t("player.playlists.name"))
                    .px(px(tema::SPACE_2))
                    .py(px(tema::SPACE_1))
                    .rounded(px(tema::RADIUS))
                    .bg(pal.panel.to_hsla())
                    .border_1()
                    .border_color(if self.named_playlists.name_editing {
                        pal.renk_1.to_hsla()
                    } else {
                        pal.border_default.to_hsla()
                    })
                    .text_size(sp(tema::FONT_SIZE_1 - 2.0))
                    .text_color(
                        if self.named_playlists.name_input.is_empty()
                            && !self.named_playlists.name_editing
                        {
                            pal.text_muted.to_hsla()
                        } else {
                            pal.text_body.to_hsla()
                        },
                    )
                    .cursor_pointer()
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.named_playlists.name_editing = true;
                        window.focus(&this.focus_handle, cx);
                        cx.notify();
                    }))
                    .child(SharedString::from(display_input)),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .flex_wrap()
                    .gap(px(tema::SPACE_1))
                    .child(action_button(
                        "named-pl-save",
                        self.strings.t("player.playlists.save"),
                        false,
                        cx.listener(|this, _, _, cx| {
                            this.save_current_queue_as_named_playlist(cx);
                        }),
                    ))
                    .child(action_button(
                        "named-pl-import",
                        self.strings.t("player.playlists.import"),
                        false,
                        cx.listener(|this, _, _, cx| this.import_named_playlist_dialog(cx)),
                    )),
            );

        if self.named_playlists.lists.is_empty() {
            card = card.child(
                div()
                    .text_size(sp(tema::FONT_SIZE_1 - 3.0))
                    .text_color(pal.text_muted.to_hsla())
                    .child(SharedString::from(self.strings.t("player.playlists.empty"))),
            );
        } else {
            for (idx, item) in self.named_playlists.lists.iter().enumerate() {
                let is_selected = self.named_playlists.selected.as_deref() == Some(&item.name);
                let row_label = if item.missing > 0 {
                    crate::i18n::tr_fmt(
                        "player.playlists.row-missing",
                        &[
                            &item.name,
                            &item.count.to_string(),
                            &item.missing.to_string(),
                        ],
                    )
                } else {
                    crate::i18n::tr_fmt(
                        "player.playlists.row",
                        &[&item.name, &item.count.to_string()],
                    )
                };
                let sel_name = item.name.clone();
                let sel_file = item.file.clone();
                card = card.child(
                    div()
                        .id(("named-pl-row", idx))
                        .px(px(tema::SPACE_2))
                        .py(px(tema::SPACE_1))
                        .rounded(px(tema::RADIUS))
                        .bg(if is_selected {
                            pal.renk_1.with_alpha(51).to_hsla()
                        } else {
                            pal.panel.to_hsla()
                        })
                        .border_1()
                        .border_color(if is_selected {
                            pal.renk_1.to_hsla()
                        } else {
                            pal.border_default.to_hsla()
                        })
                        .text_size(sp(tema::FONT_SIZE_1 - 2.0))
                        .text_color(if item.missing > 0 {
                            pal.danger_text.to_hsla()
                        } else {
                            pal.text_body.to_hsla()
                        })
                        .cursor_pointer()
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.select_named_playlist(sel_name.clone(), sel_file.clone(), cx);
                        }))
                        .child(SharedString::from(row_label)),
                );
            }
        }

        if let Some(ref sel) = self.named_playlists.selected {
            let sel_del = sel.clone();
            card = card.child(
                div()
                    .flex()
                    .flex_row()
                    .flex_wrap()
                    .gap(px(tema::SPACE_1))
                    .child(action_button(
                        "named-pl-open",
                        self.strings.t("player.playlists.open"),
                        true,
                        cx.listener(|this, _, _, cx| this.open_named_playlist(cx)),
                    ))
                    .child(action_button(
                        "named-pl-rename",
                        self.strings.t("player.playlists.rename"),
                        false,
                        cx.listener(|this, _, _, cx| this.rename_named_playlist(cx)),
                    ))
                    .child(action_button(
                        "named-pl-export",
                        self.strings.t("player.playlists.export"),
                        false,
                        cx.listener(|this, _, _, cx| this.export_named_playlist_dialog(cx)),
                    ))
                    .child(action_button(
                        "named-pl-delete",
                        self.strings.t("player.playlists.delete"),
                        self.named_playlists.confirm_delete.is_some(),
                        cx.listener(move |this, _, _, cx| {
                            this.named_playlists.confirm_delete = Some(sel_del.clone());
                            cx.notify();
                        }),
                    )),
            );

            if let Some(ref pending_del) = self.named_playlists.confirm_delete {
                let del_name = pending_del.clone();
                card = card.child(
                    div()
                        .flex()
                        .flex_row()
                        .flex_wrap()
                        .gap(px(tema::SPACE_1))
                        .child(action_button(
                            "named-pl-del-confirm",
                            crate::i18n::tr_fmt("rust.ui.playlists.confirm_delete", &[pending_del]),
                            true,
                            cx.listener(move |this, _, _, cx| {
                                this.delete_named_playlist(del_name.clone(), cx);
                            }),
                        ))
                        .child(action_button(
                            "named-pl-del-cancel",
                            self.strings.t("main.action.cancel"),
                            false,
                            cx.listener(|this, _, _, cx| {
                                this.named_playlists.confirm_delete = None;
                                cx.notify();
                            }),
                        )),
                );
            }

            if !self.named_playlists.selected_entries.is_empty() {
                let mut entries_box = div().flex().flex_col().gap(px(2.0)).child(
                    div()
                        .text_size(sp(tema::FONT_SIZE_1 - 3.0))
                        .text_color(pal.text_muted.to_hsla())
                        .child(SharedString::from(self.strings.t("player.playlists.items"))),
                );
                for (i, entry) in self.named_playlists.selected_entries.iter().enumerate() {
                    let label = crate::playlists_ui::entry_display_name(entry);
                    let missing = entry.missing;
                    let target = entry.path.clone();
                    entries_box = entries_box.child(
                        div()
                            .id(("named-pl-entry", i))
                            .text_size(sp(tema::FONT_SIZE_1 - 3.0))
                            .text_color(if missing {
                                pal.danger_text.to_hsla()
                            } else {
                                pal.text_body.to_hsla()
                            })
                            .when(!missing, |el| {
                                el.cursor_pointer()
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.open_target_string(target.clone(), cx);
                                    }))
                            })
                            .child(SharedString::from(label)),
                    );
                }
                card = card.child(entries_box);
            }
        }

        if let Some(ref notice) = self.named_playlists.notice {
            card = card.child(
                div()
                    .text_size(sp(tema::FONT_SIZE_1 - 3.0))
                    .text_color(pal.renk_1.to_hsla())
                    .child(SharedString::from(notice.clone())),
            );
        }

        card.into_any_element()
    }

    fn refresh_embedded_subtitles(&mut self, cx: &mut Context<Self>) {
        let Some(expected) = self.current_media_path.clone() else {
            return;
        };
        let probe_path = expected.clone();
        let task = cx.background_executor().spawn(async move {
            let cancel = Cancel::default();
            crate::subtitles_ui::list_embedded_subtitles(&probe_path, &cancel).unwrap_or_default()
        });
        cx.spawn(async move |this, cx| {
            let tracks = task.await;
            let _ = this.update(cx, |app, cx| {
                if app.current_media_path.as_deref() != Some(expected.as_path()) {
                    return;
                }
                app.embedded_subtitles = tracks;
                app.selected_subtitle_ordinal = app
                    .embedded_subtitles
                    .iter()
                    .find(|t| t.extractable)
                    .map(|t| t.ordinal)
                    .unwrap_or(0);
                cx.notify();
            });
        })
        .detach();
    }

    fn start_subtitle_extract(&mut self, cx: &mut Context<Self>) {
        if self.subtitle_extract_handle.is_some() {
            return;
        }
        let Some(media) = self.current_media_path.clone() else {
            self.subtitle_extract_notice = Some(self.strings.t("player.subtitle.novideo"));
            cx.notify();
            return;
        };
        let ordinal = self.selected_subtitle_ordinal;
        let expected_media = media.clone();
        let handle = crate::subtitles_ui::SubtitleExtractHandle::start(media, ordinal);
        self.subtitle_extract_handle = Some(handle);
        self.subtitle_extract_media = Some(expected_media.clone());
        self.subtitle_extract_notice = Some(crate::i18n::tr("rust.ui.subtitles.extracting"));
        cx.notify();
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(120))
                    .await;
                let keep = this
                    .update(cx, |app, cx| {
                        let Some(ref handle) = app.subtitle_extract_handle else {
                            return false;
                        };
                        match handle.snapshot() {
                            crate::subtitles_ui::ExtractStatus::Running => true,
                            crate::subtitles_ui::ExtractStatus::Done(path) => {
                                app.subtitle_extract_handle = None;
                                app.subtitle_extract_media = None;
                                if app.current_media_path.as_deref()
                                    != Some(expected_media.as_path())
                                {
                                    return false;
                                }
                                let name = path
                                    .file_name()
                                    .map(|s| s.to_string_lossy().into_owned())
                                    .unwrap_or_else(|| path.to_string_lossy().into_owned());
                                let msg =
                                    crate::i18n::tr_fmt("rust.ui.subtitles.extracted", &[&name]);
                                app.subtitle_extract_notice = Some(msg.clone());
                                app.show_osd(msg);
                                cx.notify();
                                false
                            }
                            crate::subtitles_ui::ExtractStatus::Canceled => {
                                app.subtitle_extract_handle = None;
                                app.subtitle_extract_media = None;
                                if app.current_media_path.as_deref()
                                    != Some(expected_media.as_path())
                                {
                                    return false;
                                }
                                let msg = crate::i18n::tr("rust.ui.subtitles.extract_canceled");
                                app.subtitle_extract_notice = Some(msg.clone());
                                app.show_osd(msg);
                                cx.notify();
                                false
                            }
                            crate::subtitles_ui::ExtractStatus::Failed(err) => {
                                app.subtitle_extract_handle = None;
                                app.subtitle_extract_media = None;
                                if app.current_media_path.as_deref()
                                    != Some(expected_media.as_path())
                                {
                                    return false;
                                }
                                app.subtitle_extract_notice = Some(err.clone());
                                app.show_osd(err);
                                cx.notify();
                                false
                            }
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

    fn cancel_subtitle_extract(&mut self, cx: &mut Context<Self>) {
        if let Some(ref handle) = self.subtitle_extract_handle {
            handle.cancel();
            self.subtitle_extract_notice =
                Some(crate::i18n::tr("rust.ui.subtitles.extract_canceled"));
            cx.notify();
        }
    }

    fn render_subtitle_extract_section(&self, cx: &mut Context<Self>) -> AnyElement {
        let pal = palette();
        let running = self.subtitle_extract_handle.is_some();
        let mut card = div()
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
                    .text_size(sp(tema::FONT_SIZE_1 - 2.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(pal.text_label.to_hsla())
                    .child(crate::i18n::tr("rust.ui.subtitles.extract_title")),
            );
        if self.embedded_subtitles.len() > 1 {
            let mut tracks_row = div().flex().flex_row().flex_wrap().gap(px(tema::SPACE_1));
            for track in &self.embedded_subtitles {
                let ord = track.ordinal;
                let label = track.display_label();
                let selected = self.selected_subtitle_ordinal == ord;
                tracks_row = tracks_row.child(action_button_aria(
                    ("sub-extract-track", ord),
                    label.clone(),
                    format!(
                        "{}: {label}",
                        crate::i18n::tr("rust.ui.subtitles.track_select")
                    ),
                    selected,
                    cx.listener(move |this, _, _, cx| {
                        this.selected_subtitle_ordinal = ord;
                        cx.notify();
                    }),
                ));
            }
            card = card.child(tracks_row);
        }
        card = card.child(
            div()
                .flex()
                .flex_row()
                .flex_wrap()
                .gap(px(tema::SPACE_1))
                .child(action_button(
                    "sub-extract-run",
                    crate::i18n::tr("rust.ui.subtitles.extract_btn"),
                    false,
                    cx.listener(|this, _, _, cx| this.start_subtitle_extract(cx)),
                ))
                .when(running, |el| {
                    el.child(action_button(
                        "sub-extract-cancel",
                        self.strings.t("main.action.cancel"),
                        true,
                        cx.listener(|this, _, _, cx| this.cancel_subtitle_extract(cx)),
                    ))
                }),
        );
        if let Some(ref notice) = self.subtitle_extract_notice {
            card = card.child(
                div()
                    .text_size(sp(tema::FONT_SIZE_1 - 3.0))
                    .text_color(pal.renk_1.to_hsla())
                    .child(SharedString::from(notice.clone())),
            );
        }
        card.into_any_element()
    }

    fn search_online_subtitles(&mut self, cx: &mut Context<Self>) {
        if self.subtitles_online.searching || self.subtitles_online.downloading {
            return;
        }
        let Some(media) = self.current_media_path.clone() else {
            self.subtitles_online.notice = Some(self.strings.t("player.subtitle.novideo"));
            cx.notify();
            return;
        };
        if self.settings.opensubtitles_api_key.trim().is_empty() {
            self.subtitles_online.notice = Some(self.strings.t("player.subtitle.download.nokey"));
            cx.notify();
            return;
        }
        self.subtitles_online.searching = true;
        self.subtitles_online.candidates.clear();
        self.subtitles_online.notice = Some(self.strings.t("player.subtitle.download.working"));
        self.subtitles_online
            .cancel
            .store(false, std::sync::atomic::Ordering::Release);
        let sf = self.settings_file.clone();
        let key = self.settings.opensubtitles_api_key.clone();
        let ver = self.app_version.clone();
        let langs = self.settings.subtitle_search_languages.clone();
        let cancel = Arc::clone(&self.subtitles_online.cancel);
        cx.notify();

        let searched = media.clone();
        let task = cx.background_executor().spawn(async move {
            crate::subtitles_ui::search_subtitles_for_media(
                &sf, &key, &ver, &media, &langs, &cancel,
            )
        });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |app, cx| {
                app.subtitles_online.searching = false;
                if app.current_media_path.as_deref() != Some(searched.as_path()) {
                    app.subtitles_online.notice = None;
                    cx.notify();
                    return;
                }
                app.subtitles_online.candidates_for = Some(searched);
                if result.outcome == vidshrink_subtitles::SubtitleOutcome::Ok {
                    app.subtitles_online.candidates = result.candidates;
                    app.subtitles_online.notice = None;
                } else {
                    let msg = crate::subtitles_ui::localize_subtitle_outcome(result.outcome, 0);
                    app.subtitles_online.notice = Some(msg.clone());
                    app.show_osd(msg);
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn download_online_subtitle(
        &mut self,
        candidate: vidshrink_subtitles::SubtitleCandidate,
        cx: &mut Context<Self>,
    ) {
        if self.subtitles_online.downloading {
            return;
        }
        let Some(media) = self.current_media_path.clone() else {
            self.subtitles_online.notice = Some(self.strings.t("player.subtitle.novideo"));
            cx.notify();
            return;
        };
        if self.subtitles_online.candidates_for.as_ref() != Some(&media) {
            self.subtitles_online.candidates.clear();
            self.subtitles_online.notice = None;
            cx.notify();
            return;
        }
        self.subtitles_online.downloading = true;
        self.subtitles_online
            .cancel
            .store(false, std::sync::atomic::Ordering::Release);
        let sf = self.settings_file.clone();
        let key = self.settings.opensubtitles_api_key.clone();
        let ver = self.app_version.clone();
        let cancel = Arc::clone(&self.subtitles_online.cancel);
        cx.notify();

        let target = media.clone();
        let task = cx.background_executor().spawn(async move {
            crate::subtitles_ui::download_subtitle_for_media(
                &sf, &key, &ver, &candidate, &media, &cancel,
            )
        });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |app, cx| {
                app.subtitles_online.downloading = false;
                if result.outcome == vidshrink_subtitles::SubtitleOutcome::Ok
                    && let Some(path) = result.path
                {
                    if app.current_media_path.as_deref() == Some(target.as_path())
                        && let Some(ref engine) = app.mpv_engine
                    {
                        let _ = engine.add_subtitle(&path);
                    }
                    let fname = path
                        .file_name()
                        .map(|s| s.to_string_lossy().into_owned())
                        .unwrap_or_else(|| path.to_string_lossy().into_owned());
                    let msg = crate::i18n::tr_fmt("player.subtitle.download.done", &[&fname]);
                    app.subtitles_online.notice = Some(msg.clone());
                    app.show_osd(msg);
                } else {
                    let msg = crate::subtitles_ui::localize_subtitle_outcome(
                        result.outcome,
                        result.retry_after_seconds,
                    );
                    app.subtitles_online.notice = Some(msg.clone());
                    app.show_osd(msg);
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn render_subtitle_online_section(&self, cx: &mut Context<Self>) -> AnyElement {
        let pal = palette();
        let has_key = !self.settings.opensubtitles_api_key.trim().is_empty();
        let busy = self.subtitles_online.searching || self.subtitles_online.downloading;

        let mut card = div()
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
                    .text_size(sp(tema::FONT_SIZE_1 - 2.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(pal.text_label.to_hsla())
                    .child(SharedString::from(
                        self.strings.t("player.subtitle.download"),
                    )),
            );

        if !has_key {
            card = card
                .child(
                    div()
                        .text_size(sp(tema::FONT_SIZE_1 - 3.0))
                        .text_color(pal.text_muted.to_hsla())
                        .child(SharedString::from(
                            self.strings.t("player.subtitle.download.nokey"),
                        )),
                )
                .child(action_button(
                    "sub-online-getkey",
                    self.strings.t("player.subtitle.download.getkey"),
                    false,
                    cx.listener(|_, _, _, _| {
                        let _ = crate::core_bridges::open_url_in_browser(
                            vidshrink_subtitles::KEY_PAGE_URL,
                        );
                    }),
                ));
        } else {
            card = card.child(
                div()
                    .flex()
                    .flex_row()
                    .flex_wrap()
                    .gap(px(tema::SPACE_1))
                    .child(action_button(
                        "sub-online-search",
                        crate::i18n::tr("rust.ui.subtitles.search_btn"),
                        false,
                        cx.listener(|this, _, _, cx| this.search_online_subtitles(cx)),
                    ))
                    .when(busy, |el| {
                        el.child(action_button(
                            "sub-online-cancel",
                            self.strings.t("main.action.cancel"),
                            true,
                            cx.listener(|this, _, _, cx| {
                                this.subtitles_online
                                    .cancel
                                    .store(true, std::sync::atomic::Ordering::Release);
                                cx.notify();
                            }),
                        ))
                    }),
            );
        }

        if let Some(ref notice) = self.subtitles_online.notice {
            card = card.child(
                div()
                    .text_size(sp(tema::FONT_SIZE_1 - 3.0))
                    .text_color(pal.renk_1.to_hsla())
                    .child(SharedString::from(notice.clone())),
            );
        }

        let shown = if self.subtitles_online.candidates_for == self.current_media_path {
            self.subtitles_online.candidates.as_slice()
        } else {
            &[]
        };
        for (idx, cand) in shown.iter().take(10).enumerate() {
            let title = if !cand.release.is_empty() {
                format!("[{}] {}", cand.language, cand.release)
            } else {
                format!("[{}] {}", cand.language, cand.file_name)
            };
            let cand_clone = cand.clone();
            card = card.child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .gap(px(tema::SPACE_1))
                    .child(
                        div()
                            .flex_1()
                            .text_size(sp(tema::FONT_SIZE_1 - 3.0))
                            .text_color(pal.text_body.to_hsla())
                            .child(SharedString::from(title)),
                    )
                    .child(action_button(
                        ("sub-online-dl", idx),
                        crate::i18n::tr("rust.ui.subtitles.download_btn"),
                        false,
                        cx.listener(move |this, _, _, cx| {
                            this.download_online_subtitle(cand_clone.clone(), cx);
                        }),
                    )),
            );
        }

        card.into_any_element()
    }
}

type AbLoop = (Option<f64>, Option<f64>);

fn ab_loop_after(command: &str, pos: f64, (a, b): AbLoop) -> Option<AbLoop> {
    match command {
        "LoopStart" => Some((Some(pos), b.filter(|end| *end > pos))),
        "LoopEnd" => {
            let start = a.unwrap_or(0.0);
            (pos > start).then_some((Some(start), Some(pos)))
        }
        "LoopClear" => Some((None, None)),
        _ => None,
    }
}

#[cfg(test)]
mod ab_loop_tests {
    use super::ab_loop_after;

    #[test]
    fn loop_commands_set_start_end_and_clear_separately() {
        let both = (Some(2.0), Some(8.0));
        assert_eq!(
            ab_loop_after("LoopStart", 5.0, both),
            Some((Some(5.0), Some(8.0)))
        );
        assert_eq!(
            ab_loop_after("LoopStart", 9.0, both),
            Some((Some(9.0), None))
        );
        assert_eq!(
            ab_loop_after("LoopEnd", 6.0, both),
            Some((Some(2.0), Some(6.0)))
        );
        assert_eq!(
            ab_loop_after("LoopEnd", 3.0, (None, None)),
            Some((Some(0.0), Some(3.0)))
        );
        assert_eq!(ab_loop_after("LoopEnd", 1.0, both), None);
        assert_eq!(ab_loop_after("LoopClear", 5.0, both), Some((None, None)));
    }
}
