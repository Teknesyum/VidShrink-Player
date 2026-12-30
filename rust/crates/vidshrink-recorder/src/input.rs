use std::collections::HashSet;
use std::io;
use std::sync::{Arc, Mutex, mpsc::Receiver};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Point {
    pub x: i32,
    pub y: i32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Button {
    Left,
    Right,
    Middle,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    Click(Point, Button),
    Key(String),
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum Keys {
    #[default]
    Off,
    ShortcutsOnly,
    All,
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Options {
    pub clicks: bool,
    pub moves: bool,
    pub keys: Keys,
}

pub struct KeyTracker {
    mode: Keys,
    held: HashSet<u32>,
}

impl KeyTracker {
    pub fn new(mode: Keys) -> Self {
        Self {
            mode,
            held: HashSet::new(),
        }
    }

    pub fn feed(&mut self, key: u32, down: bool) -> Option<String> {
        if self.mode == Keys::Off {
            return None;
        }
        if ctrl(key) || shift(key) || alt(key) || win(key) {
            if down {
                self.held.insert(key);
            } else {
                self.held.remove(&key);
            }
            return None;
        }

        if !down {
            return None;
        }
        let ctrl = self.held.iter().copied().any(ctrl);
        let alt = self.held.iter().copied().any(alt);
        let win = self.held.iter().copied().any(win);
        if self.mode == Keys::ShortcutsOnly
            && !ctrl
            && !alt
            && !win
            && !(0x70..=0x87).contains(&key)
        {
            return None;
        }
        let shift = self.held.iter().copied().any(shift);
        let mut text = String::new();
        for (held, label) in [
            (ctrl, "Ctrl + "),
            (alt, "Alt + "),
            (shift, "Shift + "),
            (win, "Win + "),
        ] {
            if held {
                text.push_str(label);
            }
        }
        text.push_str(&key_name(key)?);
        Some(text)
    }
}

fn ctrl(key: u32) -> bool {
    matches!(key, 0x11 | 0xa2 | 0xa3)
}
fn shift(key: u32) -> bool {
    matches!(key, 0x10 | 0xa0 | 0xa1)
}
fn alt(key: u32) -> bool {
    matches!(key, 0x12 | 0xa4 | 0xa5)
}
fn win(key: u32) -> bool {
    matches!(key, 0x5b | 0x5c)
}

fn key_name(key: u32) -> Option<String> {
    let name = match key {
        0x30..=0x39 | 0x41..=0x5a => return char::from_u32(key).map(|c| c.to_string()),
        0x60..=0x69 => return Some(format!("Num {}", key - 0x60)),
        0x70..=0x87 => return Some(format!("F{}", key - 0x6f)),
        0x08 => "Backspace",
        0x09 => "Tab",
        0x0d => "Enter",
        0x13 => "Pause",
        0x14 => "CapsLock",
        0x1b => "Esc",
        0x20 => "Space",
        0x21 => "PgUp",
        0x22 => "PgDn",
        0x23 => "End",
        0x24 => "Home",
        0x25 => "\u{2190}",
        0x26 => "\u{2191}",
        0x27 => "\u{2192}",
        0x28 => "\u{2193}",
        0x2c => "PrtSc",
        0x2d => "Insert",
        0x2e => "Delete",
        0x6a => "Num *",
        0x6b => "Num +",
        0x6d => "Num -",
        0x6e => "Num .",
        0x6f => "Num /",
        0xba => ";",
        0xbb => "=",
        0xbc => ",",
        0xbd => "-",
        0xbe => ".",
        0xbf => "/",
        0xc0 => "\x60",
        0xdb => "[",
        0xdc => "\\",
        0xdd => "]",
        0xde => "'",
        _ => return None,
    };
    Some(name.to_owned())
}

pub struct InputHooks {
    events: Receiver<Event>,
    latest_move: Arc<Mutex<Option<Point>>>,
    #[cfg(windows)]
    _worker: crate::message_worker::Worker,
}

impl InputHooks {
    pub fn start(options: Options) -> io::Result<Self> {
        #[cfg(windows)]
        {
            platform::start(options)
        }
        #[cfg(not(windows))]
        {
            let _ = options;
            Err(io::ErrorKind::Unsupported.into())
        }
    }

    pub fn try_event(&self) -> Option<Event> {
        self.events.try_recv().ok()
    }
    pub fn take_move(&self) -> Option<Point> {
        self.latest_move.lock().unwrap().take()
    }
}

#[cfg(windows)]
mod platform;
