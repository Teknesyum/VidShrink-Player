use std::fs;
use std::path::PathBuf;

use vidshrink_update::leftovers::{PACKAGE_LIST, remove_dropped};
use vidshrink_update::local_path;

struct Klasor(PathBuf);

impl Klasor {
    fn new(ad: &str) -> Self {
        let yol = std::env::temp_dir().join(format!("vidshrink-artik-{ad}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&yol);
        fs::create_dir_all(&yol).unwrap();
        Self(yol)
    }

    fn yaz(&self, ad: &str, metin: &str) {
        let yol = local_path(&self.0, ad);
        fs::create_dir_all(yol.parent().unwrap()).unwrap();
        fs::write(yol, metin).unwrap();
    }

    fn paket(&self, adlar: &[&str]) {
        for ad in adlar {
            self.yaz(ad, "yeni");
        }
        let liste: Vec<String> = adlar.iter().map(|ad| format!("\"{ad}\"")).collect();
        self.yaz(PACKAGE_LIST, &format!("[{}]", liste.join(",")));
    }

    fn var(&self, ad: &str) -> bool {
        local_path(&self.0, ad).exists()
    }
}

impl Drop for Klasor {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn eski(k: &Klasor) {
    for ad in [
        "Uyg.exe",
        "Avalonia.dll",
        "tr/kaynak.dll",
        "tr/benim.txt",
        "sonradan.dll",
    ] {
        k.yaz(ad, "eski");
    }
    let satir = |ad: &str| format!(r#"{{"path":"{ad}","sha256":"00","size":4}}"#);
    let satirlar = ["Uyg.exe", "Avalonia.dll", "tr/kaynak.dll"]
        .map(satir)
        .join(",");
    k.yaz(
        "manifest.json",
        &format!(r#"{{"version":"0.0.1","files":[{satirlar}]}}"#),
    );
    let kok = k.0.to_string_lossy().to_uppercase().replace('\\', "\\\\");
    let ayrac = if cfg!(windows) { "\\\\" } else { "/" };
    let kayit = r#"{"size":4,"ticks":1,"sha256":"00"}"#;
    k.yaz(
        ".update-hashes.json",
        &format!(r#"{{"{kok}{ayrac}sonradan.dll":{kayit},"{kok}-komsu{ayrac}tr{ayrac}benim.txt":{kayit}}}"#),
    );
}

#[test]
fn eski_paketin_dosyalari_silinir_kullanicininki_kalir() {
    let k = Klasor::new("gecis");
    eski(&k);
    k.paket(&["uyg.exe"]);
    assert_eq!(remove_dropped(&k.0).unwrap(), 3);
    for ad in ["Avalonia.dll", "tr/kaynak.dll", "sonradan.dll"] {
        assert!(!k.var(ad), "{ad}");
    }
    for ad in [
        "uyg.exe",
        "tr/benim.txt",
        "manifest.json",
        ".update-hashes.json",
    ] {
        assert!(k.var(ad), "{ad}");
    }
    k.yaz("Avalonia.dll", "sonradan konmuş");
    assert_eq!(remove_dropped(&k.0).unwrap(), 0);
    assert!(k.var("Avalonia.dll"));
}

#[test]
fn sonraki_surumun_biraktigi_dosya_da_silinir() {
    let k = Klasor::new("zincir");
    k.paket(&["Uyg.exe", "alt/ara.dat"]);
    assert_eq!(remove_dropped(&k.0).unwrap(), 0);
    k.paket(&["Uyg.exe"]);
    assert_eq!(remove_dropped(&k.0).unwrap(), 1);
    assert!(!k.var("alt"));
}

#[test]
fn yarim_kurulumda_ve_listesiz_pakette_hicbir_sey_silinmez() {
    let k = Klasor::new("yarim");
    eski(&k);
    assert_eq!(remove_dropped(&k.0).unwrap(), 0);
    k.yaz(PACKAGE_LIST, r#"["Uyg.exe","henuz-gelmedi.dll"]"#);
    assert_eq!(remove_dropped(&k.0).unwrap(), 0);
    k.paket(&["Uyg.exe"]);
    for gunluk in [".update-inplace.json", ".update-pending.json"] {
        k.yaz(gunluk, "{}");
        assert_eq!(remove_dropped(&k.0).unwrap(), 0, "{gunluk}");
        fs::remove_file(k.0.join(gunluk)).unwrap();
    }
    assert!(k.var("Avalonia.dll"));
    assert_eq!(remove_dropped(&k.0).unwrap(), 3);
}

#[test]
fn listedeki_disari_cikan_yol_yok_sayilir() {
    let k = Klasor::new("disari");
    k.yaz("disarida.txt", "kalmalı");
    k.yaz(
        "app/manifest.json",
        r#"{"files":[{"path":"../disarida.txt","sha256":"00","size":1}]}"#,
    );
    k.yaz(
        "app/.package-files.json",
        r#"["../disarida.txt","a/../../disarida.txt"]"#,
    );
    k.yaz("app/Uyg.exe", "yeni");
    k.yaz("app/package-files.json", r#"["Uyg.exe"]"#);
    assert_eq!(remove_dropped(&k.0.join("app")).unwrap(), 0);
    assert!(k.var("disarida.txt"));
}
