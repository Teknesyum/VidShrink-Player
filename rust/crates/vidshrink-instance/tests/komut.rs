use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::Duration;

use vidshrink_instance::control::{
    Command, ControlDispatcher, ControlHost, RecorderState, Reply, Request, Status, errors,
    requested, run,
};

#[derive(Default)]
struct Host {
    loaded: bool,
    calls: Vec<String>,
}

impl Host {
    fn call(&mut self, name: String) -> bool {
        self.calls.push(name);
        self.loaded
    }
}

impl ControlHost for Host {
    fn status(&self) -> Status {
        Status::default()
    }
    fn play(&mut self) -> bool {
        self.call("play".into())
    }
    fn pause(&mut self) -> bool {
        self.call("pause".into())
    }
    fn seek(&mut self, seconds: f64) -> bool {
        self.call(format!("seek:{seconds}"))
    }
    fn open(&mut self, path: &str) -> Reply {
        self.call(format!("open:{path}"));
        Reply::success(self.status())
    }
    fn start_recording(&mut self) -> Reply {
        Reply::failure(errors::BUSY, None)
    }
    fn stop_recording(&mut self) -> Reply {
        Reply::failure(errors::NOT_READY, None)
    }
    fn submit_shrink(&mut self, path: &str, target_mb: u32) -> bool {
        self.call(format!("shrink:{target_mb}:{path}"));
        true
    }
}

#[test]
fn komut_satiri_gidip_gelir() {
    let request = Request {
        id: Some("7".into()),
        command: Command::EnqueueShrink {
            path: "C:\\v\\ça b.mp4".into(),
            target_mb: 25,
        },
    };
    assert_eq!(Request::parse(&request.to_line()), Ok(request));
    let text_number = Request::parse(r#"{"command":"seek","seconds":" 1.5 "}"#).unwrap();
    assert_eq!(text_number.command, Command::Seek(1.5));
}

#[test]
fn bozuk_komut_gerekcesiyle_reddedilir() {
    for (line, expected) in [
        (r#"{"command":"ucur"}"#, errors::UNKNOWN_COMMAND),
        (r#"{"command":"seek"}"#, errors::MISSING_ARGUMENT),
        (r#"{"command":"seek","seconds":-1}"#, errors::BAD_ARGUMENT),
        (
            r#"{"command":"seek","seconds":"NaN"}"#,
            errors::BAD_ARGUMENT,
        ),
        (r#"{"command":"open"}"#, errors::MISSING_ARGUMENT),
        (
            r#"{"command":"enqueue-shrink","path":"a.mp4"}"#,
            errors::MISSING_ARGUMENT,
        ),
        (
            r#"{"command":"enqueue-shrink","path":"a.mp4","targetMb":2.5}"#,
            errors::MISSING_ARGUMENT,
        ),
        (r#"{"command":"#, errors::MALFORMED),
        ("{}", errors::MALFORMED),
    ] {
        assert_eq!(Request::parse(line), Err(expected), "{line}");
    }
}

#[test]
fn durum_uc_basamaga_yuvarlanir_bossa_null_yazilir() {
    let status = Status {
        recorder: RecorderState::Paused,
        player_path: Some("/a.mp4".into()),
        playing: true,
        position_seconds: 3.0,
        duration_seconds: Some(61.23456),
        title: Some("Başlık".into()),
        ..Status::default()
    };
    let line = Reply::success(status.clone()).to_line();
    assert!(line.contains(r#""durationSeconds":61.235"#), "{line}");
    assert!(line.contains(r#""recorder":"paused""#), "{line}");
    assert!(line.contains(r#""lastRecordingPath":null"#), "{line}");
    let read = Reply::parse(&line).status.unwrap();
    assert_eq!(read.title, status.title);
    assert_eq!(read.duration_seconds, Some(61.235));
    assert!(
        Reply::success(Status::default())
            .to_line()
            .contains(r#""title":null"#)
    );
}

#[test]
fn eski_surumun_red_satiri_desteklenmiyor_okunur() {
    assert_eq!(
        Reply::parse("HATA").error.as_deref(),
        Some(errors::UNSUPPORTED)
    );
    assert_eq!(Reply::parse("[]").error.as_deref(), Some(errors::MALFORMED));
}

#[test]
fn kapali_dagitici_konaga_ulasmaz() {
    let called = Arc::new(AtomicBool::new(false));
    let flag = Arc::clone(&called);
    let dispatcher = ControlDispatcher::new(
        || false,
        move |_| {
            flag.store(true, Ordering::SeqCst);
            Reply::success(Status::default())
        },
    );
    let reply = Reply::parse(&dispatcher.handle(r#"{"command":"record-start"}"#));
    assert_eq!(reply.error.as_deref(), Some(errors::DISABLED));
    assert!(!called.load(Ordering::SeqCst));
}

#[test]
fn bitmeyen_ve_patlayan_komut_hata_alir() {
    let slow = ControlDispatcher::new(
        || true,
        |_| {
            thread::sleep(Duration::from_secs(1));
            Reply::success(Status::default())
        },
    )
    .with_timeout(Duration::from_millis(50));
    let reply = Reply::parse(&slow.handle(r#"{"command":"status","id":"9"}"#));
    assert_eq!(reply.error.as_deref(), Some(errors::TIMEOUT));
    assert_eq!(reply.id.as_deref(), Some("9"));
    let broken = ControlDispatcher::new(|| true, |_| panic!("bozuk"));
    let reply = Reply::parse(&broken.handle(r#"{"command":"status"}"#));
    assert_eq!(reply.error.as_deref(), Some(errors::FAILED));
}

#[test]
fn konak_komutlari_denetleyip_iletir() {
    let mut host = Host::default();
    let run = |host: &mut Host, command| run(host, &command, |p| p == "var.mp4");
    let reply = run(&mut host, Command::Play);
    assert_eq!(reply.error.as_deref(), Some(errors::NOT_READY));
    assert_eq!(reply.detail.as_deref(), Some("no-media"));
    host.loaded = true;
    assert!(run(&mut host, Command::Seek(2.0)).ok);
    assert!(run(&mut host, Command::Open(" \"var.mp4\" ".into())).ok);
    assert!(run(&mut host, Command::Open("https://ornek.test/a".into())).ok);
    let missing = run(&mut host, Command::Open("yok.mp4".into()));
    assert_eq!(missing.detail.as_deref(), Some("NoPath"));
    let shrink = |path: &str, target_mb| Command::EnqueueShrink {
        path: path.into(),
        target_mb,
    };
    assert!(run(&mut host, shrink("var.mp4", 25)).ok);
    let off_list = run(&mut host, shrink("var.mp4", 26));
    assert_eq!(off_list.detail.as_deref(), Some("TargetNotInQuickList"));
    let missing = run(&mut host, shrink("yok.mp4", 25));
    assert_eq!(missing.detail.as_deref(), Some("NoPath"));
    assert_eq!(
        host.calls,
        [
            "play",
            "seek:2",
            "open:var.mp4",
            "open:https://ornek.test/a",
            "shrink:25:var.mp4"
        ]
    );
}

#[test]
fn bayrak_iki_dilde_tanir() {
    assert!(requested(&["a.mp4", "--denetim-kanali"]));
    assert!(requested(&["--control-channel"]));
    assert!(!requested(&["--Control-Channel"]));
}
