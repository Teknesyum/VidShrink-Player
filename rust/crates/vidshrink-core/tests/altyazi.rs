use std::collections::HashMap;
use std::io::Cursor;

use vidshrink_core::MediaInfo;
use vidshrink_core::media::{SourceStream, StreamKind};
use vidshrink_core::subtitles::extraction::{self, ExtractionError};
use vidshrink_core::subtitles::foreign_audio::{ForeignAudioOutcome as Sonuc, decide, flagged};
use vidshrink_core::subtitles::movie_hash::{self, CHUNK_BYTES};

fn akis(sira: i32, tur: StreamKind, kodek: &str, dil: &str) -> SourceStream {
    SourceStream {
        language: Some(dil.into()),
        ..SourceStream::new(sira, tur, kodek)
    }
}

fn ses(dil: &str) -> SourceStream {
    akis(1, StreamKind::Audio, "aac", dil)
}

fn alt(sira: i32, dil: &str) -> SourceStream {
    akis(sira, StreamKind::Subtitle, "subrip", dil)
}

fn resim(sira: i32, dil: &str) -> SourceStream {
    akis(sira, StreamKind::Subtitle, "hdmv_pgs_subtitle", dil)
}

fn zorunlu(akis: SourceStream) -> SourceStream {
    SourceStream {
        is_forced: true,
        ..akis
    }
}

fn kaynak(streams: Vec<SourceStream>) -> MediaInfo {
    MediaInfo {
        file_path: "gezi.mkv".into(),
        streams,
        ..MediaInfo::default()
    }
}

fn hash(bayt: &[u8]) -> Option<String> {
    movie_hash::compute(&mut Cursor::new(bayt), bayt.len() as u64).unwrap()
}

#[test]
fn hash_iki_uctan_toplanir() {
    assert_eq!(hash(&vec![0; 2 * CHUNK_BYTES - 1]), None);
    assert_eq!(hash(&vec![0; 2 * CHUNK_BYTES]).unwrap(), "0000000000020000");
    let boy = 256 * 1024;
    let mut bayt = vec![0; boy];
    for k in (0..CHUNK_BYTES).step_by(8) {
        bayt[k] = 1;
        bayt[boy - CHUNK_BYTES + k] = 2;
    }
    let once = hash(&bayt).unwrap();
    assert_eq!(once, format!("{:016x}", boy + 8192 + 2 * 8192));
    bayt[boy / 2] = 0xAB;
    assert_eq!(hash(&bayt).unwrap(), once);
    bayt[7] = 0xCD;
    assert_ne!(hash(&bayt).unwrap(), once);
    bayt.truncate(CHUNK_BYTES);
    let kisa = movie_hash::compute(&mut Cursor::new(bayt), boy as u64);
    assert_eq!(kisa.unwrap(), None);
}

#[test]
fn cikarma_komutu_csharp_ile_ayni() {
    let mov = akis(4, StreamKind::Subtitle, "mov_text", "tur");
    let info = kaynak(vec![ses("tur"), alt(2, "eng"), resim(3, "deu"), mov]);
    let beklenen = |harita: &str, kodek: &str, cikti: &str| -> Vec<String> {
        [
            "-hide_banner",
            "-y",
            "-i",
            "gezi.mkv",
            "-map",
            harita,
            "-c:s",
            kodek,
            cikti,
        ]
        .map(String::from)
        .to_vec()
    };
    assert_eq!(
        extraction::build(&info, 0, "a.srt").unwrap(),
        beklenen("0:2", "copy", "a.srt")
    );
    assert_eq!(
        extraction::build(&info, 2, "b.srt").unwrap(),
        beklenen("0:4", "srt", "b.srt")
    );
    assert_eq!(extraction::extension("mov_text"), Some(".srt"));
    assert_eq!(extraction::extension("SSA"), Some(".ass"));
    assert_eq!(extraction::extension("hdmv_pgs_subtitle"), None);
    assert_eq!(
        extraction::build(&info, 1, "c.srt"),
        Err(ExtractionError::NotText("hdmv_pgs_subtitle".into()))
    );
    assert_eq!(
        extraction::build(&info, 3, "d.srt"),
        Err(ExtractionError::NoTrack(3))
    );
}

#[test]
fn bayrakli_iz_sirasi() {
    let info = kaynak(vec![
        ses("eng"),
        alt(2, "fra"),
        zorunlu(alt(3, "fra")),
        zorunlu(alt(4, "eng")),
        zorunlu(alt(5, "tur")),
    ]);
    let no = |info: &MediaInfo, dil| flagged(info, dil).unwrap().number;
    assert_eq!(no(&info, Some("tr-TR")), Some(4));
    assert_eq!(no(&info, None), Some(3));
    assert_eq!(no(&info, Some("de")), Some(3));
    assert_eq!(flagged(&info, None).unwrap().outcome, Sonuc::Flagged);
    let sessiz = kaynak(vec![zorunlu(alt(1, "fra")), zorunlu(alt(2, "eng"))]);
    assert_eq!(no(&sessiz, Some("de")), Some(1));

    let bayraksiz = kaynak(vec![ses("eng"), alt(2, "eng"), alt(3, "tur")]);
    assert_eq!(flagged(&bayraksiz, Some("tr")), None);
    let yakilamaz = zorunlu(akis(2, StreamKind::Subtitle, "eia_608", "eng"));
    assert_eq!(flagged(&kaynak(vec![ses("eng"), yakilamaz]), None), None);
}

#[test]
fn seyrek_iz_esigi() {
    let info = kaynak(vec![ses("eng"), alt(2, "eng"), alt(3, "eng")]);
    for (seyrek, gecer) in [(10, true), (1, true), (11, false), (100, false), (0, false)] {
        let k = decide(&info, Some(&HashMap::from([(2, 100), (3, seyrek)])), None);
        let bulunan = (k.outcome, k.number, k.packets, k.fullest_packets);
        let beklenen = if gecer {
            (Sonuc::Sparse, Some(2), seyrek, 100)
        } else {
            (Sonuc::NoCandidate, None, 0, 0)
        };
        assert_eq!(bulunan, beklenen, "{seyrek}");
    }
    let eksik = decide(&info, Some(&HashMap::from([(2, 100)])), None);
    assert_eq!(eksik.outcome, Sonuc::NoCandidate);
    let tek = kaynak(vec![ses("eng"), alt(2, "eng")]);
    let tek = decide(&tek, Some(&HashMap::from([(2, 3)])), None);
    assert_eq!(tek.outcome, Sonuc::NoCandidate);
}

#[test]
fn dil_ve_tur_karismaz() {
    let sayim = HashMap::from([(2, 100), (3, 4)]);
    let karar = |a, b| decide(&kaynak(vec![ses("eng"), a, b]), Some(&sayim), None);
    assert_eq!(
        karar(alt(2, "eng"), alt(3, "fra")).outcome,
        Sonuc::NoCandidate
    );
    assert_eq!(
        karar(alt(2, "eng"), resim(3, "eng")).outcome,
        Sonuc::NoCandidate
    );
    assert_eq!(karar(resim(2, "eng"), resim(3, "eng")).number, Some(2));
}

#[test]
fn belirsizde_secilmez() {
    let iki_dil = |s: &str| {
        kaynak(vec![
            ses(s),
            alt(2, "fra"),
            alt(3, "fra"),
            alt(4, "eng"),
            alt(5, "eng"),
        ])
    };
    let sayim = HashMap::from([(2, 200), (3, 5), (4, 300), (5, 9)]);
    let karar = |s, dil| decide(&iki_dil(s), Some(&sayim), Some(dil));
    assert_eq!(karar("eng", "fr").number, Some(2));
    assert_eq!(karar("eng", "de").number, Some(4));
    assert_eq!(karar("jpn", "de").outcome, Sonuc::Ambiguous);
    assert_eq!(karar("jpn", "de").number, None);

    let uc = kaynak(vec![
        ses("eng"),
        alt(2, "eng"),
        alt(3, "eng"),
        alt(4, "eng"),
    ]);
    let sayim = HashMap::from([(2, 100), (3, 4), (4, 6)]);
    assert_eq!(decide(&uc, Some(&sayim), None).outcome, Sonuc::Ambiguous);
}

#[test]
fn sayimsiz_ve_altyazisiz() {
    let info = kaynak(vec![ses("eng"), alt(2, "eng"), alt(3, "eng")]);
    assert_eq!(decide(&info, None, None).outcome, Sonuc::NotMeasured);
    let bos = decide(&kaynak(vec![ses("eng")]), Some(&HashMap::new()), None);
    assert_eq!(bos.outcome, Sonuc::NoSubtitles);
}
