use serde_json::{Value, json};
use vidshrink_core::engine::{
    ceiling_guard::{self, SizeSample},
    hardware_verdict::{self, EncoderProbeResult, HardwareVerdict},
    performance::{self, Context, EncoderCost},
    plan::EncodePlan,
    quality_search::{self, SearchError, SearchOptions, SearchProbe},
};

fn f(v: &Value) -> f64 {
    v.as_f64().unwrap()
}
fn int(v: &Value) -> i64 {
    v.as_i64().unwrap()
}
fn bool_of(v: &Value) -> bool {
    v.as_bool().unwrap()
}
fn string(v: &Value) -> &str {
    v.as_str().unwrap()
}

fn equal(actual: &Value, expected: &Value) {
    match (actual, expected) {
        (Value::Number(a), Value::Number(b)) if a.is_f64() || b.is_f64() => {
            let (a, b) = (a.as_f64().unwrap(), b.as_f64().unwrap());
            assert!(
                (a - b).abs() <= 4.0 * f64::EPSILON * a.abs().max(b.abs()).max(1.0),
                "{a} != {b}"
            );
        }
        (Value::Array(a), Value::Array(b)) => {
            assert_eq!(a.len(), b.len());
            for (a, b) in a.iter().zip(b) {
                equal(a, b);
            }
        }
        (Value::Object(a), Value::Object(b)) => {
            assert_eq!(a.len(), b.len(), "{a:?} != {b:?}");
            for (key, expected) in b {
                equal(&a[key], expected);
            }
        }
        _ => assert_eq!(actual, expected),
    }
}

#[test]
fn csharp_quality_decisions() {
    let mut count = 0;
    for line in include_str!("veri/kalite.jsonl").lines() {
        let v: Value = serde_json::from_str(line).unwrap();
        let actual = match string(&v["kind"]) {
            "bracket" => {
                let probes: Vec<SearchProbe> = serde_json::from_value(v["probes"].clone()).unwrap();
                json!(quality_search::bracket_next(
                    &probes,
                    |q| if q < 69.0 {
                        -1
                    } else if q > 71.0 {
                        1
                    } else {
                        0
                    },
                    |_| f(&v["scaled"])
                ))
            }
            "search" => {
                let mut values = v["values"].as_array().unwrap().iter().map(Value::as_f64);
                let mut progress = Vec::new();
                let result = quality_search::measured_search(
                    SearchOptions {
                        requested_quality: f(&v["requested"]),
                        start_mb: f(&v["start"]),
                        floor_mb: f(&v["floor"]),
                        ceiling_mb: f(&v["ceiling"]),
                        max_rounds: int(&v["limit"]) as usize,
                        tolerance: f(&v["tolerance"]),
                    },
                    |_| Ok::<_, ()>(values.next().flatten()),
                    |_| f(&v["predicted"]),
                    |_| f(&v["step"]),
                    |round| progress.push(round),
                    || false,
                )
                .unwrap();
                equal(&json!(progress), &v["progress"]);
                equal(&json!(result.deviation()), &v["deviation"]);
                json!(result)
            }
            "should" => json!(quality_search::should_run(
                bool_of(&v["enabled"]),
                bool_of(&v["drives"]),
                bool_of(&v["meter"]),
                bool_of(&v["overridden"])
            )),
            "ceiling" => {
                let codec = string(&v["codec"]);
                let plan = EncodePlan {
                    codec: codec.into(),
                    video_bitrate_k: int(&v["k"]) as i32,
                    width: 1920,
                    height: 1080,
                    fps: 24.0,
                    audio_codec: None,
                    audio_bitrate_k: 0,
                    preset: if codec == "libsvtav1" {
                        "6".into()
                    } else {
                        "slow".into()
                    },
                    ..Default::default()
                };
                let samples: Vec<_> = v["samples"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|s| SizeSample {
                        video_bitrate_k: int(&s["videoBitrateK"]) as i32,
                        actual_mb: f(&s["actualMb"]),
                        over_ceiling: bool_of(&s["overCeiling"]),
                    })
                    .collect();
                json!(ceiling_guard::plan(&plan, &samples, f(&v["ceiling"]), f(&v["duration"])).map(|p|
                    json!({"videoBitrateK": p.video_bitrate_k, "crf": p.crf, "bitrateBias": p.bitrate_bias, "peakEqualsRate": p.peak_equals_rate})))
            }
            "hardware" => {
                let probe = &v["probe"];
                let probe = EncoderProbeResult {
                    codec: string(&probe["codec"]).into(),
                    succeeded: bool_of(&probe["succeeded"]),
                    elapsed_ms: int(&probe["elapsedMs"]),
                    measured: bool_of(&probe["measured"]),
                };
                assert_eq!(format!("{:?}", probe.state()), string(&v["probe"]["state"]));
                let verdict = HardwareVerdict::decide(
                    &probe,
                    int(&v["rate"]) as i32,
                    int(&v["w"]) as i32,
                    int(&v["h"]) as i32,
                    f(&v["fps"]),
                );
                equal(&json!(verdict.headroom_ratio()), &v["headroom"]);
                let mut selected = v["prior"].as_bool();
                assert_eq!(verdict.apply_to(&mut selected), bool_of(&v["applied"]));
                assert_eq!(json!(selected), v["selected"]);
                json!(verdict)
            }
            "performance" => {
                let cost = |name: &str| {
                    serde_json::from_value::<Option<EncoderCost>>(v[name].clone()).unwrap()
                };
                let (sw, single, free) = (cost("sw"), cost("single"), cost("free"));
                let verdict = performance::evaluate(
                    sw.as_ref(),
                    single.as_ref(),
                    free.as_ref(),
                    Context {
                        logical_cores: int(&v["cores"]) as i32,
                        elapsed_ms: int(&v["elapsed"]),
                        budget_ms: int(&v["budget"]),
                        hardware_encoder_present: bool_of(&v["present"]),
                        cpu_accounting_factor: f(&v["factor"]),
                    },
                );
                assert_eq!(
                    verdict.cpu_accounting_trustworthy(),
                    bool_of(&v["cpuAccountingTrustworthy"])
                );
                assert_eq!(verdict.software_measured(), bool_of(&v["softwareMeasured"]));
                assert_eq!(verdict.hardware_measured(), bool_of(&v["hardwareMeasured"]));
                assert_eq!(verdict.budget_exhausted(), bool_of(&v["budgetExhausted"]));
                json!(verdict)
            }
            _ => continue,
        };
        equal(&actual, &v["expected"]);
        count += 1;
    }
    assert!(count > 80);
}

#[test]
fn canceled_search_does_not_sample() {
    let options = SearchOptions {
        requested_quality: 70.0,
        start_mb: 16.0,
        floor_mb: 1.0,
        ceiling_mb: 100.0,
        max_rounds: quality_search::MAX_ROUNDS,
        tolerance: quality_search::TOLERANCE_POINTS,
    };
    let result = quality_search::measured_search::<()>(
        options,
        |_| panic!("sample"),
        |_| 0.0,
        |_| 0.0,
        |_| panic!("progress"),
        || true,
    );
    assert!(matches!(result, Err(SearchError::Canceled)));
    assert!(!HardwareVerdict::not_probed().apply_to(&mut None));
    assert!(hardware_verdict::reprobe_requested(Some("1")));
    assert!(!hardware_verdict::reprobe_requested(Some("0")));
}
