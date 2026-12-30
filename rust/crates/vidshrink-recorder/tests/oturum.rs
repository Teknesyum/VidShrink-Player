use std::fs;
use std::io::{self, BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicUsize, Ordering},
};
use std::thread;
use std::time::{Duration, Instant};

use vidshrink_recorder::{
    RecorderContainer, RecorderRegion, RecorderRequest, RecorderTargetKind, TICKS_PER_SECOND,
    session::{
        Exit, Progress, RecorderSession, RecordingBackend, RecordingProcess, State, Status,
        find_orphan_captures, read_progress_line, recover,
    },
};

static ID: AtomicUsize = AtomicUsize::new(0);

struct Scratch(PathBuf);

impl Scratch {
    fn new() -> Self {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .ancestors()
            .nth(3)
            .unwrap()
            .join(".calisma")
            .join("codex-oturum");
        let dir = root.join(format!(
            "test-{}-{}",
            std::process::id(),
            ID.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[derive(Clone, Default)]
struct Fake(Arc<AtomicUsize>);

struct FakeProcess {
    backend: Fake,
    stopped: bool,
}

impl FakeProcess {
    fn exit(&mut self) {
        if !self.stopped {
            self.stopped = true;
            self.backend.0.fetch_sub(1, Ordering::Relaxed);
        }
    }
}

impl RecordingProcess for FakeProcess {
    fn status(&mut self) -> io::Result<Status> {
        Ok(Status::default())
    }

    fn stop(&mut self, _: Duration) -> io::Result<Status> {
        self.exit();
        Ok(Status {
            progress: Progress {
                captured_ticks: TICKS_PER_SECOND,
                frames: 10,
                ..Progress::default()
            },
            exit: Some(success()),
        })
    }

    fn abort(&mut self, _: Duration) -> io::Result<()> {
        self.exit();
        Ok(())
    }
}

impl RecordingBackend for Fake {
    type Process = FakeProcess;

    fn start(&mut self, args: &[String], _: Duration) -> io::Result<Self::Process> {
        fs::write(args.last().unwrap(), b"captured")?;
        self.0.fetch_add(1, Ordering::Relaxed);
        Ok(FakeProcess {
            backend: self.clone(),
            stopped: false,
        })
    }

    fn run(&mut self, args: &[String], _: Duration) -> io::Result<Exit> {
        assert!(args.windows(2).any(|pair| pair == ["-c", "copy"]));
        fs::write(args.last().unwrap(), b"delivered")?;
        Ok(success())
    }
}

fn success() -> Exit {
    Exit {
        code: 0,
        stderr_tail: String::new(),
    }
}

fn request() -> RecorderRequest {
    RecorderRequest {
        target: RecorderTargetKind::Region,
        region: Some(RecorderRegion {
            x: 0,
            y: 0,
            width: 128,
            height: 96,
        }),
        fps: 15,
        container: RecorderContainer::Mp4,
        ..RecorderRequest::default()
    }
}

#[test]
fn session_transitions_and_orphan_recovery() -> io::Result<()> {
    let dir = Scratch::new();
    let target = dir.0.join("result.mp4");
    let mut backend = Fake::default();
    let mut session = RecorderSession::start(backend.clone(), request(), &target)?;
    assert_eq!(session.state(), State::Running);
    assert!(find_orphan_captures(&dir.0)?.is_empty());
    assert!(session.resume().is_err());
    session.pause()?;
    assert_eq!(session.state(), State::Paused);
    session.resume()?;
    let result = session.finish()?;
    assert_eq!(result.files, std::slice::from_ref(&target));
    assert_eq!(result.progress.captured_ticks, 2 * TICKS_PER_SECOND);
    assert!(session.finish().is_err());
    assert_eq!(backend.0.load(Ordering::Relaxed), 0);
    assert!(RecorderSession::start(backend.clone(), request(), &target).is_err());

    let canceled = dir.0.join("canceled.mp4");
    let preview = dir.0.join("preview.jpg");
    let options = RecorderRequest {
        preview_path: Some(preview.to_string_lossy().into()),
        ..request()
    };
    let mut session = RecorderSession::start(backend.clone(), options, &canceled)?;
    let staging = session.recovery_folder().to_path_buf();
    session.cancel()?;
    assert_eq!(session.state(), State::Canceled);
    assert!(!canceled.exists());
    assert!(!preview.exists());
    assert!(!staging.exists());
    assert_eq!(backend.0.load(Ordering::Relaxed), 0);

    let interrupted =
        RecorderSession::start(backend.clone(), request(), &dir.0.join("interrupted.mp4"))?;
    drop(interrupted);
    assert_eq!(backend.0.load(Ordering::Relaxed), 0);
    let orphan = find_orphan_captures(&dir.0)?.pop().unwrap();
    let recovered = dir.0.join("recovered.mp4");
    assert_eq!(recover(&mut backend, &orphan, &recovered)?, recovered);
    assert!(recovered.is_file());
    assert!(!orphan.exists());
    Ok(())
}

#[derive(Clone)]
struct Real {
    live: Arc<AtomicUsize>,
    desktop: bool,
}

struct RealProcess {
    child: Child,
    status: Arc<Mutex<(Progress, bool)>>,
    stderr: Arc<Mutex<String>>,
    live: Arc<AtomicUsize>,
    done: Option<i32>,
}

impl RecordingProcess for RealProcess {
    fn status(&mut self) -> io::Result<Status> {
        if self.done.is_none()
            && let Some(status) = self.child.try_wait()?
        {
            self.done = Some(status.code().unwrap_or(-1));
            self.live.fetch_sub(1, Ordering::Relaxed);
        }
        Ok(Status {
            progress: self.status.lock().unwrap().0,
            exit: self.done.map(|code| Exit {
                code,
                stderr_tail: self.stderr.lock().unwrap().clone(),
            }),
        })
    }

    fn stop(&mut self, timeout: Duration) -> io::Result<Status> {
        if self.status()?.exit.is_none() {
            if let Some(mut stdin) = self.child.stdin.take() {
                let _ = stdin.write_all(b"q\n");
            }
            match self.wait(timeout) {
                Ok(status) => return Ok(status),
                Err(error) => {
                    self.abort(Duration::from_secs(2))?;
                    return Err(error);
                }
            }
        }
        self.status()
    }

    fn abort(&mut self, timeout: Duration) -> io::Result<()> {
        if self.status()?.exit.is_none() {
            self.child.kill()?;
            self.wait(timeout)?;
        }
        Ok(())
    }
}

impl RealProcess {
    fn wait(&mut self, timeout: Duration) -> io::Result<Status> {
        let deadline = Instant::now() + timeout;
        loop {
            let status = self.status()?;
            if status.exit.is_some() {
                return Ok(status);
            }
            if Instant::now() >= deadline {
                return Err(io::Error::new(
                    io::ErrorKind::TimedOut,
                    "ffmpeg did not exit",
                ));
            }
            thread::sleep(Duration::from_millis(10));
        }
    }
}

impl Drop for RealProcess {
    fn drop(&mut self) {
        let _ = self.abort(Duration::from_secs(2));
    }
}

impl Real {
    fn spawn(&self, args: &[String]) -> io::Result<RealProcess> {
        let mut cmd = Command::new("ffmpeg");
        cmd.args(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x08000000);
        }
        let mut child = cmd.spawn()?;
        self.live.fetch_add(1, Ordering::Relaxed);
        let status = Arc::new(Mutex::new((Progress::default(), false)));
        let stderr = Arc::new(Mutex::new(String::new()));
        let stdout = child.stdout.take().unwrap();
        let events = status.clone();
        thread::spawn(move || {
            for line in BufReader::new(stdout).lines().map_while(Result::ok) {
                let mut state = events.lock().unwrap();
                let block = read_progress_line(&mut state.0, &line);
                state.1 |= block && state.0.frames > 0;
            }
        });
        let pipe = child.stderr.take().unwrap();
        let tail = stderr.clone();
        thread::spawn(move || {
            for line in BufReader::new(pipe).lines().map_while(Result::ok) {
                let mut tail = tail.lock().unwrap();
                if tail.len() > 4096 {
                    tail.clear();
                }
                tail.push_str(&line);
                tail.push('\n');
            }
        });
        Ok(RealProcess {
            child,
            status,
            stderr,
            live: self.live.clone(),
            done: None,
        })
    }
}

impl RecordingBackend for Real {
    type Process = RealProcess;

    fn start(&mut self, command: &[String], timeout: Duration) -> io::Result<Self::Process> {
        let mut command = command.to_vec();
        if !self.desktop {
            let start = command.iter().position(|value| value == "-f").unwrap();
            let end = command.iter().position(|value| value == "-i").unwrap() + 2;
            command.splice(
                start..end,
                ["-re", "-f", "lavfi", "-i", "testsrc2=s=128x96:r=15"].map(String::from),
            );
        }
        let mut process = self.spawn(&command)?;
        let deadline = Instant::now() + timeout;
        loop {
            if process.status.lock().unwrap().1 {
                return Ok(process);
            }
            if let Some(exit) = process.status()?.exit {
                return Err(io::Error::other(format!(
                    "capture failed: {}",
                    exit.stderr_tail
                )));
            }
            if Instant::now() >= deadline {
                return Err(io::Error::new(
                    io::ErrorKind::TimedOut,
                    "no recording progress",
                ));
            }
            thread::sleep(Duration::from_millis(10));
        }
    }

    fn run(&mut self, args: &[String], timeout: Duration) -> io::Result<Exit> {
        let mut proc = self.spawn(args)?;
        Ok(proc.wait(timeout)?.exit.unwrap())
    }
}

#[test]
#[ignore = "requires ffmpeg and ffprobe on PATH"]
fn real_ffmpeg_pause_resume_delivery_and_cancel() -> io::Result<()> {
    let dir = Scratch::new();
    let desktop = std::env::var_os("VIDSHRINK_RECORDER_DESKTOP").is_some();
    let backend = Real {
        live: Arc::new(AtomicUsize::new(0)),
        desktop,
    };
    let output = dir.0.join("recording.mp4");
    let mut session = RecorderSession::start(backend.clone(), request(), &output)?;
    thread::sleep(Duration::from_millis(1200));
    session.title_chapters("Scene {0}");
    assert_eq!(session.mark()?, Some(1));
    assert_eq!(session.mark()?, None);
    session.pause()?;
    assert_eq!(backend.live.load(Ordering::Relaxed), 0);
    session.resume()?;
    thread::sleep(Duration::from_millis(1200));
    let finished = session.finish()?;
    assert_eq!(finished.files, std::slice::from_ref(&output));
    assert!(finished.progress.frames >= 24);
    assert_eq!(finished.marks_lost, 0);
    assert_eq!(backend.live.load(Ordering::Relaxed), 0);

    let mut probe = Command::new("ffprobe")
        .args([
            "-v",
            "error",
            "-show_entries",
            "format=duration",
            "-of",
            "csv=p=0",
        ])
        .arg(&output)
        .stdout(Stdio::piped())
        .spawn()?;
    let deadline = Instant::now() + Duration::from_secs(5);
    while probe.try_wait()?.is_none() {
        if Instant::now() >= deadline {
            probe.kill()?;
            return Err(io::Error::new(io::ErrorKind::TimedOut, "ffprobe timed out"));
        }
        thread::sleep(Duration::from_millis(10));
    }
    let probed = probe.wait_with_output()?;
    assert!(probed.status.success());
    let duration: f64 = String::from_utf8_lossy(&probed.stdout)
        .trim()
        .parse()
        .unwrap();
    assert!(duration > 1.8);
    let mut encoder = backend.clone();
    let decoded = encoder.run(
        &[
            "-hide_banner".into(),
            "-v".into(),
            "error".into(),
            "-xerror".into(),
            "-i".into(),
            output.to_string_lossy().into_owned(),
            "-f".into(),
            "null".into(),
            "-".into(),
        ],
        Duration::from_secs(5),
    )?;
    assert_eq!(decoded.code, 0, "{}", decoded.stderr_tail);

    let canceled = dir.0.join("canceled.mp4");
    let mut session = RecorderSession::start(backend.clone(), request(), &canceled)?;
    assert_eq!(backend.live.load(Ordering::Relaxed), 1);
    let stage = session.recovery_folder().to_owned();
    session.cancel()?;
    assert_eq!(backend.live.load(Ordering::Relaxed), 0);
    assert!(!canceled.exists());
    assert!(!stage.exists());
    assert!(find_orphan_captures(&dir.0)?.is_empty());
    println!(
        "desktop={desktop} frames={} duration={duration}",
        finished.progress.frames
    );
    Ok(())
}

#[test]
#[ignore = "requires ffmpeg on PATH"]
fn real_ffmpeg_replay_save_leaves_the_buffer_recording() -> io::Result<()> {
    use vidshrink_recorder::replay::ReplayRecorder;
    let dir = Scratch::new();
    let backend = Real {
        live: Arc::new(AtomicUsize::new(0)),
        desktop: std::env::var_os("VIDSHRINK_RECORDER_DESKTOP").is_some(),
    };
    let mut replay = ReplayRecorder::start(backend.clone(), &request(), &dir.0, 3)?;
    thread::sleep(Duration::from_millis(6000));
    let output = dir.0.join("replay.mp4");
    let result = replay.save(&output)?;
    assert!(result.parts >= 2);
    assert_eq!(result.path, output);
    assert!(replay.running()?);
    let decoded = backend.clone().run(
        &[
            "-hide_banner".into(),
            "-v".into(),
            "error".into(),
            "-xerror".into(),
            "-i".into(),
            output.to_string_lossy().into_owned(),
            "-f".into(),
            "null".into(),
            "-".into(),
        ],
        Duration::from_secs(5),
    )?;
    assert_eq!(decoded.code, 0, "{}", decoded.stderr_tail);
    replay.stop()?;
    assert_eq!(backend.live.load(Ordering::Relaxed), 0);
    assert_eq!(fs::read_dir(&dir.0)?.count(), 1);
    println!("parts={}", result.parts);
    Ok(())
}
