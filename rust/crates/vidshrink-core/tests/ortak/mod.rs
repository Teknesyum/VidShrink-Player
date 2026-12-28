use serde_json::Value;
use vidshrink_core::engine::plan::{EncoderAvailability, EncoderProbeState};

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
