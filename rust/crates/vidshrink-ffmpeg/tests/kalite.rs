use serde_json::{Value, json};
use std::{path::Path, time::Duration};
use vidshrink_core::{
    engine::{
        performance::{EncoderCost, RecordingImpact},
        plan::{EncoderAvailability, EncoderProbeState},
        scenes::Scene,
    },
    media::MediaInfo,
};
use vidshrink_ffmpeg::{
    performance_probe::{self as probe, ProbeBackend, Run},
    quality::{self, Band, Metric},
    tools::{Cancel, ToolError, Tools},
};

fn text(v: &Value) -> &str {
    v.as_str().unwrap()
}
fn f(v: &Value) -> f64 {
    v.as_f64().unwrap()
}
fn metric(v: &Value) -> Metric {
    match text(v) {
        "Vmaf" => Metric::Vmaf,
        "Ssim" => Metric::Ssim,
        "Psnr" => Metric::Psnr,
        name => panic!("{name}"),
    }
}

#[test]
fn csharp_metric_and_probe_helpers() {
    let mut count = 0;
    for line in include_str!("../../vidshrink-core/tests/veri/kalite.jsonl").lines() {
        let v: Value = serde_json::from_str(line).unwrap();
        let expected = &v["expected"];
        let actual = match text(&v["kind"]) {
            "output_args" => json!(
                quality::output_arguments(
                    "test.mp4",
                    "ref.mp4",
                    "zscale=w=320:h=180",
                    "format=yuv420p",
                    metric(&v["metric"]),
                    v["sub"].as_i64().unwrap() as i32
                )
                .unwrap()
            ),
            "band" => json!(format!(
                "{:?}",
                quality::band_of(metric(&v["metric"]), f(&v["score"]))
            )),
            "parse" => {
                let parsed = quality::parse_score(metric(&v["metric"]), text(&v["stderr"]));
                let want = expected.as_str().map(|score| score.parse::<f64>().unwrap());
                assert_eq!(parsed, want, "{line}");
                continue;
            }
            "pick" => {
                let chosen = quality::pick(|name| {
                    v["filters"]
                        .as_array()
                        .unwrap()
                        .iter()
                        .any(|s| text(s) == name)
                });
                json!(chosen.map(|chosen| format!("{chosen:?}")))
            }
            "subsample" => json!(quality::subsample(f(&v["duration"]), f(&v["fps"]))),
            "progress" => {
                assert_eq!(
                    quality::progress_fraction(text(&v["line"]), f(&v["duration"])),
                    expected.as_f64(),
                    "{line}"
                );
                count += 1;
                continue;
            }
            "graph" => {
                json!(quality::filter_graph(text(&v["a"]), text(&v["b"]), text(&v["filter"])).ok())
            }
            "color" => {
                let reference: MediaInfo = serde_json::from_value(v["reference"].clone()).unwrap();
                let test: MediaInfo = serde_json::from_value(v["test"].clone()).unwrap();
                assert_eq!(
                    json!(quality::color_incompatibility(&reference, &test)),
                    v["why"]
                );
                json!(quality::color_filter(&test, &reference, 320, 180))
            }
            "pool" => {
                let scores: Vec<f64> = serde_json::from_value(v["scores"].clone()).unwrap();
                let scenes: Vec<_> = v["cuts"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|end| Scene {
                        start: 0.0,
                        end: f(end),
                        bits: 0,
                        complexity: 0.0,
                    })
                    .collect();
                let pool = quality::aggregate_vmaf(&scores, f(&v["fps"]), f(&v["offset"]), &scenes)
                    .unwrap()
                    .unwrap();
                for (key, actual) in [
                    ("mean", pool.mean),
                    ("harmonic", pool.harmonic),
                    ("p10", pool.p10),
                    ("min", pool.min),
                    ("worstScene", pool.worst_scene),
                    ("worstSceneStartSeconds", pool.worst_scene_start_seconds),
                    ("worstSceneUnitSeconds", pool.worst_scene_unit_seconds),
                ] {
                    let want = f(&expected[key]);
                    assert!(
                        (actual - want).abs()
                            <= 4.0 * f64::EPSILON * actual.abs().max(want.abs()).max(1.0),
                        "{line} {key}: {actual} != {want}"
                    );
                }
                count += 1;
                continue;
            }
            "vmaf_json" => {
                let want: Option<Vec<f64>> = serde_json::from_value(expected.clone()).unwrap();
                assert_eq!(
                    quality::read_vmaf_scores(text(&v["json"])).ok(),
                    want,
                    "{line}"
                );
                count += 1;
                continue;
            }

            "subtract" => {
                let measured: EncoderCost = serde_json::from_value(v["measured"].clone()).unwrap();
                let baseline: EncoderCost = serde_json::from_value(v["baseline"].clone()).unwrap();
                let measured = probe::subtract(measured, &baseline);
                let mut actual = serde_json::to_value(&measured).unwrap();
                actual["isHardware"] = json!(measured.is_hardware());
                actual["realtimeCores"] = json!(measured.realtime_cores());
                actual["realtimeFactor"] = json!(measured.realtime_factor());
                actual["reportedCpuParallelism"] = json!(measured.reported_cpu_parallelism());
                for k in [
                    "videoMs",
                    "cpuMs",
                    "realtimeCores",
                    "realtimeFactor",
                    "reportedCpuParallelism",
                ] {
                    assert_eq!(f(&actual[k]), f(&expected[k]), "{line} {k}");
                    actual[k] = expected[k].clone();
                }
                actual
            }
            _ => continue,
        };
        assert_eq!(&actual, expected, "{line}");
        count += 1;
    }
    assert!(count > 90);
}

struct Encoders;
impl EncoderAvailability for Encoders {
    fn has_encoder(&self, name: &str) -> bool {
        matches!(name, "h264_nvenc" | "h264_qsv")
    }
    fn works_as_encoder(&self, _: &str) -> bool {
        panic!("native encoder probing is outside this test")
    }
    fn encoder_state(&self, codec: &str) -> EncoderProbeState {
        if codec == "h264_nvenc" {
            EncoderProbeState::NotWorking
        } else {
            EncoderProbeState::Working
        }
    }
}

#[derive(Default)]
struct FakeProbe {
    elapsed_ms: i64,
    args: Vec<Vec<String>>,
    cancel_stage: Option<usize>,
    exhaust_stage: Option<usize>,
}

impl ProbeBackend for FakeProbe {
    fn elapsed_ms(&self) -> i64 {
        self.elapsed_ms
    }
    fn calibrate(&mut self, _: Duration) -> f64 {
        1.0
    }
    fn execute(&mut self, args: &[String], timeout: Duration) -> Result<Run, ToolError> {
        self.args.push(args.to_vec());
        let stage = self.args.len();
        if Some(stage) == self.cancel_stage {
            return Err(ToolError::Canceled);
        }
        if Some(stage) == self.exhaust_stage {
            self.elapsed_ms += timeout.as_millis() as i64 + 1;
            return Err(ToolError::TimedOut(timeout.as_millis()));
        }
        let wall_ms = [40, 100, 340, 320, 6500][stage - 1];
        self.elapsed_ms += wall_ms;
        Ok(Run {
            succeeded: true,
            cpu_ms: 20.0,
            wall_ms,
        })
    }
    fn sample_exists(&self, _: &Path) -> bool {
        true
    }
}

#[test]
fn fake_probe_budget_cancel_and_offload() {
    let sample = Path::new("ornek.mp4");
    let mut fake = FakeProbe::default();
    let result = probe::run_with(&mut fake, &Encoders, sample, 8, 20_000);
    assert_eq!(result.impact, RecordingImpact::HardwareOffload);
    assert_eq!(result.hardware_codec, "h264_qsv");
    assert_eq!(result.software_realtime_cores, 6400.0 / 6000.0);
    assert_eq!(result.hardware_pipeline_realtime_factor, 6000.0 / 240.0);
    assert_eq!(fake.args.len(), 5);
    assert!(
        fake.args[0]
            .iter()
            .any(|s| s == "testsrc2=size=1920x1080:rate=60:duration=6")
    );
    assert_eq!(
        fake.args[1],
        [
            "-hide_banner",
            "-loglevel",
            "error",
            "-threads",
            "1",
            "-i",
            "ornek.mp4",
            "-f",
            "null",
            "-"
        ]
    );
    assert_eq!(fake.args[2].iter().filter(|s| *s == "-threads").count(), 2);
    assert!(!fake.args[3].iter().any(|s| s == "-threads"));
    assert!(
        fake.args[4]
            .windows(2)
            .any(|w| w == ["-preset", "veryfast"])
    );

    let mut canceled = FakeProbe {
        cancel_stage: Some(3),
        ..Default::default()
    };
    let result = probe::run_with(&mut canceled, &Encoders, sample, 8, 20_000);
    assert_eq!(canceled.args.len(), 3);
    assert_eq!(result.impact, RecordingImpact::Unknown);

    let mut exhausted = FakeProbe {
        exhaust_stage: Some(4),
        ..Default::default()
    };
    let result = probe::run_with(&mut exhausted, &Encoders, sample, 8, 700);
    assert_eq!(exhausted.args.len(), 4);
    assert!(result.hardware_measured() && !result.software_measured() && result.budget_exhausted());
}

#[test]
fn fake_timestamp_and_metric_outputs() {
    let json = r#"{"streams":[{"codec_type":"audio","start_time":"-0.01"},{"codec_type":"video","start_time":"0.040"},{"codec_type":"video","start_time":"0.090"}]}"#;
    assert_eq!(quality::timestamp_offset(json), 0.05);
    assert_eq!(quality::timestamp_offset("bad json"), 0.0);
    assert_eq!(
        quality::parse_xpsnr("[Parsed_xpsnr_0 @ 0] XPSNR y: 30.0 u: 36.0 v: 42.0"),
        Some(33.0)
    );
    assert_eq!(
        quality::band_of(Metric::Psnr, f64::INFINITY),
        Band::Transparent
    );
    assert!(
        quality::aggregate_vmaf(&[], 25.0, 0.0, &[])
            .unwrap()
            .is_none()
    );
    assert!(quality::aggregate_vmaf(&[f64::NAN], 25.0, 0.0, &[]).is_err());
}

#[test]
#[ignore = "requires FFmpeg and ffprobe with zscale and ssim"]
fn tiny_live_quality_and_cleanup() {
    use std::sync::{Arc, Mutex};
    use vidshrink_ffmpeg::{capabilities::Capabilities, tools};

    let Ok(tools) = Tools::locate(None) else {
        eprintln!("SKIPPED: FFmpeg unavailable");
        return;
    };
    let cancel = Cancel::default();
    let capabilities = Capabilities::load(&tools, &cancel).unwrap();
    if !capabilities.has_filter("zscale") || !capabilities.has_filter("ssim") {
        eprintln!("SKIPPED: FFmpeg lacks zscale or ssim");
        return;
    }
    let parent =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../.calisma/codex-kalite-olcumu");
    std::fs::create_dir_all(&parent).unwrap();
    let scratch = parent.join(format!("video-{}", std::process::id()));
    std::fs::create_dir(&scratch).unwrap();
    struct Cleanup(std::path::PathBuf);
    impl Drop for Cleanup {
        fn drop(&mut self) {
            let _ = std::fs::remove_file(self.0.join("sample.mkv"));
            let _ = std::fs::remove_dir(&self.0);
        }
    }
    let _cleanup = Cleanup(scratch.clone());
    let clip = scratch.join("sample.mkv");
    let args: Vec<_> = [
        "-v",
        "error",
        "-f",
        "lavfi",
        "-i",
        "testsrc2=size=160x96:rate=12:duration=1",
        "-an",
        "-threads",
        "1",
        "-c:v",
        "ffv1",
        &clip.to_string_lossy(),
    ]
    .into_iter()
    .map(str::to_owned)
    .collect();
    let generated =
        tools::run(&tools.ffmpeg, &args, Some(Duration::from_secs(5)), &cancel).unwrap();
    assert_eq!(generated.code, 0, "{}", generated.err());

    let seen = Arc::new(Mutex::new(Vec::new()));
    let updates = seen.clone();
    let output = quality::measure_output(
        &tools,
        &clip,
        &clip,
        Some(Metric::Ssim),
        &cancel,
        move |f| updates.lock().unwrap().push(f),
    )
    .unwrap()
    .unwrap();
    assert_eq!(output.band(), Band::Transparent);
    assert_eq!(output.score, 1.0);
    assert!(seen.lock().unwrap().last().is_some_and(|f| *f > 0.0));

    let meter = quality::Meter {
        tools: &tools,
        scratch: &scratch,
        cancel: &cancel,
        has_filter: &|name| capabilities.has_filter(name),
    };
    let score = meter
        .measure(&clip, &clip, quality::Window::default(), false, &[])
        .unwrap();
    assert!(score.comparable && score.ssim == Some(1.0));
    if capabilities.has_filter("libvmaf") {
        assert!(score.vmaf.is_some_and(|value| value.mean.is_finite()));
    } else {
        eprintln!("SKIPPED: FFmpeg lacks libvmaf");
    }
    assert!(!std::fs::read_dir(&scratch).unwrap().any(|entry| {
        entry
            .unwrap()
            .file_name()
            .to_string_lossy()
            .starts_with("vidshrink_vmaf_")
    }));

    let canceled = Cancel::default();
    canceled.cancel();
    assert!(
        quality::measure_output(&tools, &clip, &clip, Some(Metric::Ssim), &canceled, |_| {})
            .is_err()
    );
}
