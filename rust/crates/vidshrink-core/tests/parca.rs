mod ortak;

use std::collections::HashMap;

use ortak::{Yetenek, farklari_yaz};
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use vidshrink_core::MediaInfo;
use vidshrink_core::engine::ai_plan;
use vidshrink_core::engine::arguments::BuildContext;
use vidshrink_core::engine::calculator;
use vidshrink_core::engine::codec::{self, HostPlatform};
use vidshrink_core::engine::complexity::ComplexityProfile;
use vidshrink_core::engine::options::PlanOptions;
use vidshrink_core::engine::plan::{EncodeMode, EncodePlan};
use vidshrink_core::engine::preview::{self, PreviewQuality, PreviewRequest};

struct Ortam {
    kaynaklar: HashMap<String, MediaInfo>,
    secenekler: HashMap<String, PlanOptions>,
    yetenekler: HashMap<String, Yetenek>,
    profiller: HashMap<String, ComplexityProfile>,
}

fn oku(yol: &str) -> impl Iterator<Item = Value> {
    let metin = std::fs::read_to_string(format!("tests/veri/{yol}.jsonl")).unwrap();
    metin
        .lines()
        .map(|satir| serde_json::from_str(satir).unwrap())
        .collect::<Vec<Value>>()
        .into_iter()
}

fn ortam() -> Ortam {
    fn al<T: DeserializeOwned>(satirlar: &[Value], tur: &str, alan: &str) -> HashMap<String, T> {
        satirlar
            .iter()
            .filter(|v| v["tur"] == tur)
            .map(|v| {
                let deger = serde_json::from_value(v[alan].clone()).unwrap();
                (v["ad"].as_str().unwrap().to_owned(), deger)
            })
            .collect()
    }
    let satirlar: Vec<Value> = std::fs::read_to_string("tests/veri/genis.jsonl")
        .unwrap()
        .lines()
        .take(200)
        .map(|satir| serde_json::from_str(satir).unwrap())
        .collect();
    let yetenekler = satirlar
        .iter()
        .filter(|v| v["tur"] == "yetenek")
        .map(|v| {
            let yetenek = Yetenek {
                kodekler: serde_json::from_value(v["kodekler"].clone()).unwrap(),
                secenekler: v["secenekler"].as_bool().unwrap(),
                hdr10: v["hdr10"].as_str().map(str::to_owned),
            };
            (v["ad"].as_str().unwrap().to_owned(), yetenek)
        })
        .collect();
    Ortam {
        kaynaklar: al(&satirlar, "kaynak", "bilgi"),
        secenekler: al(&satirlar, "secenek", "secenek"),
        profiller: al(&satirlar, "profil", "profil"),
        yetenekler,
    }
}

fn ad<'a>(v: &'a Value, alan: &str) -> &'a str {
    v[alan].as_str().unwrap()
}

fn bitir(adet: usize, beklenen: usize, farklar: Vec<(String, String)>) {
    assert_eq!(adet, beklenen);
    let ornek: Vec<_> = farklar.iter().take(12).map(|(_, f)| f.as_str()).collect();
    assert!(
        farklar.is_empty(),
        "{} fark\n{}",
        farklar.len(),
        ornek.join("\n")
    );
}

#[test]
fn onizleme_parcasi_csharp_ile_ayni() {
    let o = ortam();
    let mut farklar = Vec::new();
    let mut adet = 0;
    for v in oku("parca") {
        adet += 1;
        let info = &o.kaynaklar[ad(&v, "kaynak")];
        let options = o.secenekler[ad(&v, "secenek")].with_target(v["hedef"].as_f64().unwrap());
        if options
            .locked_codec
            .as_deref()
            .is_some_and(|k| !codec::is_offered_on(k, HostPlatform::current()))
        {
            continue;
        }
        let yetenek = &o.yetenekler[ad(&v, "yetenek")];
        let complexity = v["profil"].as_str().map(|p| &o.profiller[p]);
        let plan = calculator::build(info, &options, complexity, Some(yetenek))
            .unwrap()
            .plan;
        let request = PreviewRequest {
            start_seconds: v["baslangic"].as_f64().unwrap(),
            duration_seconds: v["istek"].as_f64(),
            complexity,
        };
        let context = BuildContext {
            availability: Some(yetenek),
            scene_seconds: None,
            null_sink: "NUL",
        };
        let gelen = match preview::segment(info, &plan, request, "parca.mp4", context) {
            Err(_) => json!({ "hata": true }),
            Ok(s) => json!({
                "tur": match s.quality {
                    PreviewQuality::Exact(_) => "Kesin",
                    PreviewQuality::Approximate(_) => "Yaklasik",
                    PreviewQuality::Unsupported => "Desteklenmiyor",
                    PreviewQuality::Copy => "Kopya",
                },
                "crf": s.quality.crf(),
                "planCrf": s.plan.crf,
                "sure": s.duration_seconds,
                "kisaldi": s.was_clamped(),
                "tekGecis": s.dropped_second_pass,
                "yaklasik": s.is_approximate(),
                "komut": s.arguments,
            }),
        };
        let baslik = format!("{} {} {}", v["kaynak"], v["secenek"], v["baslangic"]);
        farklari_yaz(&baslik, &gelen, &v["sonuc"], &mut farklar);
    }
    bitir(adet, 850, farklar);
}

fn plan_alanlari(plan: &EncodePlan, reason: &str) -> Value {
    json!({
        "codec": plan.codec,
        "mode": if plan.mode == EncodeMode::Crf { "crf" } else { "2pass" },
        "videoBitrateK": plan.video_bitrate_k,
        "crf": plan.crf,
        "audioCodec": plan.audio_codec,
        "audioBitrateK": plan.audio_bitrate_k,
        "audioChannels": plan.audio_channels,
        "width": plan.width,
        "height": plan.height,
        "fps": plan.fps,
        "preset": plan.preset,
        "tune": plan.tune,
        "pixelFormat": plan.pixel_format,
        "extraArgs": plan.extra_args,
        "reason": reason,
    })
}

#[test]
fn yapay_zeka_plani_csharp_ile_ayni() {
    const BOZUK: &str = "JSON could not be parsed: ";
    let o = ortam();
    let mut farklar = Vec::new();
    let mut adet = 0;
    let mut onceki: Option<(String, EncodePlan)> = None;
    for v in oku("yapayzeka") {
        adet += 1;
        let kaynak = ad(&v, "kaynak");
        let info = &o.kaynaklar[kaynak];
        let options = o.secenekler[ad(&v, "secenek")].with_target(v["hedef"].as_f64().unwrap());
        if v["tur"] == "ayristir" {
            let r = ai_plan::parse_on(ad(&v, "metin"), info, &options, HostPlatform::Windows);
            let hatalar: Vec<_> = r
                .errors
                .iter()
                .map(|e| if e.starts_with(BOZUK) { BOZUK } else { e })
                .collect();
            let gelen = json!({
                "plan": r.plan.as_ref().map(|p| plan_alanlari(p, &r.reason)),
                "hatalar": hatalar,
                "uyarilar": r.warnings,
            });
            let baslik = format!("{kaynak} {}", v["metin"]);
            let mut beklenen = v["sonuc"].clone();
            if beklenen["plan"].is_object() && beklenen["plan"]["reason"].is_null() {
                beklenen["plan"]["reason"] = json!("");
            }
            farklari_yaz(&baslik, &gelen, &beklenen, &mut farklar);
            continue;
        }
        let plan = calculator::build(info, &options, None, Some(&o.yetenekler["hepsi"]))
            .unwrap()
            .plan;
        let once = onceki
            .take()
            .filter(|(k, _)| k == kaynak)
            .map_or_else(EncodePlan::default, |(_, p)| p);
        let gelen = json!({
            "metin": ai_plan::prompt(info, &options, &plan),
            "fark": ai_plan::differences(&once, &plan),
        });
        for alan in ["metin", "fark"] {
            farklari_yaz(kaynak, &gelen[alan], &v[alan], &mut farklar);
        }
        onceki = Some((kaynak.to_owned(), plan));
    }
    bitir(adet, 748, farklar);
}
