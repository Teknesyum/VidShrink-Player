use serde_json::Value;
use vidshrink_core::edit::{ClipEffects, ClipSpeed, EditClip, color_match, filters};
use vidshrink_core::engine::options::PlanOptions;
use vidshrink_core::engine::plan::EncodePlan;
use vidshrink_core::engine::quality_search::SearchError;
use vidshrink_core::engine::sampling::SampleWindow;
use vidshrink_core::media::MediaInfo;
use vidshrink_ffmpeg::color_probe;
use vidshrink_ffmpeg::quality::Meter;
use vidshrink_ffmpeg::quality_search::{Sampler, encode_args};
use vidshrink_ffmpeg::tools::{Cancel, ToolError, Tools};

#[test]
fn ornek_komutu_csharp_ile_ayni() {
    let mut count = 0;
    for line in include_str!("../../vidshrink-core/tests/veri/renk.jsonl").lines() {
        let row: Value = serde_json::from_str(line).unwrap();
        if row["tur"] != "ornek-komut" {
            continue;
        }
        let i = &row["girdi"];
        let int = |key: &str| i[key].as_i64().map(|v| v as i32);
        let info = MediaInfo {
            file_path: i["input"].as_str().unwrap().into(),
            width: 1920,
            height: 1080,
            fps: 30.0,
            ..Default::default()
        };
        let plan = EncodePlan {
            codec: "libx264".into(),
            preset: "medium".into(),
            width: int("width").unwrap(),
            height: int("height").unwrap(),
            fps: i["fps"].as_f64().unwrap(),
            crf: int("crf"),
            video_bitrate_k: 750,
            pixel_format: "yuv420p".into(),
            hdr_color_args: vec!["-colorspace".into(), "bt709".into()],
            ..Default::default()
        };
        let window = SampleWindow {
            start: i["start"].as_f64().unwrap(),
            length: i["length"].as_f64().unwrap(),
            weight: 1.0,
        };
        let actual = encode_args(
            &info,
            &plan,
            &window,
            i["output"].as_str().unwrap(),
            int("threads"),
            None,
        );
        assert_eq!(serde_json::json!(actual), row["sonuc"]);
        count += 1;
    }
    assert_eq!(count, 3);
}

#[test]
fn klip_yoklamasi_kaynak_zamanini_kullanir_ve_iptal_olur() {
    let mut clip = EditClip::new(
        300_000,
        900_000,
        ClipSpeed::from_hundredths(200).unwrap(),
        true,
    )
    .unwrap();
    clip.source = 1;
    assert!(color_probe::clip_arguments(&["a.mp4"], &clip, "").is_none());
    assert_eq!(
        color_probe::clip_arguments(&["a.mp4", "b.mp4"], &clip, "eq=contrast=1.2").unwrap(),
        color_match::probe_arguments("b.mp4", 1.25, 2.5, "eq=contrast=1.2")
    );
    let cancel = Cancel::default();
    cancel.cancel();
    let tools = Tools {
        ffmpeg: "unused".into(),
        ffprobe: "unused".into(),
    };
    assert!(matches!(
        color_probe::run(&tools, "b.mp4", 0.0, 1.0, "", &cancel),
        Err(ToolError::Canceled)
    ));
}

#[test]
fn arama_iptali_ve_olculemeyen_pencere() {
    let cancel = Cancel::default();
    let tools = Tools {
        ffmpeg: "unused".into(),
        ffprobe: "unused".into(),
    };
    let meter = Meter {
        tools: &tools,
        scratch: std::path::Path::new("."),
        cancel: &cancel,
        has_filter: &|_| false,
    };
    let info = MediaInfo {
        file_path: "unused.mp4".into(),
        duration_seconds: 120.0,
        file_size_bytes: 80_000_000,
        ..Default::default()
    };
    let options = PlanOptions::default();
    let sampler = Sampler {
        info: &info,
        options: &options,
        profile: None,
        availability: None,
        meter: &meter,
        threads: Some(2),
    };
    let missing = sampler.run(85.0, 20.0, None, |_| {}).unwrap();
    assert_eq!(missing.target_mb, 20.0);
    assert_eq!(missing.measured_quality, None);
    assert!(!missing.converged);
    cancel.cancel();
    assert!(matches!(
        sampler.run(85.0, 20.0, None, |_| {}),
        Err(SearchError::Canceled)
    ));
}

#[test]
#[ignore = "ffmpeg ister"]
fn gercek_renk_yoklamasi_ve_esleme() {
    let folder = Folder::new();
    let tools = Tools::locate(None).unwrap();
    let cancel = Cancel::default();
    let source = folder.0.join("source.mkv");
    let target = folder.0.join("target.mkv");
    make_source(&tools, &source, "null");
    make_source(&tools, &target, "eq=contrast=0.7:brightness=0.12");
    let probe = |path: &std::path::Path, effect| {
        color_probe::run(&tools, &path.to_string_lossy(), 0.0, 2.0, effect, &cancel)
            .unwrap()
            .unwrap()
    };
    let reference = probe(&source, "");
    let before = probe(&target, "");
    assert_eq!(reference.frames, 8);
    assert_eq!(before.frames, 8);
    let effects = color_match::matched(&ClipEffects::default(), &reference, &before);
    let chain = filters::color_parts(&effects, &|_, _| None).join(",");
    let after = probe(&target, &chain);
    let error = |s: color_match::ColorStats| {
        (0..3)
            .map(|c| (reference.mean[c] - s.mean[c]).abs() + (reference.std[c] - s.std[c]).abs())
            .sum::<f64>()
    };
    assert!(
        error(after) < error(before),
        "{reference:?} {before:?} {after:?}"
    );
    assert!(
        color_probe::run(
            &tools,
            &folder.0.join("absent").to_string_lossy(),
            0.0,
            1.0,
            "",
            &cancel
        )
        .unwrap()
        .is_none()
    );
}

struct Folder(std::path::PathBuf);

impl Folder {
    fn new() -> Self {
        let root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../..");
        let folder = root
            .join(".calisma/codex-renk-paylasim")
            .join(vidshrink_ffmpeg::attempts::unique_id());
        std::fs::create_dir_all(&folder).unwrap();
        Self(folder)
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn make_source(tools: &Tools, path: &std::path::Path, effect: &str) {
    let result = std::process::Command::new(&tools.ffmpeg)
        .args([
            "-v",
            "error",
            "-f",
            "lavfi",
            "-i",
            "testsrc2=s=160x120:r=24:d=2",
            "-vf",
            effect,
            "-c:v",
            "ffv1",
            "-colorspace",
            "bt709",
            "-color_primaries",
            "bt709",
            "-color_trc",
            "bt709",
            "-color_range",
            "tv",
        ])
        .arg(path)
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
}

#[test]
#[ignore = "ffmpeg, libvmaf ve zscale ister"]
fn gercek_pencere_olculur_ve_gecici_dosya_silinir() {
    use vidshrink_core::engine::plan::EncodeMode;
    use vidshrink_ffmpeg::capabilities::Capabilities;

    let folder = Folder::new();
    let tools = Tools::locate(None).unwrap();
    let cancel = Cancel::default();
    let capabilities = Capabilities::load(&tools, &cancel).unwrap();
    let source = folder.0.join("quality-source.mkv");
    make_source(&tools, &source, "null");
    let info = vidshrink_ffmpeg::probe_media(&tools, &source, false, &cancel).unwrap();
    let options = PlanOptions {
        locked_codec: Some("libx264".into()),
        locked_mode: Some(EncodeMode::Crf),
        locked_crf: Some(23.0),
        locked_preset: Some("ultrafast".into()),
        ..Default::default()
    };
    let meter = Meter {
        tools: &tools,
        scratch: &folder.0,
        cancel: &cancel,
        has_filter: &|name| capabilities.has_filter(name),
    };
    assert!(meter.is_available());
    let sampler = Sampler {
        info: &info,
        options: &options,
        profile: None,
        availability: Some(&capabilities),
        meter: &meter,
        threads: Some(2),
    };
    let score = sampler
        .sample(
            0.2,
            &[SampleWindow {
                start: 0.0,
                length: 1.5,
                weight: 2.0,
            }],
        )
        .unwrap()
        .unwrap();
    assert!((0.0..=100.0).contains(&score), "{score}");
    let result = sampler.run(score, 0.2, None, |_| {}).unwrap();
    assert!(result.measured_quality.is_some());
    assert_eq!(std::fs::read_dir(&folder.0).unwrap().count(), 1);
}
