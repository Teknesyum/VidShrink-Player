use super::*;
use gpui::{WindowBackgroundAppearance, WindowBounds, WindowOptions, size};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex as StdMutex};
use vidshrink_recorder::input::Button;

use crate::recorder::{RecorderPhase, format_ticks_mmss};
use crate::recorder_helpers::{
    InputOverlayState, exclude_gpui_window_from_capture, set_window_topmost,
};

#[derive(Debug, Clone)]
pub(super) struct MiniSharedState {
    pub phase: RecorderPhase,
    pub elapsed: String,
    pub push_to_talk_enabled: bool,
    pub mic_open: bool,
    pub pending_toggle_pause: bool,
    pub pending_stop: bool,
    pub pending_ptt_press: bool,
    pub pending_ptt_release: bool,
    pub pending_expand: bool,
    pub should_close: bool,
}

impl Default for MiniSharedState {
    fn default() -> Self {
        Self {
            phase: RecorderPhase::Idle,
            elapsed: "00:00".to_string(),
            push_to_talk_enabled: false,
            mic_open: false,
            pending_toggle_pause: false,
            pending_stop: false,
            pending_ptt_press: false,
            pending_ptt_release: false,
            pending_expand: false,
            should_close: false,
        }
    }
}

pub(super) struct RecorderMiniWindow {
    shared: Arc<StdMutex<MiniSharedState>>,
    capture_excluded: bool,
    initialized: bool,
    was_active: bool,
}

impl RecorderMiniWindow {
    pub(super) fn new(shared: Arc<StdMutex<MiniSharedState>>, cx: &mut Context<Self>) -> Self {
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(120))
                    .await;
                let keep = this
                    .update(cx, |mini, cx| {
                        let close = mini
                            .shared
                            .lock()
                            .unwrap_or_else(|e| e.into_inner())
                            .should_close;
                        cx.notify();
                        !close
                    })
                    .unwrap_or(false);
                if !keep {
                    break;
                }
            }
        })
        .detach();
        Self {
            shared,
            capture_excluded: false,
            initialized: false,
            was_active: true,
        }
    }
}

impl Render for RecorderMiniWindow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if !self.initialized {
            self.initialized = true;
            set_window_topmost(window, false);
            self.capture_excluded = exclude_gpui_window_from_capture(window);
        }
        let is_active = window.is_window_active();
        if self.was_active && !is_active {
            let mut s = self.shared.lock().unwrap_or_else(|e| e.into_inner());
            if s.mic_open {
                s.pending_ptt_release = true;
            }
        }
        self.was_active = is_active;

        let snap = self
            .shared
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone();
        if snap.should_close {
            window.remove_window();
            return div().into_any_element();
        }
        let pal = palette();
        let pause_label = if snap.phase == RecorderPhase::Paused {
            crate::i18n::tr("recorder.strip.resume")
        } else {
            crate::i18n::tr("recorder.strip.pause")
        };

        div()
            .id("rec-mini-root")
            .size_full()
            .p(px(tema::SPACE_2))
            .bg(pal.panel.to_hsla())
            .border_1()
            .border_color(pal.renk_1.to_hsla())
            .flex()
            .flex_col()
            .justify_center()
            .gap(px(tema::SPACE_1))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .gap(px(tema::SPACE_2))
                    .child(
                        div()
                            .id("rec-mini-drag")
                            .cursor_grab()
                            .px(px(tema::SPACE_2))
                            .py(px(tema::SPACE_1))
                            .rounded(px(tema::RADIUS))
                            .bg(pal.surface.to_hsla())
                            .text_size(sp(tema::FONT_SIZE_2))
                            .font_weight(FontWeight::BOLD)
                            .text_color(pal.renk_1.to_hsla())
                            .on_mouse_down(MouseButton::Left, |_, window, _| {
                                window.start_window_move();
                            })
                            .child(SharedString::from(snap.elapsed)),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(tema::SPACE_1))
                            .child(action_button(
                                "mini-pause",
                                pause_label,
                                snap.phase == RecorderPhase::Paused,
                                cx.listener(|this, _, _, cx| {
                                    this.shared
                                        .lock()
                                        .unwrap_or_else(|e| e.into_inner())
                                        .pending_toggle_pause = true;
                                    cx.notify();
                                }),
                            ))
                            .child(action_button(
                                "mini-stop",
                                crate::i18n::tr("recorder.strip.stop"),
                                true,
                                cx.listener(|this, _, _, cx| {
                                    this.shared
                                        .lock()
                                        .unwrap_or_else(|e| e.into_inner())
                                        .pending_stop = true;
                                    cx.notify();
                                }),
                            ))
                            .when(snap.push_to_talk_enabled, |row| {
                                row.child(
                                    div()
                                        .id("mini-ptt")
                                        .role(Role::Button)
                                        .cursor_pointer()
                                        .px(px(tema::SPACE_2))
                                        .py(px(tema::SPACE_1))
                                        .rounded(px(tema::RADIUS))
                                        .bg(if snap.mic_open {
                                            pal.renk_1.to_hsla()
                                        } else {
                                            pal.surface.to_hsla()
                                        })
                                        .text_color(if snap.mic_open {
                                            pal.on_renk_1.to_hsla()
                                        } else {
                                            pal.text_body.to_hsla()
                                        })
                                        .border_1()
                                        .border_color(pal.border_default.to_hsla())
                                        .text_size(sp(tema::FONT_SIZE_1 - 1.0))
                                        .on_mouse_down(
                                            MouseButton::Left,
                                            cx.listener(|this, _, _, cx| {
                                                this.shared
                                                    .lock()
                                                    .unwrap_or_else(|e| e.into_inner())
                                                    .pending_ptt_press = true;
                                                cx.notify();
                                            }),
                                        )
                                        .on_mouse_up(
                                            MouseButton::Left,
                                            cx.listener(|this, _, _, cx| {
                                                this.shared
                                                    .lock()
                                                    .unwrap_or_else(|e| e.into_inner())
                                                    .pending_ptt_release = true;
                                                cx.notify();
                                            }),
                                        )
                                        .child(crate::i18n::tr("recorder.audio.push-to-talk")),
                                )
                            })
                            .child(action_button(
                                "mini-expand",
                                crate::i18n::tr("recorder.mini.expand"),
                                false,
                                cx.listener(|this, _, window, _cx| {
                                    let mut s =
                                        this.shared.lock().unwrap_or_else(|e| e.into_inner());
                                    s.pending_expand = true;
                                    s.should_close = true;
                                    window.remove_window();
                                }),
                            )),
                    ),
            )
            .when(!self.capture_excluded, |col| {
                col.child(
                    div()
                        .text_size(sp(tema::FONT_SIZE_1 - 3.0))
                        .text_color(pal.text_muted.to_hsla())
                        .child(crate::i18n::tr("recorder.prompter.not-excluded")),
                )
            })
            .into_any_element()
    }
}

#[derive(Debug, Clone)]
pub(super) struct PrompterSharedState {
    pub text: String,
    pub step: i32,
    pub size_idx: usize,
    pub line_visible: bool,
    pub playing: bool,
    pub dirty: bool,
    pub should_close: bool,
}

pub(super) struct RecorderPrompterWindow {
    shared: Arc<StdMutex<PrompterSharedState>>,
    scroll_px: f32,
    editing: bool,
    capture_excluded: bool,
    initialized: bool,
    focus_handle: FocusHandle,
    last_tick: Instant,
}

impl RecorderPrompterWindow {
    pub(super) fn new(
        shared: Arc<StdMutex<PrompterSharedState>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let focus_handle = cx.focus_handle();
        window.focus(&focus_handle, cx);
        let editing = shared
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .text
            .trim()
            .is_empty();
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(33))
                    .await;
                let keep = this
                    .update(cx, |win, cx| {
                        let s = win.shared.lock().unwrap_or_else(|e| e.into_inner()).clone();
                        if s.should_close {
                            cx.notify();
                            return false;
                        }
                        if s.playing && !win.editing {
                            let now = Instant::now();
                            let dt = now.duration_since(win.last_tick).as_secs_f32();
                            win.last_tick = now;
                            let px_per_sec = 16.0 + (s.step.clamp(1, 10) as f32) * 14.0;
                            win.scroll_px += px_per_sec * dt;
                            cx.notify();
                        } else {
                            win.last_tick = Instant::now();
                        }
                        true
                    })
                    .unwrap_or(false);
                if !keep {
                    break;
                }
            }
        })
        .detach();
        Self {
            shared,
            scroll_px: 0.0,
            editing,
            capture_excluded: false,
            initialized: false,
            focus_handle,
            last_tick: Instant::now(),
        }
    }
}

impl Render for RecorderPrompterWindow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if !self.initialized {
            self.initialized = true;
            set_window_topmost(window, false);
            self.capture_excluded = exclude_gpui_window_from_capture(window);
        }
        let snap = self
            .shared
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone();
        if snap.should_close {
            window.remove_window();
            return div().into_any_element();
        }
        let pal = palette();
        let font_px = match snap.size_idx {
            0 => 20.0,
            2 => 34.0,
            _ => 26.0,
        };

        div()
            .id("rec-prompter-root")
            .track_focus(&self.focus_handle)
            .size_full()
            .p(px(tema::SPACE_3))
            .bg(pal.panel.to_hsla())
            .border_1()
            .border_color(pal.renk_1.to_hsla())
            .flex()
            .flex_col()
            .gap(px(tema::SPACE_2))
            .on_key_down(cx.listener(|this, ev: &KeyDownEvent, _window, cx| {
                let key = ev.keystroke.key.as_str();
                if this.editing {
                    let mut s = this.shared.lock().unwrap_or_else(|e| e.into_inner());
                    match key {
                        "backspace" => {
                            s.text.pop();
                            s.dirty = true;
                        }
                        "enter" => {
                            s.text.push('\n');
                            s.dirty = true;
                        }
                        "escape" => {
                            this.editing = false;
                        }
                        _ => {
                            if let Some(ch) = ev.keystroke.key_char.as_deref()
                                && !ev.keystroke.modifiers.control
                                && !ev.keystroke.modifiers.alt
                            {
                                s.text.push_str(ch);
                                s.dirty = true;
                            }
                        }
                    }
                    cx.notify();
                    return;
                }
                let mut s = this.shared.lock().unwrap_or_else(|e| e.into_inner());
                match key {
                    "space" => {
                        s.playing = !s.playing;
                        this.last_tick = Instant::now();
                    }
                    "up" => {
                        s.step = (s.step + 1).min(10);
                        s.dirty = true;
                    }
                    "down" => {
                        s.step = (s.step - 1).max(1);
                        s.dirty = true;
                    }
                    "home" => {
                        this.scroll_px = 0.0;
                    }
                    _ => {}
                }
                cx.notify();
            }))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .flex_wrap()
                    .items_center()
                    .justify_between()
                    .gap(px(tema::SPACE_1))
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .flex_wrap()
                            .items_center()
                            .gap(px(tema::SPACE_1))
                            .child(action_button(
                                "pr-play",
                                if snap.playing {
                                    crate::i18n::tr("recorder.prompter.pause")
                                } else {
                                    crate::i18n::tr("recorder.prompter.play")
                                },
                                snap.playing,
                                cx.listener(|this, _, _, cx| {
                                    this.editing = false;
                                    let mut s =
                                        this.shared.lock().unwrap_or_else(|e| e.into_inner());
                                    s.playing = !s.playing;
                                    this.last_tick = Instant::now();
                                    cx.notify();
                                }),
                            ))
                            .child(action_button(
                                "pr-slower",
                                crate::i18n::tr("recorder.prompter.slower"),
                                false,
                                cx.listener(|this, _, _, cx| {
                                    let mut s =
                                        this.shared.lock().unwrap_or_else(|e| e.into_inner());
                                    s.step = (s.step - 1).max(1);
                                    s.dirty = true;
                                    cx.notify();
                                }),
                            ))
                            .child(action_button(
                                "pr-faster",
                                crate::i18n::tr("recorder.prompter.faster"),
                                false,
                                cx.listener(|this, _, _, cx| {
                                    let mut s =
                                        this.shared.lock().unwrap_or_else(|e| e.into_inner());
                                    s.step = (s.step + 1).min(10);
                                    s.dirty = true;
                                    cx.notify();
                                }),
                            ))
                            .child(action_button(
                                "pr-rewind",
                                crate::i18n::tr("recorder.prompter.rewind"),
                                false,
                                cx.listener(|this, _, _, cx| {
                                    this.scroll_px = 0.0;
                                    cx.notify();
                                }),
                            ))
                            .child(action_button(
                                "pr-smaller",
                                crate::i18n::tr("recorder.prompter.smaller-text"),
                                false,
                                cx.listener(|this, _, _, cx| {
                                    let mut s =
                                        this.shared.lock().unwrap_or_else(|e| e.into_inner());
                                    s.size_idx = s.size_idx.saturating_sub(1);
                                    s.dirty = true;
                                    cx.notify();
                                }),
                            ))
                            .child(action_button(
                                "pr-larger",
                                crate::i18n::tr("recorder.prompter.larger-text"),
                                false,
                                cx.listener(|this, _, _, cx| {
                                    let mut s =
                                        this.shared.lock().unwrap_or_else(|e| e.into_inner());
                                    s.size_idx = (s.size_idx + 1).min(2);
                                    s.dirty = true;
                                    cx.notify();
                                }),
                            ))
                            .child(action_button(
                                "pr-edit",
                                crate::i18n::tr("recorder.prompter.edit"),
                                self.editing,
                                cx.listener(|this, _, _, cx| {
                                    this.editing = !this.editing;
                                    if this.editing {
                                        this.shared
                                            .lock()
                                            .unwrap_or_else(|e| e.into_inner())
                                            .playing = false;
                                    }
                                    cx.notify();
                                }),
                            )),
                    )
                    .child(
                        div()
                            .text_size(sp(tema::FONT_SIZE_1 - 2.0))
                            .text_color(pal.text_muted.to_hsla())
                            .child(SharedString::from(crate::i18n::tr_fmt(
                                "recorder.prompter.speed",
                                &[&snap.step.to_string(), "10"],
                            ))),
                    ),
            )
            .when(!self.capture_excluded, |col| {
                col.child(
                    div()
                        .text_size(sp(tema::FONT_SIZE_1 - 2.0))
                        .text_color(pal.renk_1.to_hsla())
                        .child(crate::i18n::tr("recorder.prompter.not-excluded")),
                )
            })
            .child(
                div()
                    .relative()
                    .flex_1()
                    .overflow_hidden()
                    .p(px(tema::SPACE_3))
                    .rounded(px(tema::RADIUS))
                    .bg(pal.surface.to_hsla())
                    .border_1()
                    .border_color(pal.border_default.to_hsla())
                    .when(snap.line_visible && !self.editing, |stage| {
                        stage.child(
                            div()
                                .absolute()
                                .left_0()
                                .right_0()
                                .top(px(72.0))
                                .h(px(2.0))
                                .bg(pal.renk_1.to_hsla()),
                        )
                    })
                    .child(
                        div()
                            .mt(px(if self.editing { 0.0 } else { -self.scroll_px }))
                            .text_size(px(font_px))
                            .text_color(pal.text_body.to_hsla())
                            .child(SharedString::from(if snap.text.is_empty() {
                                crate::i18n::tr("recorder.prompter.placeholder")
                            } else if self.editing {
                                format!("{}|", snap.text)
                            } else {
                                snap.text
                            })),
                    ),
            )
            .into_any_element()
    }
}

pub(super) struct InputOverlayWindow {
    origin_x: i32,
    origin_y: i32,
    shared: Arc<StdMutex<InputOverlayState>>,
    close_flag: Arc<AtomicBool>,
    initialized: bool,
}

impl InputOverlayWindow {
    pub(super) fn new(
        origin_x: i32,
        origin_y: i32,
        shared: Arc<StdMutex<InputOverlayState>>,
        close_flag: Arc<AtomicBool>,
        cx: &mut Context<Self>,
    ) -> Self {
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(33))
                    .await;
                let keep = this
                    .update(cx, |ov, cx| {
                        cx.notify();
                        !ov.close_flag.load(Ordering::Acquire)
                    })
                    .unwrap_or(false);
                if !keep {
                    break;
                }
            }
        })
        .detach();
        Self {
            origin_x,
            origin_y,
            shared,
            close_flag,
            initialized: false,
        }
    }
}

impl Render for InputOverlayWindow {
    fn render(&mut self, window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        if !self.initialized {
            self.initialized = true;
            set_window_topmost(window, true);
        }
        if self.close_flag.load(Ordering::Acquire) {
            window.remove_window();
            return div().into_any_element();
        }
        let pal = palette();
        let scale = window.scale_factor().max(0.5);
        let state = self
            .shared
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone();
        let mut root = div().size_full().relative();

        if state.cursor_highlight
            && let Some(pt) = state.cursor
        {
            let x = (pt.x - self.origin_x) as f32 / scale - 18.0;
            let y = (pt.y - self.origin_y) as f32 / scale - 18.0;
            root = root.child(
                div()
                    .absolute()
                    .left(px(x))
                    .top(px(y))
                    .w(px(36.0))
                    .h(px(36.0))
                    .rounded(px(18.0))
                    .border_2()
                    .border_color(pal.renk_1.to_hsla()),
            );
        }

        if state.show_clicks {
            for ripple in &state.ripples {
                let x = (ripple.point.x - self.origin_x) as f32 / scale - 22.0;
                let y = (ripple.point.y - self.origin_y) as f32 / scale - 22.0;
                let color = match ripple.button {
                    Button::Right => pal.renk_2.to_hsla(),
                    _ => pal.renk_1.to_hsla(),
                };
                root = root.child(
                    div()
                        .absolute()
                        .left(px(x))
                        .top(px(y))
                        .w(px(44.0))
                        .h(px(44.0))
                        .rounded(px(22.0))
                        .border_2()
                        .border_color(color),
                );
            }
        }

        if state.show_keys
            && let Some((ref text, _)) = state.key_caption
        {
            root = root.child(
                div()
                    .absolute()
                    .bottom(px(48.0))
                    .left_0()
                    .right_0()
                    .flex()
                    .justify_center()
                    .child(
                        div()
                            .px(px(tema::SPACE_4))
                            .py(px(tema::SPACE_2))
                            .rounded(px(tema::RADIUS))
                            .bg(pal.panel.to_hsla())
                            .border_1()
                            .border_color(pal.renk_1.to_hsla())
                            .text_size(sp(tema::FONT_SIZE_3))
                            .font_weight(FontWeight::BOLD)
                            .text_color(pal.text_body.to_hsla())
                            .child(SharedString::from(text.clone())),
                    ),
            );
        }

        root.into_any_element()
    }
}

impl VidShrinkApp {
    pub(super) fn open_recorder_mini_window(&mut self, cx: &mut Context<Self>) {
        let snap = self.recorder_worker.snapshot();
        {
            let mut s = self
                .recorder_mini_state
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            s.phase = snap.phase;
            s.elapsed = format_ticks_mmss(snap.progress.captured_ticks);
            s.push_to_talk_enabled = self.recorder_settings.push_to_talk
                && self.recorder_settings.microphone_name.is_some();
            s.mic_open = snap.mic_open;
            s.should_close = false;
        }
        let shared = Arc::clone(&self.recorder_mini_state);
        let bounds = Bounds::new(gpui::point(px(40.0), px(40.0)), size(px(420.0), px(72.0)));
        let opening = cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                titlebar: None,
                window_background: WindowBackgroundAppearance::Transparent,
                ..Default::default()
            },
            move |_window, cx| cx.new(|cx| RecorderMiniWindow::new(shared, cx)),
        );
        cx.spawn(async move |_, _| {
            let _ = opening.await;
        })
        .detach();
    }

    pub(super) fn open_recorder_prompter_window(&mut self, cx: &mut Context<Self>) {
        {
            let mut s = self
                .recorder_prompter_state
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            s.text = self.recorder_settings.prompter_text.clone();
            s.step = self.recorder_settings.prompter_step;
            s.size_idx = self.recorder_settings.prompter_size;
            s.line_visible = self.recorder_settings.prompter_line;
            s.should_close = false;
        }
        let shared = Arc::clone(&self.recorder_prompter_state);
        let bounds = Bounds::centered(None, size(px(620.0), px(360.0)), cx);
        let opening = cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                titlebar: None,
                ..Default::default()
            },
            move |window, cx| cx.new(|cx| RecorderPrompterWindow::new(shared, window, cx)),
        );
        cx.spawn(async move |_, _| {
            let _ = opening.await;
        })
        .detach();
    }

    pub(super) fn open_input_overlay_window(&mut self, cx: &mut Context<Self>) {
        self.recorder_overlay_close.store(false, Ordering::Release);
        let screen = self
            .recorder_screens
            .get(self.recorder_settings.screen_index.max(0) as usize)
            .or_else(|| self.recorder_screens.first())
            .copied();
        let (ox, oy, sw, sh) = screen
            .map(|s| (s.x, s.y, s.width as f32, s.height as f32))
            .unwrap_or((0, 0, 1920.0, 1080.0));
        let shared = Arc::clone(&self.recorder_overlay_state);
        let close = Arc::clone(&self.recorder_overlay_close);
        let bounds = Bounds::new(gpui::point(px(0.0), px(0.0)), size(px(sw), px(sh)));
        let opening = cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Maximized(bounds)),
                titlebar: None,
                window_background: WindowBackgroundAppearance::Transparent,
                ..Default::default()
            },
            move |_window, cx| cx.new(|cx| InputOverlayWindow::new(ox, oy, shared, close, cx)),
        );
        cx.spawn(async move |_, _| {
            let _ = opening.await;
        })
        .detach();
    }
}
