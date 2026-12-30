use std::fs;

use serde_json::{Value, json};
use vidshrink_core::hls_variants;
use vidshrink_core::playlist::{self, PathStyle, PlaylistEntry};

fn karsilastir(tur: &str, sayi: usize, islem: impl Fn(&Value) -> (Value, Value)) {
    let yol = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/veri/liste.jsonl");
    let satirlar: Vec<Value> = fs::read_to_string(yol)
        .unwrap()
        .lines()
        .map(|s| serde_json::from_str::<Value>(s).unwrap())
        .filter(|v| v["tur"] == tur)
        .collect();
    assert_eq!(satirlar.len(), sayi);
    for v in &satirlar {
        let (bulunan, beklenen) = islem(v);
        assert_eq!(bulunan, beklenen, "{v}");
    }
}

fn yazi(v: &Value) -> &str {
    v.as_str().unwrap()
}

#[test]
fn liste_okumasi_csharp_ile_ayni() {
    karsilastir("oku", 23, |v| {
        let metin = yazi(&v["metin"]);
        let sonuc = playlist::parse(
            metin,
            yazi(&v["uzanti"]),
            yazi(&v["klasor"]),
            PathStyle::Windows,
        );
        (
            json!([sonuc, playlist::pls_title(metin)]),
            json!([v["sonuc"], v["baslik"]]),
        )
    });
}

#[test]
fn istasyon_basligi_csharp_ile_ayni() {
    karsilastir("baslik", 8, |v| {
        (
            json!(playlist::pls_title(yazi(&v["metin"]))),
            v["baslik"].clone(),
        )
    });
}

#[test]
fn liste_yazmasi_csharp_ile_ayni() {
    karsilastir("yaz", 16, |v| {
        let girdi: Vec<PlaylistEntry> = v["girdi"]
            .as_array()
            .unwrap()
            .iter()
            .map(|g| PlaylistEntry {
                path: yazi(&g["path"]).into(),
                seconds: g["seconds"].as_f64(),
                title: g["title"].as_str().map(str::to_owned),
            })
            .collect();
        (
            json!(playlist::format(
                &girdi,
                yazi(&v["klasor"]),
                PathStyle::Windows
            )),
            v["sonuc"].clone(),
        )
    });
}

#[test]
fn liste_adi_csharp_ile_ayni() {
    karsilastir("ad", 28, |v| {
        (
            json!(v["ad"].as_str().and_then(playlist::clean_name)),
            v["sonuc"].clone(),
        )
    });
}

#[test]
fn hls_katmanlari_csharp_ile_ayni() {
    karsilastir("hls", 7, |v| {
        let sonuc: Vec<Value> = hls_variants::parse(yazi(&v["metin"]))
            .iter()
            .map(|h| json!({"bandwidth": h.bandwidth, "width": h.width, "height": h.height}))
            .collect();
        (json!(sonuc), v["sonuc"].clone())
    });
    karsilastir("aday", 9, |v| {
        let aday = v["adres"].as_str().is_some_and(hls_variants::is_candidate);
        (json!(aday), v["sonuc"].clone())
    });
}

#[test]
fn unix_yollari() {
    let metin = "alt\\a.mp4\n/m/b.mp4\n../c.mp4\n/m/B.mp4\nfile:///m/d%20e.mp4\nC:x.mp4";
    let okunan = playlist::parse(metin, "m3u", "/muzik/liste", PathStyle::Unix);
    assert_eq!(
        okunan,
        [
            "/muzik/liste/alt/a.mp4",
            "/m/b.mp4",
            "/muzik/c.mp4",
            "/m/B.mp4",
            "/m/d e.mp4",
            "/muzik/liste/C:x.mp4"
        ]
    );
    let girdi = [
        PlaylistEntry::new("/muzik/liste/alt/a.mp4"),
        PlaylistEntry::new("/muzik/Liste/a.mp4"),
    ];
    assert_eq!(
        playlist::format(&girdi, "/muzik/liste", PathStyle::Unix),
        "#EXTM3U\n#EXTINF:-1,a\nalt/a.mp4\n#EXTINF:-1,a\n/muzik/Liste/a.mp4\n"
    );
}

#[test]
fn listenin_kodlamasi() {
    assert_eq!(playlist::decode(b"\xef\xbb\xbfa", 1254), "a");
    assert_eq!(playlist::decode(b"\xff\xfea\0b\0", 1254), "ab");
    assert_eq!(playlist::decode("ş.mp4".as_bytes(), 1251), "ş.mp4");
    assert_eq!(playlist::decode(b"\xfe.mp4", 1254), "ş.mp4");
}
