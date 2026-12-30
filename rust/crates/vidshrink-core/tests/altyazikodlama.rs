use std::fs;

use serde_json::{Value, json};
use vidshrink_core::subtitles::charset::{SubtitleCharset, ansi_code_page};

fn karsilastir(tur: &str, sayi: usize, islem: impl Fn(&Value) -> (Value, Value)) {
    let yol = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/veri/altyazikodlama.jsonl"
    );
    let satirlar: Vec<Value> = fs::read_to_string(yol)
        .unwrap()
        .lines()
        .map(|s| serde_json::from_str::<Value>(s).unwrap())
        .filter(|v| v["tur"] == tur)
        .collect();
    assert_eq!(satirlar.len(), sayi);
    for v in &satirlar {
        let (bulunan, beklenen) = islem(v);
        assert_eq!(bulunan, beklenen, "{v}");
    }
}

fn hex(v: &Value) -> Vec<u8> {
    v.as_str()
        .unwrap()
        .as_bytes()
        .chunks(2)
        .map(|c| u8::from_str_radix(std::str::from_utf8(c).unwrap(), 16).unwrap())
        .collect()
}

#[test]
fn kodlama_okumasi_csharp_ile_ayni() {
    karsilastir("oku", 282, |v| {
        let sayfa = v["sayfa"].as_i64().unwrap() as i32;
        let okunan = SubtitleCharset::read(&hex(&v["girdi"]), sayfa);
        let (sonuc, yazi) = match &okunan {
            SubtitleCharset::Utf8 => ("Utf8", None),
            SubtitleCharset::Converted { text, .. } => ("Converted", Some(text)),
            SubtitleCharset::Unknown => ("Unknown", None),
        };
        (
            json!([sonuc, okunan.name(), yazi]),
            json!([v["sonuc"], v["ad"], v["yazi"]]),
        )
    });
}

#[test]
fn tek_baytli_sayfalar_csharp_ile_ayni() {
    karsilastir("sayfa", 10, |v| {
        let sayfa = v["sayfa"].as_i64().unwrap() as i32;
        let harfler: Vec<u32> = (0x80..=0xff)
            .map(|b| match SubtitleCharset::read(&[0x41, 0xff, b], sayfa) {
                SubtitleCharset::Converted { text, .. } => text.chars().nth(2).unwrap() as u32,
                diger => panic!("{diger:?}"),
            })
            .collect();
        (json!(harfler), v["harfler"].clone())
    });
}

#[test]
fn dilin_sayfasi_csharp_ile_ayni() {
    karsilastir("dil", 42, |v| {
        (
            json!(ansi_code_page(v["dil"].as_str().unwrap())),
            v["sayfa"].clone(),
        )
    });
    assert_eq!(ansi_code_page("tr_TR.UTF-8"), 1254);
}
