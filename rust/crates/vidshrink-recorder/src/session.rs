use std::fs::{self, File, OpenOptions};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use crate::{RecorderContainer, RecorderRequest, TICKS_PER_SECOND, args, arguments};

pub(crate) mod files;
mod progress;

use files::{Auxiliary, Stage, deliver, ffmpeg_error, invalid, run, size, text, vacant};
pub use files::{find_orphan_captures, recover, recover_with_cancel};
pub use progress::read_progress_line;

pub(crate) const START: Duration = Duration::from_secs(15);
pub(crate) const STOP: Duration = Duration::from_secs(10);
pub use vidshrink_ffmpeg::tools::Cancel;
const PREFIX: &str = ".vidshrink-record-";
static SERIAL: AtomicU64 = AtomicU64::new(0);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    Running,
    Paused,
    Stopped,
    Finished,
    Canceled,
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Progress {
    pub captured_ticks: i64,
    pub frames: u64,
    pub dropped: u64,
    pub bytes: u64,
}

impl Progress {
    fn add(self, next: Self) -> Self {
        Self {
            captured_ticks: self.captured_ticks.saturating_add(next.captured_ticks),
            frames: self.frames.saturating_add(next.frames),
            dropped: self.dropped.saturating_add(next.dropped),
            bytes: self.bytes.saturating_add(next.bytes),
        }
    }
}

#[derive(Debug, Clone)]
pub struct Exit {
    pub code: i32,
    pub stderr_tail: String,
}

#[derive(Debug, Default)]
pub struct Status {
    pub progress: Progress,
    pub exit: Option<Exit>,
}

pub trait RecordingProcess {
    fn status(&mut self) -> io::Result<Status>;
    fn stop(&mut self, timeout: Duration) -> io::Result<Status>;
    fn abort(&mut self, timeout: Duration) -> io::Result<()>;
    fn write(&mut self, _command: &[u8]) -> io::Result<()> {
        Err(io::ErrorKind::Unsupported.into())
    }
    fn system_audio_state(&self) -> Option<crate::system_audio::SystemAudioState> {
        None
    }
}

pub trait RecordingBackend {
    type Process: RecordingProcess;
    fn start(&mut self, args: &[String], timeout: Duration) -> io::Result<Self::Process>;
    fn run(&mut self, args: &[String], cancel: &Cancel) -> io::Result<Exit>;
    fn has_packet(&mut self, path: &Path, cancel: &Cancel) -> io::Result<bool>;
}

#[derive(Debug)]
pub struct RecordResult {
    pub files: Vec<PathBuf>,
    pub progress: Progress,
    pub marks_lost: usize,
    pub outcome: RecordOutcome,
}

#[derive(Debug)]
pub enum RecordOutcome {
    Complete,
    Partial(Exit),
}

pub struct RecorderSession<B: RecordingBackend> {
    backend: B,
    process: Option<B::Process>,
    request: RecorderRequest,
    target: PathBuf,
    stage: Stage,
    auxiliary: Auxiliary,
    segments: Vec<PathBuf>,
    durations: Vec<i64>,
    marks: Vec<crate::chapters::Mark>,
    title_format: String,
    completed: Progress,
    progress: Progress,
    state: State,
    failure: Option<Exit>,
    microphone_open: bool,
}

impl<B: RecordingBackend> RecorderSession<B> {
    pub fn start(backend: B, mut request: RecorderRequest, output: &Path) -> io::Result<Self> {
        let target = std::path::absolute(output)?;
        let errors = arguments::validate_messages(&request, text(&target)?);
        if !errors.is_empty() {
            return Err(invalid(errors.join("\n")));
        }
        vacant(&target)?;
        let auxiliary = Auxiliary::reserve(&mut request)?;
        let mut session = Self {
            backend,
            process: None,
            request,
            stage: Stage::new(&target)?,
            auxiliary,
            target,
            segments: Vec::new(),
            durations: Vec::new(),
            marks: Vec::new(),
            title_format: "Chapter {0}".into(),
            completed: Progress::default(),
            progress: Progress::default(),
            state: State::Stopped,
            failure: None,
            microphone_open: false,
        };
        if let Err(error) = session.start_segment() {
            if session.segments.is_empty() {
                session.stage.remove()?;
            }
            return Err(error);
        }
        Ok(session)
    }

    pub fn state(&self) -> State {
        self.state
    }

    pub fn progress(&self) -> Progress {
        self.progress
    }

    pub fn recovery_folder(&self) -> &Path {
        &self.stage.path
    }

    pub fn poll(&mut self) -> io::Result<Progress> {
        if let Some(process) = self.process.as_mut() {
            let status = process.status()?;
            self.progress = self.completed.add(status.progress);
            if let Some(exit) = status.exit {
                let start = self.completed;
                self.close_segment(status.progress, exit)?;
                if self.failure.is_none()
                    && arguments::natural_exit_continues(
                        &self.request,
                        start.captured_ticks,
                        vidshrink_core::engine::retry::megabytes(start.bytes),
                        self.completed.captured_ticks,
                    )
                {
                    self.start_segment()?;
                }
            }
        }
        Ok(self.progress)
    }

    pub fn title_chapters(&mut self, format: impl Into<String>) {
        self.title_format = format.into();
    }

    pub fn mark(&mut self) -> io::Result<Option<usize>> {
        self.poll()?;
        if self.state != State::Running || !crate::chapters::carries(self.request.container) {
            return Ok(None);
        }
        let mark = crate::chapters::position(
            self.request.split.is_some_and(|split| split.is_set()),
            self.segments.len().saturating_sub(1),
            self.completed.captured_ticks,
            self.progress
                .captured_ticks
                .saturating_sub(self.completed.captured_ticks),
        );
        if !crate::chapters::accepts(&self.marks, mark) {
            return Ok(None);
        }
        self.marks.push(mark);
        Ok(Some(
            1 + self
                .marks
                .iter()
                .filter(|item| item.part == mark.part)
                .count(),
        ))
    }

    pub fn clear_marks(&mut self) {
        self.marks.clear();
    }

    pub fn system_audio_state(&self) -> Option<crate::system_audio::SystemAudioState> {
        self.process
            .as_ref()
            .and_then(RecordingProcess::system_audio_state)
    }

    pub fn set_microphone(&mut self, open: bool) -> io::Result<bool> {
        self.microphone_open = open;
        if !crate::audio::uses_push_to_talk(self.request.audio.as_ref()) {
            return Ok(false);
        }
        let Some(process) = self.process.as_mut() else {
            return Ok(false);
        };
        if process.status()?.exit.is_some() {
            return Ok(false);
        }
        process.write(crate::audio::push_to_talk_command(open).as_bytes())?;
        Ok(true)
    }

    pub fn snapshot(&mut self, output: &Path, cancel: &Cancel) -> io::Result<PathBuf> {
        if self.request.target == crate::RecorderTargetKind::Device
            && matches!(self.state, State::Running | State::Paused)
        {
            let frame = self
                .request
                .frame_path
                .as_deref()
                .filter(|path| !path.trim().is_empty())
                .ok_or_else(|| invalid("the recording has no cached camera frame"))?;
            return crate::snapshot::copy_device_frame(Path::new(frame), output, cancel);
        }
        crate::snapshot::capture(&mut self.backend, &self.request, output, cancel)
    }

    pub fn pause(&mut self) -> io::Result<()> {
        self.require(State::Running)?;
        self.stop_segment()?;
        if self.failure.is_none() {
            self.state = State::Paused;
            Ok(())
        } else {
            self.check_failure()
        }
    }

    pub fn resume(&mut self) -> io::Result<()> {
        self.require(State::Paused)?;
        self.start_segment()
    }

    pub fn finish(&mut self) -> io::Result<RecordResult> {
        self.finish_with_cancel(&Cancel::default())
    }

    pub fn finish_with_cancel(&mut self, cancel: &Cancel) -> io::Result<RecordResult> {
        files::check_cancel(cancel)?;
        if matches!(self.state, State::Finished | State::Canceled) {
            return Err(invalid("recording already closed"));
        }
        self.stop_segment()?;
        self.state = State::Stopped;
        let mut selected = Vec::new();
        for (index, path) in self.segments.iter().enumerate() {
            if self.failure.is_none() || self.backend.has_packet(path, cancel)? {
                selected.push(index);
            }
        }
        if selected.is_empty() {
            self.check_failure()?;
            return Err(io::Error::other("no playable recording"));
        }
        let split =
            self.request.split.is_some_and(|split| split.is_set()) && self.segments.len() > 1;
        let mut files = Vec::new();
        let mut written = 0;
        if split {
            for &index in &selected {
                let ext = arguments::extension(self.request.container);
                let stem = self
                    .target
                    .file_stem()
                    .ok_or_else(|| invalid("missing output filename"))?;
                let mut name = stem.to_os_string();
                name.push(format!(".bolum{}.{ext}", index + 1));
                let target = self.target.with_file_name(name);
                let result = self.deliver(
                    self.segments[index].clone(),
                    &target,
                    index,
                    self.durations[index],
                    cancel,
                );
                match result {
                    Ok(count) => written += count,
                    Err(error) => {
                        for path in files {
                            fs::remove_file(path)?;
                        }
                        return Err(error);
                    }
                }
                files.push(target);
            }
        } else {
            let source = self.assemble(&selected, cancel)?;
            written += self.deliver(
                source,
                &self.target.clone(),
                0,
                self.completed.captured_ticks,
                cancel,
            )?;
            files.push(self.target.clone());
        }
        self.state = State::Finished;
        self.auxiliary.retain();
        self.stage.remove()?;
        Ok(RecordResult {
            files,
            progress: self.completed,
            marks_lost: self.marks.len().saturating_sub(written),
            outcome: self
                .failure
                .clone()
                .map_or(RecordOutcome::Complete, RecordOutcome::Partial),
        })
    }

    pub fn cancel(&mut self) -> io::Result<()> {
        if self.state == State::Finished {
            return Err(invalid("recording is already delivered"));
        }
        if let Some(process) = self.process.as_mut() {
            process.abort(STOP)?;
            self.process = None;
        }
        self.state = State::Canceled;
        let stage = self.stage.remove();
        let aux = self.auxiliary.remove();
        stage.and(aux)
    }

    fn check_failure(&self) -> io::Result<()> {
        match &self.failure {
            Some(exit) => Err(ffmpeg_error(exit)),
            None => Ok(()),
        }
    }

    fn require(&self, expected: State) -> io::Result<()> {
        if self.state == expected {
            Ok(())
        } else {
            Err(invalid(format!("recording is in state {:?}", self.state)))
        }
    }

    fn start_segment(&mut self) -> io::Result<()> {
        let mut capture = arguments::capture_request(self.request.clone());
        capture.container = RecorderContainer::Mkv;
        let capture = arguments::for_segment(
            capture,
            self.completed.captured_ticks,
            vidshrink_core::engine::retry::megabytes(self.completed.bytes),
        )
        .ok_or_else(|| io::Error::other("recording limit reached"))?;
        let source = self
            .stage
            .path
            .join(format!("part-{}.yakalama.mkv", self.segments.len()));
        let mut command = args(["-progress", "pipe:1", "-nostats", "-stats_period", "0.1"]);
        command.extend(
            arguments::build(&capture, text(&source)?).map_err(|e| invalid(e.to_string()))?,
        );
        match self.backend.start(&command, START) {
            Ok(process) => self.process = Some(process),
            Err(error) => {
                if size(&source)? > 0 {
                    self.segments.push(source);
                    self.durations.push(0);
                    self.failure = Some(Exit {
                        code: -1,
                        stderr_tail: error.to_string(),
                    });
                    self.state = State::Stopped;
                }
                return Err(error);
            }
        }
        self.segments.push(source);
        self.state = State::Running;
        if self.microphone_open {
            let _ = self.set_microphone(true);
        }
        Ok(())
    }

    fn stop_segment(&mut self) -> io::Result<()> {
        if let Some(process) = self.process.as_mut() {
            let status = process.stop(STOP)?;
            let exit = status
                .exit
                .ok_or_else(|| io::Error::other("ffmpeg did not exit"))?;
            self.close_segment(status.progress, exit)?;
        }
        Ok(())
    }

    fn close_segment(&mut self, mut progress: Progress, exit: Exit) -> io::Result<()> {
        self.process = None;
        self.state = State::Stopped;
        if exit.code != 0 {
            self.failure = Some(exit);
        }
        let path = self
            .segments
            .last()
            .ok_or_else(|| io::Error::other("no active segment"))?;
        progress.bytes = size(path)?;
        if progress.bytes == 0 {
            self.segments.pop();
            self.marks.retain(|mark| {
                !self.request.split.is_some_and(|split| split.is_set())
                    || mark.part < self.segments.len()
            });
        } else {
            self.durations.push(progress.captured_ticks);
        }
        self.completed = self.completed.add(progress);
        self.progress = self.completed;
        Ok(())
    }

    fn assemble(&mut self, selected: &[usize], cancel: &Cancel) -> io::Result<PathBuf> {
        if let [index] = selected {
            return Ok(self.segments[*index].clone());
        }
        let list = self.stage.path.join("parts.txt");
        let mut entries = String::new();
        for &index in selected {
            let name = self.segments[index]
                .file_name()
                .and_then(|name| name.to_str())
                .ok_or_else(|| invalid("invalid segment filename"))?;
            entries.push_str(&format!("file '{name}'\n"));
        }
        fs::write(&list, entries)?;
        let capture = self.stage.path.join("joined.mkv");
        run(
            &mut self.backend,
            &args([
                "-hide_banner",
                "-nostdin",
                "-y",
                "-f",
                "concat",
                "-safe",
                "1",
                "-i",
                text(&list)?,
                "-map",
                "0",
                "-c",
                "copy",
                text(&capture)?,
            ]),
            &capture,
            cancel,
        )?;
        Ok(capture)
    }

    fn deliver(
        &mut self,
        source: PathBuf,
        target: &Path,
        part: usize,
        duration: i64,
        cancel: &Cancel,
    ) -> io::Result<usize> {
        let chapters = if self.failure.is_none() {
            crate::chapters::for_part(&self.marks, part, duration, &self.title_format)
        } else {
            Vec::new()
        };
        let count = deliver(
            &mut self.backend,
            &source,
            target,
            self.request.fps,
            &self.stage.path,
            &chapters,
            cancel,
        )?;
        Ok(count)
    }
}

impl<B: RecordingBackend> Drop for RecorderSession<B> {
    fn drop(&mut self) {
        if let Some(process) = self.process.as_mut() {
            let _ = process.abort(STOP);
        }
    }
}
