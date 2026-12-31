use std::collections::VecDeque;
use std::io::{BufRead, BufReader, Read};
use std::path::Path;
use std::process::ExitStatus;
use std::sync::mpsc::{Receiver, RecvTimeoutError, channel};
use std::thread;
use std::time::{Duration, Instant};

use vidshrink_core::engine::plan::EncodePriority;
use vidshrink_core::engine::retry::megabytes;

use crate::attempts::EncodeError;
use crate::capabilities::reports_dropped_option;
use crate::tools::{Cancel, spawn, stop};

const TAIL_LINES: usize = 15;
const TICK: Duration = Duration::from_millis(50);

#[derive(Debug, Clone, PartialEq)]
pub struct EncodeProgress {
    pub fraction: f64,
    pub elapsed: Duration,
    pub remaining: Option<Duration>,
    pub output_mb: f64,
    pub stage: String,
}

pub type OnProgress<'a> = &'a mut dyn FnMut(&EncodeProgress);

pub struct Command<'a> {
    pub ffmpeg: &'a Path,
    pub args: &'a [String],
    pub duration_seconds: f64,
    pub stage: &'a str,
    pub span: (f64, f64),
    pub started: Instant,
    pub priority: EncodePriority,
}

pub fn remaining(fraction: f64, elapsed: Duration) -> Option<Duration> {
    let spent = elapsed.as_secs_f64();
    (fraction > 0.01)
        .then(|| Duration::try_from_secs_f64((spent / fraction - spent).max(0.0)).ok())
        .flatten()
}

pub(crate) fn lines(pipe: Option<impl Read + Send + 'static>) -> Receiver<String> {
    let (sender, receiver) = channel();
    if let Some(pipe) = pipe {
        thread::spawn(move || {
            let mut reader = BufReader::new(pipe);
            let mut raw = Vec::new();
            while reader.read_until(b'\n', &mut raw).is_ok_and(|n| n > 0) {
                let text = String::from_utf8_lossy(&raw).into_owned();
                for line in text.trim_end_matches(['\r', '\n']).split('\r') {
                    if sender.send(line.to_owned()).is_err() {
                        return;
                    }
                }
                raw.clear();
            }
        });
    }
    receiver
}

pub(crate) fn follow(
    program: &Path,
    args: &[String],
    priority: EncodePriority,
    cancel: &Cancel,
    on_line: &mut dyn FnMut(&str),
) -> Result<(ExitStatus, Vec<String>), EncodeError> {
    cancel.wait_while_paused();
    if cancel.is_canceled() {
        return Err(EncodeError::Canceled);
    }
    let mut child = spawn(program, args, priority)?;
    let tracked = cancel.track(&child);
    let stdout = lines(child.stdout.take());
    let stderr = lines(child.stderr.take());
    let stderr = thread::spawn(move || stderr.into_iter().collect::<Vec<_>>());
    let mut open = true;
    let status = loop {
        if cancel.is_canceled() {
            stop(&mut child);
            return Err(EncodeError::Canceled);
        }
        if open {
            match stdout.recv_timeout(TICK) {
                Ok(line) => on_line(&line),
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => open = false,
            }
        } else if let Some(status) = child.try_wait()? {
            break status;
        } else {
            thread::sleep(Duration::from_millis(5));
        }
    };
    drop(tracked);
    Ok((status, stderr.join().unwrap_or_default()))
}

pub fn run_command(
    command: &Command,
    cancel: &Cancel,
    progress: Option<OnProgress>,
) -> Result<Vec<String>, EncodeError> {
    run_command_observed(command, cancel, progress, |_, _, _| {})
}

pub(crate) fn run_command_observed(
    command: &Command,
    cancel: &Cancel,
    mut progress: Option<OnProgress>,
    observed: impl FnOnce(i32, f64, &[String]),
) -> Result<Vec<String>, EncodeError> {
    let started = Instant::now();
    let mut args = ["-progress", "pipe:1", "-nostats"]
        .map(str::to_owned)
        .to_vec();
    args.extend_from_slice(command.args);
    let (from, to) = command.span;
    let mut output_mb = 0.0;
    let mut report = |fraction: f64, finished: bool, output_mb: f64| {
        let Some(progress) = progress.as_mut() else {
            return;
        };
        let elapsed = cancel.active_since(command.started);
        progress(&EncodeProgress {
            fraction,
            elapsed,
            remaining: if finished {
                Some(Duration::ZERO)
            } else {
                remaining(fraction, elapsed)
            },
            output_mb,
            stage: command.stage.to_owned(),
        });
    };
    let (status, errors) = follow(
        command.ffmpeg,
        &args,
        command.priority,
        cancel,
        &mut |line| {
            let Some((key, value)) = line.split_once('=') else {
                return;
            };
            match (key, value.trim().parse::<i64>()) {
                ("total_size", Ok(size)) => {
                    output_mb = megabytes(u64::try_from(size).unwrap_or_default());
                }
                ("out_time_ms", Ok(us)) if command.duration_seconds > 0.0 => {
                    let local = (us as f64 / 1e6 / command.duration_seconds).clamp(0.0, 1.0);
                    report(from + local * (to - from), false, output_mb);
                }
                _ => {}
            }
        },
    )?;
    observed(
        status.code().unwrap_or(-1),
        started.elapsed().as_secs_f64(),
        &errors,
    );
    let mut tail = VecDeque::with_capacity(TAIL_LINES + 1);
    let mut dropped = Vec::new();
    for line in errors {
        if reports_dropped_option(&line) {
            dropped.push(line.clone());
        }
        tail.push_back(line);
        if tail.len() > TAIL_LINES {
            tail.pop_front();
        }
    }
    if !status.success() {
        return Err(EncodeError::Ffmpeg {
            code: status.code().unwrap_or(-1),
            tail: Vec::from(tail).join("\n"),
        });
    }
    report(to, to >= 1.0, output_mb);
    Ok(dropped)
}
