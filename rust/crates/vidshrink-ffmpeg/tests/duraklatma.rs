use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, channel};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};
use std::{env, fs};

use vidshrink_core::engine::plan::EncodePriority;
use vidshrink_ffmpeg::attempts::EncodeError;
use vidshrink_ffmpeg::command::{Command, EncodeProgress, run_command};
use vidshrink_ffmpeg::tools::{Cancel, Tools};

struct Kosu {
    dosya: PathBuf,
    adimlar: Receiver<EncodeProgress>,
    is: JoinHandle<Result<Vec<String>, EncodeError>>,
    basla: Instant,
}

fn boy(dosya: &Path) -> u64 {
    fs::metadata(dosya).map_or(0, |m| m.len())
}

fn baslat(ad: &str, iptal: &Cancel) -> Option<Kosu> {
    let Ok(araclar) = Tools::locate(None) else {
        println!("SKIPPED: ffmpeg yok");
        return None;
    };
    let dosya = env::temp_dir().join(format!("vidshrink-durak-{ad}-{}.ts", std::process::id()));
    let mut arg: Vec<String> = "-hide_banner -y -stats_period 0.1 -re -f lavfi \
        -i testsrc2=size=160x120:rate=10:duration=3 -c:v mpeg4 -flush_packets 1 -f mpegts"
        .split_whitespace()
        .map(str::to_owned)
        .collect();
    arg.push(dosya.to_string_lossy().into_owned());
    let (yolla, adimlar) = channel();
    let basla = Instant::now();
    let is = thread::spawn({
        let iptal = iptal.clone();
        move || {
            let komut = Command {
                ffmpeg: &araclar.ffmpeg,
                args: &arg,
                duration_seconds: 3.0,
                stage: "olcum",
                span: (0.0, 1.0),
                started: Instant::now(),
                priority: EncodePriority::Normal,
            };
            let mut bildir = |adim: &EncodeProgress| {
                let _ = yolla.send(adim.clone());
            };
            run_command(&komut, &iptal, Some(&mut bildir))
        }
    });
    let kosu = Kosu {
        dosya,
        adimlar,
        is,
        basla,
    };
    while kosu
        .adimlar
        .recv_timeout(Duration::from_secs(15))
        .expect("ilerleme gelmeli")
        .fraction
        < 0.1
        || boy(&kosu.dosya) == 0
    {}
    Some(kosu)
}

#[test]
fn durakta_dosya_buyumez_surdurunce_is_biter() {
    let iptal = Cancel::default();
    let Some(kosu) = baslat("surdur", &iptal) else {
        return;
    };
    iptal.pause();
    thread::sleep(Duration::from_millis(300));
    let durak = boy(&kosu.dosya);
    thread::sleep(Duration::from_millis(1200));
    assert_eq!(boy(&kosu.dosya), durak);
    assert!(!kosu.is.is_finished());
    iptal.resume();

    kosu.is.join().unwrap().unwrap();
    let duvar = kosu.basla.elapsed();
    assert!(boy(&kosu.dosya) > durak);
    let son = kosu.adimlar.try_iter().last().unwrap();
    assert_eq!(son.fraction, 1.0);
    assert!(
        son.elapsed + Duration::from_millis(1500) <= duvar,
        "geçen {:?}, duvar {duvar:?}",
        son.elapsed
    );
    fs::remove_file(kosu.dosya).unwrap();
}

#[test]
fn durakta_iptal_sureci_bitirir() {
    let iptal = Cancel::default();
    let Some(kosu) = baslat("iptal", &iptal) else {
        return;
    };
    iptal.pause();
    thread::sleep(Duration::from_millis(200));
    let once = Instant::now();
    iptal.cancel();
    assert!(matches!(
        kosu.is.join().unwrap(),
        Err(EncodeError::Canceled)
    ));
    assert!(once.elapsed() < Duration::from_secs(5));
    fs::remove_file(kosu.dosya).unwrap();
}

#[test]
fn durakta_yeni_surec_baslamaz() {
    let iptal = Cancel::default();
    iptal.pause();
    let is = thread::spawn({
        let iptal = iptal.clone();
        move || {
            let komut = Command {
                ffmpeg: Path::new("bu-program-yok"),
                args: &[],
                duration_seconds: 1.0,
                stage: "",
                span: (0.0, 1.0),
                started: Instant::now(),
                priority: EncodePriority::Normal,
            };
            run_command(&komut, &iptal, None)
        }
    });
    thread::sleep(Duration::from_millis(100));
    assert!(!is.is_finished());
    iptal.cancel();
    assert!(matches!(is.join().unwrap(), Err(EncodeError::Canceled)));
}
