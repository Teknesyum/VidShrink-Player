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
    fn available(desktop: bool) -> io::Result<Option<Self>> {
        use vidshrink_ffmpeg::tools::{ToolError, Tools};
        let tools = match Tools::locate(None) {
            Ok(tools) => tools,
            Err(ToolError::NotFound(_)) => {
                eprintln!("SKIPPED: ffmpeg or ffprobe not on PATH");
                return Ok(None);
            }
            Err(error) => return Err(io::Error::other(error)),
        };
        Ok(Some(Self {
            backend: vidshrink_recorder::ffmpeg::FfmpegBackend::new(tools),
            live: Arc::new(AtomicUsize::new(0)),
            desktop,
        }))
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

    fn write(&mut self, command: &[u8]) -> io::Result<()> {
        self.process.write(command)
    }
    fn system_audio_state(&self) -> Option<vidshrink_recorder::system_audio::SystemAudioState> {
        self.process.system_audio_state()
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
    let Some(backend) = Real::available(desktop)? else {
        return Ok(());
    };
    let output = dir.0.join("recording.mp4");
    let mut session = RecorderSession::start(backend.clone(), request(), &output)?;
    thread::sleep(Duration::from_millis(1200));
    if desktop {
        let screenshot = dir.0.join("snapshot.png");
        assert_eq!(
            session.snapshot(&screenshot, &Cancel::default())?,
            screenshot
        );
        assert!(fs::read(screenshot)?.starts_with(b"\x89PNG\r\n\x1a\n"));
    }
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
    let Some(backend) = Real::available(std::env::var_os("VIDSHRINK_RECORDER_DESKTOP").is_some())?
    else {
        return Ok(());
    };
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

#[cfg(windows)]
#[test]
#[ignore = "requires FFmpeg and a Windows audio endpoint"]
fn live_system_audio_records_default_and_per_application_wasapi() -> io::Result<()> {
    use vidshrink_recorder::{
        audio::{AudioCapturePlan, LOOPBACK_PIPE},
        system_audio::SystemAudioState,
    };
    let dir = Scratch::new();
    let Some(backend) = Real::available(true)? else {
        return Ok(());
    };
    let mkv = dir.0.join("system.mkv");
    let mut system = request();
    system.target = RecorderTargetKind::AudioOnly;
    system.container = RecorderContainer::Mkv;
    system.audio = Some(AudioCapturePlan {
        inputs: [
            "-f",
            "s16le",
            "-ar",
            "48000",
            "-ac",
            "2",
            "-i",
            LOOPBACK_PIPE,
        ]
        .map(String::from)
        .into(),
        filter_complex: None,
        maps: vec!["0:a".into()],
        input_count: 1,
    });
    let mut session = RecorderSession::start(backend.clone(), system.clone(), &mkv)?;
    if session.system_audio_state() == Some(SystemAudioState::Unavailable) {
        session.cancel()?;
        eprintln!("SKIPPED: Windows render endpoint not available");
        return Ok(());
    }
    assert_eq!(
        session.system_audio_state(),
        Some(SystemAudioState::Capturing)
    );
    thread::sleep(Duration::from_millis(800));
    let result = session.finish()?;
    assert!(result.progress.captured_ticks > 0);
    assert!(backend.clone().has_packet(&mkv, &Cancel::default())?);

    let executable = std::env::current_exe()?;
    let name = executable
        .file_stem()
        .and_then(|stem| stem.to_str())
        .unwrap();
    let process_target = dir.0.join("process.mkv");
    let input = system.audio.as_mut().unwrap().inputs.last_mut().unwrap();
    *input = format!("{LOOPBACK_PIPE}-app-{name}");
    let mut selected = RecorderSession::start(backend.clone(), system, &process_target)?;
    if selected.system_audio_state() == Some(SystemAudioState::Unavailable) {
        selected.cancel()?;
        eprintln!("SKIPPED: Windows per-process audio interface not available");
        return Ok(());
    }
    assert_eq!(
        selected.system_audio_state(),
        Some(SystemAudioState::Capturing)
    );
    thread::sleep(Duration::from_millis(500));
    selected.finish()?;
    assert!(
        backend
            .clone()
            .has_packet(&process_target, &Cancel::default())?
    );

    println!("default and per-app WASAPI packets present");
    Ok(())
}

#[test]
#[ignore = "requires FFmpeg and ffprobe on PATH"]
fn live_push_to_talk_gates_microphone_and_cancel_interrupts_running_command() -> io::Result<()> {
    use vidshrink_recorder::audio::AudioCapturePlan;
    let dir = Scratch::new();
    let Some(backend) = Real::available(true)? else {
        return Ok(());
    };
    let cancel = Cancel::default();
    let signal = cancel.clone();
    let canceler = thread::spawn(move || {
        thread::sleep(Duration::from_millis(200));
        signal.cancel();
    });
    let canceled = backend.clone().run(
        &[
            "-nostdin".into(),
            "-re".into(),
            "-f".into(),
            "lavfi".into(),
            "-i".into(),
            "anullsrc".into(),
            "-f".into(),
            "null".into(),
            "-".into(),
        ],
        &cancel,
    );
    canceler.join().unwrap();
    assert_eq!(canceled.unwrap_err().kind(), io::ErrorKind::Interrupted);

    let mut mic = RecorderRequest {
        target: RecorderTargetKind::AudioOnly,
        container: RecorderContainer::Mkv,
        ..request()
    };
    mic.audio = Some(AudioCapturePlan {
        inputs: [
            "-re",
            "-f",
            "lavfi",
            "-i",
            "sine=frequency=440:sample_rate=48000",
        ]
        .map(String::from)
        .into(),
        filter_complex: Some("[0:a]volume@ptt=0[aout]".into()),
        maps: vec!["[aout]".into()],
        input_count: 1,
    });
    let target = dir.0.join("mic.mkv");
    let mut session = RecorderSession::start(backend.clone(), mic, &target)?;
    assert!(session.set_microphone(true)?);
    thread::sleep(Duration::from_millis(900));
    assert!(session.set_microphone(false)?);
    thread::sleep(Duration::from_millis(700));
    session.finish()?;
    let peak = |tail_only| -> io::Result<f64> {
        let mut args = vec!["-hide_banner".into()];
        if tail_only {
            args.extend(["-sseof".into(), "-0.30".into()]);
        }
        args.extend([
            "-i".into(),
            target.to_string_lossy().into(),
            "-af".into(),
            "volumedetect".into(),
            "-f".into(),
            "null".into(),
            "-".into(),
        ]);
        let exit = backend.clone().run(&args, &Cancel::default())?;
        assert_eq!(exit.code, 0, "{}", exit.stderr_tail);
        exit.stderr_tail
            .lines()
            .find_map(|line| {
                line.split_once("max_volume: ")?
                    .1
                    .split_whitespace()
                    .next()?
                    .parse()
                    .ok()
            })
            .ok_or_else(|| io::Error::other("missing FFmpeg volume report"))
    };
    let open = peak(false)?;
    let closed = peak(true)?;
    assert!(
        open > -50.0 && closed < -55.0,
        "open: {open} dB, closed: {closed} dB"
    );
    println!("running command canceled, push-to-talk peaks: {open} dB open, {closed} dB closed");
    Ok(())
}

#[test]
fn cached_camera_png_is_published_and_preserves_existing_target() -> io::Result<()> {
    use vidshrink_recorder::snapshot::copy_device_frame;
    let dir = Scratch::new();
    let source = dir.0.join("frame.png");
    let target = dir.0.join("photo.png");
    let png = b"\x89PNG\r\n\x1a\nrecorded\0\0\0\0IEND\xaeB\x60\x82";
    fs::write(&source, png)?;
    assert_eq!(
        copy_device_frame(&source, &target, &Cancel::default())?,
        target
    );
    assert_eq!(fs::read(&target)?, png);
    let later = copy_device_frame(&source, &target, &Cancel::default());
    assert_eq!(later.unwrap_err().kind(), io::ErrorKind::AlreadyExists);
    assert_eq!(fs::read(&target)?, png);
    Ok(())
}
