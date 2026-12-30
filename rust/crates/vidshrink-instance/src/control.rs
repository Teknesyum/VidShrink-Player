use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::{Arc, mpsc};
use std::thread;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use vidshrink_core::media_address;
use vidshrink_core::sayi::yuvarla;
use vidshrink_core::setup::lists::accepted_shrink_targets;

use crate::channel::{self, Exchange, NACK, exchange};

pub const FLAG: &str = "--denetim-kanali";
pub const ENGLISH_FLAG: &str = "--control-channel";
pub const DEFAULT_TIMEOUT: Duration = Duration::from_secs(15);
pub const CONNECT_TIMEOUT: Duration = Duration::from_secs(2);
pub const REPLY_TIMEOUT: Duration = Duration::from_secs(20);

pub mod errors {
    pub const DISABLED: &str = "disabled";
    pub const MALFORMED: &str = "malformed";
    pub const UNKNOWN_COMMAND: &str = "unknown-command";
    pub const MISSING_ARGUMENT: &str = "missing-argument";
    pub const BAD_ARGUMENT: &str = "bad-argument";
    pub const NOT_READY: &str = "not-ready";
    pub const BUSY: &str = "busy";
    pub const FAILED: &str = "failed";
    pub const TIMEOUT: &str = "timeout";
    pub const UNREACHABLE: &str = "unreachable";
    pub const UNSUPPORTED: &str = "unsupported";
}

const NO_MEDIA: &str = "no-media";

pub fn requested<S: AsRef<str>>(args: &[S]) -> bool {
    args.iter()
        .any(|a| [FLAG, ENGLISH_FLAG].contains(&a.as_ref()))
}

#[derive(Debug, Clone, PartialEq)]
pub enum Command {
    Play,
    Pause,
    Seek(f64),
    Open(String),
    RecordStart,
    RecordStop,
    EnqueueShrink { path: String, target_mb: u32 },
    Status,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Request {
    pub id: Option<String>,
    pub command: Command,
}

impl From<Command> for Request {
    fn from(command: Command) -> Self {
        Self { id: None, command }
    }
}

impl Request {
    pub fn to_line(&self) -> String {
        let (name, path, seconds, target) = match &self.command {
            Command::Play => ("play", None, None, None),
            Command::Pause => ("pause", None, None, None),
            Command::Seek(seconds) => ("seek", None, Some(*seconds), None),
            Command::Open(path) => ("open", Some(path), None, None),
            Command::RecordStart => ("record-start", None, None, None),
            Command::RecordStop => ("record-stop", None, None, None),
            Command::EnqueueShrink { path, target_mb } => {
                ("enqueue-shrink", Some(path), None, Some(*target_mb))
            }
            Command::Status => ("status", None, None, None),
        };
        let mut root = Map::new();
        root.insert("command".to_owned(), name.into());
        if let Some(id) = &self.id {
            root.insert("id".to_owned(), id.as_str().into());
        }
        if let Some(path) = path {
            root.insert("path".to_owned(), path.as_str().into());
        }
        if let Some(seconds) = seconds {
            root.insert("seconds".to_owned(), seconds.into());
        }
        if let Some(target) = target {
            root.insert("targetMb".to_owned(), target.into());
        }
        Value::Object(root).to_string()
    }

    pub fn parse(line: &str) -> Result<Self, &'static str> {
        let Ok(Value::Object(root)) = serde_json::from_str(line) else {
            return Err(errors::MALFORMED);
        };
        let text = |key: &str| root.get(key).and_then(Value::as_str);
        let number = |key: &str| root.get(key).and_then(number);
        let path = || {
            text("path")
                .filter(|p| !p.trim().is_empty())
                .map(str::to_owned)
                .ok_or(errors::MISSING_ARGUMENT)
        };
        let name = text("command")
            .filter(|n| !n.trim().is_empty())
            .ok_or(errors::MALFORMED)?;
        let command = match name {
            "play" => Command::Play,
            "pause" => Command::Pause,
            "seek" => match number("seconds").ok_or(errors::MISSING_ARGUMENT)? {
                seconds if seconds.is_finite() && seconds >= 0.0 => Command::Seek(seconds),
                _ => return Err(errors::BAD_ARGUMENT),
            },
            "open" => Command::Open(path()?),
            "record-start" => Command::RecordStart,
            "record-stop" => Command::RecordStop,
            "enqueue-shrink" => Command::EnqueueShrink {
                path: path()?,
                target_mb: number("targetMb")
                    .filter(|mb| *mb == mb.floor() && *mb > 0.0 && *mb <= f64::from(i32::MAX))
                    .map(|mb| mb as u32)
                    .ok_or(errors::MISSING_ARGUMENT)?,
            },
            "status" => Command::Status,
            _ => return Err(errors::UNKNOWN_COMMAND),
        };
        Ok(Self {
            id: text("id").map(str::to_owned),
            command,
        })
    }
}

fn number(value: &Value) -> Option<f64> {
    value
        .as_f64()
        .or_else(|| value.as_str()?.trim().parse().ok())
}

pub(crate) fn is_command_line(line: &str) -> bool {
    line.trim_start().starts_with('{')
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RecorderState {
    #[default]
    Idle,
    Countdown,
    Running,
    Paused,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Status {
    pub recorder: RecorderState,
    pub last_recording_path: Option<String>,
    pub player_path: Option<String>,
    pub playing: bool,
    pub position_seconds: f64,
    pub encoding: bool,
    pub duration_seconds: Option<f64>,
    pub title: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Reply {
    pub ok: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status: Option<Status>,
}

impl Reply {
    pub fn success(status: Status) -> Self {
        Self {
            ok: true,
            id: None,
            error: None,
            detail: None,
            status: Some(status),
        }
    }

    pub fn failure(error: &str, detail: Option<&str>) -> Self {
        Self {
            ok: false,
            id: None,
            error: Some(error.to_owned()),
            detail: detail.map(str::to_owned),
            status: None,
        }
    }

    pub fn to_line(&self) -> String {
        let mut reply = self.clone();
        if let Some(status) = &mut reply.status {
            status.position_seconds = yuvarla(status.position_seconds, 3);
            status.duration_seconds = status.duration_seconds.map(|d| yuvarla(d, 3));
        }
        serde_json::to_string(&reply).unwrap_or_else(|_| disabled_reply())
    }

    pub fn parse(line: &str) -> Self {
        if line == NACK {
            return Self::failure(errors::UNSUPPORTED, None);
        }
        serde_json::from_str(line).unwrap_or_else(|_| Self::failure(errors::MALFORMED, None))
    }
}

pub(crate) fn disabled_reply() -> String {
    format!(r#"{{"ok":false,"error":"{}"}}"#, errors::DISABLED)
}

pub trait ControlHost {
    fn status(&self) -> Status;
    fn play(&mut self) -> bool;
    fn pause(&mut self) -> bool;
    fn seek(&mut self, seconds: f64) -> bool;
    fn open(&mut self, path: &str) -> Reply;
    fn start_recording(&mut self) -> Reply;
    fn stop_recording(&mut self) -> Reply;
    fn submit_shrink(&mut self, path: &str, target_mb: u32) -> bool;
}

pub fn run(host: &mut dyn ControlHost, command: &Command, exists: impl Fn(&str) -> bool) -> Reply {
    let done = |host: &mut dyn ControlHost, ok: bool| {
        if ok {
            Reply::success(host.status())
        } else {
            Reply::failure(errors::NOT_READY, Some(NO_MEDIA))
        }
    };
    let clean = |path: &str| path.trim().trim_matches('"').to_owned();
    match command {
        Command::Status => Reply::success(host.status()),
        Command::Play => {
            let ok = host.play();
            done(host, ok)
        }
        Command::Pause => {
            let ok = host.pause();
            done(host, ok)
        }
        Command::Seek(seconds) => {
            let ok = host.seek(*seconds);
            done(host, ok)
        }
        Command::Open(path) => {
            let path = clean(path);
            if exists(&path) || media_address::is_address(&path) {
                host.open(&path)
            } else {
                Reply::failure(errors::BAD_ARGUMENT, Some("NoPath"))
            }
        }
        Command::RecordStart => host.start_recording(),
        Command::RecordStop => host.stop_recording(),
        Command::EnqueueShrink { path, target_mb } => {
            let path = clean(path);
            if !accepted_shrink_targets().contains(target_mb) {
                Reply::failure(errors::BAD_ARGUMENT, Some("TargetNotInQuickList"))
            } else if !exists(&path) {
                Reply::failure(errors::BAD_ARGUMENT, Some("NoPath"))
            } else if host.submit_shrink(&path, *target_mb) {
                Reply::success(host.status())
            } else {
                Reply::failure(errors::FAILED, None)
            }
        }
    }
}

type Execute = dyn Fn(Command) -> Reply + Send + Sync;

pub struct ControlDispatcher {
    enabled: Box<dyn Fn() -> bool + Send>,
    execute: Arc<Execute>,
    timeout: Duration,
}

impl ControlDispatcher {
    pub fn new(
        enabled: impl Fn() -> bool + Send + 'static,
        execute: impl Fn(Command) -> Reply + Send + Sync + 'static,
    ) -> Self {
        Self {
            enabled: Box::new(enabled),
            execute: Arc::new(execute),
            timeout: DEFAULT_TIMEOUT,
        }
    }

    pub fn with_timeout(self, timeout: Duration) -> Self {
        Self { timeout, ..self }
    }

    pub fn handle(&self, line: &str) -> String {
        if !(self.enabled)() {
            return disabled_reply();
        }
        let request = match Request::parse(line) {
            Ok(request) => request,
            Err(error) => return Reply::failure(error, None).to_line(),
        };
        let (sender, receiver) = mpsc::channel();
        let execute = Arc::clone(&self.execute);
        let command = request.command;
        thread::spawn(move || {
            let reply = catch_unwind(AssertUnwindSafe(|| execute(command)))
                .unwrap_or_else(|_| Reply::failure(errors::FAILED, None));
            let _ = sender.send(reply);
        });
        let mut reply = receiver
            .recv_timeout(self.timeout)
            .unwrap_or_else(|_| Reply::failure(errors::TIMEOUT, None));
        reply.id = request.id;
        reply.to_line()
    }
}

pub fn send(channel: &str, request: &Request, connect: Duration, reply: Duration) -> Reply {
    let pipe = channel::pipe_name(channel);
    match exchange(&pipe, &request.to_line(), connect, reply) {
        Exchange::Reply(line) => Reply::parse(&line),
        Exchange::TimedOut => Reply::failure(errors::TIMEOUT, None),
        Exchange::Unreachable => Reply::failure(errors::UNREACHABLE, None),
    }
}
