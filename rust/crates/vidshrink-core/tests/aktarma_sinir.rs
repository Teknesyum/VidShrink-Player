use vidshrink_core::edit::export::merge::{MergeMismatch, check};
use vidshrink_core::edit::export::paths::{extension, file_name};
use vidshrink_core::edit::export::{
    ExportMode, ExportPlan, ForcedFull, KEYFRAME_LEAD_NOTICE, keyframe_lead_summary,
};
use vidshrink_core::media::{ImageSequence, MediaInfo};

fn plan(requested: ExportMode, effective: ExportMode, leads: &[f64]) -> ExportPlan {
    ExportPlan {
        requested,
        effective,
        steps: Vec::new(),
        reverse_over_limit: Vec::new(),
        reverse_limit_seconds: 0.0,
        output_path: String::new(),
        work_directory: String::new(),
        motion_clips: Vec::new(),
        keyframe_leads: leads.to_vec(),
        forced_full: ForcedFull::default(),
        merge_decision: None,
        subtitle: None,
        font_families: Vec::new(),
    }
}

#[test]
fn tam_kipe_dusus_yalniz_istenmeden_olunca_bildirilir() {
    use ExportMode::{Fast, Full, Smart};
    for (istenen, olan, beklenen) in [
        (Smart, Full, true),
        (Fast, Full, true),
        (Full, Full, false),
        (Smart, Smart, false),
        (Fast, Smart, false),
    ] {
        assert_eq!(plan(istenen, olan, &[]).fell_back_to_full(), beklenen);
    }
}

#[test]
fn anahtar_kare_kaymasi_esikte_sayilir_ve_en_uzunu_verilir() {
    let esik = KEYFRAME_LEAD_NOTICE;
    let planlar = [
        plan(ExportMode::Fast, ExportMode::Fast, &[0.0, esik]),
        plan(ExportMode::Fast, ExportMode::Fast, &[]),
        plan(
            ExportMode::Fast,
            ExportMode::Fast,
            &[0.75, esik / 2.0, 0.25],
        ),
    ];
    assert_eq!(keyframe_lead_summary(&planlar), (vec![1, 2, 4], 0.75));
    assert_eq!(keyframe_lead_summary(&planlar[1..2]), (vec![], 0.0));
    assert_eq!(keyframe_lead_summary(&planlar[..1]), (vec![1], esik));
}

#[test]
fn birlestirilemeyen_kaynak_turleri_tek_tek_reddedilir() {
    let duz = MediaInfo {
        video_codec: "h264".to_owned(),
        pixel_format: Some("yuv420p".to_owned()),
        video_time_base: Some("1/90000".to_owned()),
        ..MediaInfo::default()
    };
    assert_eq!(check(&[&duz, &duz]), None);
    let ses = MediaInfo {
        is_audio_only: true,
        ..duz.clone()
    };
    let gif = MediaInfo {
        video_codec: "gif".to_owned(),
        ..duz.clone()
    };
    let dizi = MediaInfo {
        sequence: Some(ImageSequence {
            folder: String::new(),
            prefix: String::new(),
            suffix: ".png".to_owned(),
            digits: 1,
            padded: false,
            start_number: 0,
            count: 2,
            files: Vec::new(),
            skipped: 0,
        }),
        ..duz.clone()
    };
    for tur in [&ses, &gif, &dizi] {
        assert_eq!(check(&[tur, tur]), Some(MergeMismatch::Unsupported));
        assert_eq!(check(&[&duz, tur]), Some(MergeMismatch::Unsupported));
    }
}

#[test]
fn uzanti_ve_dosya_adi_sinirlari() {
    for (yol, beklenen) in [
        ("a.mp4", ".mp4"),
        ("a.b.c", ".c"),
        ("a.", ""),
        ("a", ""),
        ("k.x/a", ""),
        (r"C:\k.x\a.m", ".m"),
        (".gizli", ".gizli"),
    ] {
        assert_eq!(extension(yol), beklenen, "{yol}");
    }
    assert_eq!(file_name(r"C:\a/b.mp4"), "b.mp4");
}
