use serde_json::{Value, json};
use vidshrink_core::edit::color_match::{self, ColorStats};
use vidshrink_core::edit::effects::Rect;
use vidshrink_core::edit::filters::{self, SourceShape};
use vidshrink_core::edit::lut::{self, LutCube};
use vidshrink_core::edit::{
    self, ClipEffects, CropKey, Ease, EditClip, EditFrame, KeyframeTrack, TransformKey,
    TransitionKind, VolumeKey, grade, ramp,
};

#[path = "ortak/parca.rs"]
mod parca;
use parca::*;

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
    for v in satirlar("efekt", "duzle", 500) {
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
    for v in satirlar("efekt", "etki", 500) {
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
    for v in satirlar("efekt", "iz", 450) {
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
    for v in satirlar("efekt", "parca", 250) {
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
    for v in satirlar("efekt", "kare", 150) {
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
    for v in satirlar("efekt", "renk", 120) {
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
    for v in satirlar("efekt", "eslestir", 120) {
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
    for v in satirlar("efekt", "lut", 120) {
        let bulunan = LutCube::parse(s(&v["metin"])).map(|k| {
            json!([
                k.size,
                k.to_text().replace("\r\n", "\n"),
                k.blended(n(&v["karisim"])).to_text().replace("\r\n", "\n")
            ])
        });
        fark.bak("lut", &v, &v["s"], json!(bulunan));
    }
    for v in satirlar("efekt", "lutyolu", 7) {
        fark.bak("yol", &v, &v["s"], json!(lut::filter_path(s(&v["p"]))));
    }
}

#[test]
fn gecis_ve_yumusatma_adlari_csharp_ile_ayni() {
    let mut fark = Fark::default();
    for v in satirlar("efekt", "gecis", KINDS.len()) {
        let t = KINDS[i(&v["t"]) as usize];
        assert_eq!(TransitionKind::from_key(t.key()), Some(t));
        fark.bak(
            "gecis",
            &v,
            &v["s"],
            json!([t.xfade_name(), t.key(), format!("{t:?}")]),
        );
    }
    for v in satirlar("efekt", "yumusak", EASES.len()) {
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
