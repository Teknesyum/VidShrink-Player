use std::collections::BTreeMap;

use serde_json::{Map, Value, json};
use vidshrink_core::edit::ass;
use vidshrink_core::edit::filters::SourceShape;
use vidshrink_core::edit::look::{EditLook, part_time};
use vidshrink_core::edit::preview::{EdlPatch, EdlPreview, exact_seconds};
use vidshrink_core::edit::{EditError, EditState, EditTimeline, TextLayer};

#[path = "ortak/parca.rs"]
mod parca;
use parca::*;
#[path = "ortak/yazi.rs"]
mod yazi;
use yazi::*;

fn hazir_lut(yol: &str, karisim: i32) -> Option<String> {
    (karisim >= 100).then(|| yol.to_owned())
}

fn kur(v: &Value) -> Result<EdlPreview, EditError> {
    let durum = EditState {
        clips: liste(&v["c"], parca_oku),
        frame: kare(&v["f"]),
        ..EditState::default()
    };
    let gecis: BTreeMap<usize, String> =
        liste(&v["gecis"], |g| (i(&g[0]) as usize, s(&g[1]).into()))
            .into_iter()
            .collect();
    let yama = liste(&v["yama"], |y| EdlPatch {
        clip: i(&y[0]) as usize,
        from: i(&y[1]),
        to: i(&y[2]),
        path: s(&y[3]).into(),
    });
    EdlPreview::new(
        liste(&v["yollar"], |y| s(y).into()),
        &EditTimeline::new(durum, None, Vec::new())?,
        &gecis,
        &yama,
    )
}

fn sonuc(v: &Value, p: &EdlPreview) -> Map<String, Value> {
    let sekil = SourceShape {
        width: n(&v["w"]),
        height: n(&v["h"]),
        par_num: n(&v["pn"]),
        par_den: n(&v["pd"]),
    };
    let g = EditLook::new(p, sekil, &hazir_lut);
    let (zt, ze) = (liste(&v["zt"], i), liste(&v["ze"], i));
    let yazilar = liste(&v["t"], yazi_oku);
    let parcalar: Vec<Value> = p
        .parts()
        .iter()
        .map(|x| {
            json!([
                x.timeline_start,
                x.timeline_end(),
                x.edl_start,
                x.edl_end(),
                x.head,
                x.tail,
                x.blend,
                x.ratio,
                x.head_consumed(),
                x.tail_consumed(),
                x.source_from(),
                x.clip.source
            ])
        })
        .collect();
    let bak = |r: Result<usize, EditError>| ya(r, |x| json!(x));
    let sure = |r: Result<i64, EditError>| ya(r, |x| json!(x));
    let deger = json!({
        "parca": parcalar,
        "uri": p.uri(),
        "belge": p.document(),
        "sure": [p.timeline_duration(), p.edl_duration()],
        "gecisli": p.has_blends(),
        "edl": zt.iter().map(|z| sure(p.to_edl(*z))).collect::<Value>(),
        "cizelge": ze.iter().map(|z| sure(p.to_timeline(*z))).collect::<Value>(),
        "pt": zt.iter().map(|z| bak(p.part_at_timeline(*z))).collect::<Value>(),
        "pe": ze.iter().map(|z| bak(p.part_at_edl(*z))).collect::<Value>(),
        "ps": liste(&v["sn"], f).iter().map(|z| bak(p.part_at_seconds(*z))).collect::<Value>(),
        "zaman": p.parts().iter().map(part_time).collect::<Vec<_>>(),
        "bicim": p.parts().iter().map(|x| g.geometry(x)).collect::<Vec<_>>(),
        "tuval": g.canvas,
        "video": g.timed_video,
        "ses": g.timed_audio,
        "ass": ya(ass::write_preview(&yazilar, sekil.width, sekil.height, p), |x| json!(x)),
    });
    let Value::Object(deger) = deger else {
        unreachable!()
    };
    deger
}

#[test]
fn onizleme_csharp_ile_ayni() {
    let mut fark = Fark::default();
    for v in satirlar("onizleme", "onizleme", 500) {
        match kur(&v) {
            Err(_) => fark.bak("kurulus", &v, &v["s"], json!("hata")),
            Ok(p) => {
                for (ad, bulunan) in sonuc(&v, &p) {
                    fark.bak(&ad, &v, &v["s"][&ad], bulunan);
                }
            }
        }
    }
}

#[test]
fn altyazi_belgesi_csharp_ile_ayni() {
    let mut fark = Fark::default();
    for v in satirlar("onizleme", "ass", 500) {
        let yazilar: Vec<TextLayer> = liste(&v["t"], yazi_oku);
        let belge = ass::write(&yazilar, n(&v["w"]), n(&v["h"]));
        fark.bak("ass", &v, &v["s"], ya(belge, |x| json!(x)));
    }
}

#[test]
fn zaman_ve_renk_yazimi_csharp_ile_ayni() {
    let mut fark = Fark::default();
    for v in satirlar("onizleme", "an", 300) {
        let z = i(&v["z"]);
        fark.hepsi(
            &["damga", "saniye", "renk"],
            &v,
            vec![
                json!(ass::timestamp(z)),
                json!(exact_seconds(z)),
                json!(ass::color(i(&v["renk"]) as u32)),
            ],
        );
    }
}
