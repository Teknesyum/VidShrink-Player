use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;

use vidshrink_core::edit::silence::SilenceCutOptions;
use vidshrink_ffmpeg::edit_media::{
    create_proxy, find_proxy, load_peaks, read_peaks, scan_silence,
};
use vidshrink_ffmpeg::probe_media;
use vidshrink_ffmpeg::thumbnails::{FfmpegThumbnails, ThumbnailQueue};
use vidshrink_ffmpeg::tools::{Cancel, Tools};

struct Ortam {
    klasor: PathBuf,
    araclar: Tools,
}

impl Ortam {
    fn yeni(ad: &str) -> Self {
        let ad = format!("vidshrink_ortam_{ad}_{}", std::process::id());
        let klasor = std::env::temp_dir().join(ad);
        fs::create_dir_all(&klasor).unwrap();
        Self {
            klasor,
            araclar: Tools::locate(None).unwrap(),
        }
    }

    fn uret(&self, ad: &str, girdiler: &[&str], ek: &[&str]) -> String {
        let yol = self.klasor.join(ad);
        let mut komut = Command::new(&self.araclar.ffmpeg);
        komut.args(["-v", "error", "-y"]);
        for girdi in girdiler {
            komut.args(["-f", "lavfi", "-i", girdi]);
        }
        let cikti = komut.args(ek).arg(&yol).output().unwrap();
        assert!(cikti.status.success(), "{cikti:?}");
        yol.to_str().unwrap().to_owned()
    }

    fn ffmpeg(&self) -> &Path {
        &self.araclar.ffmpeg
    }
}

impl Drop for Ortam {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.klasor);
    }
}

#[test]
#[ignore = "ffmpeg ister"]
fn ses_dalgasi_ve_sessizlik_okunur() {
    let o = Ortam::yeni("ses");
    let ses = o.uret(
        "ses.wav",
        &["sine=frequency=440:duration=3"],
        &["-af", "volume=0:enable='between(t,1,2)'"],
    );
    let surer = Cancel::default();
    let dalga = load_peaks(o.ffmpeg(), &ses, &surer).unwrap();
    assert_eq!(dalga.duration(), 3 * 240_000);
    let genlik = |i: usize| dalga.buckets()[i].max;
    assert!(genlik(50) > 1000 && genlik(150) == 0 && genlik(250) > 1000);
    assert!(Arc::ptr_eq(
        &dalga,
        &load_peaks(o.ffmpeg(), &ses, &surer).unwrap()
    ));

    let secenek = SilenceCutOptions::default();
    let mut ilerleme = Vec::new();
    let tarama = scan_silence(o.ffmpeg(), &ses, &secenek, 3.0, &surer, |p| {
        ilerleme.push(p)
    })
    .unwrap();
    assert_eq!(tarama.silence.len(), 1);
    let bosluk = tarama.silence[0];
    assert!((bosluk.start - 1.0).abs() < 0.05 && (bosluk.end - 2.0).abs() < 0.05);
    assert_eq!(ilerleme.last(), Some(&1.0));

    let video = o.uret("sessiz.mp4", &["testsrc=s=160x90:d=1"], &[]);
    assert!(read_peaks(o.ffmpeg(), &video, &surer).unwrap().is_empty());
    let bos = scan_silence(o.ffmpeg(), &video, &secenek, 1.0, &surer, |_| ()).unwrap();
    assert_eq!(bos.all().count(), 0);

    let bozuk = o.klasor.join("bozuk.mp4");
    fs::write(&bozuk, "video değil").unwrap();
    let bozuk = bozuk.to_str().unwrap();
    assert!(
        !read_peaks(o.ffmpeg(), bozuk, &surer)
            .unwrap_err()
            .is_canceled()
    );
    assert!(load_peaks(o.ffmpeg(), "yok.mp4", &surer).is_err());
    let iptal = Cancel::default();
    iptal.cancel();
    assert!(
        read_peaks(o.ffmpeg(), &ses, &iptal)
            .unwrap_err()
            .is_canceled()
    );
    let sonuc = scan_silence(o.ffmpeg(), &ses, &secenek, 3.0, &iptal, |_| ());
    assert!(sonuc.unwrap_err().is_canceled());
}

#[test]
#[ignore = "ffmpeg ister"]
fn vekil_ve_kucuk_resim_uretilir() {
    let o = Ortam::yeni("vekil");
    let video = o.uret(
        "v.mp4",
        &["testsrc=s=1920x1080:r=30:d=2", "sine=duration=2"],
        &["-preset", "ultrafast"],
    );
    let klasor = o.klasor.join("vekiller");
    let boyut = (1920, 1080);
    let surer = Cancel::default();
    let iptal = Cancel::default();
    iptal.cancel();
    let hata = create_proxy(o.ffmpeg(), &video, &klasor, 2.0, boyut, &iptal, None).unwrap_err();
    assert!(hata.is_canceled());
    assert_eq!(fs::read_dir(&klasor).unwrap().count(), 0);

    let vekil = create_proxy(o.ffmpeg(), &video, &klasor, 2.0, boyut, &surer, None).unwrap();
    assert_eq!(find_proxy(&klasor, &video), Some(vekil.clone()));
    assert_eq!(fs::read_dir(&klasor).unwrap().count(), 1);
    let bilgi = probe_media(&o.araclar, &vekil, false, &surer).unwrap();
    assert_eq!((bilgi.width, bilgi.height), (960, 540));
    assert!((bilgi.duration_seconds - 2.0).abs() < 0.1);

    let kuyruk = ThumbnailQueue::new(FfmpegThumbnails(o.ffmpeg().into()), 1 << 20, |_| ());
    kuyruk.open(Some(&video), 40);
    kuyruk.request(&[0, 240_000, 240_000_000]);
    kuyruk.wait_idle();
    for an in [0, 240_000] {
        assert!(kuyruk.get(an).unwrap().starts_with(b"\x89PNG"));
    }
    assert!(kuyruk.get(240_000_000).is_none());
}
