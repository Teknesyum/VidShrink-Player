use std::time::Duration;

use vidshrink_cli::remote::{RemoteRequest, error_text, parse, status_lines};
use vidshrink_instance::control::{self, Command, RecorderState, Reply, Request, Status, errors};
use vidshrink_instance::{ControlDispatcher, SingleInstance};

fn ask(args: &[&str]) -> Result<RemoteRequest, String> {
    parse(&args.iter().map(|a| (*a).to_owned()).collect::<Vec<_>>())
}

#[test]
fn isler_iki_dilde_okunur() {
    for (names, command) in [
        (["kayit-baslat", "record-start"], Command::RecordStart),
        (["kayit-durdur", "record-stop"], Command::RecordStop),
        (["durum", "status"], Command::Status),
    ] {
        for name in names {
            let request = ask(&["--json", name]).unwrap();
            assert_eq!((request.command, request.json), (command.clone(), true));
        }
    }
    for wrong in [&[][..], &["oynat"], &["durum", "durum"], &["--yok"]] {
        assert!(ask(wrong).is_err(), "{wrong:?}");
    }
}

#[test]
fn durum_ve_hata_yazilir() {
    let status = Status {
        recorder: RecorderState::Running,
        last_recording_path: Some("a.mp4".into()),
        player_path: Some("b.mp4".into()),
        position_seconds: 12.34,
        encoding: true,
        ..Status::default()
    };
    assert_eq!(
        status_lines(&status),
        [
            "kaydedici: kaydediyor",
            "son kayıt: a.mp4",
            "oynatıcı: b.mp4, 12.3 sn (duraklatıldı)",
            "bir kodlama sürüyor",
        ]
    );
    assert_eq!(status_lines(&Status::default()), ["kaydedici: boşta"]);
    let text = |error, detail| error_text(&Reply::failure(error, detail));
    assert!(text(errors::DISABLED, None).contains("--denetim-kanali"));
    assert_eq!(text(errors::BUSY, Some("x")), "pencere meşgul: x");
    assert_eq!(
        text(errors::TIMEOUT, None),
        "pencere komutu reddetti: timeout"
    );
}

#[test]
fn komut_acik_pencereye_ulasir() {
    let channel = format!("denetim-testi-{}", std::process::id());
    let wait = Duration::from_secs(5);
    let send = |command: Command| control::send(&channel, &Request::from(command), wait, wait);
    let mut window = SingleInstance::new(&channel);
    let commands = ControlDispatcher::new(
        || true,
        |command| match command {
            Command::RecordStart => Reply::success(Status {
                recorder: RecorderState::Running,
                ..Status::default()
            }),
            _ => Reply::failure(errors::BUSY, Some("sayım")),
        },
    );
    window.start_listening(|_| true, Some(commands)).unwrap();
    let started = send(ask(&["kayit-baslat"]).unwrap().command);
    assert_eq!(started.status.unwrap().recorder, RecorderState::Running);
    let refused = send(ask(&["kayit-durdur"]).unwrap().command);
    assert_eq!(error_text(&refused), "pencere meşgul: sayım");
}
