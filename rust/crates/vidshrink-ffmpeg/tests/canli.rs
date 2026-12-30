use std::path::Path;
use std::sync::mpsc;
use std::time::{Duration, Instant};

use vidshrink_core::engine::plan::EncodePriority;
use vidshrink_ffmpeg::live::Live;
use vidshrink_ffmpeg::tools::Tools;

fn metinler(satir: &str) -> Vec<String> {
    satir.split(' ').map(str::to_owned).collect()
}

#[test]
fn durmayan_surec_sure_dolunca_birakilir_ve_zorla_kapanir() {
    let (ad, arg) = if cfg!(windows) {
        ("findstr", metinler("x"))
    } else {
        ("cat", Vec::new())
    };
    let mut canli =
        Live::start(Path::new(ad), &arg, EncodePriority::Normal, |_| {}, |_| {}).unwrap();
    let basla = Instant::now();
    assert_eq!(canli.finish(Duration::from_millis(200)).unwrap(), None);
    assert!(basla.elapsed() < Duration::from_secs(2));
    canli.abort(Duration::from_secs(5)).unwrap();
    assert!(canli.exit_code().unwrap().is_some());
    assert!(canli.write(b"q").is_err());
}

#[test]
fn ffmpeg_q_ile_kapanir_ve_dosya_okunur_kalir() {
    let Ok(araclar) = Tools::locate(None) else {
        println!("SKIPPED: ffmpeg yok");
        return;
    };
    let dosya = std::env::temp_dir().join(format!("vidshrink_canli_{}.mkv", std::process::id()));
    let mut arg = metinler(
        "-y -hide_banner -progress pipe:1 -nostats -stats_period 0.1 -re -f lavfi -i testsrc2=s=128x96:r=15 -c:v mpeg4",
    );
    arg.push(dosya.to_string_lossy().into_owned());
    let (yolla, al) = mpsc::channel();
    let mut canli = Live::start(
        &araclar.ffmpeg,
        &arg,
        EncodePriority::Normal,
        move |satir| {
            let _ = yolla.send(satir.to_owned());
        },
        |_| {},
    )
    .unwrap();
    while !al
        .recv_timeout(Duration::from_secs(15))
        .unwrap()
        .starts_with("progress=")
    {}
    assert_eq!(canli.exit_code().unwrap(), None);
    assert_eq!(canli.finish(Duration::from_secs(10)).unwrap(), Some(0));
    assert_eq!(al.iter().last().as_deref(), Some("progress=end"));
    assert!(canli.stderr_tail().contains("testsrc2"));
    assert!(std::fs::metadata(&dosya).unwrap().len() > 0);
    std::fs::remove_file(dosya).unwrap();
}

#[test]
fn acilmayan_girdi_kodu_ve_hata_metnini_verir() {
    let Ok(araclar) = Tools::locate(None) else {
        println!("SKIPPED: ffmpeg yok");
        return;
    };
    let mut canli = Live::start(
        &araclar.ffmpeg,
        &metinler("-hide_banner -i yok-boyle-dosya.mkv -f null -"),
        EncodePriority::Normal,
        |_| {},
        |_| {},
    )
    .unwrap();
    let kod = canli.wait(Duration::from_secs(15)).unwrap().unwrap();
    assert_ne!(kod, 0);
    assert!(canli.stderr_tail().contains("yok-boyle-dosya.mkv"));
}
