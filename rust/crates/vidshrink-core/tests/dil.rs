use std::fs;

use serde_json::{Value, json};
use vidshrink_core::locale::{
    LocalTime, bind, bind_end, culture, format_text, isolate, resolve, title,
};

fn karsilastir(tur: &str, sayi: usize, alanlar: &[&str], islem: impl Fn(&Value) -> Value) {
    let yol = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/veri/dil.jsonl");
    let satirlar: Vec<Value> = fs::read_to_string(yol)
        .unwrap()
        .lines()
        .map(|s| serde_json::from_str::<Value>(s).unwrap())
        .filter(|v| v["tur"] == tur)
        .collect();
    assert_eq!(satirlar.len(), sayi);
    let farklar: Vec<String> = satirlar
        .iter()
        .filter_map(|v| {
            let beklenen = Value::from(alanlar.iter().map(|a| v[*a].clone()).collect::<Vec<_>>());
            let bulunan = islem(v);
            (bulunan != beklenen).then(|| format!("{v}\n  rust {bulunan}\n  c#   {beklenen}"))
        })
        .collect();
    assert!(
        farklar.is_empty(),
        "{} fark\n{}",
        farklar.len(),
        farklar[..farklar.len().min(4)].join("\n")
    );
}

fn yazi(v: &Value) -> &str {
    v.as_str().unwrap()
}

fn an(v: &Value) -> LocalTime {
    let n = |i: usize| v.get(i).and_then(Value::as_i64).unwrap_or(0);
    LocalTime {
        year: n(0),
        month: n(1) as u32,
        day: n(2) as u32,
        hour: n(3) as u32,
        minute: n(4) as u32,
    }
}

#[test]
fn baslik_ve_satir_baglama_ayni() {
    let alanlar = ["baslik", "bagli", "sonu", "yalitik"];
    karsilastir("metin", 6000, &alanlar, |v| {
        let m = yazi(&v["metin"]);
        json!([title(m, yazi(&v["dil"])), bind(m), bind_end(m), isolate(m)])
    });
}

#[test]
fn sayi_yuzde_ve_boyut_bicimi_ayni() {
    let alanlar = ["kaliplar", "binlik", "yuzde", "isaretli", "bayt"];
    karsilastir("sayi", 1680, &alanlar, |v| {
        let k = culture(yazi(&v["dil"]));
        let x = v["x"].as_f64().unwrap();
        let kaliplar =
            ["0", "0.0", "0.00", "0.#", "0.##", "0.###", "00"].map(|kalip| k.number(x, kalip));
        json!([
            kaliplar,
            k.grouped(x),
            k.percent(x),
            k.percent_precise(x),
            k.bytes(x as i64)
        ])
    });
}

#[test]
fn tarih_bicimi_ayni() {
    karsilastir("tarih", 2520, &["damga", "gun", "kisa"], |v| {
        let k = culture(yazi(&v["dil"]));
        let t = an(&v["an"]);
        json!([k.stamp(t), k.weekday_time(t), k.short(t)])
    });
}

#[test]
fn iki_yuz_yillik_iran_yilbasi_ayni() {
    karsilastir("nevruz", 201, &["yil"], |v| {
        let kisa = culture("fa").short(an(&v["an"]));
        let yil = v["yil"].as_i64().unwrap();
        json!([if kisa.starts_with(&format!("{yil}/1/1 ")) {
            yil
        } else {
            -1
        }])
    });
}

#[test]
fn dil_secimi() {
    let bilinen = ["de", "en", "tr", "zh-Hans"];
    let sec = |kayit, sistem| resolve(&bilinen, kayit, sistem);
    assert_eq!(sec(Some("TR"), Some("de-DE")), "tr");
    assert_eq!(sec(Some("xx"), Some("de-DE")), "de");
    assert_eq!(sec(None, Some("ZH-hans-CN")), "zh-Hans");
    assert_eq!(sec(None, Some("zh-TW")), "en");
    assert_eq!(sec(None, Some("ü")), "en");
    assert_eq!(sec(None, None), "en");
}

#[test]
fn yer_tutucu_doldurma() {
    assert_eq!(format_text("{0} / {1}", &["a", "b"]), "a / b");
    assert_eq!(format_text("{{0}} {0}}}", &["a"]), "{0} a}");
    for bozuk in [
        "{tarih} {0}",
        "{0} {1}",
        "{0",
        "a}0} {0}",
        "0} {0}",
        "{} {0}",
        "{+0}",
    ] {
        assert_eq!(format_text(bozuk, &["a"]), bozuk);
    }
    assert_eq!(format_text("{{0}}", &[]), "{{0}}");
}
