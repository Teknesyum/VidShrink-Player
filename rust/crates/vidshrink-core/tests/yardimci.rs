use serde_json::{Value, json};
use vidshrink_core::edit::preview_clip::{
    LayerSpan, PreviewJob, pending_layers, pending_transitions,
};
use vidshrink_core::edit::remux::{self, RemuxRequest, RemuxTrack};
use vidshrink_core::edit::silence::{self, IdleAction, IdleSpan, SilenceCutOptions, SilenceScan};
use vidshrink_core::edit::still::{self, Hsl, StillShape};
use vidshrink_core::edit::{
    EditState, EditTimeline, audit, audit::AuditKind, auto_split::AutoSplit, peaks::AudioPeaks,
    peaks::PeakBucket, peaks::PeakBuilder, proxy, slideshow, strip, text_fonts, thumbnail,
};
use vidshrink_core::media::MediaInfo;
use vidshrink_core::metin::upper;

#[path = "ortak/parca.rs"]
mod parca;
use parca::*;
#[path = "ortak/yazi.rs"]
mod yazi;
use yazi::*;
#[path = "ortak/katman.rs"]
mod katman;
use katman::*;

const VERI: &str = "yardimci";
const EYLEMLER: [IdleAction; 3] = [IdleAction::Cut, IdleAction::Keep, IdleAction::Speed];
const TURLER: [AuditKind; 3] = [AuditKind::Silence, AuditKind::Black, AuditKind::Scene];

fn bilgi(v: &Value) -> MediaInfo {
    serde_json::from_value(v.clone()).unwrap()
}

fn metin(v: &Value) -> Option<String> {
    v.as_str().map(str::to_owned)
}

fn ayar(v: &Value) -> SilenceCutOptions {
    SilenceCutOptions {
        silence: d(&v[0]),
        black: d(&v[1]),
        threshold_db: f(&v[2]),
        min_seconds: f(&v[3]),
        padding_start_seconds: f(&v[4]),
        padding_end_seconds: f(&v[5]),
        audio_track: i(&v[6]) as i32,
    }
}

fn bos_oku(v: &Value) -> Vec<IdleSpan> {
    liste(v, |a| IdleSpan {
        start: f(&a[0]),
        end: f(&a[1]),
    })
}

fn bos_yaz(a: &[IdleSpan]) -> Value {
    a.iter().map(|x| json!([x.start, x.end])).collect()
}

fn tik_yaz(a: &[(i64, i64)]) -> Value {
    a.iter().map(|x| json!([x.0, x.1])).collect()
}

fn cizelge(v: &Value) -> EditTimeline {
    let durum = EditState {
        clips: liste(&v["c"], parca_oku),
        layers: if v["l"].is_null() {
            Vec::new()
        } else {
            liste(&v["l"], kat_oku)
        },
        ..EditState::default()
    };
    EditTimeline::new(durum, None, Vec::new()).unwrap()
}

#[test]
fn sessizlik_csharp_ile_ayni() {
    let mut fark = Fark::default();
    let komutlar = satirlar(VERI, "sessizkomut", 38);
    let ayarlar: Vec<_> = komutlar.iter().step_by(2).map(|v| ayar(&v["o"])).collect();
    for v in &komutlar {
        let o = ayar(&v["o"]);
        let ayni: Vec<bool> = ayarlar.iter().map(|x| o.same_scan(x)).collect();
        fark.hepsi(
            &["is_valid", "arguments", "same_scan"],
            v,
            vec![
                json!(o.is_valid()),
                ya(silence::arguments(s(&v["yol"]), &o), |a| json!(a)),
                json!(ayni),
            ],
        );
    }
    for v in satirlar(VERI, "sessizoku", 400) {
        let yazi = s(&v["metin"]);
        fark.hepsi(
            &["parse_silence", "parse_black"],
            &v,
            vec![
                bos_yaz(&silence::parse_silence(yazi, f(&v["sure"]))),
                bos_yaz(&silence::parse_black(yazi)),
            ],
        );
    }
    for v in satirlar(VERI, "sessizilerleme", 11) {
        let bulunan = json!(silence::parse_progress(s(&v["metin"])));
        fark.hepsi(&["parse_progress"], &v, vec![bulunan]);
    }
    for v in satirlar(VERI, "sessizplan", 400) {
        let bos = bos_oku(&v["bos"]);
        let tik = silence::to_ticks(&bos);
        let eylem = liste(&v["eylem"], |e| EYLEMLER[i(e) as usize]);
        let (kes, hizli) = silence::split(&tik, &eylem);
        let plan = silence::plan(bos.iter().copied(), f(&v["sure"]), &ayar(&v["o"]));
        fark.hepsi(
            &["plan", "to_ticks", "total", "split-cut", "split-speed"],
            &v,
            vec![
                bos_yaz(&plan),
                tik_yaz(&tik),
                json!(silence::total(&bos)),
                tik_yaz(&kes),
                tik_yaz(&hizli),
            ],
        );
    }
    assert_eq!(EYLEMLER.map(IdleAction::next)[2], IdleAction::Cut);
}

#[test]
fn serit_csharp_ile_ayni() {
    let mut fark = Fark::default();
    for v in satirlar(VERI, "serit", 400) {
        let t = cizelge(&v);
        let tik = strip::source_ticks(&liste(&v["sn"], f));
        let (a, b, px) = (i(&v["a"]), i(&v["b"]), f(&v["px"]));
        let anahtar = strip::keyframes(&t, &tik, a, b, i(&v["k"]) as usize);
        let cift: Vec<i64> = tik.iter().step_by(2).copied().collect();
        let kaynaklar = strip::SourceKeyframes::from([(0, tik.clone()), (1, cift)]);
        let hepsi = strip::all_keyframes(&t, &kaynaklar);
        let (imlec, pay) = (i(&v["imlec"]), i(&v["pay"]));
        let karolar: Value = strip::tiles(&t, a, b, i(&v["adim"]))
            .iter()
            .map(|x| json!([x.time, x.source_time, x.source]))
            .collect();
        fark.hepsi(
            &[
                "source_ticks",
                "keyframes",
                "thin",
                "tile_step",
                "tiles",
                "all_keyframes",
                "neighbor-ileri",
                "neighbor-geri",
                "on_keyframe",
            ],
            &v,
            vec![
                json!(tik),
                json!(anahtar),
                json!(strip::thin(&anahtar, px, f(&v["bosluk"]))),
                json!(strip::tile_step(px, f(&v["en"]))),
                karolar,
                json!(hepsi),
                json!(strip::neighbor_keyframe(&hepsi, imlec, true, pay)),
                json!(strip::neighbor_keyframe(&hepsi, imlec, false, pay)),
                json!(strip::on_keyframe(&t, &kaynaklar, imlec, pay)),
            ],
        );
    }
}

fn tepe_yaz(a: &[PeakBucket]) -> Value {
    a.iter().map(|x| json!([x.min, x.max])).collect()
}

#[test]
fn ses_tepeleri_csharp_ile_ayni() {
    let mut fark = Fark::default();
    for v in satirlar(VERI, "tepekomut", 1) {
        let bulunan = json!(vidshrink_core::edit::peaks::arguments(s(&v["yol"])).as_slice());
        fark.hepsi(&["arguments"], &v, vec![bulunan]);
    }
    for v in satirlar(VERI, "tepeses", 4) {
        let bulunan = json!(vidshrink_core::edit::peaks::reports_no_audio(s(
            &v["metin"]
        )));
        fark.hepsi(&["reports_no_audio"], &v, vec![bulunan]);
    }
    for v in satirlar(VERI, "tepe", 300) {
        let pcm = liste(&v["pcm"], |x| i(x) as i16);
        let p = AudioPeaks::from_pcm(&pcm);
        let baytlar: Vec<u8> = pcm.iter().flat_map(|x| x.to_le_bytes()).collect();
        let mut kurucu = PeakBuilder::default();
        for dilim in baytlar.chunks(7) {
            kurucu.add_bytes(dilim);
        }
        let parcali = kurucu.build();
        assert_eq!(parcali.buckets(), p.buckets());
        assert_eq!(parcali.sample_count(), p.sample_count());
        let adet = i(&v["adet"]) as usize;
        fark.hepsi(
            &["buckets", "sample_count", "duration", "loudest", "slice"],
            &v,
            vec![
                tepe_yaz(p.buckets()),
                json!(p.sample_count()),
                json!(p.duration()),
                json!(p.loudest()),
                ya(p.slice(i(&v["a"]), i(&v["b"]), d(&v["ters"]), adet), |x| {
                    tepe_yaz(&x)
                }),
            ],
        );
    }
}

#[test]
fn bolme_ve_denetim_csharp_ile_ayni() {
    let mut fark = Fark::default();
    for v in satirlar(VERI, "bolme", 400) {
        let deger = f(&v["deger"]);
        let kip = match i(&v["kip"]) {
            0 => AutoSplit::Count(deger),
            1 => AutoSplit::Duration(deger),
            _ => AutoSplit::Size {
                megabytes: deger,
                source_bytes: i(&v["bayt"]),
            },
        };
        let bulunan = ya(kip.boundaries(i(&v["sure"])), |a| json!(a));
        fark.hepsi(&["boundaries"], &v, vec![bulunan]);
    }
    let no = |k: AuditKind| TURLER.iter().position(|x| *x == k).unwrap();
    for v in satirlar(VERI, "denetim", 200) {
        let tarama = d(&v["dolu"]).then(|| SilenceScan {
            silence: bos_oku(&v["ses"]),
            black: bos_oku(&v["siyah"]),
            options: SilenceCutOptions::default(),
        });
        let girdiler = audit::build(tarama.as_ref(), &liste(&v["sahne"], f));
        let yazilan: Value = girdiler
            .iter()
            .map(|g| json!([no(g.kind), g.start, g.end]))
            .collect();
        let rapor = audit::text(&girdiler, &|k| format!("ad{}", no(k)));
        fark.hepsi(&["build", "text"], &v, vec![yazilan, json!(rapor)]);
    }
}

#[test]
fn ara_klip_csharp_ile_ayni() {
    let mut fark = Fark::default();
    for v in satirlar(VERI, "araklip", 300) {
        let m = (!v["m"].is_null()).then(|| bilgi(&v["m"]));
        let m = m.as_ref();
        fark.hepsi(
            &[
                "frame",
                "rate",
                "clamp_seconds",
                "image_frame",
                "is_heavy",
                "proxy-size",
            ],
            &v,
            vec![
                json!(still::frame(m)),
                json!(still::rate(m)),
                json!(still::clamp_seconds(f(&v["sn"]))),
                json!(still::image_frame(m)),
                json!(m.is_some_and(proxy::is_heavy)),
                m.map_or(json!(0), |m| {
                    ya(proxy::size((m.width, m.height)), |s| json!(s))
                }),
            ],
        );
    }
    for v in satirlar(VERI, "renk", 300) {
        let yazi = s(&v["yazi"]);
        let hsl = Hsl {
            hue: f(&v["hsl"][0]),
            saturation: f(&v["hsl"][1]),
            lightness: f(&v["hsl"][2]),
        };
        let geri = still::to_hsl(yazi).map(|h| [h.hue, h.saturation, h.lightness]);
        fark.hepsi(
            &["from_hsl", "color", "to_hsl"],
            &v,
            vec![
                json!(still::from_hsl(hsl)),
                json!(still::color(yazi)),
                json!(geri),
            ],
        );
    }
    for v in satirlar(VERI, "araklipkomut", 60) {
        let boy = (i(&v["w"]) as i32, i(&v["h"]) as i32);
        let sekil = StillShape {
            size: boy,
            fps: f(&v["fps"]),
            seconds: f(&v["sn"]),
        };
        fark.hepsi(
            &[
                "from_image",
                "from_color",
                "grab_frame",
                "proxy",
                "proxy-bos",
            ],
            &v,
            vec![
                json!(still::from_image("C:/r.png", "o.mp4", sekil)),
                ya(still::from_color(s(&v["renk"]), "o.mp4", sekil), |a| {
                    json!(a)
                }),
                json!(still::grab_frame("C:/v.mp4", sekil.seconds, "k.png")),
                ya(proxy::arguments("C:/v.mp4", "p.mp4", boy), |a| json!(a)),
                ya(proxy::arguments("a", "", boy), |a| json!(a)),
            ],
        );
    }
}

#[test]
fn slayt_ve_yazi_tipi_csharp_ile_ayni() {
    let mut fark = Fark::default();
    for v in satirlar(VERI, "slayt", 300) {
        let n = i(&v["n"]).max(0) as usize;
        let p = slideshow::plan(n, f(&v["sn"]), f(&v["gecis"]), f(&v["fps"]));
        fark.hepsi(
            &["fit_seconds", "plan-seconds", "plan-transition"],
            &v,
            vec![
                json!(slideshow::fit_seconds(f(&v["muzik"]), n)),
                json!(p.seconds),
                json!(p.transition_seconds),
            ],
        );
    }
    for v in satirlar(VERI, "slaytsira", 60) {
        let yollar = liste(&v["yollar"], |y| s(y).to_owned());
        let bulunan = json!(slideshow::order(&yollar, &upper));
        fark.hepsi(&["order"], &v, vec![bulunan]);
    }
    for v in satirlar(VERI, "yazitipi", 120) {
        let aile = liste(&v["aile"], |a| s(a).to_owned());
        let aile: Vec<&str> = aile.iter().map(String::as_str).collect();
        let kurulu = v["kurulu"].as_array().unwrap();
        let bulunan = text_fonts::files_for(&aile, kurulu.iter().map(|k| (s(&k[0]), s(&k[1]))));
        fark.hepsi(&["files_for"], &v, vec![json!(bulunan)]);
    }
}

fn iz_oku(v: &Value) -> RemuxTrack {
    RemuxTrack {
        index: i(&v[0]) as i32,
        kind: serde_json::from_value(v[1].clone()).unwrap(),
        language: metin(&v[2]),
        title: metin(&v[3]),
        is_default: d(&v[4]),
        offset_ms: i(&v[5]),
        rotation: v[6].as_i64().map(|x| x as i32),
        source: metin(&v[7]),
    }
}

#[test]
fn yeniden_paketleme_csharp_ile_ayni() {
    let mut fark = Fark::default();
    let ayni = |a: &str, b: &str| upper(a) == upper(b);
    for v in satirlar(VERI, "paket", 500) {
        let istek = RemuxRequest {
            source: r"C:\v\a.mp4".into(),
            output: s(&v["output"]).into(),
            tracks: liste(&v["izler"], iz_oku),
            file_title: metin(&v["fileTitle"]),
            cover: metin(&v["cover"]),
        };
        let cikar = istek
            .tracks
            .first()
            .map(|t| remux::extract_arguments(&istek.source, t, "c.mkv"))
            .unwrap_or_default();
        fark.hepsi(
            &["arguments", "carries_cover", "extract_arguments"],
            &v,
            vec![
                ya(remux::arguments(&istek, &ayni), |a| json!(a)),
                json!(remux::carries_cover(&istek.output)),
                json!(cikar),
            ],
        );
    }
    for v in satirlar(VERI, "paketuzanti", 18) {
        let bulunan = json!(remux::extract_extension(s(&v["k"])));
        fark.hepsi(&["extract_extension"], &v, vec![bulunan]);
    }
    for v in satirlar(VERI, "paketdil", 7) {
        let bulunan = json!(remux::is_language(s(&v["k"])));
        fark.hepsi(&["is_language"], &v, vec![bulunan]);
    }
    for v in satirlar(VERI, "paketiz", 40) {
        let beklenen: Vec<RemuxTrack> = liste(&v["s"][0], iz_oku);
        assert_eq!(remux::tracks_of(&bilgi(&v["m"])), beklenen, "{v}");
    }
    for v in satirlar(VERI, "kucukresim", 6) {
        let boy = i(&v["boy"]) as i32;
        let bulunan = ya(thumbnail::arguments(s(&v["yol"]), i(&v["tik"]), boy), |a| {
            json!(a)
        });
        fark.hepsi(&["thumbnail"], &v, vec![bulunan]);
    }
}

fn hazir_lut(yol: &str, karisim: i32) -> Option<String> {
    (karisim >= 100).then(|| yol.to_owned())
}

#[test]
fn on_klip_csharp_ile_ayni() {
    let mut fark = Fark::default();
    for v in satirlar(VERI, "onklip", 600) {
        let t = cizelge(&v);
        let bilgiler = liste(&v["m"], bilgi);
        let yollar: Vec<String> = bilgiler.iter().map(|m| m.file_path.clone()).collect();
        let is = PreviewJob {
            timeline: &t,
            source_paths: &yollar,
            sources: &bilgiler,
            canvas: (i(&v["en"]) as i32, i(&v["boy"]) as i32),
            fps: f(&v["fps"]),
            audio: d(&v["ses"]),
            track: i(&v["iz"]) as usize,
            lut_for_mix: &hazir_lut,
            output: s(&v["cikti"]),
        };
        let aralik = LayerSpan {
            clip: i(&v["ac"][0]) as usize,
            from: i(&v["ac"][1]),
            to: i(&v["ac"][2]),
        };
        let katlar: Value = pending_layers(&t)
            .iter()
            .map(|x| json!([x.clip, x.from, x.to]))
            .collect();
        fark.hepsi(
            &[
                "pending_transitions",
                "pending_layers",
                "transition",
                "layers",
            ],
            &v,
            vec![
                json!(pending_transitions(&t)),
                katlar,
                ya(is.transition(i(&v["n"]) as usize), |a| json!(a)),
                ya(is.layers(aralik), |a| json!(a)),
            ],
        );
    }
}
