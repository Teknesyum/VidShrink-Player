use std::collections::{BTreeMap, HashMap};

use serde_json::{Value, json};
use vidshrink_core::engine::arguments::{self, BuildContext, Pass};
use vidshrink_core::engine::calculator;
use vidshrink_core::engine::codec::{self, HostPlatform};
use vidshrink_core::engine::complexity::ComplexityProfile;
use vidshrink_core::engine::options::PlanOptions;
use vidshrink_core::engine::plan::{
    EncodeMode, EncodePlan, EncoderAvailability, EncoderProbeState,
};
use vidshrink_core::engine::streams::OutputContainer;
use vidshrink_core::media::MediaInfo;

struct Yetenek {
    kodekler: Vec<String>,
    secenekler: bool,
    hdr10: Option<String>,
}

impl EncoderAvailability for Yetenek {
    fn has_encoder(&self, name: &str) -> bool {
        self.kodekler.iter().any(|k| k.eq_ignore_ascii_case(name))
    }

    fn works_as_encoder(&self, codec: &str) -> bool {
        self.has_encoder(codec)
    }

    fn encoder_state(&self, codec: &str) -> EncoderProbeState {
        if self.has_encoder(codec) {
            EncoderProbeState::Working
        } else {
            EncoderProbeState::NotWorking
        }
    }

    fn supports_encoder_option(&self, _: &str, _: &str, _: &str) -> bool {
        self.secenekler
    }

    fn hdr10_pixel_format(&self, codec: &str) -> Option<String> {
        self.hdr10.clone().filter(|_| self.has_encoder(codec))
    }
}

fn ayni(gelen: &Value, beklenen: &Value) -> bool {
    match (gelen, beklenen) {
        (Value::Number(a), Value::Number(b)) => {
            let (a, b) = (a.as_f64().unwrap(), b.as_f64().unwrap());
            a == b || cfg!(not(windows)) && (a - b).abs() <= 1e-9 * b.abs().max(1.0)
        }
        (Value::Array(a), Value::Array(b)) => {
            a.len() == b.len() && a.iter().zip(b).all(|(a, b)| ayni(a, b))
        }
        (Value::Object(a), Value::Object(b)) => {
            a.len() == b.len() && a.iter().all(|(k, a)| b.get(k).is_some_and(|b| ayni(a, b)))
        }
        _ => gelen == beklenen,
    }
}

fn notlar(plan: &EncodePlan) -> Vec<Value> {
    plan.reason_codes
        .iter()
        .map(|n| {
            let mut alanlar = json!({
                "width": n.width,
                "height": n.height,
                "fps": n.fps,
                "scalePercent": n.scale_percent,
                "crf": n.crf,
                "budgetCrf": n.budget_crf,
                "mb": n.mb,
                "targetMb": n.target_mb,
                "audioMb": n.audio_mb,
                "factor": n.factor,
                "score": n.score,
                "bppf": n.bppf,
                "detailExponent": n.detail_exponent,
                "requestedCodec": n.requested_codec,
                "fallbackCodec": n.fallback_codec,
                "bandLowerMb": n.band_lower_mb,
                "manualOverrideValue": n.manual_override_value,
                "engineWouldHaveChosen": n.engine_would_have_chosen,
            });
            let alan = alanlar.as_object_mut().unwrap();
            alan.retain(|_, v| !v.is_null() && v.as_f64() != Some(0.0));
            alan.insert("code".into(), format!("{:?}", n.code).into());
            alan.insert(
                "fallbackCause".into(),
                format!("{:?}", n.fallback_cause).into(),
            );
            alanlar
        })
        .collect()
}

fn hesapla(
    info: &MediaInfo,
    options: &PlanOptions,
    profil: Option<&ComplexityProfile>,
    yetenek: &Yetenek,
) -> Value {
    let Ok(sonuc) = calculator::build(info, options, profil, Some(yetenek)) else {
        return json!({ "hata": true });
    };
    let plan = &sonuc.plan;
    let cikti = match options.delivered_container {
        Some(OutputContainer::Mkv) => "cikti.mkv",
        Some(OutputContainer::WebM) => "cikti.webm",
        Some(OutputContainer::Mov) => "cikti.mov",
        _ => "cikti.mp4",
    };
    let komut = |pass| {
        let context = BuildContext {
            availability: Some(yetenek),
            scene_seconds: None,
            null_sink: "NUL",
        };
        arguments::build(info, plan, cikti, pass, context).unwrap()
    };
    let gecisler = match plan.mode {
        EncodeMode::PassThrough => vec![],
        EncodeMode::TwoPass if !codec::is_hardware(&plan.codec) => vec![
            komut(Pass::First(Some("gecis"))),
            komut(Pass::Second(Some("gecis"))),
        ],
        _ => vec![komut(Pass::Single)],
    };
    let kodlar: Vec<_> = plan
        .reason_codes
        .iter()
        .map(|n| format!("{:?}", n.code))
        .collect();
    let oneri = &sonuc.advice;
    json!({
        "plan": {
            "codec": plan.codec,
            "mode": plan.mode,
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
            "peakEqualsRate": plan.peak_equals_rate,
            "turboFirstPass": plan.turbo_first_pass,
            "bitrateBias": plan.bitrate_bias,
            "nonVideoK": plan.non_video_k(),
            "hdr10PlusBridge": plan.hdr10_plus_bridge,
            "nedenler": kodlar,
        },
        "notlar": notlar(plan),
        "oneri": {
            "regime": format!("{:?}", oneri.regime),
            "ratio": oneri.ratio,
            "suggestedCodec": oneri.suggested_codec,
            "suggestedPreference": oneri.suggested_preference,
            "predictedQuality": oneri.predicted_quality,
            "notes": oneri.notes.iter().map(|n| format!("{n:?}")).collect::<Vec<_>>(),
        },
        "olculmedi": sonuc.hardware_not_measured,
        "tahmin": sonuc.estimate,
        "kalite": sonuc.predicted_quality,
        "gecisler": gecisler,
        "tekrar": tekrarlar(info, options, plan),
    })
}

fn tekrarlar(info: &MediaInfo, options: &PlanOptions, plan: &EncodePlan) -> Vec<Value> {
    if plan.mode == EncodeMode::PassThrough {
        return vec![];
    }
    let hedef = options.target_mb;
    [0.3, 0.8, 0.96, 1.07, 1.6]
        .iter()
        .map(|kat| {
            let c = calculator::correct(plan, hedef * kat, hedef, info.duration_seconds);
            json!({
                "gercek": hedef * kat,
                "mode": c.mode,
                "videoBitrateK": c.video_bitrate_k,
                "bitrateBias": c.bitrate_bias,
                "crf": c.crf,
                "notlar": notlar(&c),
            })
        })
        .collect()
}

fn kalite_ara(
    info: &MediaInfo,
    options: &PlanOptions,
    profil: Option<&ComplexityProfile>,
    yetenek: &Yetenek,
    kalite: f64,
) -> Value {
    let r =
        calculator::target_mb_for_quality(info, options, kalite, profil, Some(yetenek)).unwrap();
    json!({ "sonuc": {
        "targetMb": r.target_mb,
        "predictedQuality": r.predicted_quality,
        "requestedQuality": r.requested_quality,
        "bound": format!("{:?}", r.bound),
        "evaluations": r.evaluations,
        "codec": r.plan.plan.codec,
        "videoBitrateK": r.plan.plan.video_bitrate_k,
    }})
}

fn farklari_yaz(yol: &str, gelen: &Value, beklenen: &Value, farklar: &mut Vec<(String, String)>) {
    if let (Value::Object(g), Value::Object(b)) = (gelen, beklenen) {
        for (alan, b) in b {
            let g = g.get(alan).unwrap_or(&Value::Null);
            farklari_yaz(&format!("{yol}.{alan}"), g, b, farklar);
        }
    } else if !ayni(gelen, beklenen) {
        farklar.push((yol.to_owned(), format!("  {yol}: {gelen} != {beklenen}")));
    }
}

fn karsilastir(veri: &str, beklenen_adet: usize) {
    const KIMLIK: [&str; 7] = [
        "tur",
        "kaynak",
        "secenek",
        "yetenek",
        "profil",
        "hedef",
        "kaliteIstegi",
    ];
    let mut kaynaklar: HashMap<String, MediaInfo> = HashMap::new();
    let mut secenekler: HashMap<String, PlanOptions> = HashMap::new();
    let mut yetenekler = HashMap::new();
    let mut profiller: HashMap<String, ComplexityProfile> = HashMap::new();
    let mut satirlar = Vec::new();
    for satir in veri.lines() {
        let v: Value = serde_json::from_str(satir).unwrap();
        let ad = |alan: &str| v[alan].as_str().unwrap_or_default().to_owned();
        let tur = ad("tur");
        match tur.as_str() {
            "kaynak" => {
                kaynaklar.insert(
                    ad("ad"),
                    serde_json::from_value(v["bilgi"].clone()).unwrap(),
                );
            }
            "secenek" => {
                secenekler.insert(
                    ad("ad"),
                    serde_json::from_value(v["secenek"].clone()).unwrap(),
                );
            }
            "profil" => {
                profiller.insert(
                    ad("ad"),
                    serde_json::from_value(v["profil"].clone()).unwrap(),
                );
            }
            "yetenek" => {
                let yetenek = Yetenek {
                    kodekler: serde_json::from_value(v["kodekler"].clone()).unwrap(),
                    secenekler: v["secenekler"].as_bool().unwrap(),
                    hdr10: v["hdr10"].as_str().map(str::to_owned),
                };
                yetenekler.insert(ad("ad"), yetenek);
            }
            "durum" | "kalite" => satirlar.push(v),
            _ => {}
        }
    }
    let olculen = satirlar.len();
    let isle = |parca: &[Value]| {
        let mut farklar = Vec::new();
        for v in parca {
            let ad = |alan: &str| v[alan].as_str().unwrap_or_default().to_owned();
            let tur = ad("tur");
            let info = &kaynaklar[&ad("kaynak")];
            let options = &secenekler[&ad("secenek")];
            let yetenek = &yetenekler[&ad("yetenek")];
            let profil = v
                .get("profil")
                .and_then(Value::as_str)
                .map(|p| &profiller[p]);
            let gelen = if tur == "durum" {
                let options = options.with_target(v["hedef"].as_f64().unwrap());
                hesapla(info, &options, profil, yetenek)
            } else {
                let kalite = v["kaliteIstegi"].as_f64().unwrap();
                kalite_ara(info, options, profil, yetenek, kalite)
            };
            let baslik = format!(
                "{tur} {} / {} / {} / {} / {}{}",
                v["kaynak"], v["secenek"], v["yetenek"], v["profil"], v["hedef"], v["kaliteIstegi"]
            );
            let mut beklenen = v.as_object().unwrap().clone();
            beklenen.retain(|alan, _| !KIMLIK.contains(&alan.as_str()));
            if let Some([orta, alt, ust]) = beklenen
                .get("tahmin")
                .and_then(Value::as_array)
                .map(Vec::as_slice)
            {
                beklenen["tahmin"] = json!({ "expectedMb": orta, "lowMb": alt, "highMb": ust });
            }
            let mut satir_farki = Vec::new();
            let baska_sistemin = options
                .locked_codec
                .as_deref()
                .is_some_and(|k| !codec::is_offered_on(k, HostPlatform::current()));
            if baska_sistemin {
                if gelen.get("hata").is_none() {
                    farklar.push((baslik, vec![("hata".into(), "  reddedilmedi".into())]));
                }
                continue;
            }
            for (alan, beklenen) in beklenen.iter() {
                let gelen = gelen.get(alan).unwrap_or(&Value::Null);
                farklari_yaz(alan, gelen, beklenen, &mut satir_farki);
            }
            if gelen.get("hata") != beklenen.get("hata") {
                satir_farki.push(("hata".into(), "  hata yalnız bir tarafta".into()));
            }
            if !satir_farki.is_empty() {
                farklar.push((baslik, satir_farki));
            }
        }
        farklar
    };
    let farklar: Vec<(String, Vec<(String, String)>)> = std::thread::scope(|s| {
        let isler: Vec<_> = satirlar
            .chunks(olculen.div_ceil(4))
            .map(|parca| s.spawn(|| isle(parca)))
            .collect();
        isler.into_iter().flat_map(|i| i.join().unwrap()).collect()
    });
    let mut alanlar: BTreeMap<&str, usize> = BTreeMap::new();
    for (alan, _) in farklar.iter().flat_map(|f| &f.1) {
        *alanlar.entry(alan).or_default() += 1;
    }
    let ornekler: Vec<_> = farklar
        .iter()
        .take(8)
        .map(|(baslik, f)| {
            let f: Vec<_> = f.iter().map(|f| f.1.as_str()).collect();
            format!("{baslik}\n{}", f.join("\n"))
        })
        .collect();
    assert_eq!(olculen, beklenen_adet);
    assert!(
        farklar.is_empty(),
        "{} / {olculen} satır farklı, alanlar {alanlar:?}\n{}",
        farklar.len(),
        ornekler.join("\n")
    );
}

#[test]
fn csharp_planiyla_birebir() {
    karsilastir(include_str!("veri/plan.jsonl"), 1612);
}

#[test]
fn genis_kumede_csharp_ile_birebir() {
    karsilastir(include_str!("veri/genis.jsonl"), 2695);
}
