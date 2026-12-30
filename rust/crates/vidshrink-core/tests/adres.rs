use vidshrink_core::media_address::{SCHEMES, first, from_text, is_address, name, without_query};

#[test]
fn alti_sema_taninir_gerisi_adres_sayilmaz() {
    for scheme in SCHEMES {
        assert!(is_address(&format!("{scheme}://sunucu/klip.mp4")));
        assert!(is_address(&format!(
            " {}://sunucu:80/a ",
            scheme.to_uppercase()
        )));
    }
    for other in [
        "ftp://sunucu/klip.mp4",
        "file:///C:/klip.mp4",
        r"C:\videolar\klip.mp4",
        "klip.mp4",
        "   ",
        "http://",
        "http:///klip.mp4",
        "http://sunucu:99999/a",
        "http://iki kelime/a",
    ] {
        assert!(!is_address(other), "{other}");
    }
    assert!(is_address("http://[::1]:8080/a.mp4"));
}

#[test]
fn sorgu_parca_ve_kullanici_bilgisi_kayittan_duser() {
    for (input, expected) in [
        (
            "https://ornek.test/v/klip.mp4?token=abc&x=1",
            "https://ornek.test/v/klip.mp4",
        ),
        (
            "https://ornek.test/v/klip.mp4#t=10",
            "https://ornek.test/v/klip.mp4",
        ),
        (
            "https://ornek.test/v/klip.mp4?a=1#t=10",
            "https://ornek.test/v/klip.mp4",
        ),
        (
            "rtsp://kamera:parola@10.0.0.5:554/akis?kanal=1",
            "rtsp://10.0.0.5:554/akis",
        ),
        ("http://ad@ornek.test", "http://ornek.test"),
        (
            "  http://ornek.test/a@b/klip.mp4  ",
            "http://ornek.test/a@b/klip.mp4",
        ),
        (r"C:\videolar\klip?.mp4", r"C:\videolar\klip?.mp4"),
    ] {
        assert_eq!(without_query(input), expected);
    }
}

#[test]
fn ad_yolun_son_parcasi_yoksa_sunucu() {
    for (input, expected) in [
        (
            "https://ornek.test/v/klip%20bir.mp4?token=abc",
            "klip bir.mp4",
        ),
        ("https://ornek.test/v/canli/", "canli"),
        ("https://ornek.test/%C3%A7ay%2.mp4", "çay%2.mp4"),
        ("rtsp://kamera:parola@10.0.0.5:554", "10.0.0.5"),
        ("https://ornek.test/?id=7", "ornek.test"),
    ] {
        assert_eq!(name(input), expected);
    }
}

#[test]
fn metinden_ve_bagimsiz_degiskenlerden_ilk_adres_alinir() {
    assert_eq!(
        from_text("bak:\r\n  \"https://ornek.test/a.mp4?x=1\"  \r\nhttp://ornek.test/b.mp4"),
        Some("https://ornek.test/a.mp4?x=1")
    );
    assert_eq!(from_text("merhaba\nftp://ornek.test/a.mp4"), None);
    assert_eq!(from_text("bak https://ornek.test/a.mp4"), None);
    assert_eq!(
        first([
            "--sessiz",
            "\"rtsp://kamera/akis\"",
            "http://ornek.test/b.mp4"
        ]),
        Some("rtsp://kamera/akis")
    );
    assert_eq!(first(["--sessiz", "klip.mp4"]), None);
}
