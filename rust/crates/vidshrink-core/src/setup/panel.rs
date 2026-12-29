use super::progress::InstallState;

pub const VISIBLE_LINES: usize = 9;
pub const KEPT_LINES: usize = 300;
pub const LOG_FILE: &str = "kurulum.log";
pub const REHEARSAL_VARIABLE: &str = "VIDSHRINK_SETUP_PROVA";
pub const STARTS: [u8; 5] = [0, 62, 70, 86, 93];
pub const STAGE_KEYS: [&str; 5] = [
    "setup.stage.download",
    "setup.stage.verify",
    "setup.stage.place",
    "setup.stage.shell",
    "setup.stage.shortcut",
];
const SHELL: usize = 3;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    Ready,
    Running,
    Done,
    Failed,
}

impl From<InstallState> for Phase {
    fn from(state: InstallState) -> Self {
        match state {
            InstallState::Running => Self::Running,
            InstallState::Done => Self::Done,
            InstallState::Failed => Self::Failed,
        }
    }
}

impl Phase {
    pub fn can_close(self) -> bool {
        self != Self::Running
    }

    pub fn can_change_location(self) -> bool {
        matches!(self, Self::Ready | Self::Failed)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StageState {
    Pending,
    Running,
    Done,
    Failed,
    Skipped,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Button {
    Install,
    Installing,
    OpenApp,
    OpenLog,
    Retry,
    Close,
}

pub fn stage_at(percent: f64) -> usize {
    STARTS
        .iter()
        .rposition(|start| percent >= f64::from(*start))
        .unwrap_or(0)
}

pub fn stages(phase: Phase, percent: f64, skip_shortcuts: bool) -> [StageState; 5] {
    let at = stage_at(percent);
    std::array::from_fn(|index| {
        if skip_shortcuts && index >= SHELL {
            return StageState::Skipped;
        }
        match phase {
            Phase::Ready => StageState::Pending,
            Phase::Done => StageState::Done,
            _ if index < at => StageState::Done,
            _ if index > at => StageState::Pending,
            Phase::Failed => StageState::Failed,
            Phase::Running => StageState::Running,
        }
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Choice {
    pub buttons: &'static [Button],
    pub primary: Button,
    pub focus: Option<Button>,
}

pub fn choice(phase: Phase, rehearsal: bool, can_launch: bool) -> Choice {
    let (buttons, primary): (&'static [Button], Button) = match phase {
        Phase::Ready => (&[Button::Install], Button::Install),
        Phase::Running => (&[Button::Installing], Button::Installing),
        Phase::Done if !rehearsal && can_launch => {
            (&[Button::Close, Button::OpenApp], Button::OpenApp)
        }
        Phase::Done => (&[Button::Close], Button::Close),
        Phase::Failed => (&[Button::OpenLog, Button::Retry], Button::Retry),
    };
    Choice {
        buttons,
        primary,
        focus: (phase != Phase::Running).then_some(primary),
    }
}

pub fn line((hour, minute, second): (u16, u16, u16), message: &str) -> String {
    let flat = message.replace("\r\n", " ").replace(['\n', '\r'], " ");
    format!("{hour:02}:{minute:02}:{second:02}  {flat}")
}

#[derive(Debug, Clone, Default)]
pub struct Lines(Vec<String>);

impl Lines {
    pub fn push(&mut self, line: String) {
        self.0.push(line);
        let extra = self.0.len().saturating_sub(KEPT_LINES);
        self.0.drain(..extra);
    }

    pub fn visible(&self) -> &[String] {
        &self.0[self.0.len().saturating_sub(VISIBLE_LINES)..]
    }

    pub fn len(&self) -> usize {
        self.0.len()
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}
