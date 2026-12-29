use serde_json::{Value, json};
use vidshrink_core::edit::{
    EditError, EditMarker, EditTimeline, EditTrack, EditTrackState,
    export::{ExportMode, tracks::AudioSelection},
    project::{EditProject, ProjectJobError, SourceStamp},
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

const VERI: &str = "proje";

fn damga(v: &Value) -> SourceStamp {
    SourceStamp {
        path: s(&v[0]).to_owned(),
        size: i(&v[1]),
        modified_utc_ticks: i(&v[2]),
    }
}

fn iz_oku(v: &Value) -> EditTrackState {
    let b = |n: usize| v[n].as_bool().unwrap();
    EditTrackState {
        muted: b(0),
        hidden: b(1),
        locked: b(2),
        solo: b(3),
    }
}

fn izler(t: &EditTimeline) -> Value {
    EditTrack::ALL
        .map(|iz| {
            let d = t.track(iz);
            json!([d.muted, d.hidden, d.locked, d.solo])
        })
        .to_vec()
        .into()
}

fn kur(g: &Value) -> EditProject {
    let ek = liste(&g["ek"], i);
    let mut t = EditTimeline::new(durum_oku(&g["d"]), g["sure"].as_i64(), ek).unwrap();
    for (iz, d) in EditTrack::ALL.into_iter().zip(liste(&g["iz"], iz_oku)) {
        t.set_track(iz, d);
    }
    let mut damgalar = liste(&g["damga"], damga).into_iter();
    let kaynak = damgalar.next().unwrap();
    let mut p = EditProject::from_timeline(kaynak, &t, damgalar.collect())
        .unwrap()
        .with_markers(liste(&g["isaret"], |m| {
            EditMarker::new(i(&m[0]), m[1].as_str()).unwrap()
        }));
    p.export_mode = g["kip"].as_str().map(str::to_owned);
    p.audio_track = AudioSelection::from_number(n(&g["ses"]));
    p
}

fn yok(_: &str) -> Option<String> {
    None
}

#[test]
fn proje_dosyasi_csharp_ile_ayni() {
    let mut fark = Fark::default();
    for v in satirlar(VERI, "proje", 160) {
        let p = kur(&v["g"]);
        fark.bak("yaz", &v["g"], &v["j"], json!(p.to_json()));
        let geri = EditProject::parse(s(&v["j"]), yok).unwrap();
        fark.bak("oku", &v["g"], &v["k"], json!(geri.to_json()));
        fark.bak("eksik", &v["g"], &v["eksik"], json!(geri.missing_luts));
        fark.bak(
            "sigar",
            &v["g"],
            &v["sigar"],
            json!(geri.fits_in(i(&v["sinir"]))),
        );

        let damgalar = liste(&v["g"]["damga"], damga);
        let degisen = usize::try_from(i(&v["degisen"])).ok();
        let bak = |yol: &str| {
            let sira = damgalar.iter().position(|d| d.path == yol)?;
            let mut d = damgalar[sira].clone();
            if Some(sira) == degisen {
                match i(&v["bozma"]) {
                    0 => return None,
                    1 => d.size += 1,
                    _ => d.modified_utc_ticks -= 1,
                }
            }
            Some(d)
        };
        let (is, bayat) = match geri.to_job(bak) {
            Ok(is) => {
                let kip = ExportMode::ALL.iter().position(|k| *k == is.mode);
                let is = json!({
                    "yollar": is.sources, "d": durum_yaz(is.timeline.state()), "kip": kip,
                    "ses": is.audio_track.number(), "iz": izler(&is.timeline),
                });
                (is, Value::Null)
            }
            Err(ProjectJobError::Stale(yol)) => (Value::Null, json!(yol)),
            Err(e) => panic!("{e}"),
        };
        fark.bak("is", &v["g"], &v["is_"], is);
        fark.bak("bayat", &v["g"], &v["bayat"], bayat);
    }
}

fn uygula(taban: &str, fark: &Value) -> String {
    let (bas, son) = (i(&fark[0]) as usize, i(&fark[1]) as usize);
    format!(
        "{}{}{}",
        &taban[..bas],
        s(&fark[2]),
        &taban[taban.len() - son..]
    )
}

#[test]
fn bozuk_proje_dosyasi_csharp_gibi_okunur() {
    let mut fark = Fark::default();
    let tabanlar = satirlar(VERI, "taban", 3);
    let bozuklar = satirlar(VERI, "bozuk", 5376);
    let bul = |ad: &str| {
        ad.replace('\\', "/")
            .ends_with("var.cube")
            .then(|| "K:var.cube".to_owned())
    };
    for v in &bozuklar {
        let taban = &tabanlar[i(&v["t"]) as usize];
        let girdi = uygula(s(&taban["taban"]), &v["g"]);
        let beklenen = match &v["s"] {
            Value::Null => Value::Null,
            f => json!(uygula(s(&taban["cikti"]), f)),
        };
        let p = EditProject::parse(&girdi, bul);
        let ornek = json!([v["g"], v["s"]]);
        fark.bak(
            "okunan",
            &ornek,
            &beklenen,
            json!(p.as_ref().map(EditProject::to_json)),
        );
        fark.bak(
            "eksik",
            &ornek,
            &v["eksik"],
            json!(p.map(|p| p.missing_luts)),
        );
    }
}

const KALIP: &str = r##"{"version":1,"source":{"path":"a","size":1,"modifiedUtcTicks":2},"sourceDuration":9,"clips":[{"start":0,"end":9,"speed":#,"reversed":false}]}"##;

#[test]
fn hiz_yazilari_ve_gecersiz_metin() {
    let mut fark = Fark::default();
    for v in satirlar(VERI, "hiz", 26) {
        let p = EditProject::parse(&KALIP.replace('#', s(&v["ham"])), yok);
        let hiz = p.map(|p| p.state.clips[0].speed().to_f64());
        fark.bak("hiz", &v["ham"], &v["s"], json!(hiz));
    }
    for v in satirlar(VERI, "metin", 8) {
        let var = EditProject::parse(s(&v["ham"]), yok).is_some();
        fark.bak("metin", &v["ham"], &v["s"], json!(var));
    }
}

#[test]
fn bos_kurgu_ve_eksik_damga_hata_verir() {
    let kaynak = damga(&json!(["a", 1, 2]));
    let t = EditTimeline::new(Default::default(), None, vec![5]).unwrap();
    assert_eq!(
        EditProject::from_timeline(kaynak.clone(), &t, Vec::new()),
        Err(EditError::SourceStamps)
    );
    let t = EditTimeline::new(Default::default(), None, Vec::new()).unwrap();
    let p = EditProject::from_timeline(kaynak.clone(), &t, Vec::new()).unwrap();
    assert_eq!(p.source_duration, 1);
    let is = p.to_job(|_| Some(kaynak.clone()));
    assert_eq!(
        is.unwrap_err(),
        ProjectJobError::Edit(EditError::EmptyTimeline)
    );
}
