use std::fs;
use std::path::PathBuf;

use vidshrink_cli::external::{External, sidecars, subtitle_file, subtitle_locale};
use vidshrink_cli::parse;
use vidshrink_core::engine::filters::VideoFilterOptions;
use vidshrink_core::media::MediaInfo;

fn words(text: &str) -> Vec<String> {
    text.split_whitespace().map(str::to_owned).collect()
}

fn external(options: &str) -> Result<External, String> {
    parse(&words(&format!("kucult a.mp4 --hedef 10 {options}"))).map(|r| r.external)
}

fn folder(name: &str) -> PathBuf {
    let path = std::env::temp_dir().join(format!("vidshrink-dis-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&path);
    fs::create_dir_all(&path).unwrap();
    path
}

#[test]
fn secenekler_okunuyor() {
    let e = external(
        "--altyazi a.srt --subtitle b.VTT --yan-altyazi --ses-dosyasi m.tr.m4a --ses-degistir \
         --yak 2 --yak-yazi-tipi Arial --yak-boyut 30 --yak-kutu",
    )
    .unwrap();
    assert_eq!(e.subtitles.len(), 2);
    assert!(e.sidecars && e.replace_audio && e.boxed && !e.scan);
    assert_eq!((e.burn, e.size), (Some(2), Some(30)));
    assert_eq!(e.font.as_deref(), Some("Arial"));
}

#[test]
fn celisen_ve_bozuk_secenekler_reddediliyor() {
    for (options, part) in [
        ("--altyazi a.txt", "altyazı dosyası"),
        ("--ses-dosyasi a.mp4", "ses dosyası"),
        ("--ses-degistir", "--ses-dosyasi"),
        ("--yak 0", "1'den"),
        ("--yak-srt a.ass", ".srt"),
        ("--yak-ass a.srt", ".ass"),
        ("--yak 1 --yak-srt a.srt", "yalnız biri"),
        ("--yak-srt a.srt --yak-ass b.ass", "yalnız biri"),
        ("--yak 1 --yak-yazi-tipi a'b", "yazı tipi"),
        ("--yak 1 --yak-boyut 5", "6 ile 200"),
        ("--yak-kutu", "biçimidir"),
        ("--altyazi-tara --yak 1", "kendi seçer"),
    ] {
        let message = external(options).unwrap_err();
        assert!(message.contains(part), "{options}: {message}");
    }
    assert!(external("--altyazi-tara --yak-kutu").is_ok());
}

#[test]
fn izlemede_dis_dosya_verilemiyor() {
    for option in ["--altyazi a.srt", "--yak 1", "--altyazi-tara"] {
        let args = words(&format!("izle a --cikti b --hedef 10 {option}"));
        assert!(vidshrink_cli::watch::parse(&args[1..]).is_err(), "{option}");
    }
}

#[test]
fn yan_altyazilar_ada_gore_bulunuyor() {
    let dir = folder("yan");
    for name in [
        "film.tr.srt",
        "Film.ass",
        "film2.srt",
        "film.txt",
        "film.xx.vtt",
    ] {
        fs::write(dir.join(name), "x").unwrap();
    }
    let found = sidecars(&dir.join("film.mkv"));
    let mut codecs: Vec<_> = found
        .iter()
        .map(|s| (s.codec.as_str(), s.language.as_deref(), s.bytes))
        .collect();
    codecs.sort_unstable();
    assert_eq!(
        codecs,
        [
            ("ass", None, 1),
            ("subrip", Some("tur"), 1),
            ("webvtt", None, 1)
        ]
    );
    let given = External {
        subtitles: vec![dir.join("film.tr.srt")],
        sidecars: true,
        ..External::default()
    };
    assert_eq!(
        given.subtitle_files(&dir.join("film.mkv")).unwrap().len(),
        3
    );
    assert!(subtitle_file(&dir.join("yok.srt")).is_none());
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn dilsiz_ortamda_turkce_kod_sayfasi_secilir() {
    let sec = |adlar: [&str; 3]| subtitle_locale(adlar.map(str::to_owned));
    assert_eq!(sec(["", "", ""]), "tr");
    assert_eq!(sec(["", "", "C.UTF-8"]), "tr");
    assert_eq!(sec(["POSIX", "", "de_DE.UTF-8"]), "tr");
    assert_eq!(sec(["", "", "ru_RU.UTF-8"]), "ru_RU.UTF-8");
}

#[test]
fn utf8_olmayan_altyazi_gecici_kopyayla_yakiliyor() {
    let dir = folder("yak");
    let source = dir.join("eski.srt");
    let mut bytes = b"1\r\n00:00:00,000 --> 00:00:02,000\r\n\xDE".to_vec();
    bytes.extend(b"imdi \xFDl\xFDk g\xFCn\r\n");
    fs::write(&source, bytes).unwrap();
    let asked = External {
        burn_file: Some(source),
        ..External::default()
    };
    let mut filters = VideoFilterOptions::default();
    let copy = asked
        .burn_filters(&MediaInfo::default(), &mut filters)
        .unwrap()
        .expect("kopya");
    let used = PathBuf::from(filters.burn_file.unwrap());
    let text = fs::read_to_string(&used).unwrap();
    assert!(text.contains('ü') && text.contains("imdi"), "{text}");
    drop(copy);
    assert!(!used.exists());
    let added = External {
        subtitles: vec![dir.join("eski.srt")],
        ..External::default()
    };
    let (files, copies) = added.readable_subtitles(&dir.join("a.mkv")).unwrap();
    assert_eq!(copies.len(), 1);
    assert!(copies[0].note().contains("125"), "{}", copies[0].note());
    assert_eq!(fs::read_to_string(&files[0].path).unwrap(), text);
    fs::remove_dir_all(dir).unwrap();
}
