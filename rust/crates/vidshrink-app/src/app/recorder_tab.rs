use super::*;
use gpui::{WindowBackgroundAppearance, WindowBounds, WindowKind, WindowOptions, size};
use std::sync::Mutex as StdMutex;
use vidshrink_core::engine::retry::megabytes;
use vidshrink_recorder::audio::AudioSourceRole;
use vidshrink_recorder::replay::SECONDS_CHOICES as REPLAY_SECONDS_CHOICES;
use vidshrink_recorder::system_audio::SystemAudioState;
use vidshrink_recorder::{
    RecorderContainer, RecorderRateControl, RecorderRegion, RecorderTargetKind, ScreenBounds,
};

use crate::recorder::{
    COUNTDOWN_CHOICES, FPS_CHOICES, RecorderPhase, SCALE_CHOICES, build_recorder_request,
    format_ticks_mmss, next_recording_path, next_snapshot_path,
};
use crate::recorder_targets::{
    cursor_position, display_handle, enumerate_dda_outputs, enumerate_screens,
    enumerate_window_titles, region_within,
};

struct RegionPickerOverlay {
    screen: ScreenBounds,
    anchor: Option<(i32, i32)>,
    drag_start: Option<(f32, f32)>,
    drag_current: Option<(f32, f32)>,
    result_slot: Arc<StdMutex<Option<RecorderRegion>>>,
    focus_handle: FocusHandle,
}

impl RegionPickerOverlay {
    fn new(
        screen: ScreenBounds,
        result_slot: Arc<StdMutex<Option<RecorderRegion>>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let focus_handle = cx.focus_handle();
        window.focus(&focus_handle, cx);
        Self {
            screen,
            anchor: None,
            drag_start: None,
            drag_current: None,
            result_slot,
            focus_handle,
        }
    }

    fn physical(&self, at: (f32, f32), window: &Window) -> (i32, i32) {
        cursor_position().unwrap_or_else(|| {
            let scale = window.scale_factor();
            (
                self.screen.x + (at.0 * scale).round() as i32,
                self.screen.y + (at.1 * scale).round() as i32,
            )
        })
    }

    fn current_rect(&self) -> Option<(f32, f32, f32, f32)> {
        let (x0, y0) = self.drag_start?;
        let (x1, y1) = self.drag_current?;
        let left = x0.min(x1);
        let top = y0.min(y1);
        let w = (x1 - x0).abs();
        let h = (y1 - y0).abs();
        Some((left, top, w, h))
    }
}

impl Render for RegionPickerOverlay {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let pal = palette();
        let rect = self.current_rect();
        let hint = crate::i18n::tr("recorder.target.region-draw-hint");
        div()
            .id("region-picker-root")
            .track_focus(&self.focus_handle)
            .size_full()
            .relative()
            .cursor_crosshair()
            .bg(gpui::hsla(0.0, 0.0, 0.0, 0.35))
            .on_key_down(cx.listener(|_this, ev: &KeyDownEvent, window, _cx| {
                if ev.keystroke.key.as_str() == "escape" {
                    window.remove_window();
                }
            }))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, ev: &MouseDownEvent, window, cx| {
                    let pt = (f32::from(ev.position.x), f32::from(ev.position.y));
                    this.anchor = Some(this.physical(pt, window));
                    this.drag_start = Some(pt);
                    this.drag_current = Some(pt);
                    cx.notify();
                }),
            )
            .on_mouse_move(cx.listener(|this, ev: &MouseMoveEvent, _window, cx| {
                if this.drag_start.is_some() {
                    this.drag_current = Some((f32::from(ev.position.x), f32::from(ev.position.y)));
                    cx.notify();
                }
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, ev: &MouseUpEvent, window, _cx| {
                    if let Some(start) = this.anchor {
                        let at = (f32::from(ev.position.x), f32::from(ev.position.y));
                        let end = this.physical(at, window);
                        if (end.0 - start.0).abs() >= 16 && (end.1 - start.1).abs() >= 16 {
                            *this.result_slot.lock().unwrap_or_else(|e| e.into_inner()) =
                                Some(region_within(this.screen, start, end));
                        }
                    }
                    window.remove_window();
                }),
            )
            .child(
                div()
                    .absolute()
                    .top(px(24.0))
                    .left(px(24.0))
                    .px(px(tema::SPACE_3))
                    .py(px(tema::SPACE_2))
                    .rounded(px(tema::RADIUS))
                    .bg(pal.panel.to_hsla())
                    .border_1()
                    .border_color(pal.renk_1.to_hsla())
                    .text_color(pal.text_body.to_hsla())
                    .text_size(sp(tema::FONT_SIZE_1))
                    .child(SharedString::from(hint)),
            )
            .when_some(rect, |el, (left, top, w, h)| {
                el.child(
                    div()
                        .absolute()
                        .left(px(left))
                        .top(px(top))
                        .w(px(w.max(2.0)))
                        .h(px(h.max(2.0)))
                        .border_2()
                        .border_color(pal.renk_1.to_hsla())
                        .bg(gpui::hsla(0.55, 0.7, 0.5, 0.14)),
                )
            })
    }
}

impl VidShrinkApp {
    pub(super) fn persist_recorder_settings(&self) {
        if self.bench.is_none() {
            let _ = self.recorder_settings.save_to(&self.window_dir);
        }
    }

    pub(super) fn recorder_output_dir(&self) -> PathBuf {
        self.recorder_settings
            .resolved_output_dir(&self.storage_dir)
    }

    pub(super) fn refresh_recorder_targets(&mut self, invalidate_devices: bool) {
        self.recorder_screens = enumerate_screens();
        self.recorder_windows = enumerate_window_titles();
        self.recorder_dda = enumerate_dda_outputs();
        self.recorder_worker.refresh_devices(invalidate_devices);
        if self.recorder_settings.target == RecorderTargetKind::Device
            && let Some(ref dev) = self.recorder_settings.device_name
        {
            self.recorder_worker.load_camera_modes(dev.clone());
        }
    }

    pub(super) fn open_region_picker(&mut self, cx: &mut Context<Self>) {
        self.recorder_screens = enumerate_screens();
        let Some(screen) = self
            .recorder_screens
            .get(self.recorder_settings.screen_index.max(0) as usize)
            .or_else(|| self.recorder_screens.first())
            .copied()
        else {
            return;
        };
        let handle = display_handle(screen);
        let display = cx
            .displays()
            .into_iter()
            .find(|display| handle == Some(u64::from(display.id())))
            .or_else(|| cx.primary_display());
        let bounds = display.as_ref().map_or_else(
            || {
                Bounds::new(
                    gpui::point(px(0.0), px(0.0)),
                    size(px(screen.width as f32), px(screen.height as f32)),
                )
            },
            |display| display.bounds(),
        );
        let slot = Arc::clone(&self.recorder_region_pick);
        *slot.lock().unwrap_or_else(|e| e.into_inner()) = None;
        let opening = cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                titlebar: None,
                kind: WindowKind::PopUp,
                is_movable: false,
                is_resizable: false,
                display_id: display.map(|display| display.id()),
                window_background: WindowBackgroundAppearance::Transparent,
                ..Default::default()
            },
            move |window, cx| cx.new(|cx| RegionPickerOverlay::new(screen, slot, window, cx)),
        );
        cx.spawn(async move |_, _| {
            let _ = opening.await;
        })
        .detach();
    }

    pub(super) fn pick_recorder_output_dir(&mut self, cx: &mut Context<Self>) {
        let rx = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some(crate::i18n::tr("recorder.output.title").into()),
        });
        cx.spawn(async move |this, cx| {
            if let Ok(Ok(Some(paths))) = rx.await
                && let Some(dir) = paths.into_iter().next()
            {
                let _ = this.update(cx, |app, cx| {
                    app.recorder_settings.output_folder = Some(dir.to_string_lossy().into_owned());
                    app.persist_recorder_settings();
                    app.recorder_worker.scan_orphans(dir);
                    cx.notify();
                });
            }
        })
        .detach();
    }

    pub(super) fn recorder_validation(
        &self,
    ) -> Result<(vidshrink_recorder::RecorderRequest, PathBuf), Vec<String>> {
        let snap = self.recorder_worker.snapshot();
        build_recorder_request(
            &self.recorder_settings,
            &snap.devices,
            &self.recorder_screens,
            &self.recorder_dda,
            &self.recorder_output_dir(),
        )
    }

    pub(super) fn start_recorder_flow(&mut self, cx: &mut Context<Self>) -> Result<(), String> {
        let snap = self.recorder_worker.snapshot();
        if snap.phase != RecorderPhase::Idle || self.recorder_countdown_until.is_some() {
            return Err(crate::i18n::tr("recorder.strip.live"));
        }
        let (request, output) = self.recorder_validation().map_err(|errs| errs.join(" "))?;
        let countdown = self.recorder_settings.countdown_seconds;
        if countdown > 0 {
            self.recorder_countdown_until =
                Some(Instant::now() + Duration::from_secs(u64::from(countdown)));
            self.recorder_pending_start = Some((request, output));
            cx.notify();
            return Ok(());
        }
        let fmt = crate::i18n::tr("recorder.chapter.title");
        self.recorder_worker.start(request, output, fmt);
        cx.notify();
        Ok(())
    }

    pub(super) fn start_recorder_now_for_control(
        &mut self,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        let snap = self.recorder_worker.snapshot();
        if snap.phase != RecorderPhase::Idle || self.recorder_countdown_until.is_some() {
            return Err(crate::i18n::tr("recorder.strip.live"));
        }
        let (request, output) = self.recorder_validation().map_err(|errs| errs.join(" "))?;
        let fmt = crate::i18n::tr("recorder.chapter.title");
        self.recorder_worker.start(request, output, fmt);
        cx.notify();
        Ok(())
    }

    pub(super) fn cancel_recorder_countdown(&mut self, cx: &mut Context<Self>) {
        self.recorder_countdown_until = None;
        self.recorder_pending_start = None;
        cx.notify();
    }

    pub(super) fn watch_recorder(cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            let mut last = String::new();
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(150))
                    .await;
                let alive = this.update(cx, |app, cx| {
                    let counting = app.recorder_countdown_until.is_some();
                    let active = app.tick_recorder(cx);
                    if app.bench.is_none() {
                        app.sleep_blocker.set_active(SleepOwner::Recorder, active);
                    }
                    let now = app.recorder_worker.fingerprint();
                    if counting || now != last {
                        last = now;
                        cx.notify();
                    }
                });
                if alive.is_err() {
                    break;
                }
            }
        })
        .detach();
    }

    pub(super) fn tick_recorder(&mut self, cx: &mut Context<Self>) -> bool {
        let mut active = false;
        if let Some(region) = self
            .recorder_region_pick
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .take()
        {
            self.recorder_settings.target = RecorderTargetKind::Region;
            self.recorder_settings.region_x = region.x;
            self.recorder_settings.region_y = region.y;
            self.recorder_settings.region_width = region.width;
            self.recorder_settings.region_height = region.height;
            self.persist_recorder_settings();
            cx.notify();
        }
        if let Some(until) = self.recorder_countdown_until {
            active = true;
            if Instant::now() >= until {
                self.recorder_countdown_until = None;
                if let Some((request, output)) = self.recorder_pending_start.take() {
                    let fmt = crate::i18n::tr("recorder.chapter.title");
                    self.recorder_worker.start(request, output, fmt);
                }
                cx.notify();
            }
        }
        let snap = self.recorder_worker.snapshot();
        active || snap.phase != RecorderPhase::Idle || snap.replay_running || snap.delivery_busy
    }

    pub(super) fn take_recorder_snapshot(&mut self, cx: &mut Context<Self>) {
        let snap = self.recorder_worker.snapshot();
        let output = next_snapshot_path(&self.recorder_output_dir());
        let req = if snap.phase == RecorderPhase::Idle {
            match self.recorder_validation() {
                Ok((req, _)) => Some(req),
                Err(errs) => {
                    self.show_osd(errs.join(" "));
                    cx.notify();
                    return;
                }
            }
        } else {
            None
        };
        self.recorder_worker.take_snapshot(req, output);
        cx.notify();
    }

    pub(super) fn toggle_recorder_replay(&mut self, cx: &mut Context<Self>) {
        let snap = self.recorder_worker.snapshot();
        if snap.replay_running {
            self.recorder_worker.stop_replay();
            cx.notify();
            return;
        }
        match self.recorder_validation() {
            Ok((request, _)) => {
                self.recorder_worker.start_replay(
                    request,
                    self.recorder_output_dir(),
                    self.recorder_settings.replay_seconds,
                );
            }
            Err(errs) => {
                self.show_osd(errs.join(" "));
            }
        }
        cx.notify();
    }

    pub(super) fn save_recorder_replay(&mut self, cx: &mut Context<Self>) {
        let output = next_recording_path(
            &self.recorder_output_dir(),
            RecorderContainer::Mkv,
            self.recorder_settings.name_pattern.as_deref(),
            self.recorder_settings.window_title.as_deref(),
        );
        self.recorder_worker.save_replay(output);
        cx.notify();
    }

    pub(super) fn render_recorder_tab(&self, cx: &mut Context<Self>) -> AnyElement {
        let pal = palette();
        let snap = self.recorder_worker.snapshot();
        let validation = self.recorder_validation();
        let validation_errors = validation.as_ref().err().cloned().unwrap_or_default();
        let is_valid = validation.is_ok();
        let countdown_left = self.recorder_countdown_until.map(|until| {
            until
                .saturating_duration_since(Instant::now())
                .as_secs()
                .saturating_add(1)
        });
        let locked = snap.phase != RecorderPhase::Idle || countdown_left.is_some();

        let status_label = if let Some(secs) = countdown_left {
            crate::i18n::tr_fmt("recorder.countdown.left", &[&secs.to_string()])
        } else {
            match snap.phase {
                RecorderPhase::Idle => crate::i18n::tr("recorder.strip.idle"),
                RecorderPhase::Running => crate::i18n::tr("recorder.strip.live"),
                RecorderPhase::Paused => crate::i18n::tr("recorder.strip.paused"),
                RecorderPhase::Finishing => crate::i18n::tr("rust.ui.recorder.finishing"),
                RecorderPhase::Undelivered => crate::i18n::tr("rust.ui.recorder.undelivered"),
            }
        };

        let elapsed_str = format_ticks_mmss(snap.progress.captured_ticks);
        let size_mb = megabytes(snap.progress.bytes);
        let metrics = format!(
            "{}: {}  ·  {}: {}  ·  {}: {}  ·  {:.2} MB",
            crate::i18n::tr("recorder.strip.elapsed"),
            elapsed_str,
            crate::i18n::tr("recorder.strip.frames"),
            snap.progress.frames,
            crate::i18n::tr("recorder.strip.dropped"),
            snap.progress.dropped,
            size_mb
        );

        let mut strip_buttons = div()
            .flex()
            .flex_row()
            .flex_wrap()
            .items_center()
            .gap(px(tema::SPACE_2));

        if countdown_left.is_some() {
            strip_buttons = strip_buttons.child(action_button(
                "rec-countdown-cancel",
                crate::i18n::tr("recorder.countdown.cancel"),
                false,
                cx.listener(|this, _, _, cx| this.cancel_recorder_countdown(cx)),
            ));
        } else if snap.phase == RecorderPhase::Idle {
            strip_buttons = strip_buttons.child(
                div()
                    .id("rec-start")
                    .role(Role::Button)
                    .aria_label(SharedString::from(crate::i18n::tr("recorder.strip.start")))
                    .px(px(tema::SPACE_3))
                    .py(px(tema::SPACE_1 + 2.0))
                    .rounded(px(tema::RADIUS))
                    .bg(if is_valid {
                        pal.renk_1.to_hsla()
                    } else {
                        pal.surface.to_hsla()
                    })
                    .text_color(if is_valid {
                        pal.on_renk_1.to_hsla()
                    } else {
                        pal.text_muted.to_hsla()
                    })
                    .border_1()
                    .border_color(if is_valid {
                        pal.renk_1.to_hsla()
                    } else {
                        pal.border_default.to_hsla()
                    })
                    .when(is_valid, |el| {
                        el.cursor_pointer().on_click(cx.listener(|this, _, _, cx| {
                            if let Err(err) = this.start_recorder_flow(cx) {
                                this.show_osd(err);
                                cx.notify();
                            }
                        }))
                    })
                    .child(crate::i18n::tr("recorder.strip.start")),
            );
        } else if snap.phase == RecorderPhase::Finishing {
            strip_buttons = strip_buttons.child(action_button(
                "rec-cancel-delivery",
                crate::i18n::tr("rust.ui.recorder.cancel_delivery"),
                false,
                cx.listener(|this, _, _, cx| {
                    this.recorder_worker.cancel_delivery();
                    cx.notify();
                }),
            ));
        } else if snap.phase == RecorderPhase::Undelivered {
            strip_buttons = strip_buttons
                .child(action_button(
                    "rec-retry-delivery",
                    crate::i18n::tr("rust.ui.recorder.retry_delivery"),
                    true,
                    cx.listener(|this, _, _, cx| {
                        this.recorder_worker.finish();
                        cx.notify();
                    }),
                ))
                .child(action_button(
                    "rec-discard-undelivered",
                    crate::i18n::tr("recorder.hotkeys.discard"),
                    false,
                    cx.listener(|this, _, _, cx| {
                        this.recorder_worker.cancel_session();
                        cx.notify();
                    }),
                ));
        } else {
            strip_buttons = strip_buttons
                .child(action_button(
                    "rec-pause-resume",
                    if snap.phase == RecorderPhase::Paused {
                        crate::i18n::tr("recorder.strip.resume")
                    } else {
                        crate::i18n::tr("recorder.strip.pause")
                    },
                    snap.phase == RecorderPhase::Paused,
                    cx.listener(|this, _, _, cx| {
                        if this.recorder_worker.snapshot().phase == RecorderPhase::Paused {
                            this.recorder_worker.resume();
                        } else {
                            this.recorder_worker.pause();
                        }
                        cx.notify();
                    }),
                ))
                .child(action_button(
                    "rec-stop",
                    crate::i18n::tr("recorder.strip.stop"),
                    true,
                    cx.listener(|this, _, _, cx| {
                        this.recorder_worker.finish();
                        cx.notify();
                    }),
                ))
                .child(action_button(
                    "rec-cancel",
                    crate::i18n::tr("recorder.hotkeys.discard"),
                    false,
                    cx.listener(|this, _, _, cx| {
                        this.recorder_worker.cancel_session();
                        cx.notify();
                    }),
                ))
                .child(action_button(
                    "rec-mark",
                    if snap.marks_count > 0 {
                        format!(
                            "{} ({})",
                            crate::i18n::tr("recorder.hotkeys.chapter"),
                            snap.marks_count
                        )
                    } else {
                        crate::i18n::tr("recorder.hotkeys.chapter")
                    },
                    false,
                    cx.listener(|this, _, _, cx| {
                        this.recorder_worker.mark_chapter();
                        cx.notify();
                    }),
                ));
            if self.recorder_settings.push_to_talk
                && self.recorder_settings.microphone_name.is_some()
            {
                let mic_open = snap.mic_open;
                strip_buttons = strip_buttons.child(action_button(
                    "rec-ptt-btn",
                    if mic_open {
                        crate::i18n::tr("rust.ui.recorder.ptt_hold")
                    } else {
                        crate::i18n::tr("rust.ui.recorder.ptt_muted")
                    },
                    mic_open,
                    cx.listener(move |this, _, _, cx| {
                        this.recorder_worker.set_microphone(!mic_open);
                        cx.notify();
                    }),
                ));
            }
        }

        if self.recorder_settings.target != RecorderTargetKind::AudioOnly {
            strip_buttons = strip_buttons.child(action_button(
                "rec-snapshot",
                crate::i18n::tr("recorder.strip.snapshot"),
                false,
                cx.listener(|this, _, _, cx| this.take_recorder_snapshot(cx)),
            ));
        }

        let control_strip = div()
            .p(px(tema::SPACE_3))
            .rounded(px(tema::RADIUS))
            .bg(pal.panel.to_hsla())
            .border_1()
            .border_color(if snap.phase == RecorderPhase::Running {
                pal.renk_1.to_hsla()
            } else {
                pal.border_default.to_hsla()
            })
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
                            .flex()
                            .flex_col()
                            .gap(px(2.0))
                            .child(
                                div()
                                    .text_size(sp(tema::FONT_SIZE_2))
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(pal.renk_1.to_hsla())
                                    .child(SharedString::from(status_label)),
                            )
                            .child(
                                div()
                                    .text_size(sp(tema::FONT_SIZE_1 - 2.0))
                                    .text_color(pal.text_muted.to_hsla())
                                    .child(SharedString::from(metrics)),
                            ),
                    )
                    .child(strip_buttons),
            );

        let mut notices = div().flex().flex_col().gap(px(tema::SPACE_1));
        if let Some(sys_state) = snap.system_audio_state {
            let msg = match sys_state {
                SystemAudioState::Switched => {
                    Some(crate::i18n::tr("recorder.audio.loopback.switched"))
                }
                SystemAudioState::Unavailable => {
                    Some(crate::i18n::tr("recorder.audio.loopback.lost"))
                }
                SystemAudioState::Capturing => None,
            };
            if let Some(text) = msg {
                notices = notices.child(
                    div()
                        .p(px(tema::SPACE_2))
                        .rounded(px(tema::RADIUS))
                        .bg(pal.surface.to_hsla())
                        .border_1()
                        .border_color(pal.renk_1.to_hsla())
                        .text_size(sp(tema::FONT_SIZE_1 - 1.0))
                        .text_color(pal.text_body.to_hsla())
                        .child(SharedString::from(text)),
                );
            }
        }
        if !locked && !validation_errors.is_empty() {
            for err in &validation_errors {
                notices = notices.child(
                    div()
                        .p(px(tema::SPACE_2))
                        .rounded(px(tema::RADIUS))
                        .bg(pal.surface.to_hsla())
                        .border_1()
                        .border_color(pal.border_default.to_hsla())
                        .text_size(sp(tema::FONT_SIZE_1 - 1.0))
                        .text_color(pal.text_muted.to_hsla())
                        .child(SharedString::from(err.clone())),
                );
            }
        }
        if let Some(ref err) = snap.last_error {
            notices = notices.child(
                div()
                    .p(px(tema::SPACE_2))
                    .rounded(px(tema::RADIUS))
                    .bg(pal.surface.to_hsla())
                    .border_1()
                    .border_color(pal.renk_1.to_hsla())
                    .text_size(sp(tema::FONT_SIZE_1 - 1.0))
                    .text_color(pal.text_body.to_hsla())
                    .child(SharedString::from(err.clone())),
            );
        }
        if let Some(ref note) = snap.status_note {
            notices = notices.child(
                div()
                    .p(px(tema::SPACE_2))
                    .rounded(px(tema::RADIUS))
                    .bg(pal.surface.to_hsla())
                    .border_1()
                    .border_color(pal.border_default.to_hsla())
                    .text_size(sp(tema::FONT_SIZE_1 - 1.0))
                    .text_color(pal.text_body.to_hsla())
                    .child(SharedString::from(note.clone())),
            );
        }
        for (idx, orphan) in snap.orphans.iter().enumerate() {
            let name = orphan
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("capture")
                .to_string();
            let orphan_rec = orphan.clone();
            let orphan_dis = orphan.clone();
            notices = notices.child(
                div()
                    .p(px(tema::SPACE_2))
                    .rounded(px(tema::RADIUS))
                    .bg(pal.panel.to_hsla())
                    .border_1()
                    .border_color(pal.renk_1.to_hsla())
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
                                "recorder.recover.found",
                                &[&name],
                            ))),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .gap(px(tema::SPACE_1))
                            .child(action_button(
                                ("rec-recover", idx),
                                crate::i18n::tr("recorder.recover.action"),
                                true,
                                cx.listener(move |this, _, _, cx| {
                                    let target = next_recording_path(
                                        &this.recorder_output_dir(),
                                        RecorderContainer::Mkv,
                                        this.recorder_settings.name_pattern.as_deref(),
                                        None,
                                    );
                                    this.recorder_worker
                                        .recover_orphan(orphan_rec.clone(), target);
                                    cx.notify();
                                }),
                            ))
                            .child(action_button(
                                ("rec-orphan-dismiss", idx),
                                crate::i18n::tr("rust.ui.recorder.dismiss"),
                                false,
                                cx.listener(move |this, _, _, cx| {
                                    this.recorder_worker.dismiss_orphan(&orphan_dis);
                                    cx.notify();
                                }),
                            )),
                    ),
            );
        }

        let target_kinds = [
            (
                RecorderTargetKind::Screen,
                "recorder.target.screen",
                "rec-t-screen",
            ),
            (
                RecorderTargetKind::Window,
                "recorder.target.window",
                "rec-t-window",
            ),
            (
                RecorderTargetKind::Region,
                "recorder.target.region",
                "rec-t-region",
            ),
            (
                RecorderTargetKind::AudioOnly,
                "recorder.target.audio",
                "rec-t-audio",
            ),
            (
                RecorderTargetKind::Device,
                "recorder.target.device",
                "rec-t-device",
            ),
        ];
        let mut target_row = div().flex().flex_row().flex_wrap().gap(px(tema::SPACE_1));
        for (kind, key, id) in target_kinds {
            let active = self.recorder_settings.target == kind;
            target_row = target_row.child(action_button(
                id,
                crate::i18n::tr(key),
                active,
                cx.listener(move |this, _, _, cx| {
                    if !locked {
                        this.recorder_settings.target = kind;
                        this.persist_recorder_settings();
                        if kind == RecorderTargetKind::Window {
                            this.recorder_windows = enumerate_window_titles();
                        } else if kind == RecorderTargetKind::Screen {
                            this.recorder_screens = enumerate_screens();
                        } else if kind == RecorderTargetKind::Device
                            && let Some(ref dev) = this.recorder_settings.device_name
                        {
                            this.recorder_worker.load_camera_modes(dev.clone());
                        }
                        cx.notify();
                    }
                }),
            ));
        }

        let mut target_detail = div().flex().flex_col().gap(px(tema::SPACE_2));
        match self.recorder_settings.target {
            RecorderTargetKind::Screen => {
                let mut row = div().flex().flex_row().flex_wrap().gap(px(tema::SPACE_1));
                for screen in &self.recorder_screens {
                    let idx = screen.index;
                    let active = self.recorder_settings.screen_index == idx;
                    let label = crate::i18n::tr_fmt(
                        "recorder.target.screen-item",
                        &[
                            &(idx + 1).to_string(),
                            &screen.width.to_string(),
                            &screen.height.to_string(),
                        ],
                    );
                    row = row.child(action_button(
                        ("rec-screen", idx as usize),
                        label,
                        active,
                        cx.listener(move |this, _, _, cx| {
                            if !locked {
                                this.recorder_settings.screen_index = idx;
                                this.persist_recorder_settings();
                                cx.notify();
                            }
                        }),
                    ));
                }
                row = row.child(action_button(
                    "rec-screen-refresh",
                    crate::i18n::tr("recorder.target.window-refresh"),
                    false,
                    cx.listener(|this, _, _, cx| {
                        this.recorder_screens = enumerate_screens();
                        cx.notify();
                    }),
                ));
                target_detail = target_detail.child(row);
            }
            RecorderTargetKind::Window => {
                let mut row = div().flex().flex_row().flex_wrap().gap(px(tema::SPACE_1));
                for (idx, title) in self.recorder_windows.iter().take(18).enumerate() {
                    let active =
                        self.recorder_settings.window_title.as_deref() == Some(title.as_str());
                    let chosen = title.clone();
                    let short = if title.chars().count() > 36 {
                        format!("{}…", title.chars().take(35).collect::<String>())
                    } else {
                        title.clone()
                    };
                    row = row.child(action_button(
                        ("rec-win", idx),
                        short,
                        active,
                        cx.listener(move |this, _, _, cx| {
                            if !locked {
                                this.recorder_settings.window_title = Some(chosen.clone());
                                this.persist_recorder_settings();
                                cx.notify();
                            }
                        }),
                    ));
                }
                row = row.child(action_button(
                    "rec-win-refresh",
                    crate::i18n::tr("recorder.target.window-refresh"),
                    false,
                    cx.listener(|this, _, _, cx| {
                        this.recorder_windows = enumerate_window_titles();
                        cx.notify();
                    }),
                ));
                target_detail = target_detail.child(row);
            }
            RecorderTargetKind::Region => {
                let summary = format!(
                    "{}: {} · {}: {} · {}: {} · {}: {}",
                    crate::i18n::tr("recorder.target.region-x"),
                    self.recorder_settings.region_x,
                    crate::i18n::tr("recorder.target.region-y"),
                    self.recorder_settings.region_y,
                    crate::i18n::tr("recorder.target.region-width"),
                    self.recorder_settings.region_width,
                    crate::i18n::tr("recorder.target.region-height"),
                    self.recorder_settings.region_height
                );
                target_detail = target_detail.child(
                    div()
                        .flex()
                        .flex_row()
                        .flex_wrap()
                        .items_center()
                        .gap(px(tema::SPACE_2))
                        .child(
                            div()
                                .text_size(sp(tema::FONT_SIZE_1 - 1.0))
                                .text_color(pal.text_body.to_hsla())
                                .child(SharedString::from(summary)),
                        )
                        .child(action_button(
                            "rec-region-draw",
                            crate::i18n::tr("recorder.target.region-draw"),
                            false,
                            cx.listener(move |this, _, _, cx| {
                                if !locked {
                                    this.open_region_picker(cx);
                                }
                            }),
                        )),
                );
            }
            RecorderTargetKind::Device => {
                let mut dev_row = div().flex().flex_row().flex_wrap().gap(px(tema::SPACE_1));
                for (idx, dev) in snap.devices.video.iter().enumerate() {
                    let active =
                        self.recorder_settings.device_name.as_deref() == Some(dev.as_str());
                    let chosen = dev.clone();
                    dev_row = dev_row.child(action_button(
                        ("rec-vdev", idx),
                        dev.clone(),
                        active,
                        cx.listener(move |this, _, _, cx| {
                            if !locked {
                                this.recorder_settings.device_name = Some(chosen.clone());
                                this.recorder_settings.device_mode = None;
                                this.persist_recorder_settings();
                                this.recorder_worker.load_camera_modes(chosen.clone());
                                cx.notify();
                            }
                        }),
                    ));
                }
                target_detail = target_detail.child(dev_row);
                if !snap.camera_modes.is_empty() {
                    let mut mode_row = div().flex().flex_row().flex_wrap().gap(px(tema::SPACE_1));
                    mode_row = mode_row.child(action_button(
                        "rec-vmode-auto",
                        crate::i18n::tr("recorder.target.device-mode.auto"),
                        self.recorder_settings.device_mode.is_none(),
                        cx.listener(move |this, _, _, cx| {
                            if !locked {
                                this.recorder_settings.device_mode = None;
                                this.persist_recorder_settings();
                                cx.notify();
                            }
                        }),
                    ));
                    for (idx, mode) in snap.camera_modes.iter().take(12).enumerate() {
                        let m = *mode;
                        let active = self.recorder_settings.device_mode.is_some_and(|cur| {
                            cur.width == m.width
                                && cur.height == m.height
                                && (cur.fps - m.fps).abs() < 0.1
                        });
                        let label = crate::i18n::tr_fmt(
                            "recorder.target.device-mode.item",
                            &[
                                &m.width.to_string(),
                                &m.height.to_string(),
                                &format!("{:.0}", m.fps),
                            ],
                        );
                        mode_row = mode_row.child(action_button(
                            ("rec-vmode", idx),
                            label,
                            active,
                            cx.listener(move |this, _, _, cx| {
                                if !locked {
                                    this.recorder_settings.device_mode = Some(m);
                                    this.persist_recorder_settings();
                                    cx.notify();
                                }
                            }),
                        ));
                    }
                    target_detail = target_detail.child(mode_row);
                }
            }
            RecorderTargetKind::AudioOnly => {}
        }

        let target_card = div()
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
                    .text_size(sp(tema::FONT_SIZE_2))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(pal.text_label.to_hsla())
                    .child(crate::i18n::tr("recorder.target.title")),
            )
            .child(target_row)
            .child(target_detail);

        let containers = [
            (RecorderContainer::Mp4, "MP4", "rec-cont-mp4"),
            (RecorderContainer::Mkv, "MKV", "rec-cont-mkv"),
            (RecorderContainer::Mov, "MOV", "rec-cont-mov"),
            (RecorderContainer::Gif, "GIF", "rec-cont-gif"),
        ];
        let mut container_row = div()
            .flex()
            .flex_row()
            .flex_wrap()
            .items_center()
            .gap(px(tema::SPACE_1))
            .child(
                div()
                    .text_size(sp(tema::FONT_SIZE_1 - 2.0))
                    .text_color(pal.text_label.to_hsla())
                    .child(crate::i18n::tr("recorder.advanced.container")),
            );
        for (cont, label, id) in containers {
            container_row = container_row.child(action_button(
                id,
                label,
                self.recorder_settings.container == cont,
                cx.listener(move |this, _, _, cx| {
                    if !locked {
                        this.recorder_settings.container = cont;
                        this.persist_recorder_settings();
                        cx.notify();
                    }
                }),
            ));
        }

        let mut fps_row = div()
            .flex()
            .flex_row()
            .flex_wrap()
            .items_center()
            .gap(px(tema::SPACE_1))
            .child(
                div()
                    .text_size(sp(tema::FONT_SIZE_1 - 2.0))
                    .text_color(pal.text_label.to_hsla())
                    .child(crate::i18n::tr("recorder.option.fps")),
            );
        for fps in FPS_CHOICES {
            fps_row = fps_row.child(action_button(
                ("rec-fps", fps as usize),
                format!("{fps}"),
                self.recorder_settings.fps == fps,
                cx.listener(move |this, _, _, cx| {
                    if !locked {
                        this.recorder_settings.fps = fps;
                        this.persist_recorder_settings();
                        cx.notify();
                    }
                }),
            ));
        }

        let mut rate_row = div()
            .flex()
            .flex_row()
            .flex_wrap()
            .items_center()
            .gap(px(tema::SPACE_1))
            .child(
                div()
                    .text_size(sp(tema::FONT_SIZE_1 - 2.0))
                    .text_color(pal.text_label.to_hsla())
                    .child(crate::i18n::tr("recorder.advanced.rate")),
            )
            .child(action_button(
                "rec-rate-crf",
                crate::i18n::tr("recorder.advanced.rate-quality"),
                self.recorder_settings.rate_control == RecorderRateControl::Quality,
                cx.listener(move |this, _, _, cx| {
                    if !locked {
                        this.recorder_settings.rate_control = RecorderRateControl::Quality;
                        this.persist_recorder_settings();
                        cx.notify();
                    }
                }),
            ))
            .child(action_button(
                "rec-rate-cbr",
                crate::i18n::tr("recorder.advanced.rate-bitrate"),
                self.recorder_settings.rate_control == RecorderRateControl::Bitrate,
                cx.listener(move |this, _, _, cx| {
                    if !locked {
                        this.recorder_settings.rate_control = RecorderRateControl::Bitrate;
                        if this.recorder_settings.bitrate_kbps <= 0 {
                            this.recorder_settings.bitrate_kbps = 6000;
                        }
                        this.persist_recorder_settings();
                        cx.notify();
                    }
                }),
            ));
        if self.recorder_settings.rate_control == RecorderRateControl::Quality {
            for crf in [18_i32, 20, 23, 28] {
                rate_row = rate_row.child(action_button(
                    ("rec-crf", crf as usize),
                    format!("CRF {crf}"),
                    (self.recorder_settings.quality - f64::from(crf)).abs() < 0.5,
                    cx.listener(move |this, _, _, cx| {
                        if !locked {
                            this.recorder_settings.quality = f64::from(crf);
                            this.persist_recorder_settings();
                            cx.notify();
                        }
                    }),
                ));
            }
        } else {
            for kbps in [2500, 6000, 12000, 20000] {
                rate_row = rate_row.child(action_button(
                    ("rec-kbps", kbps as usize),
                    format!("{kbps}k"),
                    self.recorder_settings.bitrate_kbps == kbps,
                    cx.listener(move |this, _, _, cx| {
                        if !locked {
                            this.recorder_settings.bitrate_kbps = kbps;
                            this.persist_recorder_settings();
                            cx.notify();
                        }
                    }),
                ));
            }
        }

        let mut scale_row = div()
            .flex()
            .flex_row()
            .flex_wrap()
            .items_center()
            .gap(px(tema::SPACE_1))
            .child(
                div()
                    .text_size(sp(tema::FONT_SIZE_1 - 2.0))
                    .text_color(pal.text_label.to_hsla())
                    .child(crate::i18n::tr("rust.ui.recorder.scale_title")),
            );
        for (idx, (sw, sh)) in SCALE_CHOICES.iter().enumerate() {
            let w = *sw;
            let h = *sh;
            let label = if w == 0 {
                crate::i18n::tr("rust.ui.recorder.scale_original")
            } else {
                format!("{w}×{h}")
            };
            scale_row = scale_row.child(action_button(
                ("rec-scale", idx),
                label,
                self.recorder_settings.scale_width == w && self.recorder_settings.scale_height == h,
                cx.listener(move |this, _, _, cx| {
                    if !locked {
                        this.recorder_settings.scale_width = w;
                        this.recorder_settings.scale_height = h;
                        this.persist_recorder_settings();
                        cx.notify();
                    }
                }),
            ));
        }

        let mut countdown_row = div()
            .flex()
            .flex_row()
            .flex_wrap()
            .items_center()
            .gap(px(tema::SPACE_1))
            .child(
                div()
                    .text_size(sp(tema::FONT_SIZE_1 - 2.0))
                    .text_color(pal.text_label.to_hsla())
                    .child(crate::i18n::tr("recorder.countdown.title")),
            );
        for secs in COUNTDOWN_CHOICES {
            let label = if secs == 0 {
                crate::i18n::tr("recorder.countdown.off")
            } else {
                crate::i18n::tr_fmt("recorder.countdown.seconds", &[&secs.to_string()])
            };
            countdown_row = countdown_row.child(action_button(
                ("rec-cd", secs as usize),
                label,
                self.recorder_settings.countdown_seconds == secs,
                cx.listener(move |this, _, _, cx| {
                    if !locked {
                        this.recorder_settings.countdown_seconds = secs;
                        this.persist_recorder_settings();
                        cx.notify();
                    }
                }),
            ));
        }

        let toggles_row = div()
            .flex()
            .flex_row()
            .flex_wrap()
            .items_center()
            .gap(px(tema::SPACE_2))
            .child(action_button(
                "rec-cursor",
                crate::i18n::tr("recorder.option.cursor"),
                self.recorder_settings.show_cursor,
                cx.listener(move |this, _, _, cx| {
                    if !locked {
                        this.recorder_settings.show_cursor = !this.recorder_settings.show_cursor;
                        this.persist_recorder_settings();
                        cx.notify();
                    }
                }),
            ))
            .child(action_button(
                "rec-ptt-toggle",
                crate::i18n::tr("recorder.audio.push-to-talk"),
                self.recorder_settings.push_to_talk,
                cx.listener(move |this, _, _, cx| {
                    if !locked {
                        this.recorder_settings.push_to_talk = !this.recorder_settings.push_to_talk;
                        this.persist_recorder_settings();
                        cx.notify();
                    }
                }),
            ))
            .child(action_button(
                "rec-output-browse",
                format!(
                    "{}: {}",
                    crate::i18n::tr("recorder.output.browse"),
                    self.recorder_output_dir()
                        .file_name()
                        .and_then(|n| n.to_str())
                        .unwrap_or("Videos")
                ),
                false,
                cx.listener(move |this, _, _, cx| {
                    if !locked {
                        this.pick_recorder_output_dir(cx);
                    }
                }),
            ));

        let mut mic_row = div()
            .flex()
            .flex_row()
            .flex_wrap()
            .items_center()
            .gap(px(tema::SPACE_1))
            .child(
                div()
                    .text_size(sp(tema::FONT_SIZE_1 - 2.0))
                    .text_color(pal.text_label.to_hsla())
                    .child(crate::i18n::tr("recorder.audio.microphone")),
            )
            .child(action_button(
                "rec-mic-none",
                crate::i18n::tr("recorder.audio.none"),
                self.recorder_settings.microphone_name.is_none(),
                cx.listener(move |this, _, _, cx| {
                    if !locked {
                        this.recorder_settings.microphone_name = None;
                        this.persist_recorder_settings();
                        cx.notify();
                    }
                }),
            ));
        for (idx, dev) in snap
            .devices
            .audio
            .iter()
            .filter(|d| d.role == AudioSourceRole::Microphone)
            .enumerate()
        {
            let active =
                self.recorder_settings.microphone_name.as_deref() == Some(dev.name.as_str());
            let name = dev.name.clone();
            mic_row = mic_row.child(action_button(
                ("rec-mic", idx),
                name.clone(),
                active,
                cx.listener(move |this, _, _, cx| {
                    if !locked {
                        this.recorder_settings.microphone_name = Some(name.clone());
                        this.persist_recorder_settings();
                        cx.notify();
                    }
                }),
            ));
        }

        let mut sys_row = div()
            .flex()
            .flex_row()
            .flex_wrap()
            .items_center()
            .gap(px(tema::SPACE_1))
            .child(
                div()
                    .text_size(sp(tema::FONT_SIZE_1 - 2.0))
                    .text_color(pal.text_label.to_hsla())
                    .child(crate::i18n::tr("recorder.audio.system")),
            )
            .child(action_button(
                "rec-sys-none",
                crate::i18n::tr("recorder.audio.none"),
                self.recorder_settings.system_audio_name.is_none(),
                cx.listener(move |this, _, _, cx| {
                    if !locked {
                        this.recorder_settings.system_audio_name = None;
                        this.persist_recorder_settings();
                        cx.notify();
                    }
                }),
            ));
        for (idx, dev) in snap
            .devices
            .audio
            .iter()
            .filter(|d| d.role == AudioSourceRole::SystemAudio)
            .enumerate()
        {
            let active =
                self.recorder_settings.system_audio_name.as_deref() == Some(dev.name.as_str());
            let name = dev.name.clone();
            let display = if dev.name == vidshrink_recorder::audio::LOOPBACK_NAME {
                crate::i18n::tr("recorder.audio.loopback")
            } else {
                dev.name.clone()
            };
            sys_row = sys_row.child(action_button(
                ("rec-sys", idx),
                display,
                active,
                cx.listener(move |this, _, _, cx| {
                    if !locked {
                        this.recorder_settings.system_audio_name = Some(name.clone());
                        this.persist_recorder_settings();
                        cx.notify();
                    }
                }),
            ));
        }
        sys_row = sys_row.child(action_button(
            "rec-audio-refresh",
            crate::i18n::tr("recorder.audio.refresh"),
            false,
            cx.listener(|this, _, _, cx| {
                this.refresh_recorder_targets(true);
                cx.notify();
            }),
        ));

        let options_card = div()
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
                    .text_size(sp(tema::FONT_SIZE_2))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(pal.text_label.to_hsla())
                    .child(crate::i18n::tr("recorder.option.title")),
            )
            .child(container_row)
            .child(fps_row)
            .child(rate_row)
            .child(scale_row)
            .child(countdown_row)
            .child(toggles_row)
            .child(mic_row)
            .child(sys_row);

        let mut replay_secs_row = div()
            .flex()
            .flex_row()
            .flex_wrap()
            .items_center()
            .gap(px(tema::SPACE_1));
        for secs in REPLAY_SECONDS_CHOICES {
            replay_secs_row = replay_secs_row.child(action_button(
                ("rec-rep-sec", secs as usize),
                crate::i18n::tr_fmt("recorder.countdown.seconds", &[&secs.to_string()]),
                self.recorder_settings.replay_seconds == secs,
                cx.listener(move |this, _, _, cx| {
                    if !snap.replay_running {
                        this.recorder_settings.replay_seconds = secs;
                        this.persist_recorder_settings();
                        cx.notify();
                    }
                }),
            ));
        }
        replay_secs_row = replay_secs_row.child(action_button(
            "rec-replay-toggle",
            if snap.replay_running {
                crate::i18n::tr("recorder.replay.stop")
            } else {
                crate::i18n::tr("recorder.replay.start")
            },
            snap.replay_running,
            cx.listener(|this, _, _, cx| this.toggle_recorder_replay(cx)),
        ));
        if snap.replay_running {
            replay_secs_row = replay_secs_row.child(action_button(
                "rec-replay-save",
                crate::i18n::tr_fmt("recorder.replay.save", &[&snap.replay_seconds.to_string()]),
                true,
                cx.listener(|this, _, _, cx| this.save_recorder_replay(cx)),
            ));
        }

        let replay_card = div()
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
                    .text_size(sp(tema::FONT_SIZE_2))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(pal.text_label.to_hsla())
                    .child(crate::i18n::tr("recorder.replay.label")),
            )
            .child(replay_secs_row);

        let result_card = snap.last_result.as_ref().and_then(|res| {
            let first = res.files.first()?.clone();
            let fname = first
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("recording")
                .to_string();
            let total_bytes: u64 = res
                .files
                .iter()
                .filter_map(|p| std::fs::metadata(p).ok().map(|m| m.len()))
                .sum();
            let mb_str = format!("{:.2}", megabytes(total_bytes));
            let title = if res.partial_error.is_some() {
                crate::i18n::tr_fmt(
                    "recorder.output.done-partial",
                    &[&mb_str, &res.files.len().to_string()],
                )
            } else {
                crate::i18n::tr_fmt(
                    "recorder.output.done",
                    &[&mb_str, &res.files.len().to_string()],
                )
            };
            let p_play = first.clone();
            let p_shrink = first.clone();
            let p_edit = first.clone();
            let p_reveal = first;
            Some(
                div()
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
                            .text_size(sp(tema::FONT_SIZE_2))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(pal.renk_1.to_hsla())
                            .child(SharedString::from(format!("{title} — {fname}"))),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .flex_wrap()
                            .gap(px(tema::SPACE_2))
                            .child(action_button(
                                "rec-res-play",
                                crate::i18n::tr("recorder.output.to-player"),
                                true,
                                cx.listener(move |this, _, _, cx| {
                                    this.active_tab = AppTab::Player;
                                    this.open_media_path(p_play.clone(), true, cx);
                                }),
                            ))
                            .child(action_button(
                                "rec-res-shrink",
                                crate::i18n::tr("recorder.output.to-shrink"),
                                false,
                                cx.listener(move |this, _, _, cx| {
                                    this.active_tab = AppTab::Shrink;
                                    this.add_shrink_files(vec![p_shrink.clone()], cx);
                                }),
                            ))
                            .child(action_button(
                                "rec-res-editor",
                                crate::i18n::tr("recorder.output.to-editor"),
                                false,
                                cx.listener(move |this, _, _, cx| {
                                    this.active_tab = AppTab::Editor;
                                    this.open_editor_source(p_edit.clone(), cx);
                                }),
                            ))
                            .child(action_button(
                                "rec-res-reveal",
                                crate::i18n::tr("recorder.output.reveal"),
                                false,
                                cx.listener(move |this, _, _, _cx| {
                                    this.reveal_in_folder(&p_reveal);
                                }),
                            )),
                    ),
            )
        });

        div()
            .id("recorder-scroll")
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
                    .child(crate::i18n::tr("recorder.pane.title")),
            )
            .child(control_strip)
            .child(notices)
            .when_some(result_card, |el, card| el.child(card))
            .child(target_card)
            .child(options_card)
            .child(replay_card)
            .into_any_element()
    }
}
