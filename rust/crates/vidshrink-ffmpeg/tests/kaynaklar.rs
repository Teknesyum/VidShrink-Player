use std::path::Path;
use std::process::Command;

use vidshrink_ffmpeg::sources::{dropped_sequence, measure_loudness, open_sequence};
use vidshrink_ffmpeg::tools::{Cancel, Tools};

fn uret(ffmpeg: &Path, arg: &str, cikti: &Path) {
    let durum = Command::new(ffmpeg)
        .args(arg.split_whitespace())
        .arg(cikti)
        .status()
        .unwrap();
    assert!(durum.success(), "{arg}");
}

#[test]
fn resim_klasoru_ve_ses_yuksekligi_gercek_dosyada() {
    let Ok(araclar) = Tools::locate(None) else {
        println!("SKIPPED: ffmpeg yok");
        return;
    };
    let klasor = std::env::temp_dir().join(format!("vidshrink-kaynak-{}", std::process::id()));
    std::fs::create_dir_all(&klasor).unwrap();
    let iptal = Cancel::default();
    uret(
        &araclar.ffmpeg,
        "-v error -y -f lavfi -i testsrc2=s=96x64:r=5:d=1 -pix_fmt rgb24",
        &klasor.join("kare_%03d.png"),
    );
    std::fs::write(klasor.join("not.txt"), "x").unwrap();

    let dizi = dropped_sequence([klasor.clone()]).unwrap();
    assert_eq!(
        (dizi.count, dizi.start_number, dizi.display_name()),
        (5, 1, "kare")
    );
    let boyut: u64 = dizi
        .files
        .iter()
        .map(|f| std::fs::metadata(f).unwrap().len())
        .sum();
    let bilgi = open_sequence(&araclar, dizi, 10.0, &iptal)
        .unwrap()
        .unwrap();
    assert_eq!((bilgi.width, bilgi.height), (96, 64));
    assert_eq!(bilgi.video_codec, "png");
    assert_eq!(bilgi.pixel_format.as_deref(), Some("rgb24"));
    assert_eq!(bilgi.duration_seconds, 0.5);
    assert_eq!(bilgi.file_size_bytes, i64::try_from(boyut).unwrap());

    let ses = klasor.join("ses.wav");
    uret(
        &araclar.ffmpeg,
        "-v error -y -f lavfi -i sine=f=1000:d=3 -af volume=-10dB",
        &ses,
    );
    let olcum = measure_loudness(&araclar, &ses.to_string_lossy(), &iptal)
        .unwrap()
        .unwrap();
    assert!(
        (-40.0..-20.0).contains(&olcum.integrated_lufs),
        "{}",
        olcum.integrated_lufs
    );
    let tepe = olcum.true_peak_dbfs.unwrap();
    assert!((-30.0..-25.0).contains(&tepe), "{tepe}");

    let sessiz = klasor.join("not.txt");
    assert!(
        measure_loudness(&araclar, &sessiz.to_string_lossy(), &iptal)
            .unwrap()
            .is_none()
    );
    std::fs::remove_dir_all(&klasor).unwrap();
}
