use serde_json::{Value, json};
use vidshrink_core::edit::{
    EditTimeline,
    cut_list::{self, CutListContext, CutListEntry, CutListFormat},
    subtitle::{self, SubtitleFormat},
    timecode,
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

const VERI: &str = "bicim";
const KESIM_OKU: usize = 1074;

fn girdi_yaz(e: &CutListEntry) -> Value {
    json!([
        e.start,
        e.end,
        e.label,
        e.speed.to_f64(),
        e.reversed,
        e.source
    ])
}

fn girdiler(e: &[CutListEntry]) -> Value {
    e.iter().map(girdi_yaz).collect()
}

#[test]
fn zaman_kodu_csharp_ile_ayni() {
    let mut fark = Fark::default();
    for v in satirlar(VERI, "zamankodu", 22) {
        let hiz = f(&v["hiz"]);
        let yaz = liste(&v["zamanlar"], |z| {
            ya(timecode::format(i(z), hiz), |t| json!(t))
        });
        fark.bak("yaz", &v["hiz"], &v["yaz"], yaz.into());
        for o in v["oku"].as_array().unwrap() {
            let m = s(&o[0]);
            fark.bak("mutlak", o, &o[1], json!(timecode::parse(m, hiz)));
            let goreli = timecode::parse_from(m, hiz, 4_804_800);
            fark.bak("goreli", o, &o[2], json!(goreli));
        }
    }
}

#[test]
fn dosya_adindan_bicim_csharp_ile_ayni() {
    let mut fark = Fark::default();
    for v in satirlar(VERI, "ad", 15) {
        let ad = s(&v["ad"]);
        let kesim =
            CutListFormat::of(ad).and_then(|b| CutListFormat::ALL.iter().position(|x| *x == b));
        let altyazi =
            SubtitleFormat::of(ad).and_then(|b| SubtitleFormat::ALL.iter().position(|x| *x == b));
        fark.bak("ad", &v, &v["s"], json!([kesim, altyazi]));
    }
}

#[test]
fn kesim_listesi_yazimi_csharp_ile_ayni() {
    let mut fark = Fark::default();
    for v in satirlar(VERI, "kesimyaz", 140) {
        let g = &v["g"];
        let t =
            EditTimeline::new(durum_oku(&g["d"]), g["sure"].as_i64(), liste(&g["ek"], i)).unwrap();
        let yollar = liste(&g["yollar"], |y| s(y).to_owned());
        let baglam = CutListContext {
            width: n(&g["width"]),
            height: n(&g["height"]),
            has_audio: d(&g["hasAudio"]),
            chapter_title: s(&g["chapterTitle"]),
            title: g["title"].as_str(),
            ..CutListContext::new(&yollar, f(&g["hiz"]))
        };
        let liste = cut_list::entries(&t);
        fark.bak("liste", g, &v["liste"], girdiler(&liste));
        for (e, c) in liste.iter().zip(t.clips()) {
            let p = e.to_clip().unwrap();
            assert_eq!(
                (p.source_start(), p.source_end(), p.speed(), p.reversed()),
                (c.source_start(), c.source_end(), c.speed(), c.reversed())
            );
            assert_eq!((p.label(), p.source), (c.label(), c.source));
        }
        for (k, bicim) in CutListFormat::ALL.into_iter().enumerate() {
            let yazi = cut_list::write(bicim, &t, &baglam);
            assert!(bicim.can_write() || yazi.is_err());
            fark.bak(&format!("{bicim:?}"), g, &v["s"][k], ya(yazi, |t| json!(t)));
        }
    }
}

#[test]
fn kesim_listesi_okumasi_csharp_ile_ayni() {
    let mut fark = Fark::default();
    for v in satirlar(VERI, "kesimoku", KESIM_OKU) {
        let g = &v["g"];
        let bicim = CutListFormat::ALL[i(&g[0]) as usize];
        let liste = cut_list::read(bicim, s(&g[1]), f(&g[2]), i(&g[3]));
        fark.bak(
            &format!("{bicim:?}"),
            g,
            &v["s"],
            json!(liste.as_deref().map(girdiler)),
        );
    }
}

#[test]
fn altyazi_okumasi_csharp_ile_ayni() {
    let mut fark = Fark::default();
    for v in satirlar(VERI, "altyazioku", 763) {
        let g = &v["g"];
        let bicim = SubtitleFormat::ALL[i(&g[0]) as usize];
        let satir = subtitle::read(bicim, s(&g[1]));
        let yaz = satir
            .as_ref()
            .map(|c| -> Value { c.iter().map(|c| json!([c.start, c.end, c.text])).collect() });
        fark.bak(&format!("{bicim:?}"), g, &v["s"], json!(yaz));
        let kat = satir.map(|c| -> Value {
            subtitle::to_layers(&c, i(&g[2]))
                .iter()
                .map(yazi_yaz)
                .collect()
        });
        fark.bak("kat", g, &v["kat"], json!(kat));
    }
}

#[test]
fn srt_yazimi_csharp_ile_ayni() {
    let mut fark = Fark::default();
    for v in satirlar(VERI, "srtyaz", 80) {
        let yazilar = liste(&v["g"], yazi_oku);
        let srt = subtitle::write_srt(&yazilar);
        fark.bak("srt", &v["g"], &v["s"], json!(srt));
        let bayt = SubtitleFormat::ALL
            .map(|b| ya(subtitle::bytes(b, &yazilar, 1920, 1080), |b| json!(b.len())));
        fark.bak("bayt", &v["g"], &v["bayt"], bayt.to_vec().into());
    }
    for v in satirlar(VERI, "srtzaman", 1) {
        let yaz = liste(&v["anlar"], |a| json!(subtitle::srt_time(i(a))));
        fark.bak("zaman", &v["anlar"], &v["s"], yaz.into());
    }
}
