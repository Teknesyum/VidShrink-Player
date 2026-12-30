use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};
use std::thread;
use std::time::{Duration, Instant};

use vidshrink_recorder::{
    RecorderContainer, RecorderRegion, RecorderRequest, RecorderTargetKind, TICKS_PER_SECOND,
    session::{
        Cancel, Exit, Progress, RecordOutcome, RecorderSession, RecordingBackend, RecordingProcess,
        State, Status, find_orphan_captures, recover,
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
            .join("codex-kayit-ses");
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
struct Fake(Arc<AtomicUsize>, bool);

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
            exit: Some(if self.backend.1 {
                Exit {
                    code: 1,
                    stderr_tail: "simulated crash".into(),
                }
            } else {
                success()
            }),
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

    fn run(&mut self, args: &[String], _: &Cancel) -> io::Result<Exit> {
        assert!(args.windows(2).any(|pair| pair == ["-c", "copy"]));
        fs::write(args.last().unwrap(), b"delivered")?;
        Ok(success())
    }

    fn has_packet(&mut self, path: &Path, _: &Cancel) -> io::Result<bool> {
        Ok(path.is_file())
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
    assert!(!orphan.parent().unwrap().exists());
    Ok(())
}

#[test]
fn crashed_capture_is_partial_and_canceled_delivery_can_retry() -> io::Result<()> {
    let dir = Scratch::new();
    let target = dir.0.join("partial.mp4");
    let backend = Fake(Arc::new(AtomicUsize::new(0)), true);
    let mut session = RecorderSession::start(backend, request(), &target)?;
    let cancel = Cancel::default();
    cancel.cancel();
    assert_eq!(
        session.finish_with_cancel(&cancel).unwrap_err().kind(),
        io::ErrorKind::Interrupted
    );
    assert!(!target.exists());
    let result = session.finish()?;
    assert!(matches!(
        result.outcome,
        RecordOutcome::Partial(Exit { code: 1, .. })
    ));
    assert!(target.is_file());
    Ok(())
}

#[derive(Clone)]
struct Real {
    backend: vidshrink_recorder::ffmpeg::FfmpegBackend,
    live: Arc<AtomicUsize>,
    desktop: bool,
}

impl Real {
    fn new(desktop: bool) -> io::Result<Self> {
        let tools = vidshrink_ffmpeg::tools::Tools::locate(None).map_err(io::Error::other)?;
        Ok(Self {
            backend: vidshrink_recorder::ffmpeg::FfmpegBackend::new(tools),
            live: Arc::new(AtomicUsize::new(0)),
            desktop,
        })
    }
}

struct Observed {
    process: vidshrink_recorder::ffmpeg::FfmpegProcess,
    live: Arc<AtomicUsize>,
    stopped: bool,
}

impl Observed {
    fn exited(&mut self) {
        if !self.stopped {
            self.live.fetch_sub(1, Ordering::Relaxed);
            self.stopped = true;
        }
    }
}

impl RecordingProcess for Observed {
    fn status(&mut self) -> io::Result<Status> {
        let status = self.process.status()?;
        if status.exit.is_some() {
            self.exited();
        }
        Ok(status)
    }

    fn stop(&mut self, timeout: Duration) -> io::Result<Status> {
        let status = self.process.stop(timeout)?;
        if status.exit.is_some() {
            self.exited();
        }
        Ok(status)
    }

    fn abort(&mut self, timeout: Duration) -> io::Result<()> {
        self.process.abort(timeout)?;
        self.exited();
        Ok(())
    }
}

impl RecordingBackend for Real {
    type Process = Observed;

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
        let process = self.backend.start(&command, timeout)?;
        self.live.fetch_add(1, Ordering::Relaxed);
        Ok(Observed {
            process,
            live: self.live.clone(),
            stopped: false,
        })
    }

    fn run(&mut self, args: &[String], cancel: &Cancel) -> io::Result<Exit> {
        self.backend.run(args, cancel)
    }

    fn has_packet(&mut self, path: &Path, cancel: &Cancel) -> io::Result<bool> {
        self.backend.has_packet(path, cancel)
    }
}

#[test]
#[ignore = "requires ffmpeg and ffprobe on PATH"]
fn real_ffmpeg_pause_resume_delivery_and_cancel() -> io::Result<()> {
    let dir = Scratch::new();
    let desktop = std::env::var_os("VIDSHRINK_RECORDER_DESKTOP").is_some();
    let backend = Real::new(desktop)?;
    let output = dir.0.join("recording.mp4");
    let mut session = RecorderSession::start(backend.clone(), request(), &output)?;
    thread::sleep(Duration::from_millis(1200));
    session.title_chapters("Scene {0}");
    assert_eq!(session.mark()?, Some(2));
    assert_eq!(session.mark()?, None);
    session.pause()?;
    assert_eq!(backend.live.load(Ordering::Relaxed), 0);
    session.resume()?;
    thread::sleep(Duration::from_millis(1200));
    let finished = session.finish()?;
    assert_eq!(finished.files, std::slice::from_ref(&output));
    assert!(finished.progress.frames >= 24);
    assert_eq!(finished.marks_lost, 0);
    assert!(matches!(finished.outcome, RecordOutcome::Complete));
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
        &Cancel::default(),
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
    let backend = Real::new(std::env::var_os("VIDSHRINK_RECORDER_DESKTOP").is_some())?;
    let mut replay = ReplayRecorder::start(backend.clone(), &request(), &dir.0, 3)?;
    let early = dir.0.join("early.mp4");
    let deadline = Instant::now() + Duration::from_secs(2);
    loop {
        match replay.save(&early) {
            Ok(result) => {
                assert_eq!(result.parts, 1);
                break;
            }
            Err(error)
                if Instant::now() < deadline && error.kind() == io::ErrorKind::WouldBlock =>
            {
                thread::sleep(Duration::from_millis(40))
            }
            Err(error) => return Err(error),
        }
    }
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
        &Cancel::default(),
    )?;
    assert_eq!(decoded.code, 0, "{}", decoded.stderr_tail);
    replay.stop()?;
    assert_eq!(backend.live.load(Ordering::Relaxed), 0);
    assert_eq!(fs::read_dir(&dir.0)?.count(), 2);
    println!("parts={}", result.parts);
    Ok(())
}
