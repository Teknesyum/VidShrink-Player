use serde_json::{Value, json};
use vidshrink_core::engine::plan::{EncodePlan, EncoderAvailability, EncoderProbeState};

pub struct Yetenek {
    pub kodekler: Vec<String>,
    pub secenekler: bool,
    pub hdr10: Option<String>,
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

pub fn ayni(gelen: &Value, beklenen: &Value) -> bool {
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

pub fn notlar(plan: &EncodePlan) -> Vec<Value> {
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

pub fn farklari_yaz(
    yol: &str,
    gelen: &Value,
    beklenen: &Value,
    farklar: &mut Vec<(String, String)>,
) {
    if let (Value::Object(g), Value::Object(b)) = (gelen, beklenen) {
        for (alan, b) in b {
            let g = g.get(alan).unwrap_or(&Value::Null);
            farklari_yaz(&format!("{yol}.{alan}"), g, b, farklar);
        }
    } else if !ayni(gelen, beklenen) {
        farklar.push((yol.to_owned(), format!("  {yol}: {gelen} != {beklenen}")));
    }
}
