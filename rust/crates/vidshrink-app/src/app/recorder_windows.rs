use super::*;
use gpui::{WindowBackgroundAppearance, WindowBounds, WindowKind, WindowOptions, size};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex as StdMutex};

use vidshrink_recorder::input::{Button, Point as RecPoint};
use vidshrink_recorder::region::{self, Grip, snap};

static SHARED_UI_SCALE_BITS: AtomicU32 = AtomicU32::new(1.0_f32.to_bits());

pub(super) fn set_shared_ui_scale(scale: f32) {
    SHARED_UI_SCALE_BITS.store(scale.clamp(0.85, 2.00).to_bits(), Ordering::Release);
}

pub(super) fn shared_ui_scale() -> f32 {
    f32::from_bits(SHARED_UI_SCALE_BITS.load(Ordering::Acquire)).clamp(0.85, 2.00)
}

fn apply_window_ui_scale(window: &mut Window) {
    window.set_rem_size(px(16.0 * shared_ui_scale()));
}
use vidshrink_recorder::{RecorderRegion, ScreenBounds};

use crate::recorder::{RecorderPhase, RecorderSettings, format_ticks_mmss};
use crate::recorder_helpers::{
    InputOverlayState, exclude_gpui_window_from_capture, set_window_topmost,
};
use crate::recorder_targets::{
    capture_screen_bgra, cursor_position, display_handle, magnifier_source_rect,
    magnifier_window_pos,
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
        apply_window_ui_scale(window);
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
    pub mirror: bool,
    pub line_visible: bool,
    pub playing: bool,
    pub dirty: bool,
    pub should_close: bool,
}

pub(super) fn sync_prompter_to_settings(
    shared: &StdMutex<PrompterSharedState>,
    settings: &mut RecorderSettings,
) -> bool {
    let dirty = {
        let mut p = shared.lock().unwrap_or_else(|e| e.into_inner());
        if p.dirty {
            p.dirty = false;
            Some((p.text.clone(), p.step, p.size_idx, p.mirror, p.line_visible))
        } else {
            None
        }
    };
    if let Some((text, step, size_idx, mirror, line_visible)) = dirty {
        settings.prompter_text = text;
        settings.prompter_step = step;
        settings.prompter_size = size_idx;
        settings.prompter_mirror = mirror;
        settings.prompter_line = line_visible;
        true
    } else {
        false
    }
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
        apply_window_ui_scale(window);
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
                                "pr-mirror",
                                crate::i18n::tr("recorder.prompter.mirror"),
                                snap.mirror,
                                cx.listener(|this, _, _, cx| {
                                    let mut s =
                                        this.shared.lock().unwrap_or_else(|e| e.into_inner());
                                    s.mirror = !s.mirror;
                                    s.dirty = true;
                                    cx.notify();
                                }),
                            ))
                            .child(action_button(
                                "pr-line",
                                crate::i18n::tr("recorder.prompter.line"),
                                snap.line_visible,
                                cx.listener(|this, _, _, cx| {
                                    let mut s =
                                        this.shared.lock().unwrap_or_else(|e| e.into_inner());
                                    s.line_visible = !s.line_visible;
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
                            } else if snap.mirror {
                                snap.text
                                    .lines()
                                    .map(|line| line.chars().rev().collect::<String>())
                                    .collect::<Vec<_>>()
                                    .join("\n")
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
        apply_window_ui_scale(window);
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
            s.mirror = self.recorder_settings.prompter_mirror;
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

    pub(super) fn open_region_editor_window(&mut self, cx: &mut Context<Self>) {
        self.recorder_screens = crate::recorder_targets::enumerate_screens();
        let Some(screen) = self
            .recorder_screens
            .get(self.recorder_settings.screen_index.max(0) as usize)
            .or_else(|| self.recorder_screens.first())
            .copied()
        else {
            return;
        };
        let screen_rect = RecorderRegion {
            x: screen.x,
            y: screen.y,
            width: screen.width,
            height: screen.height,
        };
        let initial = region::fit(
            RecorderRegion {
                x: self.recorder_settings.region_x,
                y: self.recorder_settings.region_y,
                width: self.recorder_settings.region_width.max(region::MIN_SIDE),
                height: self.recorder_settings.region_height.max(region::MIN_SIDE),
            },
            screen_rect,
        );
        let screen_rects: Vec<RecorderRegion> = self
            .recorder_screens
            .iter()
            .map(|s| RecorderRegion {
                x: s.x,
                y: s.y,
                width: s.width,
                height: s.height,
            })
            .collect();
        let window_frames = crate::recorder_targets::enumerate_window_frames();
        let snap_targets = snap::targets(&screen_rects, &window_frames);
        let frozen = capture_screen_bgra(screen_rect)
            .map(|img| Arc::new(RenderImage::new(smallvec![Frame::new(img)])));

        let handle = display_handle(screen);
        let display = cx
            .displays()
            .into_iter()
            .find(|d| handle == Some(u64::from(d.id())))
            .or_else(|| cx.primary_display());
        let bounds = display.as_ref().map_or_else(
            || {
                Bounds::new(
                    gpui::point(px(0.0), px(0.0)),
                    size(px(screen.width as f32), px(screen.height as f32)),
                )
            },
            |d| d.bounds(),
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
                display_id: display.map(|d| d.id()),
                window_background: WindowBackgroundAppearance::Transparent,
                ..Default::default()
            },
            move |window, cx| {
                cx.new(|cx| {
                    RegionEditorWindow::new(screen, initial, snap_targets, frozen, slot, window, cx)
                })
            },
        );
        cx.spawn(async move |_, _| {
            let _ = opening.await;
        })
        .detach();
    }

    pub(super) fn toggle_sketch_windows(&mut self, cx: &mut Context<Self>) {
        let should_open = {
            let mut s = self
                .recorder_sketch_state
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            if s.open {
                s.draw_active = !s.draw_active;
                false
            } else {
                s.open = true;
                s.draw_active = true;
                s.should_close = false;
                true
            }
        };
        if !should_open {
            return;
        }
        let screen = self
            .recorder_screens
            .get(self.recorder_settings.screen_index.max(0) as usize)
            .or_else(|| self.recorder_screens.first())
            .copied()
            .unwrap_or(ScreenBounds {
                index: 0,
                x: 0,
                y: 0,
                width: 1920,
                height: 1080,
            });
        let handle = display_handle(screen);
        let display = cx
            .displays()
            .into_iter()
            .find(|d| handle == Some(u64::from(d.id())))
            .or_else(|| cx.primary_display());
        let overlay_bounds = display.as_ref().map_or_else(
            || {
                Bounds::new(
                    gpui::point(px(0.0), px(0.0)),
                    size(px(screen.width as f32), px(screen.height as f32)),
                )
            },
            |d| d.bounds(),
        );
        let shared_ov = Arc::clone(&self.recorder_sketch_state);
        let open_ov = cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(overlay_bounds)),
                titlebar: None,
                is_movable: false,
                is_resizable: false,
                display_id: display.as_ref().map(|d| d.id()),
                window_background: WindowBackgroundAppearance::Transparent,
                ..Default::default()
            },
            move |window, cx| cx.new(|cx| SketchOverlayWindow::new(shared_ov, window, cx)),
        );
        let shared_tb = Arc::clone(&self.recorder_sketch_state);
        let tb_bounds = Bounds::new(gpui::point(px(40.0), px(40.0)), size(px(620.0), px(64.0)));
        let open_tb = cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(tb_bounds)),
                titlebar: None,
                display_id: display.map(|d| d.id()),
                window_background: WindowBackgroundAppearance::Transparent,
                ..Default::default()
            },
            move |_window, cx| cx.new(|cx| SketchToolbarWindow::new(shared_tb, cx)),
        );
        cx.spawn(async move |_, _| {
            let _ = open_ov.await;
            let _ = open_tb.await;
        })
        .detach();
    }

    pub(super) fn open_magnifier_window(&mut self, cx: &mut Context<Self>) {
        let already_open = {
            let mut m = self
                .recorder_magnifier_state
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            if m.open && !m.should_close {
                true
            } else {
                m.open = true;
                m.should_close = false;
                false
            }
        };
        if already_open {
            return;
        }
        let shared = Arc::clone(&self.recorder_magnifier_state);
        let lens = shared
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .lens
            .max(120) as f32;
        let screens = self.recorder_screens.clone();
        let bounds = Bounds::new(gpui::point(px(40.0), px(40.0)), size(px(lens), px(lens)));
        let opening = cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                titlebar: None,
                is_movable: false,
                is_resizable: false,
                window_background: WindowBackgroundAppearance::Transparent,
                ..Default::default()
            },
            move |_window, cx| cx.new(|cx| MagnifierWindow::new(shared, screens, cx)),
        );
        cx.spawn(async move |_, _| {
            let _ = opening.await;
        })
        .detach();
    }

    pub(super) fn close_magnifier_window(&mut self) {
        let mut m = self
            .recorder_magnifier_state
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        m.should_close = true;
        m.open = false;
    }
}

pub(super) fn apply_region_key_nudge(
    current: RecorderRegion,
    bounds: RecorderRegion,
    key: &str,
    shift: bool,
    ctrl: bool,
    ratio: Option<f64>,
) -> Option<RecorderRegion> {
    let step = if shift { 10 } else { 2 };
    let (grip, delta) = match (ctrl, key) {
        (false, "left") => (Grip::Move, RecPoint { x: -step, y: 0 }),
        (false, "right") => (Grip::Move, RecPoint { x: step, y: 0 }),
        (false, "up") => (Grip::Move, RecPoint { x: 0, y: -step }),
        (false, "down") => (Grip::Move, RecPoint { x: 0, y: step }),
        (true, "left") => (Grip::Right, RecPoint { x: -step, y: 0 }),
        (true, "right") => (Grip::Right, RecPoint { x: step, y: 0 }),
        (true, "up") => (Grip::Bottom, RecPoint { x: 0, y: -step }),
        (true, "down") => (Grip::Bottom, RecPoint { x: 0, y: step }),
        _ => return None,
    };
    Some(region::drag(current, grip, delta, ratio, bounds))
}

struct RegionEditorWindow {
    screen: ScreenBounds,
    bounds: RecorderRegion,
    current: RecorderRegion,
    aspect_idx: usize,
    snap_targets: Vec<RecorderRegion>,
    guides: (Option<snap::Guide>, Option<snap::Guide>),
    frozen_bg: Option<Arc<RenderImage>>,
    active_grip: Grip,
    drag_origin_phys: Option<RecPoint>,
    drag_start_region: RecorderRegion,
    fresh_drag_start: Option<RecPoint>,
    result_slot: Arc<StdMutex<Option<RecorderRegion>>>,
    focus_handle: FocusHandle,
}

impl RegionEditorWindow {
    fn new(
        screen: ScreenBounds,
        initial: RecorderRegion,
        snap_targets: Vec<RecorderRegion>,
        frozen_bg: Option<Arc<RenderImage>>,
        result_slot: Arc<StdMutex<Option<RecorderRegion>>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let focus_handle = cx.focus_handle();
        window.focus(&focus_handle, cx);
        let bounds = RecorderRegion {
            x: screen.x,
            y: screen.y,
            width: screen.width,
            height: screen.height,
        };
        Self {
            screen,
            bounds,
            current: region::fit(initial, bounds),
            aspect_idx: 0,
            snap_targets,
            guides: (None, None),
            frozen_bg,
            active_grip: Grip::None,
            drag_origin_phys: None,
            drag_start_region: initial,
            fresh_drag_start: None,
            result_slot,
            focus_handle,
        }
    }

    fn ratio(&self) -> Option<f64> {
        region::ratio(region::ASPECTS[self.aspect_idx])
    }

    fn physical(&self, at: (f32, f32), window: &Window) -> RecPoint {
        if let Some((x, y)) = cursor_position() {
            RecPoint { x, y }
        } else {
            let scale = window.scale_factor().max(0.5);
            RecPoint {
                x: self.screen.x + (at.0 * scale).round() as i32,
                y: self.screen.y + (at.1 * scale).round() as i32,
            }
        }
    }

    fn apply_preset_size(&mut self, w: i32, h: i32) {
        let cx = self.current.x + self.current.width / 2;
        let cy = self.current.y + self.current.height / 2;
        let next = RecorderRegion {
            x: cx - w / 2,
            y: cy - h / 2,
            width: w,
            height: h,
        };
        self.current = region::fit(next, self.bounds);
    }

    fn confirm(&mut self, window: &mut Window) {
        if region::usable(self.current) {
            *self.result_slot.lock().unwrap_or_else(|e| e.into_inner()) = Some(self.current);
        }
        window.remove_window();
    }
}

impl Render for RegionEditorWindow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        apply_window_ui_scale(window);
        let pal = palette();
        let scale = window.scale_factor().max(0.5);
        let to_local_x = |px_val: i32| (px_val - self.screen.x) as f32 / scale;
        let to_local_y = |px_val: i32| (px_val - self.screen.y) as f32 / scale;

        let rx = to_local_x(self.current.x);
        let ry = to_local_y(self.current.y);
        let rw = (self.current.width as f32 / scale).max(2.0);
        let rh = (self.current.height as f32 / scale).max(2.0);

        let snap_lines = snap::lines(self.current, self.guides.0, self.guides.1, 2);

        let mut toolbar = div()
            .id("region-ed-toolbar")
            .absolute()
            .top(px(16.0))
            .left(px(16.0))
            .p(px(tema::SPACE_2))
            .rounded(px(tema::RADIUS))
            .bg(pal.panel.to_hsla())
            .border_1()
            .border_color(pal.renk_1.to_hsla())
            .flex()
            .flex_row()
            .flex_wrap()
            .items_center()
            .gap(px(tema::SPACE_1))
            .on_mouse_down(MouseButton::Left, |_, _, cx| {
                cx.stop_propagation();
            })
            .child(
                div()
                    .px(px(tema::SPACE_2))
                    .text_size(sp(tema::FONT_SIZE_1))
                    .font_weight(FontWeight::BOLD)
                    .text_color(pal.renk_1.to_hsla())
                    .child(SharedString::from(format!(
                        "{} × {}",
                        self.current.width, self.current.height
                    ))),
            );

        for (idx, aspect) in region::ASPECTS.iter().enumerate() {
            let label = if *aspect == "free" {
                crate::i18n::tr("recorder.target.aspect-free")
            } else {
                (*aspect).to_string()
            };
            toolbar = toolbar.child(action_button(
                ("reg-asp", idx),
                label,
                self.aspect_idx == idx,
                cx.listener(move |this, _, _, cx| {
                    this.aspect_idx = idx;
                    if let Some(r) = this.ratio() {
                        this.current = region::drag(
                            this.current,
                            Grip::BottomRight,
                            RecPoint { x: 0, y: 0 },
                            Some(r),
                            this.bounds,
                        );
                    }
                    cx.notify();
                }),
            ));
        }

        for (idx, (w, h)) in region::SIZES.iter().enumerate() {
            let (pw, ph) = (*w, *h);
            toolbar = toolbar.child(action_button(
                ("reg-sz", idx),
                format!("{pw}×{ph}"),
                self.current.width == pw && self.current.height == ph,
                cx.listener(move |this, _, _, cx| {
                    this.apply_preset_size(pw, ph);
                    cx.notify();
                }),
            ));
        }

        toolbar = toolbar
            .child(action_button(
                "reg-ed-ok",
                crate::i18n::tr("recorder.region.start"),
                true,
                cx.listener(|this, _, window, _cx| {
                    this.confirm(window);
                }),
            ))
            .child(action_button(
                "reg-ed-cancel",
                crate::i18n::tr("recorder.region.close"),
                false,
                cx.listener(|_this, _, window, _cx| {
                    window.remove_window();
                }),
            ));

        let mut root = div()
            .id("region-editor-root")
            .track_focus(&self.focus_handle)
            .size_full()
            .relative()
            .bg(pal.surface.to_hsla())
            .on_key_down(cx.listener(|this, ev: &KeyDownEvent, window, cx| {
                let key = ev.keystroke.key.as_str();
                if key == "escape" {
                    window.remove_window();
                    return;
                }
                if key == "enter" {
                    this.confirm(window);
                    return;
                }
                if let Some(next) = apply_region_key_nudge(
                    this.current,
                    this.bounds,
                    key,
                    ev.keystroke.modifiers.shift,
                    ev.keystroke.modifiers.control,
                    this.ratio(),
                ) {
                    this.current = next;
                    cx.notify();
                }
            }))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, ev: &MouseDownEvent, window, cx| {
                    let pt =
                        this.physical((f32::from(ev.position.x), f32::from(ev.position.y)), window);
                    let grip = region::hit(pt, this.current, 12, 16);
                    if grip != Grip::None {
                        this.active_grip = grip;
                        this.drag_origin_phys = Some(pt);
                        this.drag_start_region = this.current;
                        this.fresh_drag_start = None;
                    } else if pt.x >= this.current.x
                        && pt.x <= this.current.x + this.current.width
                        && pt.y >= this.current.y
                        && pt.y <= this.current.y + this.current.height
                    {
                        this.active_grip = Grip::Move;
                        this.drag_origin_phys = Some(pt);
                        this.drag_start_region = this.current;
                        this.fresh_drag_start = None;
                    } else {
                        this.active_grip = Grip::None;
                        this.drag_origin_phys = None;
                        this.fresh_drag_start = Some(pt);
                    }
                    cx.notify();
                }),
            )
            .on_mouse_move(cx.listener(|this, ev: &MouseMoveEvent, window, cx| {
                let pt =
                    this.physical((f32::from(ev.position.x), f32::from(ev.position.y)), window);
                let alt_off = ev.modifiers.alt;
                if let Some(origin) = this.drag_origin_phys
                    && this.active_grip != Grip::None
                {
                    let raw_delta = RecPoint {
                        x: pt.x.wrapping_sub(origin.x),
                        y: pt.y.wrapping_sub(origin.y),
                    };
                    let snapped = snap::drag(
                        this.drag_start_region,
                        this.active_grip,
                        raw_delta,
                        &this.snap_targets,
                        10,
                        alt_off,
                    );
                    this.guides = (snapped.x, snapped.y);
                    this.current = region::drag(
                        this.drag_start_region,
                        this.active_grip,
                        snapped.point,
                        this.ratio(),
                        this.bounds,
                    );
                    cx.notify();
                } else if let Some(start) = this.fresh_drag_start {
                    let snapped = snap::point(pt, &this.snap_targets, 10, alt_off);
                    this.guides = (snapped.x, snapped.y);
                    let next = region::from_drag(start, snapped.point, this.ratio(), this.bounds);
                    if region::usable(next) {
                        this.current = next;
                    }
                    cx.notify();
                }
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _ev: &MouseUpEvent, _window, cx| {
                    this.active_grip = Grip::None;
                    this.drag_origin_phys = None;
                    this.fresh_drag_start = None;
                    this.guides = (None, None);
                    cx.notify();
                }),
            );

        if let Some(ref bg) = self.frozen_bg {
            root = root.child(
                img(ImageSource::Render(Arc::clone(bg)))
                    .object_fit(ObjectFit::Fill)
                    .absolute()
                    .inset_0()
                    .size_full(),
            );
        }

        root = root.child(
            div()
                .absolute()
                .left(px(rx))
                .top(px(ry))
                .w(px(rw))
                .h(px(rh))
                .border_2()
                .border_color(pal.renk_1.to_hsla()),
        );

        for grip in region::HANDLES {
            let hr = region::handle_rect(self.current, grip, 12);
            root = root.child(
                div()
                    .absolute()
                    .left(px(to_local_x(hr.x)))
                    .top(px(to_local_y(hr.y)))
                    .w(px((hr.width as f32 / scale).max(8.0)))
                    .h(px((hr.height as f32 / scale).max(8.0)))
                    .rounded(px(2.0))
                    .bg(pal.renk_1.to_hsla())
                    .border_1()
                    .border_color(pal.on_renk_1.to_hsla()),
            );
        }

        for line in snap_lines {
            root = root.child(
                div()
                    .absolute()
                    .left(px(to_local_x(line.x)))
                    .top(px(to_local_y(line.y)))
                    .w(px((line.width as f32 / scale).max(2.0)))
                    .h(px((line.height as f32 / scale).max(2.0)))
                    .bg(pal.renk_2.to_hsla()),
            );
        }

        root.child(toolbar).into_any_element()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(super) enum SketchTool {
    #[default]
    Pen,
    Arrow,
    Box,
    Number,
    Text,
}

#[derive(Debug, Clone)]
pub(super) enum SketchStroke {
    Freehand {
        points: Vec<(f32, f32)>,
        ink: usize,
    },
    Arrow {
        from: (f32, f32),
        to: (f32, f32),
        ink: usize,
    },
    Box {
        from: (f32, f32),
        to: (f32, f32),
        ink: usize,
    },
    Number {
        at: (f32, f32),
        value: u32,
        ink: usize,
    },
    Text {
        at: (f32, f32),
        text: String,
        ink: usize,
    },
}

#[derive(Debug, Clone)]
pub(super) struct SketchSharedState {
    pub tool: SketchTool,
    pub ink: usize,
    pub strokes: Vec<SketchStroke>,
    pub draw_active: bool,
    pub open: bool,
    pub should_close: bool,
    pub next_number: u32,
}

impl Default for SketchSharedState {
    fn default() -> Self {
        Self {
            tool: SketchTool::Pen,
            ink: 0,
            strokes: Vec::new(),
            draw_active: false,
            open: false,
            should_close: false,
            next_number: 1,
        }
    }
}

impl SketchSharedState {
    pub(super) fn cycle_ink(&mut self) {
        self.ink = (self.ink + 1) % 4;
    }

    pub(super) fn undo(&mut self) {
        self.strokes.pop();
    }

    pub(super) fn clear(&mut self) {
        self.strokes.clear();
        self.next_number = 1;
    }

    pub(super) fn close_and_clear(&mut self) {
        self.clear();
        self.draw_active = false;
        self.open = false;
        self.should_close = true;
    }
}

fn sketch_ink_color(ink: usize) -> gpui::Hsla {
    let pal = palette();
    match ink % 4 {
        0 => pal.renk_1.to_hsla(),
        1 => pal.renk_2.to_hsla(),
        2 => pal.renk_3.to_hsla(),
        _ => pal.text_body.to_hsla(),
    }
}

struct SketchOverlayWindow {
    shared: Arc<StdMutex<SketchSharedState>>,
    drawing_start: Option<(f32, f32)>,
    typing_at: Option<(f32, f32)>,
    typing_buf: String,
    initialized: bool,
    last_draw_active: bool,
    focus_handle: FocusHandle,
}

impl SketchOverlayWindow {
    fn new(
        shared: Arc<StdMutex<SketchSharedState>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let focus_handle = cx.focus_handle();
        window.focus(&focus_handle, cx);
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(60))
                    .await;
                let keep = this
                    .update(cx, |win, cx| {
                        let close = win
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
            drawing_start: None,
            typing_at: None,
            typing_buf: String::new(),
            initialized: false,
            last_draw_active: true,
            focus_handle,
        }
    }

    fn commit_typing(&mut self) {
        if let Some(at) = self.typing_at.take() {
            let text = std::mem::take(&mut self.typing_buf);
            if !text.trim().is_empty() {
                let mut s = self.shared.lock().unwrap_or_else(|e| e.into_inner());
                let ink = s.ink;
                s.strokes.push(SketchStroke::Text { at, text, ink });
            }
        }
    }
}

impl Render for SketchOverlayWindow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        apply_window_ui_scale(window);
        let snap = self
            .shared
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone();
        if snap.should_close {
            window.remove_window();
            return div().into_any_element();
        }
        if !self.initialized || self.last_draw_active != snap.draw_active {
            self.initialized = true;
            self.last_draw_active = snap.draw_active;
            set_window_topmost(window, !snap.draw_active);
        }

        let pal = palette();
        let mut root = div()
            .id("sketch-overlay-root")
            .track_focus(&self.focus_handle)
            .size_full()
            .relative()
            .on_key_down(cx.listener(|this, ev: &KeyDownEvent, window, cx| {
                let key = ev.keystroke.key.as_str();
                if this.typing_at.is_some() {
                    match key {
                        "enter" => this.commit_typing(),
                        "escape" => {
                            this.typing_at = None;
                            this.typing_buf.clear();
                        }
                        "backspace" => {
                            this.typing_buf.pop();
                        }
                        _ => {
                            if let Some(ch) = ev.keystroke.key_char.as_deref()
                                && !ev.keystroke.modifiers.control
                                && !ev.keystroke.modifiers.alt
                            {
                                this.typing_buf.push_str(ch);
                            }
                        }
                    }
                    cx.notify();
                    return;
                }
                let mut s = this.shared.lock().unwrap_or_else(|e| e.into_inner());
                if ev.keystroke.modifiers.control && key == "z" {
                    s.undo();
                } else {
                    match key {
                        "p" => s.tool = SketchTool::Pen,
                        "a" => s.tool = SketchTool::Arrow,
                        "b" => s.tool = SketchTool::Box,
                        "n" => s.tool = SketchTool::Number,
                        "t" => s.tool = SketchTool::Text,
                        "delete" => s.clear(),
                        "escape" => {
                            s.close_and_clear();
                            drop(s);
                            window.remove_window();
                            return;
                        }
                        _ => {}
                    }
                }
                cx.notify();
            }))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, ev: &MouseDownEvent, _window, cx| {
                    let pt = (f32::from(ev.position.x), f32::from(ev.position.y));
                    let mut s = this.shared.lock().unwrap_or_else(|e| e.into_inner());
                    if !s.draw_active {
                        return;
                    }
                    let ink = s.ink;
                    match s.tool {
                        SketchTool::Pen => {
                            s.strokes.push(SketchStroke::Freehand {
                                points: vec![pt],
                                ink,
                            });
                            this.drawing_start = Some(pt);
                        }
                        SketchTool::Arrow => {
                            s.strokes.push(SketchStroke::Arrow {
                                from: pt,
                                to: pt,
                                ink,
                            });
                            this.drawing_start = Some(pt);
                        }
                        SketchTool::Box => {
                            s.strokes.push(SketchStroke::Box {
                                from: pt,
                                to: pt,
                                ink,
                            });
                            this.drawing_start = Some(pt);
                        }
                        SketchTool::Number => {
                            let val = s.next_number;
                            s.next_number = s.next_number.saturating_add(1);
                            s.strokes.push(SketchStroke::Number {
                                at: pt,
                                value: val,
                                ink,
                            });
                        }
                        SketchTool::Text => {
                            drop(s);
                            this.commit_typing();
                            this.typing_at = Some(pt);
                            this.typing_buf.clear();
                        }
                    }
                    cx.notify();
                }),
            )
            .on_mouse_move(cx.listener(|this, ev: &MouseMoveEvent, _window, cx| {
                if this.drawing_start.is_none() {
                    return;
                }
                let pt = (f32::from(ev.position.x), f32::from(ev.position.y));
                let mut s = this.shared.lock().unwrap_or_else(|e| e.into_inner());
                if let Some(last) = s.strokes.last_mut() {
                    match last {
                        SketchStroke::Freehand { points, .. } => {
                            if points
                                .last()
                                .is_none_or(|&(lx, ly)| (lx - pt.0).hypot(ly - pt.1) >= 4.0)
                            {
                                points.push(pt);
                            }
                        }
                        SketchStroke::Arrow { to, .. } | SketchStroke::Box { to, .. } => {
                            *to = pt;
                        }
                        SketchStroke::Number { .. } | SketchStroke::Text { .. } => {}
                    }
                }
                cx.notify();
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _ev: &MouseUpEvent, _window, _cx| {
                    this.drawing_start = None;
                }),
            );

        for stroke in &snap.strokes {
            match stroke {
                SketchStroke::Freehand { points, ink } => {
                    let color = sketch_ink_color(*ink);
                    for &(x, y) in points {
                        root = root.child(
                            div()
                                .absolute()
                                .left(px(x - 3.0))
                                .top(px(y - 3.0))
                                .w(px(6.0))
                                .h(px(6.0))
                                .rounded(px(3.0))
                                .bg(color),
                        );
                    }
                }
                SketchStroke::Arrow { from, to, ink } => {
                    let color = sketch_ink_color(*ink);
                    let dist = (to.0 - from.0).hypot(to.1 - from.1);
                    let steps = (dist / 6.0).ceil().clamp(1.0, 200.0) as usize;
                    for i in 0..=steps {
                        let t = i as f32 / steps as f32;
                        let x = from.0 + (to.0 - from.0) * t;
                        let y = from.1 + (to.1 - from.1) * t;
                        root = root.child(
                            div()
                                .absolute()
                                .left(px(x - 2.5))
                                .top(px(y - 2.5))
                                .w(px(5.0))
                                .h(px(5.0))
                                .rounded(px(2.5))
                                .bg(color),
                        );
                    }
                    root = root.child(
                        div()
                            .absolute()
                            .left(px(to.0 - 6.0))
                            .top(px(to.1 - 6.0))
                            .w(px(12.0))
                            .h(px(12.0))
                            .rounded(px(6.0))
                            .bg(color),
                    );
                }
                SketchStroke::Box { from, to, ink } => {
                    let color = sketch_ink_color(*ink);
                    let left = from.0.min(to.0);
                    let top = from.1.min(to.1);
                    let w = (to.0 - from.0).abs().max(4.0);
                    let h = (to.1 - from.1).abs().max(4.0);
                    root = root.child(
                        div()
                            .absolute()
                            .left(px(left))
                            .top(px(top))
                            .w(px(w))
                            .h(px(h))
                            .border_2()
                            .border_color(color),
                    );
                }
                SketchStroke::Number { at, value, ink } => {
                    let color = sketch_ink_color(*ink);
                    root = root.child(
                        div()
                            .absolute()
                            .left(px(at.0 - 14.0))
                            .top(px(at.1 - 14.0))
                            .w(px(28.0))
                            .h(px(28.0))
                            .rounded(px(14.0))
                            .bg(color)
                            .flex()
                            .items_center()
                            .justify_center()
                            .text_size(sp(tema::FONT_SIZE_1))
                            .font_weight(FontWeight::BOLD)
                            .text_color(pal.on_renk_1.to_hsla())
                            .child(SharedString::from(value.to_string())),
                    );
                }
                SketchStroke::Text { at, text, ink } => {
                    let color = sketch_ink_color(*ink);
                    root = root.child(
                        div()
                            .absolute()
                            .left(px(at.0))
                            .top(px(at.1))
                            .px(px(tema::SPACE_2))
                            .py(px(2.0))
                            .rounded(px(tema::RADIUS))
                            .bg(pal.panel.to_hsla())
                            .border_1()
                            .border_color(color)
                            .text_size(sp(tema::FONT_SIZE_2))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(color)
                            .child(SharedString::from(text.clone())),
                    );
                }
            }
        }

        if let Some((tx, ty)) = self.typing_at {
            root = root.child(
                div()
                    .absolute()
                    .left(px(tx))
                    .top(px(ty))
                    .px(px(tema::SPACE_2))
                    .py(px(2.0))
                    .rounded(px(tema::RADIUS))
                    .bg(pal.panel.to_hsla())
                    .border_1()
                    .border_color(pal.renk_1.to_hsla())
                    .text_size(sp(tema::FONT_SIZE_2))
                    .text_color(pal.text_body.to_hsla())
                    .child(SharedString::from(format!("{}|", self.typing_buf))),
            );
        }

        root.into_any_element()
    }
}

struct SketchToolbarWindow {
    shared: Arc<StdMutex<SketchSharedState>>,
    capture_excluded: bool,
    initialized: bool,
}

impl SketchToolbarWindow {
    fn new(shared: Arc<StdMutex<SketchSharedState>>, cx: &mut Context<Self>) -> Self {
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(120))
                    .await;
                let keep = this
                    .update(cx, |win, cx| {
                        let close = win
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
        }
    }
}

impl Render for SketchToolbarWindow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        apply_window_ui_scale(window);
        if !self.initialized {
            self.initialized = true;
            self.capture_excluded = exclude_gpui_window_from_capture(window);
        }
        set_window_topmost(window, false);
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
        let tools = [
            (SketchTool::Pen, "recorder.sketch.pen", "sk-pen"),
            (SketchTool::Arrow, "recorder.sketch.arrow", "sk-arrow"),
            (SketchTool::Box, "recorder.sketch.box", "sk-box"),
            (SketchTool::Number, "recorder.sketch.number", "sk-num"),
            (SketchTool::Text, "recorder.sketch.text", "sk-text"),
        ];
        let mut row = div()
            .flex()
            .flex_row()
            .flex_wrap()
            .items_center()
            .gap(px(tema::SPACE_1))
            .child(
                div()
                    .id("sk-drag")
                    .cursor_grab()
                    .px(px(tema::SPACE_2))
                    .py(px(tema::SPACE_1))
                    .rounded(px(tema::RADIUS))
                    .bg(pal.surface.to_hsla())
                    .text_size(sp(tema::FONT_SIZE_1 - 1.0))
                    .font_weight(FontWeight::BOLD)
                    .text_color(pal.renk_1.to_hsla())
                    .on_mouse_down(MouseButton::Left, |_, window, _| {
                        window.start_window_move();
                    })
                    .child(crate::i18n::tr("recorder.sketch.toolbar")),
            );
        for (tool, key, id) in tools {
            row = row.child(action_button(
                id,
                crate::i18n::tr(key),
                snap.tool == tool && snap.draw_active,
                cx.listener(move |this, _, _, cx| {
                    let mut s = this.shared.lock().unwrap_or_else(|e| e.into_inner());
                    s.tool = tool;
                    s.draw_active = true;
                    cx.notify();
                }),
            ));
        }
        row = row
            .child(action_button(
                "sk-ink",
                crate::i18n::tr_fmt("recorder.sketch.ink", &[&(snap.ink + 1).to_string()]),
                false,
                cx.listener(|this, _, _, cx| {
                    this.shared
                        .lock()
                        .unwrap_or_else(|e| e.into_inner())
                        .cycle_ink();
                    cx.notify();
                }),
            ))
            .child(action_button(
                "sk-clear",
                crate::i18n::tr("recorder.sketch.clear"),
                false,
                cx.listener(|this, _, _, cx| {
                    this.shared
                        .lock()
                        .unwrap_or_else(|e| e.into_inner())
                        .clear();
                    cx.notify();
                }),
            ))
            .child(action_button(
                "sk-close",
                crate::i18n::tr("recorder.sketch.close"),
                false,
                cx.listener(|this, _, window, _cx| {
                    this.shared
                        .lock()
                        .unwrap_or_else(|e| e.into_inner())
                        .close_and_clear();
                    window.remove_window();
                }),
            ));

        div()
            .id("sketch-toolbar-root")
            .size_full()
            .p(px(tema::SPACE_2))
            .bg(pal.panel.to_hsla())
            .border_1()
            .border_color(pal.renk_1.to_hsla())
            .flex()
            .flex_col()
            .gap(px(tema::SPACE_1))
            .child(row)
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
pub(super) struct MagnifierSharedState {
    pub open: bool,
    pub should_close: bool,
    pub lens: i32,
    pub zoom: f64,
}

impl Default for MagnifierSharedState {
    fn default() -> Self {
        Self {
            open: false,
            should_close: false,
            lens: 220,
            zoom: 2.5,
        }
    }
}

#[cfg(windows)]
fn move_window_to_physical(window: &Window, x: i32, y: i32, size: i32) {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    const SWP_NOZORDER: u32 = 0x0004;
    const SWP_NOACTIVATE: u32 = 0x0010;
    #[link(name = "user32")]
    unsafe extern "system" {
        fn SetWindowPos(
            hwnd: isize,
            insert_after: isize,
            x: i32,
            y: i32,
            cx: i32,
            cy: i32,
            flags: u32,
        ) -> i32;
    }
    if let Ok(handle) = HasWindowHandle::window_handle(window)
        && let RawWindowHandle::Win32(h) = handle.as_raw()
    {
        // SAFETY: HWND GPUI penceresinden gelir; boyut/konum guncellemesi etkin pencereyi calmaz.
        unsafe {
            SetWindowPos(
                h.hwnd.get(),
                0,
                x,
                y,
                size,
                size,
                SWP_NOZORDER | SWP_NOACTIVATE,
            );
        }
    }
}

#[cfg(not(windows))]
fn move_window_to_physical(_window: &Window, _x: i32, _y: i32, _size: i32) {}

struct MagnifierWindow {
    shared: Arc<StdMutex<MagnifierSharedState>>,
    screens: Vec<ScreenBounds>,
    current_image: Option<Arc<RenderImage>>,
    retired_image: Option<Arc<RenderImage>>,
    target_pos: Option<(i32, i32, i32)>,
    initialized: bool,
}

impl MagnifierWindow {
    fn new(
        shared: Arc<StdMutex<MagnifierSharedState>>,
        screens: Vec<ScreenBounds>,
        cx: &mut Context<Self>,
    ) -> Self {
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(33))
                    .await;
                let (close, lens, zoom, screens_snap) = {
                    let s = this
                        .update(cx, |w, _| {
                            let st = w.shared.lock().unwrap_or_else(|e| e.into_inner());
                            (st.should_close, st.lens, st.zoom, w.screens.clone())
                        })
                        .ok();
                    let Some(v) = s else {
                        break;
                    };
                    v
                };
                if close {
                    let _ = this.update(cx, |_, cx| cx.notify());
                    break;
                }
                let captured = cx
                    .background_executor()
                    .spawn(async move {
                        let cursor = cursor_position()?;
                        let scr = screens_snap
                            .iter()
                            .copied()
                            .find(|s| {
                                cursor.0 >= s.x
                                    && cursor.0 < s.x + s.width
                                    && cursor.1 >= s.y
                                    && cursor.1 < s.y + s.height
                            })
                            .or_else(|| screens_snap.first().copied())?;
                        let scr_rect = RecorderRegion {
                            x: scr.x,
                            y: scr.y,
                            width: scr.width,
                            height: scr.height,
                        };
                        let src = magnifier_source_rect(cursor, lens, zoom, scr_rect);
                        let pos = magnifier_window_pos(src, lens, 24, scr_rect);
                        let img = capture_screen_bgra(src)?;
                        Some((pos, img))
                    })
                    .await;
                let keep = this
                    .update(cx, |w, cx| {
                        if let Some(((wx, wy), rgba)) = captured {
                            w.target_pos = Some((wx, wy, lens));
                            let next = Arc::new(RenderImage::new(smallvec![Frame::new(rgba)]));
                            w.retired_image = w.current_image.take();
                            w.current_image = Some(next);
                        }
                        cx.notify();
                        !w.shared
                            .lock()
                            .unwrap_or_else(|e| e.into_inner())
                            .should_close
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
            screens,
            current_image: None,
            retired_image: None,
            target_pos: None,
            initialized: false,
        }
    }
}

impl Render for MagnifierWindow {
    fn render(&mut self, window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        apply_window_ui_scale(window);
        if !self.initialized {
            self.initialized = true;
            set_window_topmost(window, true);
        }
        if let Some(old) = self.retired_image.take() {
            let _ = window.drop_image(old);
        }
        let close = self
            .shared
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .should_close;
        if close {
            if let Some(cur) = self.current_image.take() {
                let _ = window.drop_image(cur);
            }
            window.remove_window();
            return div().into_any_element();
        }
        if let Some((wx, wy, lens)) = self.target_pos {
            move_window_to_physical(window, wx, wy, lens);
        }
        let pal = palette();
        div()
            .id("rec-magnifier-root")
            .size_full()
            .relative()
            .overflow_hidden()
            .rounded(px(tema::RADIUS))
            .bg(pal.panel.to_hsla())
            .border_2()
            .border_color(pal.renk_1.to_hsla())
            .when_some(self.current_image.clone(), |el, image| {
                el.child(
                    img(ImageSource::Render(image))
                        .object_fit(ObjectFit::Fill)
                        .size_full(),
                )
            })
            .child(
                div()
                    .absolute()
                    .left(px(108.0))
                    .top(px(108.0))
                    .w(px(4.0))
                    .h(px(4.0))
                    .rounded(px(2.0))
                    .bg(pal.renk_1.to_hsla()),
            )
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prompter_mirror_writes_back_to_recorder_settings() {
        let shared = StdMutex::new(PrompterSharedState {
            text: "merhaba".into(),
            step: 4,
            size_idx: 2,
            mirror: true,
            line_visible: false,
            playing: false,
            dirty: true,
            should_close: false,
        });
        let mut settings = RecorderSettings::default();
        assert!(!settings.prompter_mirror);
        assert!(sync_prompter_to_settings(&shared, &mut settings));
        assert!(settings.prompter_mirror);
        assert!(!settings.prompter_line);
        assert_eq!(settings.prompter_step, 4);
        assert_eq!(settings.prompter_size, 2);
        assert_eq!(settings.prompter_text, "merhaba");
        assert!(!sync_prompter_to_settings(&shared, &mut settings));
    }

    #[test]
    fn region_editor_nudge_handles_move_and_resize_within_bounds() {
        let bounds = RecorderRegion {
            x: 0,
            y: 0,
            width: 1920,
            height: 1080,
        };
        let start = RecorderRegion {
            x: 100,
            y: 100,
            width: 640,
            height: 360,
        };
        let moved = apply_region_key_nudge(start, bounds, "right", true, false, None).unwrap();
        assert_eq!(moved.x, 110);
        assert_eq!(moved.width, 640);
        let resized =
            apply_region_key_nudge(start, bounds, "right", true, true, region::ratio("16:9"))
                .unwrap();
        assert_eq!(resized.width, 650);
        assert_eq!(resized.width % 2, 0);
        assert_eq!(resized.height % 2, 0);
    }

    #[test]
    fn sketch_state_cycles_ink_undo_clear_and_close() {
        let mut st = SketchSharedState::default();
        assert_eq!(st.ink, 0);
        st.cycle_ink();
        assert_eq!(st.ink, 1);
        st.strokes.push(SketchStroke::Number {
            at: (10.0, 20.0),
            value: 1,
            ink: st.ink,
        });
        st.undo();
        assert!(st.strokes.is_empty());
        st.strokes.push(SketchStroke::Box {
            from: (0.0, 0.0),
            to: (50.0, 50.0),
            ink: 0,
        });
        st.open = true;
        st.draw_active = true;
        st.close_and_clear();
        assert!(st.strokes.is_empty());
        assert!(!st.open);
        assert!(!st.draw_active);
        assert!(st.should_close);
    }

    #[test]
    fn shared_ui_scale_clamps_to_supported_range() {
        set_shared_ui_scale(2.5);
        assert!((shared_ui_scale() - 2.0).abs() < 1e-4);
        set_shared_ui_scale(0.5);
        assert!((shared_ui_scale() - 0.85).abs() < 1e-4);
        set_shared_ui_scale(1.5);
        assert!((shared_ui_scale() - 1.5).abs() < 1e-4);
        set_shared_ui_scale(1.0);
    }
}
