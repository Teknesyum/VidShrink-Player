use std::env;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use thiserror::Error;

use crate::control::{self, ControlDispatcher};
use crate::platform::{self, Lock, Server, Stream};

pub const ACK: &str = "TAMAM";
pub const NACK: &str = "HATA";
pub const CHANNEL_VARIABLE: &str = "VIDSHRINK_INSTANCE_CHANNEL";
pub const CONNECT_TIMEOUT: Duration = Duration::from_secs(2);
pub const REPLY_TIMEOUT: Duration = Duration::from_secs(5);

const REOPEN_DELAY: Duration = Duration::from_millis(200);
const REQUEST_TIMEOUT: Duration = Duration::from_secs(10);
const CLOSE_TIMEOUT: Duration = Duration::from_secs(5);

#[derive(Debug, Error, PartialEq, Eq)]
pub enum ListenError {
    #[error("Bu örnek kanalın sahibi değil.")]
    NotOwner,
    #[error("Kanal zaten dinleniyor.")]
    AlreadyListening,
}

pub fn pipe_name(channel: &str) -> String {
    format!("VidShrinkTekOrnek-{channel}")
}

pub fn default_channel() -> String {
    let user = if cfg!(windows) { "USERNAME" } else { "USER" };
    channel_from(
        env::var(CHANNEL_VARIABLE).ok().as_deref(),
        &env::var(user).unwrap_or_default(),
    )
}

pub fn channel_from(overridden: Option<&str>, user: &str) -> String {
    match overridden.map(str::trim).filter(|o| !o.is_empty()) {
        Some(channel) => sanitize(channel),
        None => format!("ana-{}", sanitize(user)),
    }
}

fn sanitize(value: &str) -> String {
    if value.is_empty() {
        return "_".to_owned();
    }
    value
        .encode_utf16()
        .map(|unit| {
            u8::try_from(unit)
                .map(char::from)
                .ok()
                .filter(|c| c.is_ascii_alphanumeric() || *c == '-')
                .unwrap_or('_')
        })
        .collect()
}

#[derive(Debug)]
pub struct SingleInstance {
    pipe: String,
    listener: Option<Listener>,
    lock: Option<Lock>,
}

#[derive(Debug)]
struct Listener {
    closing: Arc<AtomicBool>,
    thread: JoinHandle<()>,
}

impl SingleInstance {
    pub fn new(channel: &str) -> Self {
        Self {
            pipe: pipe_name(channel),
            listener: None,
            lock: Lock::take(channel),
        }
    }

    pub fn is_owner(&self) -> bool {
        self.lock.is_some()
    }

    pub fn start_listening(
        &mut self,
        mut open: impl FnMut(Vec<String>) -> bool + Send + 'static,
        commands: Option<ControlDispatcher>,
    ) -> Result<(), ListenError> {
        if !self.is_owner() {
            return Err(ListenError::NotOwner);
        }
        if self.listener.is_some() {
            return Err(ListenError::AlreadyListening);
        }
        let closing = Arc::new(AtomicBool::new(false));
        let flag = Arc::clone(&closing);
        let pipe = self.pipe.clone();
        let thread = thread::spawn(move || {
            listen(&pipe, &flag, |line| {
                if control::is_command_line(line) {
                    return match &commands {
                        Some(commands) => commands.handle(line),
                        None => control::disabled_reply(),
                    };
                }
                let accepted = serde_json::from_str(line).is_ok_and(|paths| {
                    catch_unwind(AssertUnwindSafe(|| open(paths))).unwrap_or(false)
                });
                if accepted { ACK } else { NACK }.to_owned()
            });
        });
        self.listener = Some(Listener { closing, thread });
        Ok(())
    }

    pub fn forward(&self, paths: &[String], connect: Duration, reply: Duration) -> bool {
        if self.is_owner() {
            return false;
        }
        let Ok(line) = serde_json::to_string(paths) else {
            return false;
        };
        matches!(exchange(&self.pipe, &line, connect, reply), Exchange::Reply(r) if r == ACK)
    }
}

impl Drop for SingleInstance {
    fn drop(&mut self) {
        let Some(listener) = self.listener.take() else {
            return;
        };
        listener.closing.store(true, Ordering::SeqCst);
        let deadline = Instant::now() + CLOSE_TIMEOUT;
        while !listener.thread.is_finished() && Instant::now() < deadline {
            let _ = Stream::connect(&self.pipe, Instant::now() + Duration::from_millis(50));
            thread::sleep(Duration::from_millis(5));
        }
    }
}

fn listen(pipe: &str, closing: &AtomicBool, mut answer: impl FnMut(&str) -> String) {
    let mut server: Option<Server> = None;
    while !closing.load(Ordering::SeqCst) {
        let Some(waiting) = server.take().or_else(|| Server::open(pipe).ok()) else {
            thread::sleep(REOPEN_DELAY);
            continue;
        };
        let Ok((mut stream, next)) = waiting.accept(pipe) else {
            continue;
        };
        server = next;
        if closing.load(Ordering::SeqCst) {
            return;
        }
        let Ok(line) = stream.read_line(Instant::now() + REQUEST_TIMEOUT) else {
            continue;
        };
        let reply = answer(&line);
        if stream
            .write_line(&reply, Instant::now() + REQUEST_TIMEOUT)
            .is_ok()
        {
            stream.finish();
        }
    }
}

pub(crate) enum Exchange {
    Reply(String),
    TimedOut,
    Unreachable,
}

pub(crate) fn exchange(pipe: &str, line: &str, connect: Duration, reply: Duration) -> Exchange {
    let Ok(mut stream) = Stream::connect(pipe, Instant::now() + connect) else {
        return Exchange::Unreachable;
    };
    let deadline = Instant::now() + reply;
    match stream
        .write_line(line, deadline)
        .and_then(|()| stream.read_line(deadline))
    {
        Ok(reply) => Exchange::Reply(reply),
        Err(e) if platform::is_timeout(&e) => Exchange::TimedOut,
        Err(_) => Exchange::Unreachable,
    }
}
