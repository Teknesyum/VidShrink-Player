use serde_json::Value;
use vidshrink_core::sayi::{bicim, yuvarla, yuvarla_uzak};

#[test]
fn csharp_ile_birebir() {
    let mut farklar = Vec::new();
    let mut olculen = 0;
    for satir in include_str!("veri/sayi.jsonl").lines() {
        let v: Value = serde_json::from_str(satir).unwrap();
        let x = v["x"].as_f64().unwrap();
        for (ad, islem) in [
            ("cift", yuvarla as fn(f64, u32) -> f64),
            ("uzak", yuvarla_uzak),
        ] {
            for (d, beklenen) in v[ad].as_array().unwrap().iter().enumerate() {
                let beklenen = beklenen.as_f64().unwrap();
                let gelen = islem(x, d as u32);
                olculen += 1;
                if gelen.to_bits() != beklenen.to_bits() {
                    farklar.push(format!("{ad} {x} {d}: {gelen} != {beklenen}"));
                }
            }
        }
        for (kalip, beklenen) in v["bicim"].as_object().unwrap() {
            let gelen = bicim(x, kalip);
            olculen += 1;
            if gelen != beklenen.as_str().unwrap() {
                farklar.push(format!("{x} {kalip}: {gelen} != {beklenen}"));
            }
        }
    }
    assert!(olculen > 0);
    assert!(
        farklar.is_empty(),
        "{} / {olculen} fark:\n{}",
        farklar.len(),
        farklar[..farklar.len().min(25)].join("\n")
    );
}
