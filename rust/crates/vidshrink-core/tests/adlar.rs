use std::cell::Cell;

use serde_json::{Value, json};
use vidshrink_core::edit::export::EditExportSettings;
use vidshrink_core::engine::presets::{self, EditExportPreset, PresetError};
use vidshrink_core::naming::{self, NameDate, NameInfo, NamePattern, SegmentName};

#[path = "ortak/parca.rs"]
mod parca;
use parca::{Fark, f, i, n, satirlar};

fn tarih(v: &Value) -> NameDate {
    let a = |k: usize| i(&v[k]) as u8;
    NameDate {
        year: n(&v[0]),
        month: a(1),
        day: a(2),
        hour: a(3),
        minute: a(4),
        second: a(5),
    }
}

fn hata_anahtari(kalip: &NamePattern, desen: &str) -> Option<&'static str> {
    kalip.check(desen).err().map(|e| e.locale_key())
}

fn dolu(v: &Value) -> impl Fn(&str) -> bool + use<> {
    let kalan = Cell::new(i(&v["dolu"]));
    move |_| {
        kalan.set(kalan.get() - 1);
        kalan.get() >= 0
    }
}

fn hata(e: &PresetError) -> Value {
    json!({
        "hata": format!("{:?}", e.error),
        "ayrinti": e.detail,
        "anahtar": e.locale_key(),
        "ileti": e.to_string(),
    })
}

#[test]
fn ad_desenleri_csharp_ile_ayni() {
    let mut fark = Fark::default();
    for v in satirlar("adlar", "desen", 900) {
        let b = &v["b"];
        let sayi = |k: usize| b[k].as_i64().map(|x| x as i32);
        let bilgi = NameInfo {
            stem: b[0].as_str().unwrap(),
            target_mb: b[1].as_f64(),
            crf: b[2].as_f64(),
            video_bitrate_k: sayi(3),
            height: sayi(4),
            codec: b[5].as_str(),
            date: tarih(&b[6]),
            fps: b[7].as_f64(),
            source_folder: b[8].as_str(),
            counter: sayi(9),
            part: b[10].as_str(),
            label: b[11].as_str(),
            time: b[12].as_str(),
            window: None,
        };
        let kalip = if v["parca"] == true {
            &naming::PART
        } else {
            &naming::SHRINK
        };
        let desen = v["desen"].as_str().unwrap();
        let bulunan = vec![
            json!(hata_anahtari(kalip, desen)),
            json!(kalip.apply(desen, &bilgi)),
        ];
        fark.hepsi(&["hata", "ad"], &v, bulunan);
    }
}

#[test]
fn kayit_adlari_csharp_ile_ayni() {
    let mut fark = Fark::default();
    for v in satirlar("adlar", "kayit", 400) {
        let desen = v["desen"].as_str().unwrap();
        let ad = naming::recording(
            desen,
            ".mkv",
            tarih(&v["an"]),
            v["pencere"].as_str(),
            dolu(&v),
        );
        let bulunan = vec![json!(hata_anahtari(&naming::RECORDING, desen)), json!(ad)];
        fark.hepsi(&["hata", "ad"], &v, bulunan);
    }
}

#[test]
fn duzenleyici_cikti_adlari_csharp_ile_ayni() {
    let mut fark = Fark::default();
    for mut v in satirlar("adlar", "parca", 700) {
        let duz = v["s"].to_string().replace("\\\\", "/");
        v["s"] = serde_json::from_str(&duz).unwrap();
        let cikti = v["cikti"].as_str().unwrap();
        let parcalar: Vec<SegmentName> = v["parcalar"]
            .as_array()
            .unwrap()
            .iter()
            .map(|p| SegmentName {
                label: p[0].as_str().map(str::to_owned),
                start: i(&p[1]),
            })
            .collect();
        let desen = v["desen"].as_str().unwrap();
        let damgalar: Vec<String> = parcalar.iter().map(|p| naming::stamp(p.start)).collect();
        let bulunan = vec![
            json!(naming::edited(cikti, dolu(&v))),
            json!(naming::edited_extension(cikti)),
            json!(naming::numbered_segments(cikti, parcalar.len(), dolu(&v))),
            json!(naming::segments(
                cikti,
                &parcalar,
                desen,
                NameDate::default(),
                dolu(&v)
            )),
            json!(damgalar),
        ];
        fark.hepsi(
            &["tek", "uzanti", "numarali", "desenli", "damga"],
            &v,
            bulunan,
        );
    }
}

#[test]
fn kurgu_onayarlari_csharp_ile_ayni() {
    let mut fark = Fark::default();
    for v in satirlar("adlar", "onayar", 707) {
        let bulunan = presets::parse_editing(v["metin"].as_str().unwrap())
            .map_or_else(|e| hata(&e), |p| json!(presets::serialize_editing(&p)));
        fark.bak("onayar", &v, &v["sonuc"], bulunan);
    }
    let gomulu = &satirlar("adlar", "gomulu", 1)[0];
    let yazi = presets::serialize_editing(presets::built_in_editing());
    fark.bak("gomulu", gomulu, &gomulu["sonuc"], json!(yazi));
}

#[test]
fn kurgu_onayari_kaydi_csharp_ile_ayni() {
    let mut fark = Fark::default();
    let mut liste = Vec::new();
    for v in satirlar("adlar", "kaydet", 40) {
        let o = &v["o"];
        let onayar = EditExportPreset {
            id: o[0].as_str().unwrap().to_owned(),
            name: o[1].as_str().map(str::to_owned),
            settings: EditExportSettings {
                width: n(&o[2]),
                height: n(&o[3]),
                fps: f(&o[4]),
                crf: n(&o[5]),
                ..EditExportSettings::default()
            },
        };
        let bulunan = match presets::save_editing(liste.clone(), onayar) {
            Ok(yeni) => {
                liste = yeni;
                json!(presets::serialize_editing(&liste))
            }
            Err(e) => hata(&e),
        };
        fark.bak("kaydet", &v, &v["sonuc"], bulunan);
    }
}
