use std::collections::BTreeMap;
use std::fs;

use serde_json::{Map, Value, json};
use vidshrink_core::edit::color_match::{self, ColorStats};
use vidshrink_core::edit::effects::Rect;
use vidshrink_core::edit::filters::{self, SourceShape};
use vidshrink_core::edit::lut::{self, LutCube};
use vidshrink_core::edit::{
    self, ClipEffects, ClipSpeed, ClipTransition, CropKey, Ease, EditClip, EditFrame, Keyframe,
    KeyframeTrack, TransformKey, TransitionKind, VolumeKey, grade, ramp,
};

const EASES: [Ease; 4] = Ease::ALL;
const KINDS: [TransitionKind; 4] = TransitionKind::ALL;

fn satirlar(tur: &str, sayi: usize) -> Vec<Value> {
    let yol = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/veri/efekt.jsonl");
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

fn esit(a: &Value, b: &Value) -> bool {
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
struct Fark(BTreeMap<String, (usize, String)>, BTreeMap<String, bool>);

impl Fark {
    fn bak(&mut self, ad: &str, v: &Value, beklenen: &Value, bulunan: Value) {
        *self.1.entry(ad.to_owned()).or_default() |= !beklenen.is_null();
        if !esit(beklenen, &bulunan) {
            let kayit = self.0.entry(ad.to_owned()).or_insert_with(|| {
                let girdi: String = v.to_string().chars().take(900).collect();
                (0, format!("C#   {beklenen}\nRust {bulunan}\n{girdi}"))
            });
            kayit.0 += 1;
        }
    }

    fn hepsi(&mut self, adlar: &[&str], v: &Value, bulunan: Vec<Value>) {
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

fn f(v: &Value) -> f64 {
    match v {
        Value::String(s) => s.parse().unwrap(),
        _ => v.as_f64().unwrap(),
    }
}

fn i(v: &Value) -> i64 {
    v.as_i64().unwrap()
}

fn n(v: &Value) -> i32 {
    i(v) as i32
}

fn s(v: &Value) -> &str {
    v.as_str().unwrap()
}

fn cift(v: &Value) -> (i32, i32) {
    (n(&v[0]), n(&v[1]))
}

fn araliklar(v: &Value) -> Vec<(i64, i64)> {
    v.as_array()
        .unwrap()
        .iter()
        .map(|x| (i(&x[0]), i(&x[1])))
        .collect()
}

fn hiz(v: &Value) -> ClipSpeed {
    ClipSpeed::from_hundredths(i(v)).unwrap()
}

trait Anahtar: Keyframe {
    fn oku(v: &Value) -> Self;
    fn yaz(&self) -> Value;
}

fn yumusak(v: &Value) -> Ease {
    EASES[i(v) as usize]
}

fn sira(e: Ease) -> usize {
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

fn iz_oku<T: Anahtar>(v: &Value) -> KeyframeTrack<T> {
    v.as_array().unwrap().iter().map(T::oku).collect()
}

fn iz_yaz<T: Anahtar>(iz: &KeyframeTrack<T>) -> Value {
    iz.iter().map(Anahtar::yaz).collect()
}

macro_rules! etki_alanlari {
    ($($ad:literal $oku:ident $($yol:ident)+ $([$no:literal])?;)+) => {
        fn etki_oku(v: &Value) -> ClipEffects {
            let mut e = ClipEffects::default();
            for (ad, v) in v.as_object().unwrap() {
                match ad.as_str() {
                    $($ad => e.$($yol).+$([$no])? = alan::$oku(v),)+
                    _ => panic!("bilinmeyen alan {ad}"),
                }
            }
            e
        }

        fn etki_yaz(e: &ClipEffects) -> Value {
            let bos = ClipEffects::default();
            let mut o = Map::new();
            $(if e.$($yol).+$([$no])? != bos.$($yol).+$([$no])? {
                o.insert($ad.to_owned(), yazim::$oku(&e.$($yol).+$([$no])?));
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

mod yazim {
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

fn bayraklar(e: &ClipEffects) -> String {
    [
        e.has_blur(),
        e.has_blur_region(),
        e.has_transform(),
        e.has_keyframes(),
        e.has_moving_crop(),
        e.has_moving_transform(),
        e.has_lut(),
        e.has_fit(),
        e.has_equalizer(),
        e.has_cleanup(),
        e.has_crop(),
        e.has_geometry(),
        e.has_audio(),
        e.has_curves(),
        e.has_wheels(),
        e.has_grade(),
        e.has_match(),
        e.has_color(),
        e.is_neutral(),
    ]
    .map(|b| if b { '1' } else { '0' })
    .iter()
    .collect()
}

fn kutu(r: Rect) -> Value {
    json!([r.x, r.y, r.width, r.height])
}

fn parca_oku(v: &Value) -> EditClip {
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

fn parca_yaz(c: &EditClip) -> Value {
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

fn parcalar(c: &[EditClip]) -> Value {
    c.iter().map(parca_yaz).collect()
}

fn sekil(v: &Value) -> SourceShape {
    SourceShape {
        width: n(&v["w"]),
        height: n(&v["h"]),
        par_num: n(&v["pn"]),
        par_den: n(&v["pd"]),
    }
}

fn hazir_lut(yol: &str, karisim: i32) -> Option<String> {
    (karisim >= 100).then(|| yol.to_owned())
}

#[test]
fn etki_duzeltme_csharp_ile_ayni() {
    let mut fark = Fark::default();
    for v in satirlar("duzle", 500) {
        let e = etki_oku(&v["e"]);
        let d = e.normalized();
        fark.bak("bayrak", &v, &v["bayrak"], json!(bayraklar(&e)));
        fark.bak("normalized", &v, &v["n"], etki_yaz(&d));
        fark.bak("bayrak-n", &v, &v["bayrakN"], json!(bayraklar(&d)));
    }
}

#[test]
fn etki_islemleri_ve_filtreleri_csharp_ile_ayni() {
    let adlar = [
        "crop_rect",
        "output_size",
        "blur_rect",
        "fades",
        "with_aspect",
        "with_fit",
        "with_blur_region",
        "with_color",
        "with_grade",
        "without_match",
        "sliced",
        "scaled",
        "mirrored",
        "still",
        "geometry",
        "gain",
        "video_fades",
        "color_parts",
        "blur",
        "audio",
        "display_width",
        "frame_size",
    ];
    let mut fark = Fark::default();
    for v in satirlar("etki", 500) {
        let e = etki_oku(&v["e"]);
        let o = etki_oku(&v["o"]);
        let sekil = sekil(&v);
        let (w, h) = (sekil.width, sekil.height);
        let (on, od, boy) = (n(&v["on"]), n(&v["od"]), i(&v["boy"]));
        let tuval = v["tuval"].is_array().then(|| cift(&v["tuval"]));
        let zaman = s(&v["zaman"]);
        let q = &v["q"];
        fark.hepsi(
            &adlar,
            &v,
            vec![
                kutu(e.crop_rect(w, h)),
                json!(e.output_size(w, h)),
                kutu(e.blur_rect(w, h)),
                json!(e.fades(boy)),
                etki_yaz(&e.with_aspect(on, od, w, h)),
                etki_yaz(&e.with_fit(on, od, s(&v["renk"]))),
                etki_yaz(&e.with_blur_region(f(&q[0]), f(&q[1]), f(&q[2]), f(&q[3]))),
                etki_yaz(&e.with_color(&o)),
                etki_yaz(&e.with_grade(&o)),
                etki_yaz(&e.without_match()),
                etki_yaz(&e.sliced_keys(i(&v["a"]), i(&v["b"]))),
                etki_yaz(&e.scaled_keys(f(&v["k"]))),
                etki_yaz(&e.mirrored_keys(i(&v["b"]))),
                e.still_transform().yaz(),
                json!(filters::geometry(&e, &sekil, tuval, zaman)),
                json!(filters::gain(&e, zaman)),
                json!(filters::video_fades(&e, boy)),
                json!(filters::color_parts(&e, &hazir_lut)),
                json!(filters::blur(&e, (w, h), "p")),
                json!(filters::audio(&e, boy)),
                json!(sekil.display_width()),
                json!(filters::frame_size(w, h, tuval)),
            ],
        );
    }
}

fn iz_sonuclari<T: Anahtar>(v: &Value, al: impl Fn(&T) -> f64) -> Vec<Value> {
    let iz: KeyframeTrack<T> = iz_oku(&v["ham"]);
    let anlar: Vec<Value> = v["anlar"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| iz.value_at(i(t)).unwrap().yaz())
        .collect();
    vec![
        iz_yaz(&iz),
        iz_yaz(&iz.with(T::oku(&v["ek"]))),
        json!(anlar),
        iz_yaz(&iz.slice(i(&v["a"]), i(&v["b"]))),
        iz_yaz(&iz.scaled(f(&v["k"]))),
        iz_yaz(&iz.mirrored(i(&v["b"]))),
        json!(iz.expression(al, "t")),
    ]
}

#[test]
fn anahtar_izleri_csharp_ile_ayni() {
    let adlar = [
        "yeni", "with", "value_at", "slice", "scaled", "mirrored", "ifade",
    ];
    let mut fark = Fark::default();
    for v in satirlar("iz", 450) {
        let bulunan = match s(&v["ad"]) {
            "ses" => iz_sonuclari::<VolumeKey>(&v, |k| k.db),
            "kirpma" => iz_sonuclari::<CropKey>(&v, |k| k.left),
            _ => iz_sonuclari::<TransformKey>(&v, |k| k.angle),
        };
        fark.hepsi(&adlar, &v, bulunan);
    }
}

#[test]
fn parca_islemleri_csharp_ile_ayni() {
    let adlar = [
        "source_length",
        "timeline_length",
        "to_source",
        "to_offset",
        "contains",
        "offsets_of",
        "with_motion",
        "with_range",
        "split_at",
        "without",
        "reshape",
        "speeds",
        "pieces",
        "interpolates",
        "smooth_filter",
    ];
    let mut fark = Fark::default();
    for v in satirlar("parca", 250) {
        let c = parca_oku(&v["c"]);
        let (a, b, kaynak) = (i(&v["a"]), i(&v["b"]), i(&v["kaynak"]));
        let (kes, hizli) = (araliklar(&v["kes"]), araliklar(&v["hizli"]));
        let (h1, h2, dilim) = (hiz(&v["h1"]), hiz(&v["h2"]), i(&v["dilim"]) as usize);
        let hizlar: Vec<i64> = ramp::speeds(h1, h2, dilim)
            .unwrap()
            .iter()
            .map(|x| x.hundredths())
            .collect();
        let bicim = if v["tasar"] == true {
            Value::Null
        } else {
            parcalar(&c.reshape(&kes, &hizli, hiz(&v["carpan"])))
        };
        fark.hepsi(
            &adlar,
            &v,
            vec![
                json!(c.source_length()),
                json!(c.timeline_length()),
                json!(c.to_source(i(&v["konum"])).ok()),
                json!(c.to_offset(kaynak).ok()),
                json!(c.contains(kaynak)),
                json!(c.offsets_of(a, b)),
                parca_yaz(&c.with_motion(hiz(&v["hiz"]), v["ters"] == true)),
                json!(c.with_range(a, b).ok().map(|c| parca_yaz(&c))),
                json!(
                    c.split_at(i(&v["konum"]))
                        .map(|(a, b)| [parca_yaz(&a), parca_yaz(&b)])
                ),
                parcalar(&c.without(&kes)),
                bicim,
                json!(hizlar),
                parcalar(&ramp::pieces(&c, h1, h2, dilim)),
                json!(ramp::interpolates(&c)),
                json!(ramp::smooth_filter(f(&v["fps"]), &c)),
            ],
        );
    }
}

#[test]
fn kare_ve_tuval_csharp_ile_ayni() {
    let mut fark = Fark::default();
    for v in satirlar("kare", 150) {
        let (num, den) = cift(&v["kare"]);
        let kare = EditFrame { num, den };
        let duz = kare.normalized();
        let sekil = sekil(&v);
        let clips: Vec<EditClip> = v["parcalar"]
            .as_array()
            .unwrap()
            .iter()
            .map(parca_oku)
            .collect();
        fark.hepsi(
            &["is_source", "normalized", "yazi", "size", "canvas"],
            &v,
            vec![
                json!(kare.is_source()),
                json!([duz.num, duz.den]),
                json!(kare.to_string()),
                json!((!kare.is_source()).then(|| kare.size(sekil.width, sekil.height))),
                json!(filters::canvas(&clips, &sekil, kare)),
            ],
        );
    }
}

#[test]
fn renk_hesaplari_csharp_ile_ayni() {
    let mut fark = Fark::default();
    for v in satirlar("renk", 120) {
        let l = color_match::levels(f(&v["kazanc"]), f(&v["kaydir"]));
        let tik = edit::ticks(f(&v["saniye"]));
        fark.hepsi(
            &["levels", "shift", "ticks", "seconds", "probe"],
            &v,
            vec![
                json!([l.in_min, l.in_max, l.out_min, l.out_max]),
                json!(grade::shift(n(&v["renk"]), f(&v["guc"]))),
                json!(tik),
                json!(edit::seconds(tik)),
                json!(color_match::probe_arguments(
                    "a b.mp4",
                    f(&v["bas"]),
                    f(&v["sure"]),
                    s(&v["zincir"])
                )),
            ],
        );
    }
}

#[test]
fn renk_eslestirme_csharp_ile_ayni() {
    let olcum = |d: &Option<ColorStats>| {
        d.as_ref().map(|d| {
            let ([a, b, c], [x, y, z]) = (d.mean, d.std);
            json!([a, b, c, x, y, z, d.frames])
        })
    };
    let mut fark = Fark::default();
    for v in satirlar("eslestir", 120) {
        let hedef = etki_oku(&v["hedef"]);
        let (d1, d2) = (
            color_match::parse(s(&v["m1"])),
            color_match::parse(s(&v["m2"])),
        );
        let sonuc = d1
            .as_ref()
            .zip(d2.as_ref())
            .map(|(a, b)| etki_yaz(&color_match::matched(&hedef, a, b)));
        fark.hepsi(
            &["parse-1", "parse-2", "matched"],
            &v,
            vec![json!(olcum(&d1)), json!(olcum(&d2)), json!(sonuc)],
        );
    }
}

#[test]
fn lut_dosyasi_csharp_ile_ayni() {
    let mut fark = Fark::default();
    for v in satirlar("lut", 120) {
        let bulunan = LutCube::parse(s(&v["metin"])).map(|k| {
            json!([
                k.size,
                k.to_text().replace("\r\n", "\n"),
                k.blended(n(&v["karisim"])).to_text().replace("\r\n", "\n")
            ])
        });
        fark.bak("lut", &v, &v["s"], json!(bulunan));
    }
    for v in satirlar("lutyolu", 7) {
        fark.bak("yol", &v, &v["s"], json!(lut::filter_path(s(&v["p"]))));
    }
}

#[test]
fn gecis_ve_yumusatma_adlari_csharp_ile_ayni() {
    let mut fark = Fark::default();
    for v in satirlar("gecis", KINDS.len()) {
        let t = KINDS[i(&v["t"]) as usize];
        assert_eq!(TransitionKind::from_key(t.key()), Some(t));
        fark.bak(
            "gecis",
            &v,
            &v["s"],
            json!([t.xfade_name(), t.key(), format!("{t:?}")]),
        );
    }
    for v in satirlar("yumusak", EASES.len()) {
        let e = yumusak(&v["e"]);
        assert_eq!(Ease::from_key(e.key()), e);
        let p: Vec<f64> = v["p"]
            .as_array()
            .unwrap()
            .iter()
            .map(|x| e.shape(f(x)))
            .collect();
        fark.bak(
            "yumusak",
            &v,
            &v["s"],
            json!([e.key(), sira(e.mirrored()), p]),
        );
    }
}
