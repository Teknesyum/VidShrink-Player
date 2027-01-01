use vidshrink_cli::parse;
use vidshrink_cli::report::{vmaf_text, vmaf_window};
use vidshrink_core::engine::calculator;
use vidshrink_core::engine::filters::CropRect;
use vidshrink_core::engine::options::PlanOptions;
use vidshrink_core::engine::plan::EncodeMode;
use vidshrink_core::engine::trim::TrimWindow;
use vidshrink_core::media::MediaInfo;
use vidshrink_ffmpeg::quality::{QualityScore, TimestampAlignment, VmafAggregate, Window};

fn kaynak() -> MediaInfo {
    MediaInfo {
        file_path: "a.mp4".into(),
        duration_seconds: 60.0,
        width: 1920,
        height: 1080,
        fps: 30.0,
        file_size_bytes: 200 * 1024 * 1024,
        video_codec: "h264".into(),
        ..MediaInfo::default()
    }
}

fn puan(vmaf: Option<f64>, kayma: f64) -> QualityScore {
    QualityScore {
        vmaf: vmaf.map(|mean| VmafAggregate {
            mean,
            harmonic: mean,
            p10: mean,
            min: mean,
            worst_scene: mean,
            worst_scene_start_seconds: 0.0,
            worst_scene_unit_seconds: 1.0,
        }),
        xpsnr: None,
        ssim: None,
        comparable: true,
        message: None,
        color_normalization: None,
        tonemapped_reference: false,
        alignment: TimestampAlignment {
            reference_offset_seconds: kayma,
            test_offset_seconds: 0.0,
            frame_duration_seconds: 0.04,
        },
    }
}

#[test]
fn secenek_okunur_ve_varsayilan_kapali() {
    let oku = |satir: &str| {
        let kelimeler: Vec<_> = satir.split_whitespace().map(str::to_owned).collect();
        parse(&kelimeler).unwrap()
    };
    assert!(oku("kucult a.mp4 --hedef 10 --vmaf").vmaf);
    assert!(!oku("kucult a.mp4 --hedef 10").vmaf);
}

#[test]
fn yalniz_kareleri_eslesen_cikti_olculur() {
    let info = kaynak();
    let mut options = PlanOptions {
        target_mb: 50.0,
        ..PlanOptions::default()
    };
    let mut plan = calculator::build(&info, &options, None, None).unwrap().plan;
    plan.fps = info.fps;
    let tam = vmaf_window(&info, &options, &plan).unwrap();
    assert_eq!(tam.duration_seconds, Window::default().duration_seconds);
    assert_eq!(tam.reference_start_seconds, None);

    plan.fps = 15.0;
    assert!(vmaf_window(&info, &options, &plan).is_err());
    plan.fps = info.fps;

    options.trim = Some(TrimWindow {
        start_seconds: 10.0,
        end_seconds: 25.0,
    });
    let kesit = vmaf_window(&info, &options, &plan).unwrap();
    assert_eq!(kesit.reference_start_seconds, Some(10.0));
    assert_eq!(kesit.test_start_seconds, None);
    assert_eq!(kesit.duration_seconds, Some(15.0));
    plan.mode = EncodeMode::PassThrough;
    assert!(vmaf_window(&info, &options, &plan).is_err());
    options.trim = None;
    assert!(vmaf_window(&info, &options, &plan).is_ok());

    options.filters.crop = Some(CropRect {
        width: 1920,
        height: 800,
        x: 0,
        y: 140,
    });
    assert!(vmaf_window(&info, &options, &plan).is_err());
}

#[test]
fn puan_satiri() {
    assert_eq!(vmaf_text(None), "VMAF:      ölçülmedi");
    assert_eq!(vmaf_text(Some(&puan(None, 0.0))), "VMAF:      ölçülmedi");
    assert_eq!(vmaf_text(Some(&puan(Some(93.04), 0.0))), "VMAF:      93,0");
    let kaymis = vmaf_text(Some(&puan(Some(90.0), 0.08)));
    assert!(kaymis.contains("80 ms (2 kare)"), "{kaymis}");
}
