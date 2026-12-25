use serde_json::{Value, json};
use vidshrink_core::engine::retry::{MediaPacket, TrimSide, check_output, plan_trim};

#[test]
fn kirpma_plani_csharp_ile_ayni() {
    let (mut toplam, mut dolu) = (0, 0);
    for satir in include_str!("veri/kirpma.jsonl").lines() {
        let v: Value = serde_json::from_str(satir).unwrap();
        let paketler: Vec<_> = v["paketler"]
            .as_array()
            .unwrap()
            .iter()
            .map(|p| MediaPacket {
                is_video: p[0].as_bool().unwrap(),
                pts: p[1].as_f64().unwrap(),
                size: p[2].as_u64().unwrap(),
                keyframe: p[3].as_bool().unwrap(),
            })
            .collect();
        for (sira, yan) in [TrimSide::End, TrimSide::Start, TrimSide::Both]
            .into_iter()
            .enumerate()
        {
            let plan = plan_trim(
                &paketler,
                v["dosya"].as_u64().unwrap(),
                v["hedef"].as_u64().unwrap(),
                v["sure"].as_f64().unwrap(),
                yan,
                v["fazla"].as_u64().unwrap(),
            );
            let bizim = plan.map_or(Value::Null, |p| {
                json!([
                    p.start_seconds,
                    p.end_seconds,
                    p.duration_seconds,
                    p.kept_bytes
                ])
            });
            let c = &v["planlar"][sira];
            let onun = if c.is_null() {
                Value::Null
            } else {
                assert_eq!(c["side"], format!("{yan:?}"));
                json!([
                    c["startSeconds"].as_f64(),
                    c["endSeconds"].as_f64(),
                    c["durationSeconds"].as_f64(),
                    c["keptBytes"]
                ])
            };
            assert_eq!(bizim, onun, "satır {toplam} {yan:?}");
            dolu += usize::from(plan.is_some());
        }
        toplam += 1;
    }
    assert_eq!(toplam, 600);
    assert!(dolu > 300, "{dolu}");
}

#[test]
fn cikti_denetimi_sinirlari() {
    assert!(check_output(10.0, Some(9.0)).is_none());
    assert!(check_output(10.0, Some(8.99)).is_some());
    assert!(check_output(100.0, Some(95.0)).is_none());
    assert!(check_output(100.0, Some(94.9)).is_some());
    assert!(check_output(0.0, Some(1.0)).is_none());
    for okunan in [None, Some(0.0), Some(f64::NAN)] {
        assert!(check_output(0.0, okunan).unwrap().read_seconds.is_none());
    }
}
