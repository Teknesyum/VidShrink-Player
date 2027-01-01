use super::*;
use vidshrink_core::engine::retry::megabytes;
use vidshrink_recorder::app_audio;
use vidshrink_recorder::audio::AudioSourceRole;
use vidshrink_recorder::desktop;
use vidshrink_recorder::hotkeys::{Action as HotkeyAction, Event as HotkeyEvent};
use vidshrink_recorder::replay::SECONDS_CHOICES as REPLAY_SECONDS_CHOICES;
use vidshrink_recorder::schedule::{self, Repeat as ScheduleRepeat, Weekday};
use vidshrink_recorder::system_audio::SystemAudioState;
use vidshrink_recorder::{RecorderContainer, RecorderRateControl, RecorderTargetKind};

use crate::recorder::{
    COUNTDOWN_CHOICES, FPS_CHOICES, RecorderPhase, SCALE_CHOICES, build_recorder_request,
    format_schedule_ticks, format_ticks_mmss, local_wall_clock_ticks, next_recording_path,
    next_snapshot_path,
};
use crate::recorder_targets::{enumerate_screens, enumerate_window_titles};

pub(super) fn reset_ptt_when_idle(
    phase: RecorderPhase,
    starting: bool,
    ptt: &mut PushToTalkState,
) -> bool {
    phase == RecorderPhase::Idle && !starting && ptt.reset().is_some()
}

pub(super) fn check_scheduled_recording_due(
    settings: &mut RecorderSettings,
    last_fired_ticks: &mut Option<i64>,
    now_ticks: i64,
) -> bool {
    if settings.schedule_repeat == ScheduleRepeat::Off {
        return false;
    }
    let Some(anchor) = settings.schedule_at_ticks else {
        return false;
    };
    let Some(due) = schedule::latest(anchor, settings.schedule_repeat, now_ticks) else {
        return false;
    };
    if now_ticks - due > schedule::LATE_LIMIT_TICKS {
        return false;
    }
    if *last_fired_ticks == Some(due) {
        return false;
    }
    *last_fired_ticks = Some(due);
    if settings.schedule_repeat == ScheduleRepeat::Once {
        settings.schedule_repeat = ScheduleRepeat::Off;
        settings.schedule_at_ticks = None;
    }
    true
}

impl VidShrinkApp {
    pub(super) fn persist_recorder_settings(&self) {
        if self.bench.is_none() && !self.userdata_locked {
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
        self.recorder_worker.refresh_devices(
            invalidate_devices,
            self.recorder_settings.system_audio_name.clone(),
        );
        if self.recorder_settings.target == RecorderTargetKind::Device
            && let Some(ref dev) = self.recorder_settings.device_name
        {
            self.recorder_worker.load_camera_modes(dev.clone());
        }
    }

    pub(super) fn rearm_recorder_schedule(&mut self) {
        if self.recorder_settings.schedule_repeat == ScheduleRepeat::Off {
            self.recorder_settings.schedule_at_ticks = None;
        } else if let Some(time_ticks) = schedule::parse_time(&self.recorder_settings.schedule_time)
        {
            self.recorder_settings.schedule_at_ticks = schedule::first(
                local_wall_clock_ticks(),
                time_ticks,
                self.recorder_settings.schedule_repeat,
                self.recorder_settings.schedule_day,
            );
        } else {
            self.recorder_settings.schedule_at_ticks = None;
        }
        self.persist_recorder_settings();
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
            &snap.dda_outputs,
            &self.recorder_output_dir(),
        )
    }

    pub(super) fn start_recorder_flow(&mut self, cx: &mut Context<Self>) -> Result<(), String> {
        let snap = self.recorder_worker.snapshot();
        if snap.phase != RecorderPhase::Idle
            || snap.starting
            || self.recorder_countdown_until.is_some()
        {
            return Err(crate::i18n::tr("recorder.strip.live"));
        }
        let (request, output) = self.recorder_validation().map_err(|errs| errs.join(" "))?;
        let countdown = self.recorder_settings.countdown_seconds;
        if countdown > 0 {
            self.recorder_countdown_until =
                Some(Instant::now() + Duration::from_secs(u64::from(countdown)));
            self.recorder_pending_start = true;
            cx.notify();
            return Ok(());
        }
        self.launch_recorder_session(request, output, cx);
        Ok(())
    }

    pub(super) fn start_recorder_now_for_control(
        &mut self,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        let snap = self.recorder_worker.snapshot();
        if snap.phase != RecorderPhase::Idle
            || snap.starting
            || self.recorder_countdown_until.is_some()
        {
            return Err(crate::i18n::tr("recorder.strip.live"));
        }
        let (request, output) = self.recorder_validation().map_err(|errs| errs.join(" "))?;
        self.launch_recorder_session(request, output, cx);
        Ok(())
    }

    fn launch_recorder_session(
        &mut self,
        request: vidshrink_recorder::RecorderRequest,
        output: PathBuf,
        cx: &mut Context<Self>,
    ) {
        let fmt = crate::i18n::tr("recorder.chapter.title");
        let icon_state = desktop::icon_state_path(&self.settings_file);
        self.recorder_worker.start(
            request,
            output,
            fmt,
            self.recorder_settings.hide_desktop_icons,
            icon_state,
        );
        self.recorder_input_hooks.start_for_recording(
            self.recorder_settings.show_clicks,
            self.recorder_settings.cursor_highlight,
            self.recorder_settings.show_keys,
            self.recorder_settings.keys_shortcuts_only,
        );
        if self.recorder_input_hooks.is_active() {
            self.open_input_overlay_window(cx);
        }
        if self.recorder_settings.show_magnifier {
            self.open_magnifier_window(cx);
        }
        {
            let mut pr = self
                .recorder_prompter_state
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            if !pr.text.trim().is_empty() {
                pr.playing = true;
            }
        }
        cx.notify();
    }

    pub(super) fn cancel_recorder_countdown(&mut self, cx: &mut Context<Self>) {
        self.recorder_countdown_until = None;
        self.recorder_pending_start = false;
        cx.notify();
    }

    pub(super) fn sync_recorder_level_monitor(&mut self) {
        if self.bench.is_some() {
            return;
        }
        let visible = self.active_tab == AppTab::Recorder;
        let mic_name = self.recorder_settings.microphone_name.clone();
        let sys_name = self
            .recorder_settings
            .system_audio_name
            .clone()
            .filter(|n| n != app_audio::PLACEHOLDER_NAME);
        let snap = self.recorder_worker.snapshot();
        let key = (
            visible,
            mic_name.clone(),
            sys_name.clone(),
            snap.devices.audio.len(),
        );
        if self.recorder_level_key.as_ref() == Some(&key) {
            return;
        }
        self.recorder_level_key = Some(key);
        if !visible {
            self.recorder_worker.set_level_monitoring(false, None, None);
            return;
        }
        let mic = mic_name.as_deref().and_then(|name| {
            snap.devices
                .audio
                .iter()
                .find(|d| d.role == AudioSourceRole::Microphone && d.name == name)
                .cloned()
        });
        let sys = sys_name.as_deref().and_then(|name| {
            snap.devices
                .audio
                .iter()
                .find(|d| d.role == AudioSourceRole::SystemAudio && d.name == name)
                .cloned()
        });
        self.recorder_worker
            .set_level_monitoring(mic.is_some() || sys.is_some(), mic, sys);
    }

    fn poll_recorder_hotkeys(&mut self, cx: &mut Context<Self>) -> bool {
        let events = self.recorder_hotkeys.poll_events();
        if events.is_empty() {
            return false;
        }
        for ev in events {
            match ev {
                HotkeyEvent::Pressed(HotkeyAction::Toggle) => {
                    let snap = self.recorder_worker.snapshot();
                    match snap.phase {
                        RecorderPhase::Idle => {
                            if let Err(err) = self.start_recorder_flow(cx) {
                                self.show_osd(err);
                            }
                        }
                        RecorderPhase::Running => self.recorder_worker.pause(),
                        RecorderPhase::Paused => self.recorder_worker.resume(),
                        _ => {}
                    }
                }
                HotkeyEvent::Pressed(HotkeyAction::Stop) => {
                    if self.recorder_countdown_until.is_some() {
                        self.cancel_recorder_countdown(cx);
                    } else if self.recorder_worker.snapshot().phase != RecorderPhase::Idle {
                        self.recorder_worker.finish();
                    }
                }
                HotkeyEvent::Pressed(HotkeyAction::Discard) => {
                    if self.recorder_worker.snapshot().phase != RecorderPhase::Idle {
                        self.recorder_worker.cancel_session();
                    }
                }
                HotkeyEvent::Pressed(HotkeyAction::ReplaySave) => {
                    if self.recorder_worker.snapshot().replay_running {
                        self.save_recorder_replay(cx);
                    }
                }
                HotkeyEvent::Pressed(HotkeyAction::Chapter) => {
                    if self.recorder_worker.snapshot().phase == RecorderPhase::Running {
                        self.recorder_worker.mark_chapter();
                    }
                }
                HotkeyEvent::Pressed(HotkeyAction::PushToTalk) => {
                    if self.recorder_settings.push_to_talk
                        && self.recorder_ptt.press_key() == Some(true)
                    {
                        self.recorder_worker.set_microphone(true);
                    }
                }
                HotkeyEvent::Released(HotkeyAction::PushToTalk) => {
                    if self.recorder_ptt.release_key() == Some(false) {
                        self.recorder_worker.set_microphone(false);
                    }
                }
                HotkeyEvent::Pressed(HotkeyAction::Draw) => {
                    self.toggle_sketch_windows(cx);
                }
                HotkeyEvent::Pressed(HotkeyAction::Ink) => {
                    self.recorder_sketch_state
                        .lock()
                        .unwrap_or_else(|e| e.into_inner())
                        .cycle_ink();
                }
                _ => {}
            }
        }
        true
    }

    fn poll_recorder_auxiliary_windows(&mut self, _cx: &mut Context<Self>) -> bool {
        let mut changed = false;
        let snap = self.recorder_worker.snapshot();

        if reset_ptt_when_idle(snap.phase, snap.starting, &mut self.recorder_ptt) {
            self.recorder_worker.set_microphone(false);
            changed = true;
        }
        if snap.phase == RecorderPhase::Idle && !snap.starting {
            self.close_magnifier_window();
        }

        if snap.phase == RecorderPhase::Idle
            && !snap.starting
            && self.recorder_input_hooks.is_active()
        {
            self.recorder_input_hooks.stop();
            self.recorder_overlay_close
                .store(true, std::sync::atomic::Ordering::Release);
        } else if self.recorder_input_hooks.is_active() && self.recorder_input_hooks.poll() {
            *self
                .recorder_overlay_state
                .lock()
                .unwrap_or_else(|e| e.into_inner()) = self.recorder_input_hooks.state.clone();
        }

        let (mini_pause, mini_stop, mini_ptt_down, mini_ptt_up, mini_expand) = {
            let mut m = self
                .recorder_mini_state
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            m.phase = snap.phase;
            m.elapsed = format_ticks_mmss(snap.progress.captured_ticks);
            m.push_to_talk_enabled = self.recorder_settings.push_to_talk
                && self.recorder_settings.microphone_name.is_some();
            m.mic_open = snap.mic_open;
            (
                std::mem::take(&mut m.pending_toggle_pause),
                std::mem::take(&mut m.pending_stop),
                std::mem::take(&mut m.pending_ptt_press),
                std::mem::take(&mut m.pending_ptt_release),
                std::mem::take(&mut m.pending_expand),
            )
        };
        if mini_pause {
            if snap.phase == RecorderPhase::Paused {
                self.recorder_worker.resume();
            } else if snap.phase == RecorderPhase::Running {
                self.recorder_worker.pause();
            }
            changed = true;
        }
        if mini_stop {
            self.recorder_worker.finish();
            changed = true;
        }
        if mini_ptt_down && self.recorder_ptt.press_button() == Some(true) {
            self.recorder_worker.set_microphone(true);
            changed = true;
        }
        if mini_ptt_up && self.recorder_ptt.release_button() == Some(false) {
            self.recorder_worker.set_microphone(false);
            changed = true;
        }
        if mini_expand {
            self.active_tab = AppTab::Recorder;
            changed = true;
        }

        if sync_prompter_to_settings(&self.recorder_prompter_state, &mut self.recorder_settings) {
            self.persist_recorder_settings();
        }
        changed
    }

    pub(super) fn watch_recorder(cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            let mut last = String::new();
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(150))
                    .await;
                let alive = this.update(cx, |app, cx| {
                    app.sync_recorder_level_monitor();
                    let hk = app.poll_recorder_hotkeys(cx);
                    let aux = app.poll_recorder_auxiliary_windows(cx);
                    let counting = app.recorder_countdown_until.is_some();
                    let active = app.tick_recorder(cx);
                    if app.bench.is_none() {
                        app.sleep_blocker.set_active(SleepOwner::Recorder, active);
                    }
                    let now = app.recorder_worker.fingerprint();
                    if counting || hk || aux || now != last {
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
                if self.recorder_pending_start {
                    self.recorder_pending_start = false;
                    match self.recorder_validation() {
                        Ok((request, output)) => self.launch_recorder_session(request, output, cx),
                        Err(errs) => self.show_osd(errs.join(" ")),
                    }
                }
                cx.notify();
            }
        }
        let snap = self.recorder_worker.snapshot();
        if snap.phase == RecorderPhase::Idle
            && !snap.starting
            && self.recorder_countdown_until.is_none()
            && self.bench.is_none()
            && check_scheduled_recording_due(
                &mut self.recorder_settings,
                &mut self.recorder_last_scheduled_ticks,
                local_wall_clock_ticks(),
            )
        {
            self.persist_recorder_settings();
            if let Err(err) = self.start_recorder_flow(cx) {
                self.show_osd(err);
            }
            cx.notify();
        }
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
                strip_buttons = strip_buttons.child(
                    div()
                        .id("rec-ptt-btn")
                        .role(Role::Button)
                        .aria_label(SharedString::from(crate::i18n::tr(
                            "recorder.audio.push-to-talk",
                        )))
                        .cursor_pointer()
                        .px(px(tema::SPACE_3))
                        .py(px(tema::SPACE_1 + 2.0))
                        .rounded(px(tema::RADIUS))
                        .bg(if mic_open {
                            pal.renk_1.to_hsla()
                        } else {
                            pal.surface.to_hsla()
                        })
                        .text_color(if mic_open {
                            pal.on_renk_1.to_hsla()
                        } else {
                            pal.text_body.to_hsla()
                        })
                        .border_1()
                        .border_color(if mic_open {
                            pal.renk_1.to_hsla()
                        } else {
                            pal.border_default.to_hsla()
                        })
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _, _, cx| {
                                if this.recorder_ptt.press_button() == Some(true) {
                                    this.recorder_worker.set_microphone(true);
                                    cx.notify();
                                }
                            }),
                        )
                        .on_mouse_up(
                            MouseButton::Left,
                            cx.listener(|this, _, _, cx| {
                                if this.recorder_ptt.release_button() == Some(false) {
                                    this.recorder_worker.set_microphone(false);
                                    cx.notify();
                                }
                            }),
                        )
                        .child(if mic_open {
                            crate::i18n::tr("rust.ui.recorder.ptt_hold")
                        } else {
                            crate::i18n::tr("rust.ui.recorder.ptt_muted")
                        }),
                );
            }
            strip_buttons = strip_buttons.child(action_button(
                "rec-open-mini",
                crate::i18n::tr("recorder.mini.offer"),
                false,
                cx.listener(|this, _, _, cx| this.open_recorder_mini_window(cx)),
            ));
        }

        if self.recorder_settings.target != RecorderTargetKind::AudioOnly {
            if snap.snapshot_busy {
                strip_buttons = strip_buttons.child(action_button(
                    "rec-snapshot-cancel",
                    crate::i18n::tr("rust.ui.recorder.cancel_snapshot"),
                    false,
                    cx.listener(|this, _, _, cx| {
                        this.recorder_worker.cancel_snapshot();
                        cx.notify();
                    }),
                ));
            } else {
                strip_buttons = strip_buttons.child(action_button(
                    "rec-snapshot",
                    crate::i18n::tr("recorder.strip.snapshot"),
                    false,
                    cx.listener(|this, _, _, cx| this.take_recorder_snapshot(cx)),
                ));
            }
        }
        strip_buttons = strip_buttons
            .child(action_button(
                "rec-open-prompter",
                crate::i18n::tr("recorder.prompter.title"),
                false,
                cx.listener(|this, _, _, cx| this.open_recorder_prompter_window(cx)),
            ))
            .child(action_button(
                "rec-toggle-sketch",
                crate::i18n::tr("recorder.hotkeys.draw"),
                self.recorder_sketch_state
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .open,
                cx.listener(|this, _, _, cx| {
                    this.toggle_sketch_windows(cx);
                    cx.notify();
                }),
            ));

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
                            crate::i18n::tr("recorder.region.title"),
                            false,
                            cx.listener(move |this, _, _, cx| {
                                if !locked {
                                    this.open_region_editor_window(cx);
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
                "rec-hide-icons",
                crate::i18n::tr("recorder.option.hide-desktop-icons"),
                self.recorder_settings.hide_desktop_icons,
                cx.listener(move |this, _, _, cx| {
                    if !locked {
                        this.recorder_settings.hide_desktop_icons =
                            !this.recorder_settings.hide_desktop_icons;
                        this.persist_recorder_settings();
                        cx.notify();
                    }
                }),
            ))
            .child(action_button(
                "rec-show-clicks",
                crate::i18n::tr("recorder.option.show-clicks"),
                self.recorder_settings.show_clicks,
                cx.listener(move |this, _, _, cx| {
                    if !locked {
                        this.recorder_settings.show_clicks = !this.recorder_settings.show_clicks;
                        this.persist_recorder_settings();
                        cx.notify();
                    }
                }),
            ))
            .child(action_button(
                "rec-cursor-hi",
                crate::i18n::tr("recorder.option.cursor-highlight"),
                self.recorder_settings.cursor_highlight,
                cx.listener(move |this, _, _, cx| {
                    if !locked {
                        this.recorder_settings.cursor_highlight =
                            !this.recorder_settings.cursor_highlight;
                        this.persist_recorder_settings();
                        cx.notify();
                    }
                }),
            ))
            .child(action_button(
                "rec-magnifier",
                crate::i18n::tr("recorder.option.magnifier"),
                self.recorder_settings.show_magnifier,
                cx.listener(move |this, _, _, cx| {
                    if !locked {
                        this.recorder_settings.show_magnifier =
                            !this.recorder_settings.show_magnifier;
                        this.persist_recorder_settings();
                        cx.notify();
                    }
                }),
            ))
            .child(action_button(
                "rec-show-keys",
                crate::i18n::tr("recorder.option.show-keys"),
                self.recorder_settings.show_keys,
                cx.listener(move |this, _, _, cx| {
                    if !locked {
                        this.recorder_settings.show_keys = !this.recorder_settings.show_keys;
                        this.persist_recorder_settings();
                        cx.notify();
                    }
                }),
            ))
            .when(self.recorder_settings.show_keys, |row| {
                row.child(action_button(
                    "rec-keys-sc-only",
                    crate::i18n::tr("recorder.keys.shortcuts-only"),
                    self.recorder_settings.keys_shortcuts_only,
                    cx.listener(move |this, _, _, cx| {
                        if !locked {
                            this.recorder_settings.keys_shortcuts_only =
                                !this.recorder_settings.keys_shortcuts_only;
                            this.persist_recorder_settings();
                            cx.notify();
                        }
                    }),
                ))
            })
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
            if dev.name == app_audio::PLACEHOLDER_NAME {
                sys_row = sys_row.child(
                    div()
                        .px(px(tema::SPACE_2))
                        .py(px(tema::SPACE_1))
                        .rounded(px(tema::RADIUS))
                        .bg(pal.surface.to_hsla())
                        .text_size(sp(tema::FONT_SIZE_1 - 2.0))
                        .text_color(pal.text_muted.to_hsla())
                        .child(crate::i18n::tr("recorder.audio.app.requires")),
                );
                continue;
            }
            let active =
                self.recorder_settings.system_audio_name.as_deref() == Some(dev.name.as_str());
            let name = dev.name.clone();
            let display = if dev.name == vidshrink_recorder::audio::LOOPBACK_NAME {
                crate::i18n::tr("recorder.audio.loopback")
            } else if let Some(app_name) = app_audio::process_name(&dev.name) {
                crate::i18n::tr_fmt("recorder.audio.app", &[app_name])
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
            .when(self.recorder_settings.show_keys, |col| {
                col.child(
                    div()
                        .text_size(sp(tema::FONT_SIZE_1 - 2.0))
                        .text_color(pal.text_muted.to_hsla())
                        .child(crate::i18n::tr("recorder.keys.shortcuts-only-hint")),
                )
            })
            .child(mic_row)
            .when(self.recorder_settings.microphone_name.is_some(), |col| {
                let w = (snap.mic_level.clamp(0.0, 1.0) * 180.0) as f32;
                col.child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(px(tema::SPACE_2))
                        .child(
                            div()
                                .text_size(sp(tema::FONT_SIZE_1 - 2.0))
                                .text_color(pal.text_muted.to_hsla())
                                .child(crate::i18n::tr("recorder.audio.level.microphone")),
                        )
                        .child(
                            div()
                                .w(px(180.0))
                                .h(px(6.0))
                                .rounded(px(3.0))
                                .bg(pal.surface.to_hsla())
                                .child(
                                    div()
                                        .w(px(w))
                                        .h(px(6.0))
                                        .rounded(px(3.0))
                                        .bg(pal.renk_1.to_hsla()),
                                ),
                        ),
                )
            })
            .child(sys_row)
            .when(
                self.recorder_settings
                    .system_audio_name
                    .as_deref()
                    .is_some_and(|n| n != app_audio::PLACEHOLDER_NAME),
                |col| {
                    let w = (snap.sys_level.clamp(0.0, 1.0) * 180.0) as f32;
                    col.child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(tema::SPACE_2))
                            .child(
                                div()
                                    .text_size(sp(tema::FONT_SIZE_1 - 2.0))
                                    .text_color(pal.text_muted.to_hsla())
                                    .child(crate::i18n::tr("recorder.audio.level.system")),
                            )
                            .child(
                                div()
                                    .w(px(180.0))
                                    .h(px(6.0))
                                    .rounded(px(3.0))
                                    .bg(pal.surface.to_hsla())
                                    .child(
                                        div()
                                            .w(px(w))
                                            .h(px(6.0))
                                            .rounded(px(3.0))
                                            .bg(pal.renk_2.to_hsla()),
                                    ),
                            ),
                    )
                },
            );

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
            let mb_str = format!("{:.2}", megabytes(res.total_bytes));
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

        let schedule_card = {
            let mut repeat_row = div()
                .flex()
                .flex_row()
                .flex_wrap()
                .items_center()
                .gap(px(tema::SPACE_1))
                .child(
                    div()
                        .text_size(sp(tema::FONT_SIZE_1 - 2.0))
                        .text_color(pal.text_label.to_hsla())
                        .child(crate::i18n::tr("recorder.schedule.repeat")),
                );
            for (rep, key, id) in [
                (ScheduleRepeat::Off, "recorder.schedule.off", "rec-sch-off"),
                (
                    ScheduleRepeat::Once,
                    "recorder.schedule.once",
                    "rec-sch-once",
                ),
                (
                    ScheduleRepeat::Daily,
                    "recorder.schedule.daily",
                    "rec-sch-daily",
                ),
                (
                    ScheduleRepeat::Weekly,
                    "recorder.schedule.weekly",
                    "rec-sch-weekly",
                ),
            ] {
                repeat_row = repeat_row.child(action_button(
                    id,
                    crate::i18n::tr(key),
                    self.recorder_settings.schedule_repeat == rep,
                    cx.listener(move |this, _, _, cx| {
                        this.recorder_settings.schedule_repeat = rep;
                        this.rearm_recorder_schedule();
                        cx.notify();
                    }),
                ));
            }

            let time_label = if self.recorder_schedule_time_editing {
                format!("{}|", self.recorder_settings.schedule_time)
            } else {
                self.recorder_settings.schedule_time.clone()
            };
            let time_row = div()
                .flex()
                .flex_row()
                .flex_wrap()
                .items_center()
                .gap(px(tema::SPACE_2))
                .child(
                    div()
                        .text_size(sp(tema::FONT_SIZE_1 - 2.0))
                        .text_color(pal.text_label.to_hsla())
                        .child(crate::i18n::tr("recorder.schedule.time")),
                )
                .child(action_button(
                    "rec-sch-time",
                    time_label,
                    self.recorder_schedule_time_editing,
                    cx.listener(|this, _, _, cx| {
                        this.recorder_schedule_time_editing = !this.recorder_schedule_time_editing;
                        if !this.recorder_schedule_time_editing {
                            this.rearm_recorder_schedule();
                        }
                        cx.notify();
                    }),
                ));

            let mut day_row = div()
                .flex()
                .flex_row()
                .flex_wrap()
                .items_center()
                .gap(px(tema::SPACE_1))
                .child(
                    div()
                        .text_size(sp(tema::FONT_SIZE_1 - 2.0))
                        .text_color(pal.text_label.to_hsla())
                        .child(crate::i18n::tr("recorder.schedule.day")),
                );
            for (day, key, id) in [
                (Weekday::Monday, "rust.ui.recorder.day_mon", "rec-day-mon"),
                (Weekday::Tuesday, "rust.ui.recorder.day_tue", "rec-day-tue"),
                (
                    Weekday::Wednesday,
                    "rust.ui.recorder.day_wed",
                    "rec-day-wed",
                ),
                (Weekday::Thursday, "rust.ui.recorder.day_thu", "rec-day-thu"),
                (Weekday::Friday, "rust.ui.recorder.day_fri", "rec-day-fri"),
                (Weekday::Saturday, "rust.ui.recorder.day_sat", "rec-day-sat"),
                (Weekday::Sunday, "rust.ui.recorder.day_sun", "rec-day-sun"),
            ] {
                day_row = day_row.child(action_button(
                    id,
                    crate::i18n::tr(key),
                    self.recorder_settings.schedule_day == day,
                    cx.listener(move |this, _, _, cx| {
                        this.recorder_settings.schedule_day = day;
                        this.rearm_recorder_schedule();
                        cx.notify();
                    }),
                ));
            }

            let schedule_status = if self.recorder_settings.schedule_repeat == ScheduleRepeat::Off {
                None
            } else if schedule::parse_time(&self.recorder_settings.schedule_time).is_none() {
                Some(crate::i18n::tr("recorder.schedule.invalid"))
            } else if let Some(anchor) = self.recorder_settings.schedule_at_ticks {
                schedule::upcoming(
                    anchor,
                    self.recorder_settings.schedule_repeat,
                    local_wall_clock_ticks(),
                )
                .map(|next| {
                    crate::i18n::tr_fmt("recorder.schedule.next", &[&format_schedule_ticks(next)])
                })
            } else {
                None
            };

            div()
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
                        .child(crate::i18n::tr("recorder.schedule.open")),
                )
                .child(repeat_row)
                .when(
                    self.recorder_settings.schedule_repeat != ScheduleRepeat::Off,
                    |col| col.child(time_row),
                )
                .when(
                    self.recorder_settings.schedule_repeat == ScheduleRepeat::Weekly,
                    |col| col.child(day_row),
                )
                .when_some(schedule_status, |col, msg| {
                    col.child(
                        div()
                            .text_size(sp(tema::FONT_SIZE_1 - 2.0))
                            .text_color(pal.renk_1.to_hsla())
                            .child(SharedString::from(msg)),
                    )
                })
        };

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
            .child(schedule_card)
            .child(replay_card)
            .child(self.render_recent_recordings_card(cx))
            .into_any_element()
    }

    pub(super) fn refresh_recorder_recent(&mut self, cx: &mut Context<Self>) {
        let dir = self
            .recorder_settings
            .resolved_output_dir(&self.storage_dir);
        let task = cx
            .background_executor()
            .spawn(async move { crate::core_bridges::list_recent_recordings(&dir) });
        cx.spawn(async move |this, cx| {
            let items = task.await;
            let _ = this.update(cx, |app, cx| {
                app.recorder_recent = items;
                cx.notify();
            });
        })
        .detach();
    }

    fn render_recent_recordings_card(&self, cx: &mut Context<Self>) -> AnyElement {
        let pal = palette();
        let mut card = div()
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
                    .gap(px(tema::SPACE_2))
                    .child(
                        div()
                            .text_size(sp(tema::FONT_SIZE_2))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(pal.text_body.to_hsla())
                            .child(SharedString::from(crate::i18n::tr(
                                "rust.ui.recorder.recent_title",
                            ))),
                    )
                    .child(action_button(
                        "rec-recent-refresh",
                        crate::i18n::tr("rust.ui.recorder.recent_refresh"),
                        false,
                        cx.listener(|this, _, _, cx| this.refresh_recorder_recent(cx)),
                    )),
            );

        if self.recorder_recent.is_empty() {
            card = card.child(
                div()
                    .text_size(sp(tema::FONT_SIZE_1 - 2.0))
                    .text_color(pal.text_muted.to_hsla())
                    .child(SharedString::from(crate::i18n::tr(
                        "rust.ui.recorder.recent_empty",
                    ))),
            );
        } else {
            for (idx, rec) in self.recorder_recent.iter().enumerate() {
                let name = rec
                    .path
                    .file_name()
                    .map(|s| s.to_string_lossy().into_owned())
                    .unwrap_or_else(|| rec.path.to_string_lossy().into_owned());
                let mb = rec.bytes as f64 / (1024.0 * 1024.0);
                let open_path = rec.path.to_string_lossy().into_owned();
                let reveal_path = rec.path.clone();
                card = card.child(
                    div()
                        .flex()
                        .flex_row()
                        .flex_wrap()
                        .items_center()
                        .justify_between()
                        .gap(px(tema::SPACE_2))
                        .px(px(tema::SPACE_2))
                        .py(px(tema::SPACE_1))
                        .rounded(px(tema::RADIUS))
                        .bg(pal.surface.to_hsla())
                        .child(
                            div()
                                .text_size(sp(tema::FONT_SIZE_1 - 2.0))
                                .text_color(pal.text_body.to_hsla())
                                .child(SharedString::from(format!("{name} ({mb:.2} MB)"))),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_row()
                                .items_center()
                                .gap(px(tema::SPACE_1))
                                .child(action_button(
                                    ("rec-recent-open", idx),
                                    crate::i18n::tr("rust.ui.recorder.recent_open"),
                                    false,
                                    cx.listener(move |this, _, _, cx| {
                                        this.active_tab = AppTab::Player;
                                        this.open_target_string(open_path.clone(), cx);
                                        cx.notify();
                                    }),
                                ))
                                .child(action_button(
                                    ("rec-recent-reveal", idx),
                                    crate::i18n::tr("rust.ui.recorder.recent_reveal"),
                                    false,
                                    cx.listener(move |this, _, _, _| {
                                        this.reveal_in_folder(&reveal_path);
                                    }),
                                )),
                        ),
                );
            }
        }

        card.into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ptt_resets_when_idle_even_without_input_hooks() {
        let mut ptt = PushToTalkState::default();
        assert_eq!(ptt.press_key(), Some(true));
        assert!(ptt.is_open());
        assert!(!reset_ptt_when_idle(
            RecorderPhase::Running,
            false,
            &mut ptt
        ));
        assert!(ptt.is_open());
        assert!(!reset_ptt_when_idle(RecorderPhase::Idle, true, &mut ptt));
        assert!(ptt.is_open());
        assert!(reset_ptt_when_idle(RecorderPhase::Idle, false, &mut ptt));
        assert!(!ptt.is_open());
        assert!(!reset_ptt_when_idle(RecorderPhase::Idle, false, &mut ptt));
    }

    #[test]
    fn scheduled_recording_triggers_within_late_limit_and_disarms_once() {
        let anchor = 639_398_895_000_000_000_i64;
        let mut settings = RecorderSettings {
            schedule_repeat: ScheduleRepeat::Once,
            schedule_at_ticks: Some(anchor),
            ..RecorderSettings::default()
        };
        let mut last_fired = None;
        assert!(!check_scheduled_recording_due(
            &mut settings,
            &mut last_fired,
            anchor - 1
        ));
        assert!(!check_scheduled_recording_due(
            &mut settings,
            &mut last_fired,
            anchor + schedule::LATE_LIMIT_TICKS + 1
        ));
        assert!(check_scheduled_recording_due(
            &mut settings,
            &mut last_fired,
            anchor + 5 * vidshrink_recorder::TICKS_PER_SECOND
        ));
        assert_eq!(settings.schedule_repeat, ScheduleRepeat::Off);
        assert!(settings.schedule_at_ticks.is_none());
        assert!(!check_scheduled_recording_due(
            &mut settings,
            &mut last_fired,
            anchor + 10 * vidshrink_recorder::TICKS_PER_SECOND
        ));
    }
}
