use std::io;
use std::sync::mpsc::Receiver;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Toggle,
    Stop,
    Frame,
    Discard,
    ReplaySave,
    Chapter,
    PushToTalk,
    Draw,
    Ink,
}

pub const ALT: u8 = 1;
pub const CONTROL: u8 = 2;
pub const SHIFT: u8 = 4;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Binding {
    action: Action,
    key: u8,
    modifiers: u8,
}

impl Binding {
    pub fn bind(action: Action, key: u8, modifiers: u8) -> Option<Self> {
        key_name(key)?;
        let modifiers = modifiers & (ALT | CONTROL | SHIFT);
        (matches!(key, 0x70..=0x87) || modifiers & (ALT | CONTROL) != 0).then_some(Self {
            action,
            key,
            modifiers,
        })
    }

    pub const fn unassigned(action: Action) -> Self {
        Self {
            action,
            key: 0,
            modifiers: 0,
        }
    }
    pub fn action(self) -> Action {
        self.action
    }
    pub fn virtual_key(self) -> Option<u8> {
        (self.key != 0).then_some(self.key)
    }
    pub fn modifiers(self) -> u8 {
        self.modifiers
    }
    pub fn conflicts(self, other: Self) -> bool {
        self.key != 0 && self.key == other.key && self.modifiers == other.modifiers
    }

    fn new(action: Action, key: u8, modifiers: u8) -> Self {
        Self {
            action,
            key,
            modifiers,
        }
    }
}

pub fn defaults() -> [Binding; 9] {
    use Action::*;
    [
        Binding::new(Toggle, 0x76, 0),
        Binding::new(Stop, 0x77, 0),
        Binding::new(Frame, 0x78, 0),
        Binding::new(Discard, 0x79, 0),
        Binding::new(ReplaySave, 0x7a, 0),
        Binding::new(Chapter, 0x75, 0),
        Binding::new(PushToTalk, 0x74, CONTROL),
        Binding::new(Draw, 0x71, CONTROL),
        Binding::new(Ink, 0x72, CONTROL),
    ]
}

pub fn action_of(bindings: &[Binding], key: u8, modifiers: u8) -> Option<Action> {
    bindings
        .iter()
        .find(|b| b.key != 0 && b.key == key && b.modifiers == modifiers & 7)
        .map(|b| b.action)
}

pub fn write(bindings: &[Binding; 9]) -> Option<String> {
    defaults()
        .iter()
        .map(|default| {
            let binding = bindings.iter().find(|b| b.action == default.action)?;
            Some(format!(
                "{}:{}",
                binding.modifiers,
                key_name(binding.key).unwrap_or_else(|| "None".to_owned())
            ))
        })
        .collect::<Option<Vec<_>>>()
        .map(|parts| parts.join(","))
}

pub fn read(text: &str) -> Option<[Binding; 9]> {
    let defaults = defaults();
    let mut bindings = Vec::new();
    for (i, part) in text.split(',').enumerate() {
        let action = defaults.get(i)?.action;
        let (mods, name) = part.split_once(':')?;
        if i >= 5 && mods == "0" && name == "None" {
            bindings.push(Binding::unassigned(action));
            continue;
        }
        if mods.is_empty() || !mods.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        let mods: u8 = mods.parse().ok()?;
        let binding = Binding::bind(action, parse_key(name)?, mods)?;
        if binding.modifiers != mods || bindings.iter().any(|b| binding.conflicts(*b)) {
            return None;
        }
        bindings.push(binding);
    }
    if bindings.len() < 5 {
        return None;
    }
    for default in &defaults[bindings.len()..] {
        bindings.push(if bindings.iter().any(|b| default.conflicts(*b)) {
            Binding::unassigned(default.action)
        } else {
            *default
        });
    }
    bindings.try_into().ok()
}

const KEYS: [std::ops::RangeInclusive<u8>; 6] = [
    0x70..=0x87,
    b'A'..=b'Z',
    b'0'..=b'9',
    0x60..=0x69,
    0x21..=0x24,
    0x2d..=0x2d,
];

fn parse_key(name: &str) -> Option<u8> {
    let name = name.trim();
    let numeric = name.parse::<u32>().ok();
    if let Some(numeric) = numeric {
        return match numeric {
            34..=43 => Some(b'0' + (numeric - 34) as u8),
            44..=69 => Some(b'A' + (numeric - 44) as u8),
            74..=83 => Some(0x60 + (numeric - 74) as u8),
            90..=113 => Some(0x70 + (numeric - 90) as u8),
            7 => Some(0x13),
            19..=22 => Some(0x21 + (numeric - 19) as u8),
            31 => Some(0x2d),
            _ => None,
        };
    }
    match name {
        "Prior" => return Some(0x21),
        "Next" => return Some(0x22),
        _ => {}
    }
    KEYS.into_iter()
        .flatten()
        .chain([0x13])
        .find(|&key| key_name(key).as_deref() == Some(name))
}

fn key_name(key: u8) -> Option<String> {
    Some(match key {
        0x70..=0x87 => format!("F{}", key - 0x6f),
        b'A'..=b'Z' => char::from(key).to_string(),
        b'0'..=b'9' => format!("D{}", key - b'0'),
        0x60..=0x69 => format!("NumPad{}", key - 0x60),
        0x21 => "PageUp".to_owned(),
        0x22 => "PageDown".to_owned(),
        0x23 => "End".to_owned(),
        0x24 => "Home".to_owned(),
        0x2d => "Insert".to_owned(),
        0x13 => "Pause".to_owned(),
        _ => return None,
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Event {
    Pressed(Action),
    Released(Action),
}

pub struct GlobalHotkeys {
    events: Receiver<Event>,
    #[cfg(windows)]
    _worker: crate::message_worker::Worker,
}

impl GlobalHotkeys {
    pub fn register(bindings: &[Binding]) -> io::Result<(Self, Vec<Binding>)> {
        #[cfg(windows)]
        {
            platform::register(bindings)
        }
        #[cfg(not(windows))]
        {
            let _ = bindings;
            Err(io::ErrorKind::Unsupported.into())
        }
    }

    pub fn try_event(&self) -> Option<Event> {
        self.events.try_recv().ok()
    }
}

#[cfg(windows)]
mod platform;
