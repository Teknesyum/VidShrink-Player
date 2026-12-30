use std::env;
use std::process::Command as Process;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::thread;
use std::time::{Duration, Instant};

use vidshrink_instance::channel::{ListenError, channel_from};
use vidshrink_instance::control::{Command, ControlDispatcher, Reply, Status, errors, send};
use vidshrink_instance::{SingleInstance, control};

const SHORT: Duration = Duration::from_secs(5);
const CHILD_CHANNEL: &str = "VIDSHRINK_TEST_KANAL";

fn channel() -> String {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let n = NEXT.fetch_add(1, Ordering::Relaxed);
    format!("test-{}-{n}", std::process::id())
}

fn texts(items: &[&str]) -> Vec<String> {
    items.iter().map(|s| (*s).to_owned()).collect()
}

#[test]
fn ilk_acilan_sahip_olur_kapaninca_kanal_bosalir() {
    let channel = channel();
    let mut first = SingleInstance::new(&channel);
    let mut second = SingleInstance::new(&channel);
    assert!(first.is_owner());
    assert!(!second.is_owner());
    assert!(!first.forward(&texts(&["x"]), SHORT, SHORT));
    assert_eq!(
        second.start_listening(|_| true, None),
        Err(ListenError::NotOwner)
    );
    assert_eq!(first.start_listening(|_| true, None), Ok(()));
    assert_eq!(
        first.start_listening(|_| true, None),
        Err(ListenError::AlreadyListening)
    );
    let clock = Instant::now();
    drop((first, second));
    assert!(clock.elapsed() < Duration::from_secs(1));
    assert!(SingleInstance::new(&channel).is_owner());
}

#[test]
fn yollar_sahibe_aynen_ulasir() {
    let channel = channel();
    let (sender, receiver) = mpsc::channel();
    let mut owner = SingleInstance::new(&channel);
    owner
        .start_listening(move |paths| sender.send(paths).is_ok(), None)
        .unwrap();
    let client = SingleInstance::new(&channel);
    let mut sent = texts(&["C:\\Video Klasörü\\çift \"özel\"\n.mp4", "ikinci.mkv"]);
    sent.extend((0..200).map(|i| format!("uzun-yol-{i:0>120}")));
    assert!(client.forward(&sent, SHORT, SHORT));
    assert!(client.forward(&[], SHORT, SHORT));
    assert_eq!(receiver.recv_timeout(SHORT).unwrap(), sent);
    assert!(receiver.recv_timeout(SHORT).unwrap().is_empty());
}

#[test]
fn es_zamanli_bes_iletim_ulasir() {
    let channel = channel();
    let received = Arc::new(Mutex::new(Vec::new()));
    let list = Arc::clone(&received);
    let mut owner = SingleInstance::new(&channel);
    owner
        .start_listening(
            move |paths| {
                thread::sleep(Duration::from_millis(60));
                list.lock().unwrap().extend(paths);
                true
            },
            None,
        )
        .unwrap();
    thread::scope(|scope| {
        for i in 0..5 {
            let channel = &channel;
            scope.spawn(move || {
                let client = SingleInstance::new(channel);
                assert!(client.forward(&[format!("dosya-{i}.mp4")], SHORT, SHORT));
            });
        }
    });
    let mut received = received.lock().unwrap().clone();
    received.sort();
    assert_eq!(
        received,
        (0..5).map(|i| format!("dosya-{i}.mp4")).collect::<Vec<_>>()
    );
}

#[test]
fn reddeden_ya_da_patlayan_isleyici_kanali_dusurmez() {
    let channel = channel();
    let mut owner = SingleInstance::new(&channel);
    let mut calls = 0;
    owner
        .start_listening(
            move |_| {
                calls += 1;
                assert_ne!(calls, 2, "pencere meşgul");
                calls == 3
            },
            None,
        )
        .unwrap();
    let client = SingleInstance::new(&channel);
    let results = [(); 3].map(|()| client.forward(&texts(&["a.mp4"]), SHORT, SHORT));
    assert_eq!(results, [false, false, true]);
}

#[test]
fn dinlemeyen_sahibe_iletim_zaman_asiminda_doner() {
    let channel = channel();
    let _owner = SingleInstance::new(&channel);
    let client = SingleInstance::new(&channel);
    let clock = Instant::now();
    assert!(!client.forward(&texts(&["a.mp4"]), Duration::from_millis(300), SHORT));
    assert!(clock.elapsed() < Duration::from_secs(4));
}

#[test]
fn yanit_vermeyen_sahip_zaman_asimi_olarak_doner() {
    let channel = channel();
    let mut owner = SingleInstance::new(&channel);
    let dispatcher = ControlDispatcher::new(
        || true,
        |_| {
            thread::sleep(Duration::from_millis(800));
            Reply::success(Status::default())
        },
    );
    owner.start_listening(|_| true, Some(dispatcher)).unwrap();
    let reply = send(
        &channel,
        &Command::Status.into(),
        SHORT,
        Duration::from_millis(100),
    );
    assert_eq!(reply.error.as_deref(), Some(errors::TIMEOUT));
}

#[test]
fn kanal_adi_ad_guvenli_hale_gelir() {
    assert_eq!(
        channel_from(Some(" Deneme Kanal/1\\ç "), "u"),
        "Deneme_Kanal_1__"
    );
    assert_eq!(channel_from(Some("  "), "Ali Veli"), "ana-Ali_Veli");
    assert_eq!(channel_from(None, ""), "ana-_");
}

#[test]
fn komut_boru_ustunden_gidip_gelir() {
    let channel = channel();
    let mut owner = SingleInstance::new(&channel);
    let dispatcher = ControlDispatcher::new(
        || true,
        |command| match command {
            Command::Seek(position_seconds) => Reply::success(Status {
                position_seconds,
                ..Status::default()
            }),
            _ => Reply::failure(errors::BUSY, None),
        },
    );
    owner.start_listening(|_| true, Some(dispatcher)).unwrap();
    let request = control::Request {
        id: Some("d1".to_owned()),
        command: Command::Seek(12.5),
    };
    let reply = send(&channel, &request, SHORT, SHORT);
    assert!(reply.ok);
    assert_eq!(reply.id.as_deref(), Some("d1"));
    assert_eq!(reply.status.unwrap().position_seconds, 12.5);
    let client = SingleInstance::new(&channel);
    assert!(client.forward(&texts(&["a.mp4"]), SHORT, SHORT));
}

#[test]
fn kapali_kanal_komutu_reddeder_yol_iletimi_surer() {
    let channel = channel();
    let mut owner = SingleInstance::new(&channel);
    owner.start_listening(|_| true, None).unwrap();
    let reply = send(&channel, &Command::RecordStart.into(), SHORT, SHORT);
    assert_eq!(reply.error.as_deref(), Some(errors::DISABLED));
    let client = SingleInstance::new(&channel);
    assert!(client.forward(&texts(&["a.mp4"]), SHORT, SHORT));
}

#[test]
fn sahipsiz_kanal_ulasilamaz_doner() {
    let reply = send(
        &channel(),
        &Command::Status.into(),
        Duration::from_millis(100),
        SHORT,
    );
    assert_eq!(reply.error.as_deref(), Some(errors::UNREACHABLE));
}

#[test]
fn baska_surecten_iletim_ulasir() {
    let channel = channel();
    let (sender, receiver) = mpsc::channel();
    let mut owner = SingleInstance::new(&channel);
    owner
        .start_listening(move |paths| sender.send(paths).is_ok(), None)
        .unwrap();
    let status = Process::new(env::current_exe().unwrap())
        .args(["--exact", "cocuk_surec_iletir", "--ignored"])
        .env(CHILD_CHANNEL, &channel)
        .status()
        .unwrap();
    assert!(status.success());
    assert_eq!(receiver.recv_timeout(SHORT).unwrap(), ["cocuktan.mp4"]);
}

#[test]
#[ignore = "baska_surecten_iletim_ulasir tarafından ayrı süreçte koşulur"]
fn cocuk_surec_iletir() {
    let Ok(channel) = env::var(CHILD_CHANNEL) else {
        return;
    };
    let client = SingleInstance::new(&channel);
    assert!(!client.is_owner());
    assert!(client.forward(&texts(&["cocuktan.mp4"]), SHORT, SHORT));
}
