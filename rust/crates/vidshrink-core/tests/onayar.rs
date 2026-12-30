use std::fs;
use std::time::Duration;

use serde_json::{Value, json};
use vidshrink_core::engine::codec::HostPlatform;
use vidshrink_core::engine::conversion::ConversionPlan;
use vidshrink_core::engine::plan::HdrPolicy;
use vidshrink_core::engine::presets::{self, ConversionPreset, PresetError, PresetProfile};
use vidshrink_core::engine::queue::{self, QueueStart};
use vidshrink_core::sayi::{bicim, genel};

fn satirlar(tur: &str, sayi: usize) -> Vec<Value> {
    let yol = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/veri/onayar.jsonl");
    let satirlar: Vec<Value> = fs::read_to_string(yol)
        .unwrap()
        .lines()
        .map(|s| serde_json::from_str::<Value>(s).unwrap())
        .filter(|v| v["tur"] == tur)
        .collect();
    assert_eq!(satirlar.len(), sayi);
    satirlar
}

fn hata(e: &PresetError) -> Value {
    json!({
        "hata": format!("{:?}", e.error),
        "ayrinti": e.detail,
        "anahtar": e.locale_key(),
        "ileti": e.to_string(),
    })
}

fn profiller(p: &[PresetProfile]) -> Value {
    let secenekler: Vec<Value> = p
        .iter()
        .map(|x| x.plan_options(presets::DEFAULT_TARGET_MB))
        .map(|o| {
            json!([
                genel(o.target_mb),
                format!("{:?}", o.intent),
                format!("{:?}", o.codec),
                format!("{:?}", o.fill_policy),
                o.fixed_resolution,
                o.locked_audio_kbps,
                o.locked_codec,
                o.drop_metadata
            ])
        })
        .collect();
    json!({
        "yazi": presets::serialize(p),
        "secenekler": secenekler,
        "uzantilar": p.iter().map(|x| presets::delivered_extension(x.container)).collect::<Vec<_>>(),
    })
}

fn hedefi_yaziya_cevir(mut v: Value) -> Value {
    if let Some(secenekler) = v.get_mut("secenekler").and_then(Value::as_array_mut) {
        for s in secenekler {
            s[0] = json!(genel(s[0].as_f64().unwrap()));
        }
    }
    v
}

fn baska_platformun_kodlayicisi(metin: &str) -> bool {
    HostPlatform::current() != HostPlatform::Windows
        && ["_vaapi", "_mf", "_videotoolbox"]
            .iter()
            .any(|ek| metin.contains(ek))
}

fn karsilastir(tur: &str, sayi: usize, islem: impl Fn(&str) -> Value) {
    let farklar: Vec<String> = satirlar(tur, sayi)
        .into_iter()
        .filter(|v| !baska_platformun_kodlayicisi(v["metin"].as_str().unwrap()))
        .filter_map(|v| {
            let bulunan = islem(v["metin"].as_str().unwrap());
            let beklenen = hedefi_yaziya_cevir(v["sonuc"].clone());
            (bulunan != beklenen)
                .then(|| format!("{}\n  C#   {beklenen}\n  Rust {bulunan}", v["metin"]))
        })
        .collect();
    assert!(
        farklar.is_empty(),
        "{} fark\n{}",
        farklar.len(),
        farklar[..farklar.len().min(12)].join("\n")
    );
}

#[test]
fn gomulu_onayarlar_csharp_ile_ayni() {
    let v = &satirlar("gomulu", 1)[0];
    assert_eq!(
        profiller(presets::built_in()),
        hedefi_yaziya_cevir(v["sonuc"].clone())
    );
}

#[test]
fn kucult_onayari_csharp_ile_ayni() {
    karsilastir("kucult", 782, |m| {
        presets::parse(m).map_or_else(|e| hata(&e), |p| profiller(&p))
    });
}

#[test]
fn donustur_onayari_csharp_ile_ayni() {
    karsilastir("donustur", 418, |m| {
        presets::parse_conversion(m)
            .map_or_else(|e| hata(&e), |p| json!(presets::serialize_conversion(&p)))
    });
}

#[test]
fn elfreni_cevirisi_csharp_ile_ayni() {
    karsilastir("elfreni", 596, |m| {
        presets::translate(m).map_or_else(
            |e| hata(&e),
            |liste| {
                liste
                    .iter()
                    .map(|t| {
                        let notlar: Vec<Value> = t
                            .notes
                            .iter()
                            .map(|n| {
                                json!([
                                    n.field,
                                    format!("{:?}", n.outcome),
                                    format!("{:?}", n.reason),
                                    n.value,
                                    n.locale_key()
                                ])
                            })
                            .collect();
                        json!({
                            "ad": t.preset_name,
                            "yazi": presets::serialize(std::slice::from_ref(&t.profile)),
                            "notlar": notlar,
                        })
                    })
                    .collect()
            },
        )
    });
}

#[test]
fn onayardan_plan_csharp_ile_ayni() {
    for v in satirlar("plan", 700) {
        let onayar: ConversionPreset = serde_json::from_value(v["onayar"].clone()).unwrap();
        let hdr: HdrPolicy = serde_json::from_value(v["hdr"].clone()).unwrap();
        let beklenen: ConversionPlan = serde_json::from_value(v["plan"].clone()).unwrap();
        assert_eq!(onayar.plan(hdr), beklenen, "{v}");
    }
}

#[test]
fn zamanlama_csharp_ile_ayni() {
    let sure =
        |tick: i64| Duration::new(tick as u64 / 10_000_000, (tick % 10_000_000) as u32 * 100);
    for v in satirlar("zaman", 600) {
        let kip = if v["kip"] == "At" {
            QueueStart::At
        } else {
            QueueStart::After
        };
        let gun = sure(v["gun"].as_i64().unwrap());
        assert_eq!(
            queue::start_delay(kip, v["metin"].as_str().unwrap(), gun),
            v["bekle"].as_i64().map(sure),
            "{v}"
        );
    }
}

#[test]
fn tam_o_saatte_baslatma_ertesi_gune_kalir() {
    let on = Duration::from_secs(10 * 3600);
    let gun = Duration::from_secs(24 * 3600);
    let bekle = |simdi| queue::start_delay(QueueStart::At, "10:00", simdi);
    assert_eq!(bekle(on), Some(gun));
    assert_eq!(
        bekle(on - Duration::from_nanos(1)),
        Some(Duration::from_nanos(1))
    );
}

#[test]
fn yuva_hesabi_csharp_ile_ayni() {
    for v in satirlar("yuva", 300) {
        let n = |ad: &str| usize::try_from(v[ad].as_i64().unwrap()).unwrap_or(0);
        let dur = v["dur"].as_bool().unwrap();
        let (bekleyen, kosan) = (n("bekleyen"), n("kosan"));
        assert_eq!(
            queue::start_count(bekleyen, kosan, n("sinir"), dur),
            n("baslar"),
            "{v}"
        );
        if v["bekleyen"].as_i64() >= Some(0) {
            assert_eq!(
                queue::drained(bekleyen, kosan, dur, n("biten")),
                v["bosaldi"].as_bool().unwrap(),
                "{v}"
            );
        }
        assert_eq!(queue::max_parallel(n("islemci")), n("azami"), "{v}");
        assert_eq!(
            queue::clamp_parallel(n("istek"), n("islemci")),
            n("kisik"),
            "{v}"
        );
    }
}

#[test]
fn defter_csharp_ile_ayni() {
    for v in satirlar("defter", 25) {
        let isler = queue::read_journal(v["metin"].as_str().unwrap());
        assert_eq!(queue::write_journal(&isler), v["yazi"], "{v}");
    }
}

#[test]
fn defter_is_ayarlarini_tasir() {
    use vidshrink_core::json::Json;

    let ayar = Json::Obj(vec![
        ("codec".into(), Json::Str("libx265".into())),
        ("crf".into(), Json::Num("23.5".into())),
    ]);
    let is = |options| queue::JournalJob {
        path: "a.mp4".into(),
        target_mb: 8.5,
        ceiling: true,
        options,
    };
    let isler = vec![is(Some(ayar)), is(None)];
    let metin = queue::write_journal(&isler);
    assert_eq!(metin.matches("\"options\"").count(), 1);
    assert_eq!(queue::read_journal(&metin), isler);
}

#[test]
fn sayi_yazimi_csharp_ile_ayni() {
    for v in satirlar("genel", 24) {
        let x = f64::from_bits(v["x"].as_str().unwrap().parse::<i64>().unwrap() as u64);
        assert_eq!(genel(x), v["genel"].as_str().unwrap(), "{v}");
        if let Some(kalip) = v["kalip"].as_str() {
            assert_eq!(bicim(x, "0.##"), kalip, "{v}");
        }
    }
}

#[test]
fn iceri_alma_ve_kaydetme() {
    let hazir = &presets::built_in()[1];
    let ayrilmis = presets::import(&presets::serialize(std::slice::from_ref(hazir))).unwrap_err();
    assert_eq!(ayrilmis.to_string(), format!("ReservedId: {}", hazir.id));

    let benim = PresetProfile {
        id: "Benim".into(),
        kind: presets::PresetKind::Platform,
        chip: Some("x".into()),
        ..hazir.clone()
    };
    let alinan = presets::import(&presets::serialize(std::slice::from_ref(&benim))).unwrap();
    assert_eq!(alinan[0].kind, presets::PresetKind::User);
    assert_eq!(alinan[0].chip, None);

    let ikinci = PresetProfile {
        id: "BENIM".into(),
        target_mb: Some(3.0),
        ..benim.clone()
    };
    let liste = presets::save(alinan, ikinci).unwrap();
    assert_eq!(liste.len(), 1);
    assert_eq!(liste[0].target_mb, Some(3.0));
    assert!(presets::save(liste, hazir.clone()).is_err());
}
