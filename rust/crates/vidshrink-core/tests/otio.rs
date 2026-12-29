use serde_json::{Value, json};
use vidshrink_core::edit::{
    EditMarker, EditTimeline,
    cut_list::CutListContext,
    project::{ProjectJobError, SourceStamp, otio},
};

#[path = "ortak/parca.rs"]
mod parca;
use parca::*;
#[path = "ortak/yazi.rs"]
mod yazi;
use yazi::*;
#[path = "ortak/katman.rs"]
mod katman;
use katman::*;

const VERI: &str = "otio";
const OKU: usize = 1065;

fn isaret_oku(v: &Value) -> EditMarker {
    EditMarker::new(i(&v[0]), v[1].as_str()).unwrap()
}

fn damga(yol: &str) -> Option<SourceStamp> {
    Some(SourceStamp {
        path: yol.to_owned(),
        size: 1000,
        modified_utc_ticks: 5,
    })
}

#[test]
fn otio_yazimi_csharp_ile_ayni() {
    let mut fark = Fark::default();
    for v in satirlar(VERI, "otioyaz", 95) {
        let g = &v["g"];
        let t =
            EditTimeline::new(durum_oku(&g["d"]), g["sure"].as_i64(), liste(&g["ek"], i)).unwrap();
        let yollar = liste(&g["yollar"], |y| s(y).to_owned());
        let baglam = CutListContext {
            has_audio: d(&g["hasAudio"]),
            title: g["title"].as_str(),
            ..CutListContext::new(&yollar, f(&g["hiz"]))
        };
        let isaretler = liste(&g["isaretler"], isaret_oku);
        let yazi = otio::write(&t, &baglam, &isaretler);
        fark.bak("yaz", g, &v["s"], ya(yazi, |t| json!(t)));
    }
}

#[test]
fn otio_okumasi_csharp_ile_ayni() {
    let mut fark = Fark::default();
    for v in satirlar(VERI, "otiooku", OKU) {
        let okunan = otio::read(s(&v["metin"])).map(|o| {
            json!([
                o.name,
                sayi_yaz(o.fps),
                o.sources,
                o.durations,
                parcalar(&o.clips),
                o.texts.iter().map(yazi_yaz).collect::<Value>(),
                o.markers
                    .iter()
                    .map(|m| json!([m.time(), m.name()]))
                    .collect::<Value>(),
                o.music.as_ref().map(muzik_yaz),
                o.skipped
            ])
        });
        fark.bak("oku", &v["metin"], &v["s"], json!(okunan));
    }
}

#[test]
fn okunan_otio_projeye_doner() {
    let mut kurulan = 0;
    for v in satirlar(VERI, "otiooku", OKU) {
        let Some(okunan) = otio::read(s(&v["metin"])) else {
            continue;
        };
        let proje = okunan.to_project(damga).unwrap();
        assert_eq!(proje.markers, okunan.markers);
        assert_eq!(proje.source.path, okunan.sources[0]);
        assert_eq!(proje.extra_sources.len(), okunan.sources.len() - 1);
        assert_eq!(proje.state.music, okunan.music);
        let son = okunan.sources.last().unwrap();
        let eksik = okunan.to_project(|yol| if yol == son { None } else { damga(yol) });
        assert_eq!(eksik, Err(ProjectJobError::Stale(son.clone())));
        kurulan += 1;
    }
    assert!(kurulan > 500, "{kurulan}");
}
