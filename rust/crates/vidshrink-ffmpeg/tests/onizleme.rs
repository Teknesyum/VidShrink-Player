use std::fs;
use std::path::{Path, PathBuf};
use std::thread;
use std::time::Duration;

use vidshrink_core::MediaInfo;
use vidshrink_core::edit::remux::{RemuxRequest, tracks_of};
use vidshrink_core::engine::plan::{EncodeMode, EncodePlan};
use vidshrink_ffmpeg::attempts::EncodeError;
use vidshrink_ffmpeg::preview::{ClipRequest, PreviewFailure, SegmentEncoder};
use vidshrink_ffmpeg::probe_media;
use vidshrink_ffmpeg::remux::{self, RemuxRunError};
use vidshrink_ffmpeg::tools::{Cancel, Tools, run};

struct Klasor(PathBuf);

impl Klasor {
    fn yeni(ad: &str) -> Self {
        let ad = format!("vidshrink_onizleme_{ad}_{}", std::process::id());
        let yol = std::env::temp_dir().join(ad);
        fs::create_dir_all(&yol).unwrap();
        Self(yol)
    }

    fn yol(&self, ad: &str) -> String {
        self.0.join(ad).to_string_lossy().into_owned()
    }

    fn adet(&self) -> usize {
        fs::read_dir(&self.0).unwrap().count()
    }
}

impl Drop for Klasor {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn kaynak(araclar: &Tools, yol: &str) -> MediaInfo {
    let mut args: Vec<String> = "-v error -y -f lavfi -i testsrc2=s=160x120:r=10:d=8 -f lavfi -i sine=d=8 -c:v libx264 -preset ultrafast -pix_fmt yuv420p -c:a aac"
        .split(' ')
        .map(str::to_owned)
        .collect();
    args.push(yol.to_owned());
    let sonuc = run(&araclar.ffmpeg, &args, None, &Cancel::default()).unwrap();
    assert_eq!(sonuc.code, 0, "{}", sonuc.err());
    probe_media(araclar, Path::new(yol), false, &Cancel::default()).unwrap()
}

fn plan(info: &MediaInfo) -> EncodePlan {
    EncodePlan {
        mode: EncodeMode::Crf,
        crf: Some(30),
        preset: "ultrafast".into(),
        width: info.width,
        height: info.height,
        fps: info.fps,
        audio_codec: None,
        ..EncodePlan::default()
    }
}

fn istek<'a>(info: &'a MediaInfo, plan: &'a EncodePlan, start_seconds: f64) -> ClipRequest<'a> {
    ClipRequest {
        info,
        plan,
        start_seconds,
        complexity: None,
        availability: None,
        scene_seconds: None,
    }
}

#[test]
fn parca_cifti_uretilir_ve_eskisi_silinir() {
    let Ok(araclar) = Tools::locate(None) else {
        return;
    };
    let (girdi, cikti) = (Klasor::yeni("girdi"), Klasor::yeni("cikti"));
    let info = kaynak(&araclar, &girdi.yol("a.mp4"));
    let plan = plan(&info);
    let kodlayici = SegmentEncoder::in_folder(araclar.clone(), cikti.0.clone());
    let ilk = kodlayici.encode(istek(&info, &plan, 7.5)).unwrap().unwrap();
    assert!((ilk.start_seconds - (info.duration_seconds - 5.0)).abs() < 1e-9);
    assert_eq!((ilk.crf, ilk.is_approximate), (Some(30), false));
    for yol in [ilk.source(), ilk.encoded()] {
        let parca = probe_media(&araclar, yol, false, &Cancel::default()).unwrap();
        assert!((parca.duration_seconds - 5.0).abs() < 0.25, "{parca:?}");
    }
    drop(ilk);
    for baslangic in [0.0, 1.0] {
        kodlayici.encode(istek(&info, &plan, baslangic)).unwrap();
    }
    assert_eq!(cikti.adet(), 4);

    let bozuk = MediaInfo {
        file_path: girdi.yol("yok.mp4"),
        ..info.clone()
    };
    let hata = kodlayici.encode(istek(&bozuk, &plan, 0.0)).err().unwrap();
    assert!(matches!(hata, PreviewFailure::Engine(_)), "{hata}");
    assert_eq!(cikti.adet(), 4);
    drop(kodlayici);
    assert_eq!(cikti.adet(), 0);
}

#[test]
fn yeni_istek_yuruyen_parcayi_keser() {
    let Ok(araclar) = Tools::locate(None) else {
        return;
    };
    let (girdi, cikti) = (Klasor::yeni("kes"), Klasor::yeni("kesik"));
    let mut info = kaynak(&araclar, &girdi.yol("a.mp4"));
    let hizli = plan(&info);
    info.width = 1920;
    info.height = 1440;
    let agir = EncodePlan {
        codec: "libx265".into(),
        preset: "veryslow".into(),
        width: 1920,
        height: 1440,
        ..hizli.clone()
    };
    let kodlayici = SegmentEncoder::in_folder(araclar, cikti.0.clone());
    thread::scope(|scope| {
        let ilk = scope.spawn(|| kodlayici.encode(istek(&info, &agir, 0.0)).unwrap());
        while cikti.adet() == 0 {
            thread::sleep(Duration::from_millis(5));
        }
        let ikinci = kodlayici.encode(istek(&info, &hizli, 0.0)).unwrap();
        assert!(ilk.join().unwrap().is_none());
        assert!(ikinci.is_some());
    });
    assert_eq!(cikti.adet(), 2);
}

#[test]
fn yeniden_paketleme_kaynagi_korur_ve_iz_cikarir() {
    let Ok(araclar) = Tools::locate(None) else {
        return;
    };
    let klasor = Klasor::yeni("paket");
    let info = kaynak(&araclar, &klasor.yol("a.mp4"));
    let mut request = RemuxRequest {
        source: info.file_path.clone(),
        output: klasor.yol("b.mkv"),
        tracks: tracks_of(&info),
        file_title: Some("Başlık".into()),
        cover: None,
    };
    let iptal = Cancel::default();
    let sure = info.duration_seconds;
    let mut son = 0.0;
    remux::run(
        &araclar,
        &request,
        sure,
        &iptal,
        Some(&mut |p| son = p.fraction),
    )
    .unwrap();
    assert_eq!(son, 1.0);
    let yeni = probe_media(&araclar, Path::new(&request.output), false, &iptal).unwrap();
    assert_eq!(yeni.streams.len(), 2);
    assert_eq!(yeni.video_codec, info.video_codec);

    let ses = klasor.yol("ses.m4a");
    let iz = &request.tracks[1];
    remux::extract(&araclar, &info.file_path, iz, &ses, sure, &iptal, None).unwrap();
    assert!(fs::metadata(&ses).unwrap().len() > 0);
    assert_eq!(klasor.adet(), 3);

    request.output = info.file_path.clone();
    let hata = remux::run(&araclar, &request, sure, &iptal, None);
    assert!(matches!(hata, Err(RemuxRunError::SameAsSource)));
    request.output = klasor.yol("c.mkv");
    iptal.cancel();
    let hata = remux::run(&araclar, &request, sure, &iptal, None);
    assert!(matches!(
        hata,
        Err(RemuxRunError::Encode(EncodeError::Canceled))
    ));
    assert_eq!(klasor.adet(), 3);
}
