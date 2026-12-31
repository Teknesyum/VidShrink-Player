use vidshrink_cli::{CropMode, parse, watch};
use vidshrink_core::engine::plan::{AudioCodecChoice, EncodePriority, FrameRateMode};
use vidshrink_core::media::{ChapterMark, MediaInfo};

fn words(text: &str) -> Vec<String> {
    text.split_whitespace().map(str::to_owned).collect()
}

fn error(options: &str) -> String {
    parse(&words(&format!("kucult a.mp4 {options}"))).unwrap_err()
}

#[test]
fn secenekler_plana_geciyor() {
    let request = parse(&words(
        "kucult a.mp4 --hedef 10 --crf 23,5 --on-ayar SLOW --modul 8 --suzgec crop=640:360:0:20 \
         --ses-kodek ac3 --ses-temizle --ses-normal --ses-kazanc -3 --ses-hizi 44.1 --ses-drc 2 \
         --meta-yok --altyazi-dil TUR,en --ilk-altyazi --kare-hizi 30 --oncelik dusuk --is-parcacigi 4",
    ))
    .unwrap();
    assert_eq!(request.crop, None);
    let o = request.plan_options();
    assert_eq!((o.target_mb, o.locked_crf), (10.0, Some(23.5)));
    assert_eq!(o.locked_preset.as_deref(), Some("slow"));
    assert_eq!(o.scale_modulus, 8);
    let crop = o.filters.crop.unwrap();
    assert_eq!((crop.width, crop.height, crop.x, crop.y), (640, 360, 0, 20));
    assert_eq!(o.audio_codec, AudioCodecChoice::Ac3);
    assert!(o.audio_denoise && o.audio_loudnorm && o.drop_metadata && o.first_subtitle_only);
    assert_eq!(
        (o.audio_gain_db, o.audio_drc_scale),
        (Some(-3.0), Some(2.0))
    );
    assert_eq!(o.audio_sample_rate, Some(44100));
    assert_eq!(o.subtitle_languages, ["tur", "en"]);
    assert_eq!((o.frame_rate, o.max_fps), (FrameRateMode::Peak, Some(30.0)));
    assert_eq!(
        (o.priority, o.encoder_threads),
        (EncodePriority::Low, Some(4))
    );
}

#[test]
fn varsayilan_plan_degismiyor() {
    let o = parse(&words("kucult a.mp4 --hedef 10"))
        .unwrap()
        .plan_options();
    let expected = vidshrink_core::engine::options::PlanOptions {
        target_mb: 10.0,
        codec: vidshrink_core::engine::plan::CodecPreference::Auto,
        ..Default::default()
    };
    assert_eq!(format!("{o:?}"), format!("{expected:?}"));
    let cfr = parse(&words("kucult a.mp4 --hedef 10 --cfr --fps 25")).unwrap();
    assert_eq!(cfr.plan_options().frame_rate, FrameRateMode::Constant);
}

#[test]
fn celisen_ve_bozuk_secenekler_reddediliyor() {
    for (options, reason) in [
        ("", "--hedef ya da --kalite"),
        ("--hedef 10 --kalite 80", "birlikte verilemez"),
        ("--kalite 0", "kalite 1 ile 100"),
        ("--hedef 10 --crf 64", "CRF 0 ile 63"),
        ("--hedef 10 --crf NaN", "CRF 0 ile 63"),
        ("--hedef 10 --on-ayar cokyavas", "bilinmeyen ön ayar"),
        ("--hedef 10 --modul 3", "ölçek çarpanı"),
        ("--hedef 10 --kes 40-10", "kesit değil"),
        ("--hedef 10 --bolum 3-2", "bölüm numarası"),
        ("--hedef 10 --kes 1-2 --bolum 1", "--kes ile --bolum"),
        ("--hedef 10 --suzgec yok=1", "tanınmayan süzgeç"),
        ("--hedef 10 --ses-kodek mp3", "tanınmayan ses kodeği"),
        ("--hedef 10 --ses-kazanc 21", "kazanç -20"),
        ("--hedef 10 --ses-hizi 45", "örnekleme hızı"),
        ("--hedef 10 --ses-drc 5", "DRC ölçeği"),
        ("--hedef 10 --altyazi-dil turkce", "altyazı dili"),
        (
            "--hedef 10 --cfr --pfr --fps 30",
            "--sabit-kare ile --tavan-kare",
        ),
        ("--hedef 10 --pfr", "--tavan-kare bir tavan ister"),
        ("--hedef 10 --fps 0", "kare hızı 1 ile 240"),
        ("--hedef 10 --oncelik yuksek", "öncelik normal"),
        ("--hedef 10 --is-parcacigi 65", "iş parçacığı"),
        ("--hedef 10 --kirpma-kipi yok --kirp", "kapatır"),
        ("--hedef 10 --kirpma-kipi elle", "dikdörtgen ister"),
        ("--hedef 10 --kirpma-kipi elle --kirp", "--kirp ile"),
        (
            "--hedef 10 --kirp --suzgec crop=64:64:0:0",
            "elle kırpma için",
        ),
    ] {
        let message = error(options);
        assert!(message.contains(reason), "{options}: {message}");
    }
    let elle = "kucult a.mp4 --hedef 10 --kirpma-kipi elle --suzgec crop=64:64:0:0";
    assert_eq!(parse(&words(elle)).unwrap().crop, None);
    let kip = "kucult a.mp4 --hedef 10 --kirpma-kipi otomatik";
    assert_eq!(parse(&words(kip)).unwrap().crop, Some(CropMode::Auto));
}

#[test]
fn kesit_ve_bolum_kaynaga_gore_cozuluyor() {
    let mark = |number: i32| ChapterMark {
        number,
        start_seconds: f64::from(number - 1) * 10.0,
        end_seconds: f64::from(number) * 10.0,
        title: None,
    };
    let mut info = MediaInfo {
        duration_seconds: 30.0,
        fps: 25.0,
        chapters: vec![mark(1), mark(2), mark(3)],
        ..MediaInfo::default()
    };
    let trim = |options: &str, info: &MediaInfo| {
        parse(&words(&format!("kucult a.mp4 --hedef 10 {options}")))
            .unwrap()
            .tuning
            .trim(info)
            .map(|t| t.map(|t| (t.start_seconds, t.end_seconds)))
    };
    assert_eq!(trim("", &info), Ok(None));
    assert_eq!(trim("--kes 5-12", &info), Ok(Some((5.0, 12.0))));
    assert_eq!(trim("--kes 20-", &info), Ok(Some((20.0, 30.0))));
    assert_eq!(trim("--bolum 2-3", &info), Ok(Some((10.0, 30.0))));
    assert!(
        trim("--bolum 4", &info)
            .unwrap_err()
            .contains("bölüm numarası")
    );
    info.chapters.clear();
    assert!(
        trim("--bolum 1", &info)
            .unwrap_err()
            .contains("bölüm işareti yok")
    );
}

#[test]
fn izle_yalniz_kendi_seceneklerini_aliyor() {
    let request = watch::parse(&words(
        "gelen -o giden --kalite 80 --oncelik normalin-alti --is-parcacigi 2",
    ))
    .unwrap();
    assert_eq!(request.shrink.tuning.quality, Some(80.0));
    assert_eq!(request.shrink.tuning.priority, EncodePriority::BelowNormal);
    assert_eq!(request.shrink.tuning.threads, Some(2));
    for option in [
        "--crf 20",
        "--kes 1-2",
        "--suzgec crop=2:2:0:0",
        "--meta-yok",
        "--fps 30",
    ] {
        let message =
            watch::parse(&words(&format!("gelen -o giden --hedef 5 {option}"))).unwrap_err();
        assert!(
            message.contains("izle bu seçeneği almaz"),
            "{option}: {message}"
        );
    }
}
