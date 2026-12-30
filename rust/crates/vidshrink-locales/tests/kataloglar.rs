use std::fs;

use serde_json::Value;
use vidshrink_core::locale::{
    bind_end, format_text, is_right_to_left, is_untracked, isolate, title,
};
use vidshrink_locales::{choose, languages, load};

fn satirlar(tur: &str) -> Vec<Value> {
    let yol = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../vidshrink-core/tests/veri/dil.jsonl"
    );
    let hepsi: Vec<Value> = fs::read_to_string(yol)
        .unwrap()
        .lines()
        .map(|s| serde_json::from_str::<Value>(s).unwrap())
        .filter(|v| v["tur"] == tur)
        .collect();
    assert_eq!(hepsi.len(), 42);
    hepsi
}

fn yazi(v: &Value) -> &str {
    v.as_str().unwrap()
}

fn ozet(metin: &str) -> String {
    let h = metin.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |h, b| {
        (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3)
    });
    format!("{h:016x}")
}

fn anahtarlar() -> Vec<String> {
    let kok = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../../src/VidShrink.App/Locales/en"
    );
    let mut hepsi: Vec<String> = fs::read_dir(kok)
        .unwrap()
        .flat_map(|d| {
            let metin = fs::read_to_string(d.unwrap().path()).unwrap();
            let v: Value = serde_json::from_str(metin.trim_start_matches('\u{feff}')).unwrap();
            v.as_object().unwrap().keys().cloned().collect::<Vec<_>>()
        })
        .collect();
    hepsi.sort();
    hepsi.dedup();
    hepsi
}

#[test]
fn kirk_iki_dilin_butun_metinleri_ayni() {
    let anahtarlar = anahtarlar();
    let etiketler = languages();
    let mut farklar = Vec::new();
    for v in satirlar("katalog") {
        let dil = yazi(&v["dil"]);
        let s = load(dil);
        assert_eq!(v["sayi"], anahtarlar.len());
        let etiket = &etiketler.iter().find(|l| l.code == dil).unwrap().label;
        assert_eq!(etiket, yazi(&v["etiket"]));
        assert_eq!(is_right_to_left(dil), v["sagdan"]);
        assert_eq!(is_untracked(dil), v["araliksiz"]);
        let beklenen = yazi(&v["ozetler"]).as_bytes().chunks(16);
        assert_eq!(beklenen.len(), anahtarlar.len());
        for (anahtar, beklenen) in anahtarlar.iter().zip(beklenen) {
            let ham = s.get(anahtar);
            let baslik = title(ham, dil);
            let hepsi = [
                ham.to_owned(),
                s.format(anahtar, &["12,5", "mp4", "ملف", "x", "y"]),
                baslik.clone(),
                bind_end(&baslik),
                isolate(ham),
            ];
            if ozet(&hepsi.join("\u{1}")).as_bytes() != beklenen {
                farklar.push(format!("{dil} {anahtar}: {hepsi:?}"));
            }
        }
    }
    assert!(
        farklar.is_empty(),
        "{} fark\n{}",
        farklar.len(),
        farklar
            .iter()
            .map(|f| f.chars().take(45).collect::<String>())
            .step_by(60)
            .collect::<Vec<_>>()
            .join("\n")
    );
}

#[test]
fn dogrulama_cumleleri_ve_kodlama_isareti_ayni() {
    for v in satirlar("dogrulama") {
        let s = load(yazi(&v["dil"]));
        for cift in v["sonuclar"].as_array().unwrap() {
            assert_eq!(s.validation(yazi(&cift[0])), yazi(&cift[1]), "{cift}");
        }
    }
    for v in satirlar("isaret") {
        let s = load(yazi(&v["dil"]));
        assert_eq!(s.encode_marker(1, 2, 3), yazi(&v["sonuc"]));
    }
}

#[test]
fn eksik_anahtar_ve_bilinmeyen_dil() {
    let s = load("TR");
    assert_eq!(s.language(), "tr");
    assert_eq!(s.get("boyle.bir.anahtar.yok"), "boyle.bir.anahtar.yok");
    assert_eq!(load("xx").language(), "en");
    assert_eq!(choose(None, Some("pt-BR")), "pt");
    let anahtar = "main.unit.kbps-value";
    assert_eq!(
        s.display_format(anahtar, &["12"]),
        vidshrink_core::locale::bind(&title(&format_text(s.get(anahtar), &["12"]), "tr"))
    );
}

#[test]
fn yeni_arayuz_metinleri_iki_dilde_de_tam() {
    let oku = |dil: &str| -> std::collections::BTreeMap<String, String> {
        let yol = format!("{}/metinler/{dil}.json", env!("CARGO_MANIFEST_DIR"));
        serde_json::from_str(&fs::read_to_string(yol).unwrap()).unwrap()
    };
    let yerler = |metin: &str| -> Vec<bool> {
        (0..6)
            .map(|n| metin.contains(&format!("{{{n}}}")))
            .collect()
    };
    let (tr, en) = (oku("tr"), oku("en"));
    assert!(!tr.is_empty());
    assert_eq!(tr.keys().collect::<Vec<_>>(), en.keys().collect::<Vec<_>>());
    let (turkce, ingilizce, almanca) = (load("tr"), load("en"), load("de"));
    for (anahtar, metin) in &tr {
        assert_eq!(yerler(metin), yerler(&en[anahtar]), "{anahtar}");
        assert_eq!(turkce.get(anahtar), metin);
        assert_eq!(ingilizce.get(anahtar), en[anahtar]);
        assert_eq!(almanca.get(anahtar), en[anahtar]);
    }
}
