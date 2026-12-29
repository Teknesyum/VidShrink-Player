use std::collections::BTreeMap;

use serde_json::{Value, json};
use vidshrink_core::edit::EditTimeline;
use vidshrink_core::edit::export::codec::{self, SmartCutPacket};
use vidshrink_core::edit::export::{
    self, AudioSelection, EditExportSettings, ExportList, ExportMode, ExportPlan, ExportRequest,
    ExportSource, ExportStep, ExportTarget, MergeDecision, SmartCutPoint, chapters, merge,
    settings, tracks,
};
use vidshrink_core::media::MediaInfo;

#[path = "ortak/parca.rs"]
mod parca;
use parca::*;
#[path = "ortak/yazi.rs"]
mod yazi;
use yazi::*;
#[path = "ortak/katman.rs"]
mod katman;
use katman::*;

const KIPLER: [ExportMode; 3] = [ExportMode::Fast, ExportMode::Smart, ExportMode::Full];
const KARARLAR: [MergeDecision; 8] = [
    MergeDecision::Copy,
    MergeDecision::FullRequested,
    MergeDecision::Edits,
    MergeDecision::Settings,
    MergeDecision::AudioTrack,
    MergeDecision::NoKeyframes,
    MergeDecision::CutOffKeyframe,
    MergeDecision::Incompatible,
];

fn bilgi(v: &Value) -> MediaInfo {
    serde_json::from_value(v.clone()).unwrap()
}

fn iz(v: &Value) -> AudioSelection {
    match i(v) {
        -2 => AudioSelection::All,
        -1 => AudioSelection::None,
        x => AudioSelection::Track(x as usize),
    }
}

fn iz_yaz(a: AudioSelection) -> i64 {
    match a {
        AudioSelection::All => -2,
        AudioSelection::None => -1,
        AudioSelection::Track(x) => x as i64,
    }
}

fn kaynak_oku(v: &Value) -> (usize, ExportSource) {
    let kaynak = ExportSource {
        info: bilgi(&v[1]),
        keyframes: liste(&v[2], f),
        start_time: f(&v[3]),
        cuts: if v[4].is_null() {
            Vec::new()
        } else {
            liste(&v[4], |c| SmartCutPoint {
                time: f(&c[0]),
                packet: i(&c[1]) as usize,
            })
        },
    };
    (i(&v[0]) as usize, kaynak)
}

fn ayar_oku(v: &Value) -> EditExportSettings {
    EditExportSettings {
        width: n(&v[0]),
        height: n(&v[1]),
        fps: f(&v[2]),
        video_codec: s(&v[3]).to_owned(),
        crf: n(&v[4]),
        audio_kbps: n(&v[5]),
        audio_only: d(&v[6]),
    }
}

fn adim_yaz(a: &ExportStep) -> Value {
    let yer = |l: &Option<ExportList>| l.as_ref().map(|l| l.path.clone());
    let icerik = |l: &Option<ExportList>| l.as_ref().map(|l| l.content.clone());
    json!([
        a.args,
        sayi_yaz(a.duration_seconds),
        yer(&a.list),
        icerik(&a.list),
        yer(&a.audio_list),
        icerik(&a.audio_list),
        a.extra_lists
            .iter()
            .map(|l| json!([l.path, l.content]))
            .collect::<Value>()
    ])
}

fn plan_yaz(p: &ExportPlan) -> Value {
    let kip = |k: ExportMode| KIPLER.iter().position(|x| *x == k);
    let z = &p.forced_full;
    json!({
        "kip": [kip(p.requested), kip(p.effective)],
        "adim": p.steps.iter().map(adim_yaz).collect::<Value>(),
        "ters": p.reverse_over_limit,
        "sinir": sayi_yaz(p.reverse_limit_seconds),
        "yer": [p.output_path, p.work_directory],
        "hareket": p.motion_clips,
        "kayma": p.keyframe_leads.iter().map(|x| sayi_yaz(*x)).collect::<Value>(),
        "zorla": [z.text, z.effects, z.audio, z.merge, z.settings, z.transitions, z.music, z.layers],
        "karar": p.merge_decision.map(|k| KARARLAR.iter().position(|x| *x == k)),
        "yazi": p.subtitle.as_ref().map(|y| json!([y.path, y.content, y.fonts_directory])),
        "tip": p.font_families,
    })
}

fn egik(v: &Value) -> Value {
    match v {
        Value::String(x) => {
            let mut x = x.replace("C:/is\\", "C:/is/");
            for k in 0..10 {
                x = x.replace(&format!("C:/is/{k}\\"), &format!("C:/is/{k}/"));
            }
            Value::String(x)
        }
        Value::Array(x) => x.iter().map(egik).collect(),
        Value::Object(x) => x.iter().map(|(k, x)| (k.clone(), egik(x))).collect(),
        _ => v.clone(),
    }
}

fn planlari_bak(fark: &mut Fark, on: &str, v: &Value, beklenen: &Value, bulunan: &Value) {
    let (Some(b), Some(r)) = (beklenen.as_array(), bulunan.as_array()) else {
        fark.bak(&format!("{on}hata"), v, beklenen, bulunan.clone());
        return;
    };
    fark.bak(&format!("{on}sayi"), v, &json!(b.len()), json!(r.len()));
    for (b, r) in b.iter().zip(r) {
        assert_eq!(b.as_object().unwrap().len(), r.as_object().unwrap().len());
        for (ad, deger) in b.as_object().unwrap() {
            if !on.is_empty() && ad == "karar" {
                assert!(deger.is_null() && r[ad].is_null());
                continue;
            }
            fark.bak(&format!("{on}{ad}"), v, deger, r[ad].clone());
        }
    }
}

#[test]
fn aktarma_planlari_csharp_ile_ayni() {
    let mut fark = Fark::default();
    for v in satirlar("aktarma", "aktarma", 1000) {
        let kaynaklar: BTreeMap<_, _> = liste(&v["k"], kaynak_oku).into_iter().collect();
        let t = EditTimeline::new(durum_oku(&v), None, Vec::new()).unwrap();
        let ayar = ayar_oku(&v["ayar"]);
        let kodlayici = v["kodlayici"].as_array().cloned();
        let var_mi = |ad: &str| kodlayici.iter().flatten().any(|k| s(k) == ad);
        let lut = |yol: &str, karisim: i32| (karisim >= 100).then(|| yol.to_owned());
        let istek = ExportRequest {
            mode: KIPLER[i(&v["kip"]) as usize],
            memory_budget_bytes: i(&v["butce"]),
            settings: &ayar,
            audio: iz(&v["iz"]),
            drop_metadata: d(&v["meta"]),
            clip_chapters: d(&v["bolumlu"]),
            chapter_title: s(&v["baslik"]),
            has_encoder: kodlayici.is_some().then_some(&var_mi),
            lut_for_mix: &lut,
        };
        let cikti = s(&v["cikti"]);
        let hedef = ExportTarget {
            output: cikti,
            work: "C:/is",
        };
        let planlar = |p: Vec<ExportPlan>| p.iter().map(plan_yaz).collect::<Value>();
        let bulunan = if d(&v["parca"]) {
            let adet = t.clips().len().saturating_sub(i(&v["eksik"]) as usize);
            let yollar: Vec<_> = (0..adet)
                .map(|k| {
                    let yer = cikti.replace("/cikti/", &format!("/cikti/{k}-"));
                    (yer, format!("C:/is/{k}"))
                })
                .collect();
            let hedefler: Vec<_> = yollar
                .iter()
                .map(|(output, work)| ExportTarget { output, work })
                .collect();
            ya(
                export::build_segments(&t, &kaynaklar, &istek, &hedefler),
                planlar,
            )
        } else {
            ya(export::build(&t, &kaynaklar, &istek, hedef), |p| {
                planlar(vec![p])
            })
        };
        planlari_bak(&mut fark, "", &v, &egik(&v["s"]), &bulunan);
        if !v["tek"].is_null() {
            let tek = export::build_single(&t, &kaynaklar[&0], &istek, hedef);
            planlari_bak(
                &mut fark,
                "tek-",
                &v,
                &egik(&v["tek"]),
                &ya(tek, |p| planlar(vec![p])),
            );
        }
        let bolum = export::chapters_for(
            &t,
            &kaynaklar,
            istek.clip_chapters,
            istek.chapter_title,
            &[],
        );
        let bolum = ya(bolum, |b| {
            b.iter()
                .map(|b| json!([b.start.0, b.end.0, b.title]))
                .collect()
        });
        fark.bak("bolum", &v, &v["bolum"], bolum);
    }
}

#[test]
fn aktarma_yardimcilari_csharp_ile_ayni() {
    let mut fark = Fark::default();
    for v in satirlar("aktarma", "yardimci", 300) {
        let (m, es, secim) = (bilgi(&v["bilgi"]), bilgi(&v["es"]), iz(&v["iz"]));
        let (csv, cikti, basla) = (s(&v["csv"]), s(&v["cikti"]), f(&v["hasta"]));
        let ayar = ayar_oku(&v["ayar"]);
        let paketler = liste(&v["paketler"], |p| SmartCutPacket {
            time: f(&p[0]),
            key: d(&p[1]),
        });
        let (kareler, ilk) = export::parse_keyframes(csv);
        let mut beklenen = v.clone();
        beklenen["s"][2] = serde_json::to_value(bilgi(&v["s"][2])).unwrap();
        fark.hepsi(
            &[
                "cozulen", "izler", "secilen", "dil", "uyum", "atempo", "parcali", "seskopya",
                "itme", "kareler", "paketler", "kesimler", "kodlama", "gecersiz", "ayar", "isaret",
            ],
            &beklenen,
            vec![
                json!(iz_yaz(tracks::resolve(&m, secim))),
                json!(tracks::tracks(&m, secim)),
                serde_json::to_value(tracks::select(&m, secim)).unwrap(),
                json!(tracks::language(&m, secim)),
                json!(merge::check(&[&m, &es]).map_or(0, |u| u as i32 + 1)),
                json!(export::atempo_filter(hiz(&v["hiz"]))),
                json!(export::supports_segments(&m)),
                json!([
                    export::smart_audio_copies(&m, false, cikti),
                    export::smart_audio_copies(&m, true, cikti)
                ]),
                sayi_yaz(codec::copy_seek_nudge(&m)),
                json!([kareler, ilk]),
                codec::parse_packets(csv)
                    .iter()
                    .map(|p| json!([sayi_yaz(p.time), p.key]))
                    .collect(),
                codec::clean_cuts(&paketler, basla)
                    .iter()
                    .map(|p| json!([sayi_yaz(p.time), p.packet]))
                    .collect(),
                json!(codec::resolve(&m, None).map(|e| json!([
                    e.encoder,
                    e.video_args,
                    e.container,
                    e.extension,
                    e.output_tag
                ]))),
                json!(ayar.invalid()),
                json!([
                    ayar.preset(),
                    ayar.audio_bitrate(),
                    settings::audio_only_codec(cikti)
                ]),
                ya(chapters::markers(&m.chapters, basla), |i| {
                    i.iter().map(|x| json!([x.time(), x.name()])).collect()
                }),
            ],
        );
    }
}
