mod ortak;

use std::collections::{BTreeMap, HashMap};

use ortak::{Yetenek, farklari_yaz};
use serde_json::{Value, json};
use vidshrink_core::engine::conversion::{self, ConversionContext, ConversionPlan};
use vidshrink_core::engine::custom_arguments::{self, CustomArgumentProblem};
use vidshrink_core::engine::gif::{self, GifStep};
use vidshrink_core::engine::{chapters, intermediate};
use vidshrink_core::media::MediaInfo;

const SATIR: usize = 7872;

fn plan_satiri(
    v: &Value,
    kaynaklar: &HashMap<String, MediaInfo>,
    yetenekler: &HashMap<String, Yetenek>,
) -> Value {
    let info = &kaynaklar[v["kaynak"].as_str().unwrap()];
    let yetenek = &yetenekler[v["yetenek"].as_str().unwrap()];
    let plan: ConversionPlan = serde_json::from_value(v["plan"].clone()).unwrap();
    let cikti = v["cikti"].as_str().unwrap();
    let kur = |palette, pass, pass_log| match conversion::build(
        info,
        &plan,
        cikti,
        ConversionContext {
            palette,
            availability: Some(yetenek),
            pass,
            pass_log,
            null_sink: "NUL",
        },
    ) {
        Ok(args) => json!(args),
        Err(hata) => json!(hata.to_string()),
    };
    let hatalar = conversion::validate(info, &plan);
    let iki = conversion::uses_two_pass(info, &plan);
    let mut komutlar = vec![kur(None, 0, None)];
    if hatalar.is_empty() && plan.gif() {
        komutlar.push(kur(Some("palet.png"), 0, None));
    }
    if hatalar.is_empty() && iki {
        komutlar.extend([1, 2].map(|gecis| kur(None, gecis, Some("gecis"))));
    }
    let plan_notlari = conversion::notes(&plan, Some(info));
    json!({
        "hatalar": hatalar,
        "komutlar": komutlar,
        "iki": iki,
        "notlar": plan_notlari.iter().map(|n| format!("{n:?}")).collect::<Vec<_>>(),
        "bolumler": chapters::metadata(info, &plan),
        "sesten": conversion::makes_video_from_audio(info, &plan),
        "sigar": conversion::container_fits_source(&plan.container, info, plan.audio_visual),
        "sesSaniye": conversion::audio_video_seconds(info, &plan),
        "acilir": conversion::container_available(&plan.container, Some(yetenek)),
    })
}

fn metin_satiri(v: &Value) -> Value {
    match custom_arguments::parse(v["metin"].as_str().unwrap()) {
        Ok(args) => json!({ "arguments": args, "problem": "None", "offender": null }),
        Err(sorun) => {
            let (ad, sozcuk) = match sorun {
                CustomArgumentProblem::UnclosedQuote => ("UnclosedQuote", None),
                CustomArgumentProblem::Forbidden(s) => ("Forbidden", Some(s)),
                CustomArgumentProblem::StrayValue(s) => ("StrayValue", Some(s)),
            };
            json!({ "arguments": [], "problem": ad, "offender": sozcuk })
        }
    }
}

fn gif_satiri(v: &Value, kaynaklar: &HashMap<String, MediaInfo>) -> Value {
    let info = &kaynaklar[v["kaynak"].as_str().unwrap()];
    let plan: ConversionPlan = serde_json::from_value(v["plan"].clone()).unwrap();
    let basamaklar = gif::ladder_for(info, &plan);
    let su = v["su"].as_u64().unwrap() as usize;
    let sayi = |alan: &str| v[alan].as_i64().unwrap();
    let yaz = |b: &GifStep| json!([b.fps, b.width, b.height, b.colors]);
    json!({
        "basamaklar": basamaklar.iter().map(yaz).collect::<Vec<_>>(),
        "sonraki": gif::next_step(&basamaklar, su, sayi("olculen"), sayi("hedef")),
        "tavan": gif::target_for(info, "gif", v["mb"].as_f64().unwrap()),
    })
}

fn secenek_satiri(v: &Value) -> Value {
    let kodek = v["kodek"].as_str().unwrap();
    json!({
        "hazir": conversion::preset_options(kodek),
        "ayar": conversion::tune_options(kodek),
        "profil": conversion::profile_options(kodek),
        "duzey": conversion::level_options(kodek),
        "iki": conversion::two_pass_available(kodek),
    })
}

fn ara_satiri(v: &Value) -> Value {
    let id = v["id"].as_str().unwrap();
    let ara = intermediate::from_id(id).unwrap();
    json!({
        "encoder": ara.encoder,
        "profile": ara.profile,
        "pixelFormat": ara.pixel_format,
        "id": ara.id(),
    })
}

#[test]
fn donusturme_csharp_ile_ayni() {
    let veri = include_str!("veri/donustur.jsonl");
    let mut kaynaklar = HashMap::new();
    let mut yetenekler = HashMap::new();
    let mut sayim = BTreeMap::<String, usize>::new();
    let mut dagilim = BTreeMap::<String, (usize, Vec<String>)>::new();
    let mut toplam = 0;
    let mut bozuk = 0;
    for satir in veri.lines() {
        let v: Value = serde_json::from_str(satir).unwrap();
        let tur = v["tur"].as_str().unwrap();
        toplam += 1;
        *sayim.entry(tur.to_owned()).or_default() += 1;
        let ad = || v["ad"].as_str().unwrap().to_owned();
        let gelen = match tur {
            "kaynak" => {
                kaynaklar.insert(ad(), serde_json::from_value(v["bilgi"].clone()).unwrap());
                continue;
            }
            "yetenek" => {
                let y = &v["yetenek"];
                let yetenek = Yetenek {
                    kodekler: serde_json::from_value(y["kodekler"].clone()).unwrap(),
                    secenekler: y["secenekler"].as_bool().unwrap(),
                    hdr10: y["hdr10"].as_str().map(str::to_owned),
                };
                yetenekler.insert(ad(), yetenek);
                continue;
            }
            "plan" => plan_satiri(&v, &kaynaklar, &yetenekler),
            "metin" => metin_satiri(&v),
            "gif" => gif_satiri(&v, &kaynaklar),
            "secenek" => secenek_satiri(&v),
            "ara" => ara_satiri(&v),
            _ => panic!("bilinmeyen tür: {tur}"),
        };
        let beklenen: Value = gelen
            .as_object()
            .unwrap()
            .keys()
            .map(|k| (k.clone(), v[k].clone()))
            .collect::<serde_json::Map<_, _>>()
            .into();
        let mut farklar = Vec::new();
        farklari_yaz(tur, &gelen, &beklenen, &mut farklar);
        bozuk += usize::from(!farklar.is_empty());
        for (alan, fark) in farklar {
            let kayit = dagilim.entry(alan).or_default();
            kayit.0 += 1;
            if kayit.1.len() < 4 {
                kayit
                    .1
                    .push(format!("{fark}\n    {} {}", v["kaynak"], v["plan"]));
            }
        }
    }
    let ozet: Vec<_> = dagilim
        .iter()
        .map(|(alan, (n, ornek))| format!("{alan}: {n}\n{}", ornek.join("\n")))
        .collect();
    assert!(bozuk == 0, "{bozuk}/{toplam}\n{}", ozet.join("\n"));
    assert_eq!(toplam, SATIR);
    assert_eq!(sayim["plan"], 7000);
}
