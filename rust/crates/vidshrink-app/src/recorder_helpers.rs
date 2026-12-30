use std::io;
use std::time::{Duration, Instant};

use vidshrink_ffmpeg::tools::Tools;
use vidshrink_recorder::audio::AudioCaptureDevice;
use vidshrink_recorder::desktop;
use vidshrink_recorder::hotkeys::{self, Action, Binding, Event as HotkeyEvent, GlobalHotkeys};
use vidshrink_recorder::input::{self, Button, Event as InputEvent, InputHooks, Keys, Point};
use vidshrink_recorder::level::{self, LevelEvent, LevelSource};

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct PushToTalkState {
    key_held: bool,
    button_held: bool,
}

impl PushToTalkState {
    pub fn is_open(self) -> bool {
        self.key_held || self.button_held
    }

    pub fn press_key(&mut self) -> Option<bool> {
        let was = self.is_open();
        self.key_held = true;
        (self.is_open() != was).then_some(true)
    }

    pub fn release_key(&mut self) -> Option<bool> {
        let was = self.is_open();
        self.key_held = false;
        (self.is_open() != was).then_some(false)
    }

    pub fn press_button(&mut self) -> Option<bool> {
        let was = self.is_open();
        self.button_held = true;
        (self.is_open() != was).then_some(true)
    }

    pub fn release_button(&mut self) -> Option<bool> {
        let was = self.is_open();
        self.button_held = false;
        (self.is_open() != was).then_some(false)
    }

    pub fn window_focus_lost(&mut self) -> Option<bool> {
        let was = self.is_open();
        self.button_held = false;
        (self.is_open() != was).then_some(false)
    }

    pub fn reset(&mut self) -> Option<bool> {
        let was = self.is_open();
        self.key_held = false;
        self.button_held = false;
        was.then_some(false)
    }
}

pub fn format_binding_label(binding: Binding) -> String {
    let Some(vk) = binding.virtual_key() else {
        return crate::i18n::tr("recorder.hotkeys.unassigned");
    };
    let mut out = String::new();
    let mods = binding.modifiers();
    if mods & hotkeys::CONTROL != 0 {
        out.push_str("Ctrl+");
    }
    if mods & hotkeys::ALT != 0 {
        out.push_str("Alt+");
    }
    if mods & hotkeys::SHIFT != 0 {
        out.push_str("Shift+");
    }
    out.push_str(&vk_display_name(vk));
    out
}

fn vk_display_name(vk: u8) -> String {
    match vk {
        0x70..=0x87 => format!("F{}", vk - 0x6f),
        b'A'..=b'Z' | b'0'..=b'9' => char::from(vk).to_string(),
        0x60..=0x69 => format!("Num{}", vk - 0x60),
        0x21 => "PgUp".to_string(),
        0x22 => "PgDn".to_string(),
        0x23 => "End".to_string(),
        0x24 => "Home".to_string(),
        0x2d => "Ins".to_string(),
        0x13 => "Pause".to_string(),
        _ => format!("0x{vk:02X}"),
    }
}

pub fn gpui_key_to_vk(key: &str) -> Option<u8> {
    let lower = key.to_ascii_lowercase();
    if let Some(rest) = lower.strip_prefix('f')
        && let Ok(n) = rest.parse::<u8>()
        && (1..=24).contains(&n)
    {
        return Some(0x6f + n);
    }
    if lower.len() == 1 {
        let b = lower.as_bytes()[0];
        if b.is_ascii_lowercase() {
            return Some(b.to_ascii_uppercase());
        }
        if b.is_ascii_digit() {
            return Some(b);
        }
    }
    match lower.as_str() {
        "pageup" => Some(0x21),
        "pagedown" => Some(0x22),
        "end" => Some(0x23),
        "home" => Some(0x24),
        "insert" => Some(0x2d),
        "pause" => Some(0x13),
        _ => None,
    }
}

pub fn hotkey_action_label(action: Action) -> String {
    match action {
        Action::Toggle => crate::i18n::tr("recorder.strip.start"),
        Action::Stop => crate::i18n::tr("recorder.strip.stop"),
        Action::Frame => crate::i18n::tr("recorder.hotkeys.frame"),
        Action::Discard => crate::i18n::tr("recorder.hotkeys.discard"),
        Action::ReplaySave => crate::i18n::tr("recorder.hotkeys.replay-save"),
        Action::Chapter => crate::i18n::tr("recorder.hotkeys.chapter"),
        Action::PushToTalk => crate::i18n::tr("recorder.audio.push-to-talk"),
        Action::Draw => crate::i18n::tr("recorder.hotkeys.draw"),
        Action::Ink => crate::i18n::tr("recorder.hotkeys.ink"),
    }
}

pub struct HotkeyController {
    bindings: [Binding; 9],
    registered: Option<GlobalHotkeys>,
    failed: Vec<Binding>,
}

impl HotkeyController {
    pub fn from_stored(raw: &str) -> Self {
        let bindings = hotkeys::read(raw).unwrap_or_else(hotkeys::defaults);
        Self {
            bindings,
            registered: None,
            failed: Vec::new(),
        }
    }

    pub fn bindings(&self) -> &[Binding; 9] {
        &self.bindings
    }

    pub fn failed(&self) -> &[Binding] {
        &self.failed
    }

    pub fn serialize(&self) -> String {
        hotkeys::write(&self.bindings).unwrap_or_default()
    }

    pub fn register_now(&mut self) {
        self.registered = None;
        self.failed.clear();
        match GlobalHotkeys::register(&self.bindings) {
            Ok((handle, failed)) => {
                self.registered = Some(handle);
                self.failed = failed;
            }
            Err(_) => {
                self.failed = self
                    .bindings
                    .iter()
                    .copied()
                    .filter(|b| b.virtual_key().is_some())
                    .collect();
            }
        }
    }

    pub fn unregister(&mut self) {
        self.registered = None;
    }

    pub fn set_binding(&mut self, action: Action, vk: u8, modifiers: u8) -> Result<(), String> {
        let Some(new_binding) = Binding::bind(action, vk, modifiers) else {
            return Err(crate::i18n::tr("recorder.hotkeys.unsupported"));
        };
        if let Some(other) = self
            .bindings
            .iter()
            .find(|b| b.action() != action && b.conflicts(new_binding))
        {
            return Err(crate::i18n::tr_fmt(
                "recorder.hotkeys.duplicate",
                &[
                    &format_binding_label(new_binding),
                    &hotkey_action_label(other.action()),
                ],
            ));
        }
        if let Some(slot) = self.bindings.iter_mut().find(|b| b.action() == action) {
            *slot = new_binding;
        }
        Ok(())
    }

    pub fn update_binding(&mut self, action: Action, vk: u8, modifiers: u8) -> Result<(), String> {
        self.set_binding(action, vk, modifiers)?;
        self.register_now();
        Ok(())
    }

    pub fn reset_defaults(&mut self) {
        self.bindings = hotkeys::defaults();
        self.register_now();
    }

    pub fn poll_events(&self) -> Vec<HotkeyEvent> {
        let mut out = Vec::new();
        if let Some(ref handle) = self.registered {
            while let Some(ev) = handle.try_event() {
                out.push(ev);
            }
        }
        out
    }
}

pub trait LevelReader: Send {
    fn poll(&mut self) -> Option<LevelEvent>;
}

pub struct RealLevelReader(LevelSource);

impl LevelReader for RealLevelReader {
    fn poll(&mut self) -> Option<LevelEvent> {
        self.0.poll()
    }
}

struct MeterSlot<R: LevelReader> {
    device_key: Option<String>,
    reader: Option<R>,
    target: f64,
    shown: f64,
}

impl<R: LevelReader> Default for MeterSlot<R> {
    fn default() -> Self {
        Self {
            device_key: None,
            reader: None,
            target: 0.0,
            shown: 0.0,
        }
    }
}

impl<R: LevelReader> MeterSlot<R> {
    fn close(&mut self) {
        self.reader = None;
        self.device_key = None;
        self.target = 0.0;
        self.shown = 0.0;
    }

    fn sync_device(
        &mut self,
        device: Option<&AudioCaptureDevice>,
        open_fn: &mut impl FnMut(&AudioCaptureDevice) -> io::Result<R>,
    ) {
        let wanted = device.map(|d| d.name.clone());
        if wanted == self.device_key && (wanted.is_none() || self.reader.is_some()) {
            return;
        }
        self.close();
        if let Some(dev) = device
            && let Ok(reader) = open_fn(dev)
        {
            self.device_key = Some(dev.name.clone());
            self.reader = Some(reader);
        }
    }

    fn poll(&mut self, dt: f64) -> f64 {
        if let Some(reader) = self.reader.as_mut() {
            let mut ended = false;
            while let Some(ev) = reader.poll() {
                match ev {
                    LevelEvent::Level { hold, .. } => {
                        self.target = level::fraction(hold.db);
                    }
                    LevelEvent::Ended => {
                        ended = true;
                        break;
                    }
                }
            }
            if ended {
                self.reader = None;
                self.target = 0.0;
            }
        }
        self.shown = level::smooth(self.shown, self.target, dt);
        if self.shown < level::SETTLED_FRACTION && self.target == 0.0 {
            self.shown = 0.0;
        }
        self.shown
    }
}

pub struct AudioLevelMonitor<R: LevelReader = RealLevelReader> {
    mic: MeterSlot<R>,
    sys: MeterSlot<R>,
    active: bool,
    last_tick: Instant,
}

impl<R: LevelReader> Default for AudioLevelMonitor<R> {
    fn default() -> Self {
        Self {
            mic: MeterSlot::default(),
            sys: MeterSlot::default(),
            active: false,
            last_tick: Instant::now(),
        }
    }
}

impl<R: LevelReader> AudioLevelMonitor<R> {
    pub fn deactivate(&mut self) {
        self.active = false;
        self.mic.close();
        self.sys.close();
    }

    #[cfg(test)]
    pub fn is_open(&self) -> bool {
        self.mic.reader.is_some() || self.sys.reader.is_some()
    }

    #[cfg(test)]
    pub fn mic_level(&self) -> f64 {
        self.mic.shown
    }

    pub fn sync_with(
        &mut self,
        should_run: bool,
        mic: Option<&AudioCaptureDevice>,
        sys: Option<&AudioCaptureDevice>,
        mut open_fn: impl FnMut(&AudioCaptureDevice) -> io::Result<R>,
    ) {
        if !should_run {
            self.deactivate();
            return;
        }
        self.active = true;
        self.mic.sync_device(mic, &mut open_fn);
        self.sys.sync_device(sys, &mut open_fn);
    }

    pub fn poll(&mut self) -> (f64, f64) {
        let now = Instant::now();
        let dt = now.duration_since(self.last_tick).as_secs_f64();
        self.last_tick = now;
        if !self.active {
            return (0.0, 0.0);
        }
        (self.mic.poll(dt), self.sys.poll(dt))
    }
}

impl AudioLevelMonitor<RealLevelReader> {
    pub fn sync_ffmpeg(
        &mut self,
        should_run: bool,
        mic: Option<&AudioCaptureDevice>,
        sys: Option<&AudioCaptureDevice>,
    ) {
        if !should_run {
            self.deactivate();
            return;
        }
        let Ok(tools) = Tools::locate(None) else {
            self.deactivate();
            return;
        };
        self.sync_with(true, mic, sys, |dev| {
            LevelSource::open(&tools, dev).map(RealLevelReader)
        });
    }
}

#[derive(Debug, Clone)]
pub struct ClickRipple {
    pub point: Point,
    pub button: Button,
    pub at: Instant,
}

#[derive(Debug, Clone, Default)]
pub struct InputOverlayState {
    pub cursor: Option<Point>,
    pub ripples: Vec<ClickRipple>,
    pub key_caption: Option<(String, Instant)>,
    pub show_clicks: bool,
    pub cursor_highlight: bool,
    pub show_keys: bool,
}

#[derive(Default)]
pub struct InputHookController {
    hooks: Option<InputHooks>,
    pub state: InputOverlayState,
}

impl InputHookController {
    pub fn is_active(&self) -> bool {
        self.hooks.is_some()
    }

    pub fn start_for_recording(
        &mut self,
        show_clicks: bool,
        cursor_highlight: bool,
        show_keys: bool,
        shortcuts_only: bool,
    ) {
        self.stop();
        if !show_clicks && !cursor_highlight && !show_keys {
            return;
        }
        let keys = if !show_keys {
            Keys::Off
        } else if shortcuts_only {
            Keys::ShortcutsOnly
        } else {
            Keys::All
        };
        let options = input::Options {
            clicks: show_clicks,
            moves: cursor_highlight,
            keys,
        };
        if let Ok(hooks) = InputHooks::start(options) {
            self.hooks = Some(hooks);
            self.state.show_clicks = show_clicks;
            self.state.cursor_highlight = cursor_highlight;
            self.state.show_keys = show_keys;
        }
    }

    pub fn stop(&mut self) {
        self.hooks = None;
        self.state.ripples.clear();
        self.state.key_caption = None;
        self.state.cursor = None;
    }

    pub fn poll(&mut self) -> bool {
        let mut changed = false;
        let now = Instant::now();
        if let Some(ref hooks) = self.hooks {
            if let Some(pt) = hooks.take_move() {
                self.state.cursor = Some(pt);
                changed = true;
            }
            while let Some(ev) = hooks.try_event() {
                match ev {
                    InputEvent::Click(point, button) => {
                        self.state.ripples.push(ClickRipple {
                            point,
                            button,
                            at: now,
                        });
                        changed = true;
                    }
                    InputEvent::Key(text) => {
                        self.state.key_caption = Some((text, now + Duration::from_millis(1600)));
                        changed = true;
                    }
                }
            }
        }
        let before = self.state.ripples.len();
        self.state
            .ripples
            .retain(|r| now.duration_since(r.at) < Duration::from_millis(450));
        if self.state.ripples.len() != before {
            changed = true;
        }
        if let Some((_, until)) = self.state.key_caption
            && now >= until
        {
            self.state.key_caption = None;
            changed = true;
        }
        changed
    }
}

#[cfg(windows)]
fn hwnd_of(window: &gpui::Window) -> Option<isize> {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    let handle = HasWindowHandle::window_handle(window).ok()?;
    match handle.as_raw() {
        RawWindowHandle::Win32(h) => Some(h.hwnd.get()),
        _ => None,
    }
}

pub fn exclude_gpui_window_from_capture(window: &gpui::Window) -> bool {
    if !desktop::capture_affinity_supported() {
        return false;
    }
    #[cfg(windows)]
    {
        if let Some(hwnd) = hwnd_of(window) {
            return desktop::exclude_from_capture(hwnd).is_ok();
        }
    }
    #[cfg(not(windows))]
    {
        let _ = window;
    }
    false
}

pub fn set_window_topmost(window: &gpui::Window, click_through: bool) {
    #[cfg(windows)]
    {
        const GWL_EXSTYLE: i32 = -20;
        const WS_EX_TRANSPARENT: isize = 0x20;
        const WS_EX_LAYERED: isize = 0x80000;
        const WS_EX_TOOLWINDOW: isize = 0x80;
        const HWND_TOPMOST: isize = -1;
        const SWP_NOMOVE: u32 = 0x0002;
        const SWP_NOSIZE: u32 = 0x0001;
        const SWP_NOACTIVATE: u32 = 0x0010;

        #[link(name = "user32")]
        unsafe extern "system" {
            fn GetWindowLongPtrW(hwnd: isize, n_index: i32) -> isize;
            fn SetWindowLongPtrW(hwnd: isize, n_index: i32, dw_new_long: isize) -> isize;
            fn SetWindowPos(
                hwnd: isize,
                hwnd_insert_after: isize,
                x: i32,
                y: i32,
                cx: i32,
                cy: i32,
                u_flags: u32,
            ) -> i32;
        }

        if let Some(hwnd) = hwnd_of(window) {
            unsafe {
                let mut ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE) | WS_EX_TOOLWINDOW;
                if click_through {
                    ex |= WS_EX_TRANSPARENT | WS_EX_LAYERED;
                } else {
                    ex &= !WS_EX_TRANSPARENT;
                }
                SetWindowLongPtrW(hwnd, GWL_EXSTYLE, ex);
                SetWindowPos(
                    hwnd,
                    HWND_TOPMOST,
                    0,
                    0,
                    0,
                    0,
                    SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
                );
            }
        }
    }
    #[cfg(not(windows))]
    {
        let _ = (window, click_through);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    };
    use vidshrink_recorder::audio::{AudioSourceRole, CaptureBackend};
    use vidshrink_recorder::level::Hold;

    #[test]
    fn push_to_talk_press_release_and_focus_loss() {
        let mut ptt = PushToTalkState::default();
        assert!(!ptt.is_open());

        assert_eq!(ptt.press_key(), Some(true));
        assert!(ptt.is_open());
        assert_eq!(ptt.press_key(), None);
        assert_eq!(ptt.release_key(), Some(false));
        assert!(!ptt.is_open());

        assert_eq!(ptt.press_button(), Some(true));
        assert!(ptt.is_open());
        assert_eq!(ptt.window_focus_lost(), Some(false));
        assert!(!ptt.is_open());

        assert_eq!(ptt.press_key(), Some(true));
        assert_eq!(ptt.press_button(), None);
        assert_eq!(ptt.window_focus_lost(), None);
        assert!(ptt.is_open());
        assert_eq!(ptt.release_key(), Some(false));
        assert!(!ptt.is_open());
    }

    #[test]
    fn hotkeys_settings_roundtrip_and_conflict_detection() {
        let defaults = hotkeys::defaults();
        let raw = hotkeys::write(&defaults).expect("write defaults");
        let parsed = hotkeys::read(&raw).expect("read defaults");
        assert_eq!(parsed, defaults);

        let mut ctrl = HotkeyController::from_stored(&raw);
        let err = ctrl.set_binding(Action::Toggle, 0x77, 0);
        assert!(err.is_err());

        let ok = ctrl.set_binding(Action::Toggle, 0x7b, hotkeys::CONTROL);
        assert!(ok.is_ok());
        let saved = ctrl.serialize();
        let reloaded = HotkeyController::from_stored(&saved);
        assert_eq!(reloaded.bindings(), ctrl.bindings());
    }

    #[test]
    fn level_monitor_closes_sources_when_leaving_tab() {
        struct FakeReader {
            dropped: Arc<AtomicBool>,
            sent: bool,
        }
        impl LevelReader for FakeReader {
            fn poll(&mut self) -> Option<LevelEvent> {
                if !self.sent {
                    self.sent = true;
                    return Some(LevelEvent::Level {
                        measured: -12.0,
                        hold: Hold {
                            db: -12.0,
                            held_seconds: 0.0,
                        },
                    });
                }
                None
            }
        }
        impl Drop for FakeReader {
            fn drop(&mut self) {
                self.dropped.store(true, Ordering::SeqCst);
            }
        }

        let mic_dev = AudioCaptureDevice {
            name: "Mic".into(),
            backend: CaptureBackend::DirectShow,
            role: AudioSourceRole::Microphone,
            address: None,
            alternative: None,
        };
        let dropped = Arc::new(AtomicBool::new(false));
        let mut monitor = AudioLevelMonitor::<FakeReader>::default();

        monitor.sync_with(true, Some(&mic_dev), None, |_| {
            Ok(FakeReader {
                dropped: Arc::clone(&dropped),
                sent: false,
            })
        });
        assert!(monitor.is_open());
        let (mic_v, _) = monitor.poll();
        assert!(mic_v > 0.0);
        assert!(!dropped.load(Ordering::SeqCst));

        monitor.sync_with(false, Some(&mic_dev), None, |_| unreachable!());
        assert!(!monitor.is_open());
        assert!(dropped.load(Ordering::SeqCst));
        assert_eq!(monitor.mic_level(), 0.0);
    }
}
