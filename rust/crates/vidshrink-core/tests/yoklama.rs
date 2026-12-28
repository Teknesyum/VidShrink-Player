use std::collections::BTreeMap;

use serde_json::{Value, json};
use vidshrink_core::engine::complexity::ComplexityProfile;
use vidshrink_core::engine::filters::CropRect;
use vidshrink_core::engine::plan::EncodePlan;
use vidshrink_core::engine::sampling::{PacketSample, Sample, SampleWindow, SamplingPlan};
use vidshrink_core::engine::scenes::{ProbeFrame, Scene, SceneScore};
use vidshrink_core::engine::strategy::SpeedMode;
use vidshrink_core::engine::{calibration, crop, sampling, scenes};
use vidshrink_core::media::MediaInfo;

fn f(v: &Value) -> f64 {
    v.as_f64().unwrap()
}

fn sayilar(v: &Value) -> Vec<f64> {
    v.as_array().unwrap().iter().map(f).collect()
}

fn ikililer(v: &Value) -> Vec<(f64, f64)> {
    let list = v.as_array().unwrap().iter();
    list.map(|p| (f(&p[0]), f(&p[1]))).collect()
}

fn pencereler(v: &Value) -> Vec<SampleWindow> {
    let list = v.as_array().unwrap().iter();
    list.map(|p| SampleWindow {
        start: f(&p[0]),
        length: f(&p[1]),
        weight: f(&p[2]),
    })
    .collect()
}

fn pencere_yaz(list: &[SampleWindow]) -> Value {
    json!(
        list.iter()
            .map(|w| [w.start, w.length, w.weight])
            .collect::<Vec<_>>()
    )
}

fn ornekler(v: &Value) -> Vec<Sample> {
    let list = v.as_array().unwrap().iter();
    list.map(|p| Sample {
        bytes: p[0].as_i64().unwrap(),
        frames: p[1].as_i64().unwrap(),
    })
    .collect()
}

fn paketler(v: &Value) -> Vec<PacketSample> {
    ikililer(v)
        .into_iter()
        .map(|(pts_seconds, size)| PacketSample {
            pts_seconds,
            size: size as i64,
        })
        .collect()
}

fn hiz(v: &Value) -> SpeedMode {
    match v.as_str().unwrap() {
        "Fast" => SpeedMode::Fast,
        "Quality" => SpeedMode::Quality,
        other => panic!("bilinmeyen hız {other}"),
    }
}

fn ayni(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => x.as_f64() == y.as_f64(),
        (Value::Array(x), Value::Array(y)) => {
            x.len() == y.len() && x.iter().zip(y).all(|(p, q)| ayni(p, q))
        }
        (Value::Object(x), Value::Object(y)) => {
            x.len() == y.len() && x.iter().all(|(k, p)| y.get(k).is_some_and(|q| ayni(p, q)))
        }
        _ => a == b,
    }
}

fn karsilastir(veri: &str, beklenen: &[(&str, usize)], hesapla: impl Fn(&Value) -> Value) {
    let mut sayim: BTreeMap<String, usize> = BTreeMap::new();
    let mut farklar = Vec::new();
    for (no, satir) in veri.trim_start_matches('\u{feff}').lines().enumerate() {
        let row: Value = serde_json::from_str(satir).unwrap();
        let tur = row["tur"].as_str().unwrap().to_owned();
        for (alan, deger) in hesapla(&row).as_object().unwrap() {
            let hedef = row
                .get(alan)
                .unwrap_or_else(|| panic!("{tur} satırında {alan} yok"));
            if tur == "gunluk" && alan == "video" && hedef.is_null() {
                continue;
            }
            if !ayni(deger, hedef) {
                farklar.push(format!(
                    "{} {tur}.{alan}\n  rust {deger}\n  c#   {hedef}",
                    no + 1
                ));
            }
        }
        *sayim.entry(tur).or_default() += 1;
    }
    let ilkler: Vec<&str> = farklar.iter().take(8).map(String::as_str).collect();
    assert!(
        farklar.is_empty(),
        "{} fark\n{}",
        farklar.len(),
        ilkler.join("\n")
    );
    let beklenen: BTreeMap<String, usize> = beklenen
        .iter()
        .map(|(k, n)| ((*k).to_owned(), *n))
        .collect();
    assert_eq!(sayim, beklenen);
}

#[test]
fn ornekleme_csharp_ile_ayni() {
    let beklenen = [
        ("sure", 500),
        ("plan", 500),
        ("bppf", 500),
        ("tarama", 500),
        ("paket", 125),
        ("paketMetni", 5),
        ("vstats", 8),
        ("gunluk", 13),
        ("komut", 6),
    ];
    karsilastir(include_str!("veri/pencere.jsonl"), &beklenen, |r| {
        match r["tur"].as_str().unwrap() {
            "sure" => {
                let d = f(&r["sure"]);
                json!({
                    "pencereler": sampling::windows(d),
                    "tarama": sampling::scan_points(d),
                    "taramaPencere": sampling::window_scan_points(d),
                    "araliklar": sampling::packet_intervals(d),
                })
            }
            "plan" => {
                let plan = match r["plan"].as_str().unwrap() {
                    "Fixed" => SamplingPlan::Fixed,
                    "Profile" => SamplingPlan::Profile,
                    "Scene" => SamplingPlan::Scene,
                    other => panic!("bilinmeyen plan {other}"),
                };
                let (d, boy) = (f(&r["sure"]), f(&r["pencereBoyu"]));
                let bitler = sayilar(&r["bitler"]);
                let adet = r["adet"].as_u64().unwrap() as usize;
                let duzensizlik = sampling::heterogeneity(&bitler);
                let w = sampling::plan_windows(
                    plan,
                    d,
                    Some(&bitler),
                    &sayilar(&r["kesimler"]),
                    adet,
                    boy,
                );
                json!({
                    "duzensizlik": duzensizlik,
                    "sayi": sampling::plan_window_count(d, duzensizlik, boy),
                    "pencereler": pencere_yaz(&w),
                    "sapma": sampling::plan_bias(&w, &bitler),
                })
            }
            "bppf" => json!({ "deger": sampling::weighted_bppf(
                &pencereler(&r["pencereler"]),
                &ornekler(&r["ornekler"]),
                r["en"].as_i64().unwrap() as i32,
                r["boy"].as_i64().unwrap() as i32,
            ) }),
            "tarama" => {
                let d = f(&r["sure"]);
                json!({ "deger": sampling::scan_bias(
                    &sampling::scan_points(d),
                    &sampling::window_scan_points(d),
                    &ornekler(&r["ornekler"]),
                    d,
                ) })
            }
            "paket" => {
                let d = f(&r["sure"]);
                let p = paketler(&r["paketler"]);
                json!({
                    "profil": sampling::second_profile(&p, d),
                    "tam": sampling::window_bias(&p, d, &[]),
                    "aralikli": sampling::window_bias(&p, d, &sampling::packet_intervals(d)),
                })
            }
            "paketMetni" => {
                let p = sampling::parse_packets(r["metin"].as_str().unwrap());
                let p: Vec<(f64, i64)> = p
                    .iter()
                    .filter(|p| p.pts_seconds.is_finite())
                    .map(|p| (p.pts_seconds, p.size))
                    .collect();
                json!({ "paketler": p })
            }
            "vstats" => {
                let s = sampling::parse_vstats(r["metin"].as_str().unwrap(), f(&r["isinma"]));
                json!({ "bayt": s.bytes, "kare": s.frames })
            }
            "gunluk" => {
                let m = r["metin"].as_str().unwrap();
                json!({
                    "kare": sampling::parse_frames(m),
                    "parlaklik": sampling::parse_mean_luma(m),
                    "kalibreKare": sampling::parse_frames(m),
                    "video": calibration::parse_video_bytes(m),
                })
            }
            _ => {
                let (k, bas, boy) = (r["kaynak"].as_str().unwrap(), f(&r["bas"]), f(&r["boy"]));
                let h = hiz(&r["hiz"]);
                let yarim = (960, 540);
                json!({
                    "sade": sampling::sample_args(k, bas, boy, None, "medium", h, "h.mkv"),
                    "suzgecli": sampling::sample_args(
                        k, bas, boy, Some("scale=960:540"), "veryfast", h, "h.mkv"),
                    "bolunmus": sampling::split_args(k, bas, yarim, "medium", h, "t.mkv", "y.mkv"),
                    "parlaklik": sampling::luma_args(k, bas, boy),
                })
            }
        }
    });
}

#[test]
fn sahne_haritasi_csharp_ile_ayni() {
    let beklenen = [
        ("harita", 120),
        ("puan", 3),
        ("istatistik", 3),
        ("komut", 1),
    ];
    karsilastir(
        include_str!("veri/sahne.jsonl"),
        &beklenen,
        |r| match r["tur"].as_str().unwrap() {
            "harita" => {
                let adaylar: Vec<SceneScore> = ikililer(&r["adaylar"])
                    .into_iter()
                    .map(|(time, score)| SceneScore { time, score })
                    .collect();
                let kareler: Vec<ProbeFrame> = ikililer(&r["kareler"])
                    .into_iter()
                    .map(|(time, size)| ProbeFrame {
                        time,
                        size: size as i64,
                    })
                    .collect();
                let harita = scenes::build_map(f(&r["sure"]), &adaylar, &kareler);
                json!({ "sahneler": harita.map(|h| h
                    .iter()
                    .map(|s| (s.start, s.end, s.bits, s.complexity))
                    .collect::<Vec<_>>()) })
            }
            "puan" => {
                let s = scenes::parse_scores(r["metin"].as_str().unwrap());
                json!({ "sonuc": s.iter().map(|s| (s.time, s.score)).collect::<Vec<_>>() })
            }
            "istatistik" => {
                let s = scenes::parse_frame_stats(r["metin"].as_str().unwrap());
                json!({ "sonuc": s.iter().map(|s| (s.time, s.size)).collect::<Vec<_>>() })
            }
            _ => json!({ "args": scenes::scan_args("C:\\a b\\k.mp4", "C:\\t\\v.log") }),
        },
    );
}

#[test]
fn siyah_kenar_csharp_ile_ayni() {
    let beklenen = [("karar", 500), ("zaman", 60), ("metin", 5), ("komut", 3)];
    karsilastir(
        include_str!("veri/siyahkenar.jsonl"),
        &beklenen,
        |r| match r["tur"].as_str().unwrap() {
            "karar" => {
                let ornekler: Vec<CropRect> =
                    serde_json::from_value(r["ornekler"].clone()).unwrap();
                let en = r["en"].as_i64().unwrap() as i32;
                let boy = r["boy"].as_i64().unwrap() as i32;
                json!({
                    "karar": crop::decide(&ornekler, en, boy),
                    "temkinli": crop::decide_conservative(&ornekler, en, boy),
                })
            }
            "zaman" => json!({ "zamanlar": crop::sample_times(f(&r["sure"])) }),
            "metin" => json!({ "sonuc": crop::parse_last(r["metin"].as_str().unwrap()) }),
            _ => json!({ "args": crop::sample_args("C:\\a b\\k.mp4", f(&r["saniye"])) }),
        },
    );
}

#[test]
fn kalibrasyon_csharp_ile_ayni() {
    let beklenen = [
        ("pencere", 400),
        ("kalite", 78),
        ("suzgec", 30),
        ("capa", 216),
    ];
    karsilastir(
        include_str!("veri/kalibrasyon.jsonl"),
        &beklenen,
        |r| match r["tur"].as_str().unwrap() {
            "pencere" => {
                let harita: Option<Vec<Scene>> = r["sahneler"].as_array().map(|list| {
                    list.iter()
                        .map(|s| Scene {
                            start: f(&s[0]),
                            end: f(&s[1]),
                            bits: s[2].as_i64().unwrap(),
                            complexity: 0.0,
                        })
                        .collect()
                });
                let w = calibration::windows(f(&r["sure"]), hiz(&r["hiz"]), harita.as_deref());
                let kirpma: Vec<_> = w.iter().map(calibration::trim_args).collect();
                json!({ "pencereler": pencere_yaz(&w), "kirpma": kirpma })
            }
            "kalite" => {
                json!({ "args": calibration::quality_args(r["kodek"].as_str().unwrap(), f(&r["q"])) })
            }
            "capa" => {
                let info = MediaInfo {
                    width: 1920,
                    height: 1080,
                    fps: 60.0,
                    duration_seconds: 60.0,
                    ..MediaInfo::default()
                };
                let draft = EncodePlan {
                    codec: r["kodek"].as_str().unwrap().to_owned(),
                    crf: r["crf"].as_i64().map(|v| v as i32),
                    video_bitrate_k: r["bitHizi"].as_i64().unwrap() as i32,
                    width: 1280,
                    height: 720,
                    fps: 30.0,
                    ..EncodePlan::default()
                };
                let profile = ComplexityProfile::new(f(&r["referans"]), true);
                let c = calibration::prepare(&info, &draft, &profile, SpeedMode::Quality, None);
                json!({ "uclar": c.map(|c| [c.low_crf, c.high_crf]) })
            }
            _ => {
                let info = MediaInfo {
                    width: 1920,
                    height: 1080,
                    fps: 60.0,
                    duration_seconds: 60.0,
                    ..MediaInfo::default()
                };
                let draft = EncodePlan {
                    width: r["en"].as_i64().unwrap() as i32,
                    height: r["boy"].as_i64().unwrap() as i32,
                    fps: f(&r["fps"]),
                    hdr_video_filter: r["hdr"].as_str().map(str::to_owned),
                    ..EncodePlan::default()
                };
                json!({ "sonuc": calibration::filter(&info, &draft) })
            }
        },
    );
}
