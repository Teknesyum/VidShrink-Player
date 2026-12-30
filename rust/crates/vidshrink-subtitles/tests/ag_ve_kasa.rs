use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::sync::atomic::AtomicBool;
use std::thread;

use vidshrink_subtitles::{
    FileSessionStore, MemorySessionStore, OpenSubtitles, SESSION_FILE_NAME, Session, SessionStore,
    SubtitleCandidate, SubtitleOutcome, SubtitleQuery, WebTransport, system_code_page,
};

fn sunucu(yanitlar: Vec<String>) -> (String, thread::JoinHandle<Vec<String>>) {
    let dinleyici = TcpListener::bind("127.0.0.1:0").unwrap();
    let adres = format!("http://{}", dinleyici.local_addr().unwrap());
    let is = thread::spawn(move || {
        yanitlar
            .into_iter()
            .map(|yanit| {
                let (akis, _) = dinleyici.accept().unwrap();
                let mut okur = BufReader::new(akis);
                let mut istek = String::new();
                let mut uzunluk = 0;
                loop {
                    let mut satir = String::new();
                    okur.read_line(&mut satir).unwrap();
                    let kucuk = satir.to_lowercase();
                    if let Some(n) = kucuk.strip_prefix("content-length:") {
                        uzunluk = n.trim().parse().unwrap();
                    }
                    istek.push_str(&satir);
                    if satir.trim().is_empty() {
                        break;
                    }
                }
                let mut govde = vec![0; uzunluk];
                okur.read_exact(&mut govde).unwrap();
                istek.push_str(&String::from_utf8(govde).unwrap());
                okur.get_mut().write_all(yanit.as_bytes()).unwrap();
                istek
            })
            .collect()
    });
    (adres, is)
}

fn yanit(durum: &str, ek: &str, govde: &str) -> String {
    format!(
        "HTTP/1.1 {durum}\r\n{ek}Content-Length: {}\r\nConnection: close\r\n\r\n{govde}",
        govde.len()
    )
}

fn saglayici(taban: &str) -> OpenSubtitles {
    OpenSubtitles::new(
        Box::new(WebTransport::allowing_http()),
        Box::new(MemorySessionStore::default()),
        "K",
        "1.2.3",
    )
    .with_base(taban)
}

#[test]
fn gercek_baglanti_istegi_ve_yaniti_tasir() {
    let (adres, is) = sunucu(vec![
        yanit("200 OK", "", "{\"token\":\"b\"}"),
        yanit("200 OK", "", "{\"data\":[]}"),
        yanit("429 Too Many Requests", "Retry-After: 37\r\n", ""),
    ]);
    let p = saglayici(&adres);
    let dur = AtomicBool::new(false);
    assert_eq!(
        p.login("ali", "çok gizli", &dur).outcome,
        SubtitleOutcome::Ok
    );
    assert!(p.has_session());
    let sorgu = SubtitleQuery {
        name: "Kış Uykusu".to_owned(),
        ..SubtitleQuery::default()
    };
    assert_eq!(p.search(&sorgu, &dur).outcome, SubtitleOutcome::NoResult);
    let aday = SubtitleCandidate {
        file_id: 5,
        language: "tr".to_owned(),
        release: String::new(),
        file_name: String::new(),
        download_count: 0,
        hash_match: false,
    };
    let indirme = p.download(&aday, "yok/Film.mkv".as_ref(), &dur);
    assert_eq!(indirme.outcome, SubtitleOutcome::RateLimited);
    assert_eq!(indirme.retry_after_seconds, 37);

    let istekler = is.join().unwrap();
    let kucuk: Vec<String> = istekler.iter().map(|i| i.to_lowercase()).collect();
    assert!(istekler[0].starts_with("POST /login HTTP/1.1\r\n"));
    assert!(istekler[0].contains("çok gizli"));
    assert!(istekler[1].starts_with("GET /subtitles?query=k%C4%B1%C5%9F+uykusu HTTP/1.1\r\n"));
    assert!(!kucuk[1].contains("authorization"));
    assert!(kucuk[2].contains("authorization: bearer b\r\n"));
    for istek in &kucuk {
        assert_eq!(istek.matches("user-agent: vidshrink v1.2.3\r\n").count(), 1);
        assert_eq!(istek.matches("user-agent:").count(), 1);
        assert_eq!(istek.matches("accept: */*\r\n").count(), 1);
        assert!(istek.contains("api-key: k\r\n"));
    }
}

#[test]
fn duz_http_varsayilan_tasiyicida_kapali() {
    let p = OpenSubtitles::new(
        Box::new(WebTransport::new()),
        Box::new(MemorySessionStore::default()),
        "K",
        "1.2.3",
    )
    .with_base("http://127.0.0.1:9");
    let sonuc = p.login("a", "b", &AtomicBool::new(false));
    assert_eq!(sonuc.outcome, SubtitleOutcome::NetworkError);
}

#[test]
fn oturum_ayar_dosyasinin_yaninda_sifreli_durur() {
    let klasor =
        std::env::temp_dir().join(format!("vidshrink-altyazi-kasa-{}", std::process::id()));
    let ayar = klasor.join("settings.json");
    let dosya = klasor.join(SESSION_FILE_NAME);
    let oturum = Session {
        token: "gorunmemeli".to_owned(),
        host: "vip-api.opensubtitles.com".to_owned(),
        expires: 1_900_000_000,
    };
    let kasa = FileSessionStore::beside(&ayar);
    assert_eq!(kasa.read(), None);
    kasa.write(&oturum);
    assert_eq!(kasa.read(), Some(oturum.clone()));
    assert!(!format!("{oturum:?}").contains("gorunmemeli"));
    if FileSessionStore::PERSISTS {
        assert!(
            !std::fs::read_to_string(&dosya)
                .unwrap()
                .contains("gorunmemeli")
        );
        assert_eq!(FileSessionStore::beside(&ayar).read(), Some(oturum));
        for bozuk in ["", "!!", "AAAA"] {
            std::fs::write(&dosya, bozuk).unwrap();
            assert_eq!(kasa.read(), None);
        }
    }
    kasa.clear();
    assert_eq!(kasa.read(), None);
    assert!(!dosya.exists());
    let _ = std::fs::remove_dir_all(klasor);
}

#[test]
fn sistemin_kod_sayfasi_bilinen_bir_sayfa() {
    let sayfa = system_code_page();
    assert!((0..=65001).contains(&sayfa), "{sayfa}");
}
