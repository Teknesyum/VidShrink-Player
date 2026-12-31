use serde_json::{Value, json};
use vidshrink_core::edit::{ClipEffects, color_match, filters};
use vidshrink_core::engine::plan::EncodePlan;
use vidshrink_core::engine::retry::{self, SizeSample};
use vidshrink_core::share_targets::ShareTargetTable;

fn exact(actual: &Value, expected: &Value) -> bool {
    match (actual, expected) {
        (Value::Number(a), Value::Number(b)) if a.is_f64() || b.is_f64() => {
            a.as_f64() == b.as_f64()
        }
        (Value::Array(a), Value::Array(b)) => {
            a.len() == b.len() && a.iter().zip(b).all(|(a, b)| exact(a, b))
        }
        (Value::Object(a), Value::Object(b)) => {
            a.len() == b.len()
                && a.iter()
                    .all(|(name, value)| b.get(name).is_some_and(|v| exact(value, v)))
        }
        _ => actual == expected,
    }
}

fn sample(v: &Value) -> SizeSample {
    SizeSample {
        video_bitrate_k: v["videoBitrateK"].as_i64().unwrap() as i32,
        actual_mb: v["actualMb"].as_f64().unwrap(),
        over_ceiling: v["overCeiling"].as_bool().unwrap(),
    }
}

fn stats(v: &Value) -> color_match::ColorStats {
    color_match::ColorStats {
        mean: ["meanR", "meanG", "meanB"].map(|key| v[key].as_f64().unwrap()),
        std: ["stdR", "stdG", "stdB"].map(|key| v[key].as_f64().unwrap()),
        frames: v["frames"].as_u64().unwrap() as u32,
    }
}

#[test]
fn renk_doygunluk_ve_paylasim_csharp_ile_ayni() {
    let mut count = 0;
    for (index, line) in include_str!("veri/renk.jsonl").lines().enumerate() {
        let row: Value = serde_json::from_str(line).unwrap();
        let i = &row["girdi"];
        let integer = |key: &str| i[key].as_i64().map(|v| v as i32);
        let float = |key: &str| i[key].as_f64().unwrap();
        let text = |key: &str| i[key].as_str().unwrap();
        let actual = match row["tur"].as_str().unwrap() {
            "taban" => {
                let earlier: Vec<_> = i["earlier"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(sample)
                    .collect();
                json!(retry::floor_reference(&earlier, &sample(&i["later"])).map(|s| json!({
                    "videoBitrateK": s.video_bitrate_k, "actualMb": s.actual_mb, "overCeiling": s.over_ceiling
                })))
            }
            "verim" => json!(retry::yield_is_dead(i["value"].as_f64())),
            "bit" => json!(retry::under_band_bitrate_k(
                integer("current").unwrap(),
                integer("high"),
                integer("budget").unwrap()
            )),
            "yerlesim" => {
                let plan = EncodePlan {
                    codec: "libsvtav1".into(),
                    width: integer("width").unwrap(),
                    height: integer("height").unwrap(),
                    layout_step_min_height: integer("minHeight"),
                    fps: 24.0,
                    audio_bitrate_k: integer("audio").unwrap(),
                    audio_codec: i["audioCodec"].as_str().map(str::to_owned),
                    video_bitrate_k: 98,
                    ..EncodePlan::default()
                };
                let later = SizeSample {
                    video_bitrate_k: 29,
                    actual_mb: 1.0,
                    over_ceiling: true,
                };
                json!(retry::step_layout_down(&plan, &later, 0.45).map(|r| json!({
                    "width":r.width, "height":r.height, "videoBitrateK":r.video_bitrate_k, "audioBitrateK":r.audio_bitrate_k
                })))
            }
            "renk-komut" => json!(color_match::probe_arguments(
                text("input"),
                float("start"),
                float("length"),
                text("chain")
            )),
            "renk-istatistik" => json!(
                color_match::parse(text("log"))
                    .map(|s| json!({"mean": s.mean, "std": s.std, "frames": s.frames}))
            ),
            "renk-seviye" => {
                let l = color_match::levels(float("gain"), float("lift"));
                json!([l.in_min, l.in_max, l.out_min, l.out_max])
            }
            "renk-esleme" => {
                let e = ClipEffects {
                    contrast: 1.2,
                    ..ClipEffects::default()
                };
                let e = color_match::matched(&e, &stats(&i["reference"]), &stats(&i["source"]));
                json!({"gain": e.match_gain, "lift": e.match_lift, "chain": filters::color_parts(&e, &|_, _| None).join(",")})
            }
            "paylasim" => {
                let table = ShareTargetTable::parse_or_fallback(i["json"].as_str());
                let m = table.find(text("find"));
                let bytes = i["bytes"].as_i64().unwrap();
                json!({
                    "version":table.version, "defaultId":table.default_target().map(|t| &t.id),
                    "accepting":table.accepting(bytes).map(|t| &t.id).collect::<Vec<_>>(),
                    "smallest":table.smallest_accepting(bytes, i["exclude"].as_str()).map(|t| &t.id),
                    "found":m.map(|t| &t.id), "name":m.map(|t| &t.display_name),
                    "days":m.map(|t| &t.retention_days), "defaultDays":m.and_then(|t| t.default_retention_days),
                    "hours":m.and_then(|t| t.fixed_retention_hours), "fixedRetention":m.map(|t| t.has_fixed_retention()),
                    "delete":m.map(|t| t.can_delete), "browser":m.map(|t| t.plays_in_browser),
                    "upload":m.and_then(|t| t.endpoint("Upload")), "lower":m.and_then(|t| t.endpoint("upload")),
                    "remove":m.and_then(|t| t.endpoint("remove"))
                })
            }
            "ornek-komut" => continue,
            kind => panic!("{kind}"),
        };
        assert!(
            exact(&actual, &row["sonuc"]),
            "satır {} ({}): {actual} != {}",
            index + 1,
            row["tur"],
            row["sonuc"]
        );
        count += 1;
    }
    assert_eq!(count, 45);
}

#[test]
fn bozuk_paylasim_tablosu_adressiz_yedege_doner() {
    for input in [
        Some("{"),
        Some(r#"{"targets":[{"maxBytes":"10"}]}"#),
        Some("[]"),
    ] {
        assert_eq!(
            ShareTargetTable::parse_or_fallback(input),
            ShareTargetTable::fallback()
        );
    }
    assert!(
        ShareTargetTable::fallback()
            .targets
            .iter()
            .all(|t| t.endpoints.is_empty())
    );
}

#[test]
fn ses_tabani_kopyalanan_izleri_ve_yan_akis_butcesini_korur() {
    use vidshrink_core::engine::calculator::video_budget_k;
    use vidshrink_core::engine::streams::{
        AudioTrack, OutputContainer, StreamPlan, StreamRequest, TrackAction,
    };

    let copied = AudioTrack {
        map: "0:2".into(),
        action: TrackAction::Copy,
        codec: "ac3".into(),
        bitrate_k: 192,
        channels: None,
        language: Some("tur".into()),
        title: None,
        filter: None,
        sample_rate: None,
        drc_scale: None,
        input_path: None,
    };
    let encoded = AudioTrack {
        map: "0:1".into(),
        action: TrackAction::Encode,
        codec: "aac".into(),
        bitrate_k: 128,
        channels: Some(2),
        language: Some("eng".into()),
        ..copied.clone()
    };
    let streams = StreamPlan {
        container: OutputContainer::Mkv,
        video_map: "0:0".into(),
        audio: vec![encoded, copied.clone()],
        subtitles: vec![],
        attachments: vec![],
        notes: vec![],
        side_k: 320.0,
        request: StreamRequest {
            keep_all_tracks: true,
            ..Default::default()
        },
        cover_map: None,
        cover_attachment: None,
    };
    let plan = EncodePlan {
        layout_step_min_height: None,
        audio_codec: Some("aac".into()),
        audio_bitrate_k: 128,
        streams: Some(streams),
        ..Default::default()
    };
    let sample = SizeSample {
        video_bitrate_k: 29,
        actual_mb: 1.0,
        over_ceiling: true,
    };
    let stepped = retry::step_layout_down(&plan, &sample, 0.1).unwrap();
    assert_eq!(stepped.non_video_k(), 256.0);
    let stepped_streams = stepped.streams.unwrap();
    assert_eq!(stepped_streams.audio[1], copied);
    assert!(
        stepped_streams
            .output_arguments(false)
            .contains(&"64k".into())
    );
    assert!(
        plan.streams
            .as_ref()
            .unwrap()
            .output_arguments(false)
            .contains(&"128k".into())
    );

    let mut streams = plan.streams.unwrap();
    streams.audio.clear();
    streams.side_k = 200.0;
    let mut plan = EncodePlan {
        video_bitrate_k: video_budget_k(0.5, 200, 10.0),
        audio_codec: None,
        audio_bitrate_k: 0,
        streams: Some(streams),
        ..Default::default()
    };
    assert!(retry::step_dead_yield(&plan, 0.012, 0.5, 10.0, &[]).is_none());
    plan.streams = None;
    assert!(retry::step_dead_yield(&plan, 0.012, 0.5, 10.0, &[]).is_some());
    assert!(retry::fill_is_saturated(0.033, 1.0));
    assert!(!retry::fill_is_saturated(0.5, 1.0));
}
