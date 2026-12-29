#![allow(dead_code)]

use std::collections::BTreeMap;
use std::fs;

use serde_json::{Map, Value, json};
use vidshrink_core::edit::{
    ClipEffects, ClipSpeed, ClipTransition, CropKey, Ease, EditClip, Keyframe, KeyframeTrack,
    TransformKey, TransitionKind, VolumeKey,
};

pub const EASES: [Ease; 4] = Ease::ALL;
pub const KINDS: [TransitionKind; 4] = TransitionKind::ALL;

pub fn satirlar(dosya: &str, tur: &str, sayi: usize) -> Vec<Value> {
    let yol = format!("{}/tests/veri/{dosya}.jsonl", env!("CARGO_MANIFEST_DIR"));
    let onek = format!("{{\"tur\":\"{tur}\"");
    let satirlar: Vec<Value> = fs::read_to_string(yol)
        .unwrap()
        .lines()
        .filter(|s| s.starts_with(&onek))
        .map(|s| serde_json::from_str(s).unwrap())
        .collect();
    assert_eq!(satirlar.len(), sayi, "{tur}");
    satirlar
}

pub fn esit(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Number(a), Value::Number(b)) => a == b || a.as_f64() == b.as_f64(),
        (Value::Array(a), Value::Array(b)) => {
            a.len() == b.len() && a.iter().zip(b).all(|(a, b)| esit(a, b))
        }
        (Value::Object(a), Value::Object(b)) => {
            a.len() == b.len() && a.iter().all(|(k, a)| b.get(k).is_some_and(|b| esit(a, b)))
        }
        _ => a == b,
    }
}

#[derive(Default)]
pub struct Fark(BTreeMap<String, (usize, String)>, BTreeMap<String, bool>);

impl Fark {
    pub fn bak(&mut self, ad: &str, v: &Value, beklenen: &Value, bulunan: Value) {
        *self.1.entry(ad.to_owned()).or_default() |= !beklenen.is_null();
        if !esit(beklenen, &bulunan) {
            let kayit = self.0.entry(ad.to_owned()).or_insert_with(|| {
                let girdi: String = v.to_string().chars().take(900).collect();
                (0, format!("C#   {beklenen}\nRust {bulunan}\n{girdi}"))
            });
            kayit.0 += 1;
        }
    }

    pub fn hepsi(&mut self, adlar: &[&str], v: &Value, bulunan: Vec<Value>) {
        let beklenen = v["s"].as_array().unwrap();
        assert_eq!(beklenen.len(), bulunan.len());
        assert_eq!(adlar.len(), bulunan.len());
        for ((ad, b), r) in adlar.iter().zip(beklenen).zip(bulunan) {
            self.bak(ad, v, b, r);
        }
    }
}

impl Drop for Fark {
    fn drop(&mut self) {
        if std::thread::panicking() {
            return;
        }
        let bos: Vec<_> = self.1.iter().filter(|(_, dolu)| !**dolu).collect();
        assert!(bos.is_empty(), "C# sonucu hep bos: {bos:?}");
        if !self.0.is_empty() {
            let yazi: Vec<String> = self
                .0
                .iter()
                .map(|(ad, (n, ornek))| format!("== {ad}: {n} fark\n{ornek}"))
                .collect();
            panic!("{}", yazi.join("\n"));
        }
    }
}

pub fn f(v: &Value) -> f64 {
    match v {
        Value::String(s) => s.parse().unwrap(),
        _ => v.as_f64().unwrap(),
    }
}

pub fn i(v: &Value) -> i64 {
    v.as_i64().unwrap()
}

pub fn n(v: &Value) -> i32 {
    i(v) as i32
}

pub fn s(v: &Value) -> &str {
    v.as_str().unwrap()
}

pub fn cift(v: &Value) -> (i32, i32) {
    (n(&v[0]), n(&v[1]))
}

pub fn araliklar(v: &Value) -> Vec<(i64, i64)> {
    v.as_array()
        .unwrap()
        .iter()
        .map(|x| (i(&x[0]), i(&x[1])))
        .collect()
}

pub fn hiz(v: &Value) -> ClipSpeed {
    ClipSpeed::from_hundredths(i(v)).unwrap()
}

pub trait Anahtar: Keyframe {
    fn oku(v: &Value) -> Self;
    fn yaz(&self) -> Value;
}

pub fn yumusak(v: &Value) -> Ease {
    EASES[i(v) as usize]
}

pub fn sira(e: Ease) -> usize {
    EASES.iter().position(|x| *x == e).unwrap()
}

impl Anahtar for VolumeKey {
    fn oku(v: &Value) -> Self {
        Self {
            offset: i(&v[0]),
            db: f(&v[1]),
            ease: yumusak(&v[2]),
        }
    }
    fn yaz(&self) -> Value {
        json!([self.offset, self.db, sira(self.ease)])
    }
}

impl Anahtar for CropKey {
    fn oku(v: &Value) -> Self {
        Self {
            offset: i(&v[0]),
            left: f(&v[1]),
            top: f(&v[2]),
            right: f(&v[3]),
            bottom: f(&v[4]),
            ease: yumusak(&v[5]),
        }
    }
    fn yaz(&self) -> Value {
        json!([
            self.offset,
            self.left,
            self.top,
            self.right,
            self.bottom,
            sira(self.ease)
        ])
    }
}

impl Anahtar for TransformKey {
    fn oku(v: &Value) -> Self {
        Self {
            offset: i(&v[0]),
            scale: f(&v[1]),
            offset_x: f(&v[2]),
            offset_y: f(&v[3]),
            angle: f(&v[4]),
            ease: yumusak(&v[5]),
        }
    }
    fn yaz(&self) -> Value {
        json!([
            self.offset,
            self.scale,
            self.offset_x,
            self.offset_y,
            self.angle,
            sira(self.ease)
        ])
    }
}

pub fn iz_oku<T: Anahtar>(v: &Value) -> KeyframeTrack<T> {
    v.as_array().unwrap().iter().map(T::oku).collect()
}

pub fn iz_yaz<T: Anahtar>(iz: &KeyframeTrack<T>) -> Value {
    iz.iter().map(Anahtar::yaz).collect()
}

macro_rules! etki_alanlari {
    ($($ad:literal $oku:ident $($yol:ident)+ $([$no:literal])?;)+) => {
        pub fn etki_oku(v: &Value) -> ClipEffects {
            let mut e = ClipEffects::default();
            for (ad, v) in v.as_object().unwrap() {
                match ad.as_str() {
                    $($ad => e.$($yol).+$([$no])? = alan::$oku(v),)+
                    _ => panic!("bilinmeyen alan {ad}"),
                }
            }
            e
        }

        pub fn etki_yaz(e: &ClipEffects) -> Value {
            let bos = ClipEffects::default();
            let mut o = Map::new();
            $({
                let v = yazim::$oku(&e.$($yol).+$([$no])?);
                if e.$($yol).+$([$no])? != bos.$($yol).+$([$no])? || v.as_f64().is_some_and(|v| v == 0.0 && v.is_sign_negative()) {
                    o.insert($ad.to_owned(), v);
                }
            })+
            Value::Object(o)
        }
    };
}

mod alan {
    use super::*;
    pub fn sayi(v: &Value) -> f64 {
        f(v)
    }
    pub fn tam(v: &Value) -> i32 {
        n(v)
    }
    pub fn uzun(v: &Value) -> i64 {
        i(v)
    }
    pub fn dogru(v: &Value) -> bool {
        v.as_bool().unwrap()
    }
    pub fn yazi(v: &Value) -> String {
        s(v).to_owned()
    }
    pub fn belki(v: &Value) -> Option<String> {
        v.as_str().map(str::to_owned)
    }
    pub fn iz<T: Anahtar>(v: &Value) -> KeyframeTrack<T> {
        iz_oku(v)
    }
}

pub mod yazim {
    use super::*;
    pub fn sayi(v: &f64) -> Value {
        if v.is_nan() {
            json!("NaN")
        } else if v.is_infinite() {
            json!(if *v > 0.0 { "Infinity" } else { "-Infinity" })
        } else {
            json!(v)
        }
    }
    pub fn tam(v: &i32) -> Value {
        json!(v)
    }
    pub fn uzun(v: &i64) -> Value {
        json!(v)
    }
    pub fn dogru(v: &bool) -> Value {
        json!(v)
    }
    pub fn yazi(v: &str) -> Value {
        json!(v)
    }
    pub fn belki(v: &Option<String>) -> Value {
        json!(v)
    }
    pub fn iz<T: Anahtar>(v: &KeyframeTrack<T>) -> Value {
        iz_yaz(v)
    }
}

etki_alanlari! {
    "CropLeft" sayi crop_left;
    "CropTop" sayi crop_top;
    "CropRight" sayi crop_right;
    "CropBottom" sayi crop_bottom;
    "Rotation" tam rotation;
    "FlipH" dogru flip_h;
    "FlipV" dogru flip_v;
    "VolumeDb" sayi volume_db;
    "Muted" dogru muted;
    "FadeIn" uzun fade_in;
    "FadeOut" uzun fade_out;
    "Brightness" sayi brightness;
    "Contrast" sayi contrast;
    "Saturation" sayi saturation;
    "Temperature" tam temperature;
    "Denoise" dogru denoise;
    "Loudnorm" dogru loudnorm;
    "Compressor" dogru compressor;
    "Limiter" dogru limiter;
    "BassDb" sayi bass_db;
    "MidDb" sayi mid_db;
    "TrebleDb" sayi treble_db;
    "FitNum" tam fit_num;
    "FitDen" tam fit_den;
    "PadColor" yazi pad_color;
    "BlurSigma" sayi blur_sigma;
    "BlurX" sayi blur_x;
    "BlurY" sayi blur_y;
    "BlurWidth" sayi blur_width;
    "BlurHeight" sayi blur_height;
    "Scale" sayi scale;
    "OffsetX" sayi offset_x;
    "OffsetY" sayi offset_y;
    "Angle" sayi angle;
    "VolumeKeys" iz volume_keys;
    "CropKeys" iz crop_keys;
    "TransformKeys" iz transform_keys;
    "Lut" belki lut;
    "LutMix" tam lut_mix;
    "AutoColor" dogru auto_color;
    "CurveShadows" sayi curve_shadows;
    "CurveMids" sayi curve_mids;
    "CurveHighlights" sayi curve_highlights;
    "ShadowHue" tam shadow_hue;
    "ShadowAmount" sayi shadow_amount;
    "MidHue" tam mid_hue;
    "MidAmount" sayi mid_amount;
    "HighlightHue" tam highlight_hue;
    "HighlightAmount" sayi highlight_amount;
    "MatchGainR" sayi match_gain[0];
    "MatchGainG" sayi match_gain[1];
    "MatchGainB" sayi match_gain[2];
    "MatchLiftR" sayi match_lift[0];
    "MatchLiftG" sayi match_lift[1];
    "MatchLiftB" sayi match_lift[2];
}

pub fn parca_oku(v: &Value) -> EditClip {
    let mut c = EditClip::new(i(&v[0]), i(&v[1]), hiz(&v[2]), v[3] == true).unwrap();
    c.effects = etki_oku(&v[4]);
    c.source = i(&v[5]) as usize;
    c.set_label(v[6].as_str());
    c.group = v[7].as_i64().map(|x| x as i32);
    c.transition = v[8]
        .as_array()
        .map(|t| ClipTransition::new(KINDS[i(&t[0]) as usize], i(&t[1])).unwrap());
    c.smooth = v[9] == true;
    c
}

pub fn parca_yaz(c: &EditClip) -> Value {
    let gecis = c.transition.as_ref().map(|t| {
        json!([
            KINDS.iter().position(|k| *k == t.kind()).unwrap(),
            t.duration()
        ])
    });
    json!([
        c.source_start(),
        c.source_end(),
        c.speed().hundredths(),
        c.reversed(),
        etki_yaz(&c.effects),
        c.source,
        c.label(),
        c.group,
        gecis,
        c.smooth
    ])
}

pub fn parcalar(c: &[EditClip]) -> Value {
    c.iter().map(parca_yaz).collect()
}
