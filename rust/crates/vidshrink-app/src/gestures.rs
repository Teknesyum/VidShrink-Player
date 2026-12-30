use std::collections::HashSet;

pub const HOLD_DELAY_SEC: f64 = 0.50;
pub const DOUBLE_CLICK_SEC: f64 = 0.32;
pub const DRAG_THRESHOLD_PX: f32 = 6.0;
pub const HOLD_SPEED: f64 = 2.0;

pub fn parse_goto_time(text: &str) -> Option<f64> {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return None;
    }
    let parts: Vec<&str> = trimmed.split(':').collect();
    if parts.is_empty() || parts.len() > 3 {
        return None;
    }
    let mut total = 0.0_f64;
    for (idx, raw) in parts.iter().enumerate() {
        let part = raw.trim();
        if part.is_empty() {
            return None;
        }
        let is_last = idx + 1 == parts.len();
        let val = if is_last {
            let norm = part.replace(',', ".");
            if norm.starts_with('-') || norm.starts_with('+') {
                return None;
            }
            norm.parse::<f64>().ok()?
        } else {
            if !part.chars().all(|c| c.is_ascii_digit()) {
                return None;
            }
            part.parse::<u64>().ok()? as f64
        };
        if !val.is_finite() || val < 0.0 {
            return None;
        }
        if idx > 0 && val >= 60.0 {
            return None;
        }
        total = total * 60.0 + val;
    }
    if total.is_finite() { Some(total) } else { None }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LeftClickOutcome {
    None,
    SingleClick,
    DoubleClick,
    Drag,
    HoldEnded,
}

#[derive(Debug, Clone)]
pub struct LeftClickGesture {
    down: bool,
    dragging: bool,
    holding: bool,
    press_time: f64,
    press_x: f32,
    press_y: f32,
    last_click_time: Option<f64>,
    last_click_x: f32,
    last_click_y: f32,
    second_click: bool,
}

impl Default for LeftClickGesture {
    fn default() -> Self {
        Self::new()
    }
}

impl LeftClickGesture {
    pub fn new() -> Self {
        Self {
            down: false,
            dragging: false,
            holding: false,
            press_time: 0.0,
            press_x: 0.0,
            press_y: 0.0,
            last_click_time: None,
            last_click_x: 0.0,
            last_click_y: 0.0,
            second_click: false,
        }
    }

    pub fn press(&mut self, x: f32, y: f32, now_sec: f64) {
        self.second_click = self.last_click_time.is_some_and(|prev| {
            now_sec - prev <= DOUBLE_CLICK_SEC
                && (x - self.last_click_x).abs() < DRAG_THRESHOLD_PX
                && (y - self.last_click_y).abs() < DRAG_THRESHOLD_PX
        });
        self.down = true;
        self.dragging = false;
        self.holding = false;
        self.press_time = now_sec;
        self.press_x = x;
        self.press_y = y;
    }

    pub fn pointer_move(&mut self, x: f32, y: f32) -> bool {
        if !self.down || self.holding {
            return false;
        }
        if self.dragging {
            return true;
        }
        let dx = (x - self.press_x).abs();
        let dy = (y - self.press_y).abs();
        if dx >= DRAG_THRESHOLD_PX || dy >= DRAG_THRESHOLD_PX {
            self.dragging = true;
            return true;
        }
        false
    }

    pub fn poll_hold(&mut self, now_sec: f64) -> bool {
        if self.holding || !self.down || self.dragging {
            return false;
        }
        if now_sec - self.press_time < HOLD_DELAY_SEC {
            return false;
        }
        self.holding = true;
        self.second_click = false;
        self.last_click_time = None;
        true
    }

    pub fn is_down(&self) -> bool {
        self.down
    }

    #[cfg(test)]
    pub fn is_holding(&self) -> bool {
        self.holding
    }

    pub fn release(&mut self, now_sec: f64) -> LeftClickOutcome {
        if self.holding {
            self.holding = false;
            self.down = false;
            self.dragging = false;
            return LeftClickOutcome::HoldEnded;
        }
        if !self.down {
            return LeftClickOutcome::None;
        }
        let delayed = !self.dragging && (now_sec - self.press_time >= HOLD_DELAY_SEC);
        let was_drag = self.dragging;
        self.down = false;
        self.dragging = false;
        if was_drag {
            self.second_click = false;
            self.last_click_time = None;
            return LeftClickOutcome::Drag;
        }
        if delayed {
            self.second_click = false;
            self.last_click_time = None;
            return LeftClickOutcome::HoldEnded;
        }
        if self.second_click {
            self.second_click = false;
            self.last_click_time = None;
            return LeftClickOutcome::DoubleClick;
        }
        self.last_click_time = Some(self.press_time);
        self.last_click_x = self.press_x;
        self.last_click_y = self.press_y;
        LeftClickOutcome::SingleClick
    }

    #[allow(dead_code)]
    pub fn cancel(&mut self) -> bool {
        let was_holding = self.holding;
        self.down = false;
        self.dragging = false;
        self.holding = false;
        self.second_click = false;
        self.last_click_time = None;
        was_holding
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SleepOwner {
    Player,
    Comparison,
    Shrink,
    Convert,
    Editor,
    Recorder,
}

pub trait SleepProvider: Send {
    fn acquire(&mut self) -> bool;
    fn release(&mut self);
}

pub struct SystemSleepProvider;

#[cfg(target_os = "windows")]
mod win_sleep {
    pub const ES_CONTINUOUS: u32 = 0x8000_0000;
    pub const ES_SYSTEM_REQUIRED: u32 = 0x0000_0001;
    pub const ES_DISPLAY_REQUIRED: u32 = 0x0000_0002;

    #[link(name = "kernel32")]
    unsafe extern "system" {
        pub fn SetThreadExecutionState(es_flags: u32) -> u32;
    }
}

impl SleepProvider for SystemSleepProvider {
    fn acquire(&mut self) -> bool {
        #[cfg(target_os = "windows")]
        {
            let flags = win_sleep::ES_CONTINUOUS
                | win_sleep::ES_SYSTEM_REQUIRED
                | win_sleep::ES_DISPLAY_REQUIRED;
            unsafe { win_sleep::SetThreadExecutionState(flags) != 0 }
        }
        #[cfg(not(target_os = "windows"))]
        {
            false
        }
    }

    fn release(&mut self) {
        #[cfg(target_os = "windows")]
        unsafe {
            win_sleep::SetThreadExecutionState(win_sleep::ES_CONTINUOUS);
        }
    }
}

pub struct SleepBlocker {
    provider: Box<dyn SleepProvider>,
    owners: HashSet<SleepOwner>,
}

impl Default for SleepBlocker {
    fn default() -> Self {
        Self::new(Box::new(SystemSleepProvider))
    }
}

impl SleepBlocker {
    pub fn new(provider: Box<dyn SleepProvider>) -> Self {
        Self {
            provider,
            owners: HashSet::new(),
        }
    }

    pub fn set_active(&mut self, owner: SleepOwner, active: bool) {
        let was_empty = self.owners.is_empty();
        if active {
            self.owners.insert(owner);
        } else {
            self.owners.remove(&owner);
        }
        let is_empty = self.owners.is_empty();
        if was_empty && !is_empty {
            self.provider.acquire();
        } else if !was_empty && is_empty {
            self.provider.release();
        }
    }

    #[cfg(test)]
    pub fn is_active(&self) -> bool {
        !self.owners.is_empty()
    }
}

impl Drop for SleepBlocker {
    fn drop(&mut self) {
        if !self.owners.is_empty() {
            self.owners.clear();
            self.provider.release();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    };

    #[derive(Clone, Default)]
    struct MockSleep {
        acquires: Arc<AtomicUsize>,
        releases: Arc<AtomicUsize>,
    }

    impl SleepProvider for MockSleep {
        fn acquire(&mut self) -> bool {
            self.acquires.fetch_add(1, Ordering::SeqCst);
            true
        }

        fn release(&mut self) {
            self.releases.fetch_add(1, Ordering::SeqCst);
        }
    }

    #[test]
    fn parses_goto_timestamps_like_csharp() {
        assert_eq!(parse_goto_time("45"), Some(45.0));
        assert_eq!(parse_goto_time("12,5"), Some(12.5));
        assert_eq!(parse_goto_time("04:18"), Some(258.0));
        assert_eq!(parse_goto_time("1:02:03.5"), Some(3723.5));
        assert_eq!(parse_goto_time(""), None);
        assert_eq!(parse_goto_time("04:60"), None);
        assert_eq!(parse_goto_time("1:61:00"), None);
        assert_eq!(parse_goto_time("-5"), None);
        assert_eq!(parse_goto_time("1:2:3:4"), None);
        assert_eq!(parse_goto_time("abc"), None);
    }

    #[test]
    fn left_click_gesture_handles_single_double_drag_and_hold() {
        let mut g = LeftClickGesture::new();
        g.press(100.0, 100.0, 1.0);
        assert_eq!(g.release(1.08), LeftClickOutcome::SingleClick);

        g.press(101.0, 99.0, 1.2);
        assert_eq!(g.release(1.25), LeftClickOutcome::DoubleClick);

        g.press(50.0, 50.0, 2.0);
        assert!(g.pointer_move(60.0, 50.0));
        assert!(!g.poll_hold(3.0));
        assert_eq!(g.release(3.0), LeftClickOutcome::Drag);

        g.press(50.0, 50.0, 4.0);
        assert!(!g.poll_hold(4.3));
        assert!(g.poll_hold(4.55));
        assert!(g.is_holding());
        assert_eq!(g.release(5.0), LeftClickOutcome::HoldEnded);
        assert!(!g.is_holding());
    }

    #[test]
    fn sleep_blocker_reference_counts_multiple_owners() {
        let mock = MockSleep::default();
        let acq = Arc::clone(&mock.acquires);
        let rel = Arc::clone(&mock.releases);
        let mut blocker = SleepBlocker::new(Box::new(mock));

        blocker.set_active(SleepOwner::Player, true);
        blocker.set_active(SleepOwner::Shrink, true);
        assert_eq!(acq.load(Ordering::SeqCst), 1);
        assert_eq!(rel.load(Ordering::SeqCst), 0);

        blocker.set_active(SleepOwner::Player, false);
        assert_eq!(rel.load(Ordering::SeqCst), 0);
        assert!(blocker.is_active());

        blocker.set_active(SleepOwner::Shrink, false);
        assert_eq!(rel.load(Ordering::SeqCst), 1);
        assert!(!blocker.is_active());
    }
}
