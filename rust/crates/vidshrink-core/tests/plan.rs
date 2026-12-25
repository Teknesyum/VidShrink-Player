use std::collections::{BTreeMap, HashMap};

use serde_json::{Value, json};
use vidshrink_core::engine::arguments::{self, BuildContext, Pass};
use vidshrink_core::engine::calculator;
use vidshrink_core::engine::codec;
use vidshrink_core::engine::options::PlanOptions;
use vidshrink_core::engine::plan::{EncodeMode, EncoderAvailability, EncoderProbeState};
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
            (a - b).abs() <= 1e-9 * b.abs().max(1.0)
        }
        (Value::Array(a), Value::Array(b)) => {
            a.len() == b.len() && a.iter().zip(b).all(|(a, b)| ayni(a, b))
        }
        _ => gelen == beklenen,
    }
}

fn hesapla(info: &MediaInfo, options: &PlanOptions, yetenek: &Yetenek) -> Value {
    let sonuc = calculator::build(info, options, None, Some(yetenek)).unwrap();
    let plan = &sonuc.plan;
    let cikti = if options.delivered_container == Some(OutputContainer::Mkv) {
        "cikti.mkv"
    } else {
        "cikti.mp4"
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
    let nedenler: Vec<_> = plan
        .reason_codes
        .iter()
        .map(|n| format!("{:?}", n.code))
        .collect();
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
            "nedenler": nedenler,
        },
        "tahmin": [
            sonuc.estimate.expected_mb,
            sonuc.estimate.low_mb,
            sonuc.estimate.high_mb,
        ],
        "kalite": sonuc.predicted_quality,
        "gecisler": gecisler,
    })
}

#[test]
fn csharp_planiyla_birebir() {
    let mut kaynaklar = HashMap::new();
    let mut secenekler = HashMap::new();
    let mut yetenekler = HashMap::new();
    let mut farklar = Vec::new();
    let mut alanlar: BTreeMap<String, usize> = BTreeMap::new();
    let mut olculen = 0;
    for satir in include_str!("veri/plan.jsonl").lines() {
        let v: Value = serde_json::from_str(satir).unwrap();
        let ad = |alan: &str| v[alan].as_str().unwrap().to_owned();
        match v["tur"].as_str().unwrap() {
            "kaynak" => {
                let info: MediaInfo = serde_json::from_value(v["bilgi"].clone()).unwrap();
                kaynaklar.insert(ad("ad"), info);
            }
            "secenek" => {
                let options: PlanOptions = serde_json::from_value(v["secenek"].clone()).unwrap();
                secenekler.insert(ad("ad"), options);
            }
            "yetenek" => {
                let yetenek = Yetenek {
                    kodekler: serde_json::from_value(v["kodekler"].clone()).unwrap(),
                    secenekler: v["secenekler"].as_bool().unwrap(),
                    hdr10: v["hdr10"].as_str().map(str::to_owned),
                };
                yetenekler.insert(ad("ad"), yetenek);
            }
            "durum" => {
                olculen += 1;
                let options = secenekler[&ad("secenek")].with_target(v["hedef"].as_f64().unwrap());
                let gelen = hesapla(
                    &kaynaklar[&ad("kaynak")],
                    &options,
                    &yetenekler[&ad("yetenek")],
                );
                let mut satir_farki = Vec::new();
                let mut bak = |alan: &str, gelen: &Value, beklenen: &Value| {
                    if !ayni(gelen, beklenen) {
                        *alanlar.entry(alan.to_owned()).or_default() += 1;
                        satir_farki.push(format!("  {alan}: {gelen} != {beklenen}"));
                    }
                };
                for (alan, beklenen) in v["plan"].as_object().unwrap() {
                    bak(alan, &gelen["plan"][alan], beklenen);
                }
                for alan in ["tahmin", "kalite", "gecisler"] {
                    bak(alan, &gelen[alan], &v[alan]);
                }
                if !satir_farki.is_empty() {
                    farklar.push(format!(
                        "{} / {} / {} / {}\n{}",
                        ad("kaynak"),
                        ad("secenek"),
                        ad("yetenek"),
                        v["hedef"],
                        satir_farki.join("\n")
                    ));
                }
            }
            _ => {}
        }
    }
    assert_eq!(olculen, 1612);
    assert!(
        farklar.is_empty(),
        "{} / {olculen} satır farklı, alanlar {alanlar:?}\n{}",
        farklar.len(),
        farklar[..farklar.len().min(8)].join("\n")
    );
}
