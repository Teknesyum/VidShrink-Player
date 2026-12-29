use std::collections::BTreeMap;

use serde_json::{Value, json};
use vidshrink_core::edit::export::codec::{self, SmartCutPacket};
use vidshrink_core::edit::export::{
    self, AudioSelection, EditExportSettings, ExportList, ExportMode, ExportPlan, ExportRequest,
    ExportSource, ExportStep, ExportTarget, MergeDecision, SmartCutPoint, chapters, merge,
    settings, tracks,
};
use vidshrink_core::edit::{
    ClipSpeed, EditClip, EditState, EditTimeline, TICKS_PER_SECOND, TextLayer,
};
use vidshrink_core::media::{ChapterMark, MediaInfo};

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

fn bolum(start_seconds: f64, end_seconds: f64) -> ChapterMark {
    ChapterMark {
        number: 1,
        start_seconds,
        end_seconds,
        title: None,
    }
}

fn iki_klip(texts: Vec<TextLayer>) -> EditTimeline {
    let klip = |a, b| EditClip::new(a * SANIYE, b * SANIYE, ClipSpeed::default(), false).unwrap();
    let durum = EditState {
        clips: vec![klip(0, 10), klip(20, 30)],
        texts,
        ..EditState::default()
    };
    EditTimeline::new(durum, None, Vec::new()).unwrap()
}

const SANIYE: i64 = TICKS_PER_SECOND;

#[test]
fn baslangictan_once_biten_bolum_duser() {
    let b = [bolum(0.0, 5.0), bolum(5.0, 10.0), bolum(8.0, 14.0)];
    assert_eq!(chapters::relative(&b, 10.0), [bolum(0.0, 4.0)]);
}

#[test]
fn bolumler_gecis_payi_kadar_kayar() {
    let b = BTreeMap::from([(0, vec![bolum(2.0, 8.0), bolum(22.0, 28.0)])]);
    let c = chapters::shifted(&iki_klip(Vec::new()), &b, "{0}", &[1.0, 3.0]).unwrap();
    let yer: Vec<_> = c.iter().map(|b| (b.start.0, b.end.0)).collect();
    assert_eq!(
        yer,
        [(3, 9), (16, 22)].map(|(a, b)| (a * 10_000_000, b * 10_000_000))
    );
}

#[test]
fn gecmeli_goruntude_yalniz_mpeg2_akilli_kesilir() {
    let coz = |kodek: &str, gecmeli| {
        let info = MediaInfo {
            video_codec: kodek.to_owned(),
            pixel_format: Some("yuv420p".to_owned()),
            bit_depth: 8,
            is_interlaced: gecmeli,
            ..MediaInfo::default()
        };
        codec::resolve(&info, None).is_some()
    };
    assert_eq!(
        [
            coz("h264", false),
            coz("h264", true),
            coz("mpeg2video", true)
        ],
        [true, false, true]
    );
}

#[test]
fn tam_pay_kadar_yakin_paket_temiz_kesim_degil() {
    let paket = |time, key| SmartCutPacket { time, key };
    let kesim = |a, b| {
        let p = [paket(a, false), paket(0.0, true), paket(b, false)];
        codec::clean_cuts(&p, 0.0).len()
    };
    assert_eq!(
        [kesim(-1.0, 1.0), kesim(-1e-6, 1.0), kesim(-1.0, 1e-6)],
        [1, 0, 0]
    );
}

#[test]
fn sinirda_biten_yazi_komsu_parcayi_bozmaz() {
    let yazi = TextLayer::new("x", 2 * SANIYE, 10 * SANIYE).unwrap();
    let kaynaklar = BTreeMap::from([(
        0,
        ExportSource {
            info: MediaInfo {
                width: 640,
                height: 360,
                fps: 25.0,
                duration_seconds: 40.0,
                video_codec: "h264".to_owned(),
                ..MediaInfo::default()
            },
            keyframes: vec![0.0],
            start_time: 0.0,
            cuts: Vec::new(),
        },
    )]);
    let ayar = EditExportSettings::default();
    let lut = |yol: &str, _: i32| Some(yol.to_owned());
    let istek = ExportRequest {
        mode: ExportMode::Full,
        memory_budget_bytes: 0,
        settings: &ayar,
        audio: AudioSelection::All,
        drop_metadata: false,
        clip_chapters: false,
        chapter_title: "{0}",
        has_encoder: None,
        lut_for_mix: &lut,
    };
    let hedef = |output, work| ExportTarget { output, work };
    let hedefler = [hedef("a-1.mp4", "C:/is/1"), hedef("a-2.mp4", "C:/is/2")];
    let planlar =
        export::build_segments(&iki_klip(vec![yazi]), &kaynaklar, &istek, &hedefler).unwrap();
    assert_eq!(planlar.len(), 2);
}

#[test]
fn vp9_profili_bit_derinligiyle_eslesir() {
    let coz = |bicim: &str, derinlik, profil: &str| {
        let info = MediaInfo {
            video_codec: "vp9".to_owned(),
            pixel_format: Some(bicim.to_owned()),
            bit_depth: derinlik,
            video_profile: Some(profil.to_owned()),
            ..MediaInfo::default()
        };
        codec::resolve(&info, None).is_some()
    };
    assert!(coz("yuv420p", 8, "Profile 0"));
    assert!(coz("yuv420p10le", 10, "Profile 2"));
    assert!(!coz("yuv420p", 8, "Profile 2"));
    assert!(!coz("yuv420p10le", 10, "Profile 0"));
}

#[test]
fn mpeg2_bit_hizi_tam_esikte_kullanilir() {
    let coz = |total_bitrate_bps| {
        let info = MediaInfo {
            video_codec: "mpeg2video".to_owned(),
            pixel_format: Some("yuv420p".to_owned()),
            bit_depth: 8,
            total_bitrate_bps,
            ..MediaInfo::default()
        };
        codec::resolve(&info, None).unwrap().video_args
    };
    assert!(coz(200_000).contains(&"200000".to_owned()));
    assert!(coz(199_999).contains(&"-q:v".to_owned()));
}
