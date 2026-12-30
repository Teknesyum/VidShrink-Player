use std::io;
use std::path::Path;
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use vidshrink_core::engine::plan::EncodePriority;
use vidshrink_ffmpeg::{
    live::Live,
    tools::{self, Tools},
};

use crate::{
    args,
    devices::{DeviceProbe, ProbeProgram, ProbeStream},
    session::{
        Cancel, Exit, Progress, RecordingBackend, RecordingProcess, Status, read_progress_line,
    },
};

const POLL: Duration = Duration::from_millis(10);
const KILL_WAIT: Duration = Duration::from_secs(2);

#[derive(Clone, Debug)]
pub struct FfmpegBackend {
    tools: Tools,
}

impl FfmpegBackend {
    pub fn new(tools: Tools) -> Self {
        Self { tools }
    }

    pub fn probe(&self, probe: DeviceProbe<'_>, cancel: &Cancel) -> Option<String> {
        let program = match probe.program {
            ProbeProgram::Ffmpeg => &self.tools.ffmpeg,
            ProbeProgram::Pactl => Path::new("pactl"),
        };
        let args: Vec<_> = probe
            .arguments
            .iter()
            .map(|arg| (*arg).to_owned())
            .collect();
        let output = tools::run(program, &args, Some(probe.timeout), cancel).ok()?;
        if probe.program == ProbeProgram::Pactl && output.code != 0 {
            return None;
        }
        Some(match probe.stream {
            ProbeStream::Stdout => output.out(),
            ProbeStream::Stderr => output.err(),
        })
    }
}

pub struct FfmpegProcess {
    live: Live,
    progress: Arc<Mutex<(Progress, bool)>>,
    feed: Option<crate::system_audio::Feed>,
}

impl FfmpegProcess {
    pub fn id(&self) -> u32 {
        self.live.id()
    }
}

impl RecordingProcess for FfmpegProcess {
    fn status(&mut self) -> io::Result<Status> {
        let code = self.live.exit_code()?;
        Ok(Status {
            progress: self
                .progress
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .0,
            exit: code.map(|code| Exit {
                code,
                stderr_tail: self.live.stderr_tail(),
            }),
        })
    }

    fn stop(&mut self, timeout: Duration) -> io::Result<Status> {
        if self.live.finish(timeout)?.is_none() {
            self.live.abort(KILL_WAIT)?;
        }
        self.status()
    }

    fn abort(&mut self, timeout: Duration) -> io::Result<()> {
        self.live.abort(timeout)
    }

    fn write(&mut self, command: &[u8]) -> io::Result<()> {
        self.live.write(command)
    }

    fn system_audio_state(&self) -> Option<crate::system_audio::SystemAudioState> {
        self.feed.as_ref().map(crate::system_audio::Feed::state)
    }
}

impl RecordingBackend for FfmpegBackend {
    type Process = FfmpegProcess;

    fn start(&mut self, args: &[String], timeout: Duration) -> io::Result<Self::Process> {
        let progress = Arc::new(Mutex::new((Progress::default(), false)));
        let writes = progress.clone();
        let mut arguments = args.to_vec();
        let feed = crate::system_audio::Feed::bind(&mut arguments)?;
        let mut anchor = feed.as_ref().map(crate::system_audio::Feed::anchor);
        let live = Live::start(
            &self.tools.ffmpeg,
            &arguments,
            EncodePriority::Normal,
            move |line| {
                let mut update = writes.lock().unwrap_or_else(PoisonError::into_inner);
                let block = read_progress_line(&mut update.0, line);
                update.1 |= block && (update.0.frames > 0 || update.0.captured_ticks > 0);
            },
            move |line| {
                if let Some(anchor) = anchor.as_mut() {
                    anchor(line);
                }
            },
        )?;
        let mut process = FfmpegProcess {
            live,
            progress,
            feed,
        };
        let started = Instant::now();
        loop {
            if process
                .progress
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .1
            {
                return Ok(process);
            }
            if let Some(exit) = process.status()?.exit {
                return Err(crate::session::files::ffmpeg_error(&exit));
            }
            if started.elapsed() >= timeout {
                process.abort(KILL_WAIT)?;
                return Err(io::Error::new(
                    io::ErrorKind::TimedOut,
                    "ffmpeg produced no recording progress",
                ));
            }
            thread::sleep(POLL);
        }
    }

    fn run(&mut self, args: &[String], cancel: &Cancel) -> io::Result<Exit> {
        crate::session::files::check_cancel(cancel)?;
        let mut live = Live::start(
            &self.tools.ffmpeg,
            args,
            EncodePriority::Normal,
            |_| {},
            |_| {},
        )?;
        let code = wait_cancelable(&mut live, cancel)?;
        Ok(Exit {
            code,
            stderr_tail: live.stderr_tail(),
        })
    }

    fn has_packet(&mut self, path: &Path, cancel: &Cancel) -> io::Result<bool> {
        crate::session::files::check_cancel(cancel)?;
        let packet = Arc::new(Mutex::new(false));
        let seen = packet.clone();
        let path = crate::session::files::text(path)?;
        let mut live = Live::start(
            &self.tools.ffprobe,
            &args([
                "-v",
                "error",
                "-read_intervals",
                "%+#1",
                "-show_entries",
                "packet=size",
                "-of",
                "default=nw=1:nk=1",
                path,
            ]),
            EncodePriority::Normal,
            move |line| {
                if line.trim().parse::<u64>().is_ok_and(|size| size > 0) {
                    *seen.lock().unwrap_or_else(PoisonError::into_inner) = true;
                }
            },
            |_| {},
        )?;
        let code = wait_cancelable(&mut live, cancel)?;
        Ok(code == 0 && *packet.lock().unwrap_or_else(PoisonError::into_inner))
    }
}

fn wait_cancelable(live: &mut Live, cancel: &Cancel) -> io::Result<i32> {
    loop {
        if cancel.is_canceled() {
            live.abort(KILL_WAIT)?;
            crate::session::files::check_cancel(cancel)?;
        }
        if let Some(code) = live.exit_code()? {
            return Ok(code);
        }
        thread::sleep(POLL);
    }
}
