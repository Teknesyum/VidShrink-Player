use std::fs;

use serde_json::{Value, json};
use vidshrink_core::edit::{ClipSpeed, EditClip, EditError, EditTimeline, seconds, ticks};

const SANIYE: usize = 600;
const PARCA: usize = 1500;
const AKIS: usize = 400;

fn satirlar(tur: &str) -> Vec<Value> {
    let yol = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/veri/cizelge.jsonl");
    fs::read_to_string(yol)
        .unwrap()
        .lines()
        .map(|s| serde_json::from_str::<Value>(s).unwrap())
        .filter(|v| v["tur"] == tur)
        .collect()
}

fn tam(v: &Value) -> i64 {
    v.as_i64().unwrap()
}

fn sira(v: &Value) -> usize {
    v.as_u64().unwrap() as usize
}

fn sonuc<T: Into<Value>>(r: Result<T, EditError>) -> Value {
    r.map_or_else(|_| json!("hata"), Into::into)
}

fn durum(t: &EditTimeline) -> Value {
    t.clips()
        .iter()
        .map(|c| {
            json!([
                c.source,
                c.source_start(),
                c.source_end(),
                c.speed().hundredths(),
                c.reversed(),
                c.timeline_length()
            ])
        })
        .collect()
}

fn hizla(t: &mut EditTimeline, sira: usize, hiz: f64) -> Result<bool, EditError> {
    let boyut = ClipSpeed::from_f64(hiz.abs()).ok_or(EditError::Factor)?;
    t.set_speed(sira, boyut, hiz < 0.0)
}

#[test]
fn saniye_csharp_ile_ayni() {
    let satirlar = satirlar("saniye");
    assert_eq!(satirlar.len(), SANIYE);
    for v in satirlar {
        let t = ticks(v["girdi"].as_f64().unwrap());
        assert_eq!(t, tam(&v["tick"]), "{v}");
        assert_eq!(seconds(t), v["geri"].as_f64().unwrap(), "{v}");
    }
}

#[test]
fn parca_csharp_ile_ayni() {
    let satirlar = satirlar("parca");
    assert_eq!(satirlar.len(), PARCA);
    for v in satirlar {
        let c = EditClip::new(
            tam(&v["bas"]),
            tam(&v["son"]),
            ClipSpeed::from_hundredths(tam(&v["hiz"])).unwrap(),
            v["ters"].as_bool().unwrap(),
        )
        .unwrap();
        assert_eq!(c.timeline_length(), tam(&v["uzunluk"]), "{v}");
        for a in v["anlar"].as_array().unwrap() {
            let bulunan = c.to_source(tam(&a[0]));
            let bulunan = bulunan.map_or_else(|_| json!("hata"), Into::into);
            assert_eq!(bulunan, a[1], "an {a} {v}");
        }
        for k in v["kaynaklar"].as_array().unwrap() {
            let bulunan = c.to_offset(tam(&k[0]));
            let bulunan = bulunan.map_or_else(|_| json!("hata"), Into::into);
            assert_eq!(bulunan, k[1], "kaynak {k} {v}");
        }
    }
}

#[test]
fn duzenleme_akisi_csharp_ile_ayni() {
    let satirlar = satirlar("akis");
    assert_eq!(satirlar.len(), AKIS);
    for (n, v) in satirlar.iter().enumerate() {
        let mut t = EditTimeline::from_source(tam(&v["ilk"])).unwrap();
        for (k, a) in v["adimlar"].as_array().unwrap().iter().enumerate() {
            let g = &a["girdi"];
            let bulunan = match a["ad"].as_str().unwrap() {
                "bol" => sonuc(t.split(tam(&g[0]))),
                "hiz" => sonuc(hizla(&mut t, sira(&g[0]), g[1].as_f64().unwrap())),
                "kirp" => sonuc(t.trim_edge(sira(&g[0]), g[1].as_bool().unwrap(), tam(&g[2]))),
                "tasi" => sonuc(t.move_clip(sira(&g[0]), sira(&g[1]))),
                "sil" => sonuc(t.delete(sira(&g[0])).map(|()| true)),
                "ekle" => sonuc(t.add_source(tam(&g[0]))),
                "geri" => json!(t.undo()),
                "ileri" => json!(t.redo()),
                ad => panic!("{ad}"),
            };
            let yer = format!("akış {n} adım {k}: {a}");
            assert_eq!(bulunan, a["sonuc"], "{yer}");
            assert_eq!(durum(&t), a["durum"], "{yer}");
            assert_eq!(t.duration(), tam(&a["sure"]), "{yer}");
            assert_eq!(json!(t.can_undo()), a["geri"], "{yer}");
            assert_eq!(json!(t.can_redo()), a["ileri"], "{yer}");
            let kaynagi = t.to_source(tam(&a["bak"]));
            let kaynagi = kaynagi.map_or_else(|_| json!("hata"), |s| s.into());
            assert_eq!(kaynagi, a["kaynagi"], "{yer}");
            let cizelgede = t.to_timeline(tam(&a["tik"]), sira(&a["kaynak"]));
            assert_eq!(json!(cizelgede), a["cizelgede"], "{yer}");
        }
    }
}
