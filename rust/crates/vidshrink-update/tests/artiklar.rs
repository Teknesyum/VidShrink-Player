use std::fs;
use std::path::Path;

use vidshrink_update::leftovers::{PACKAGE_LIST, remove_dropped};
use vidshrink_update::local_path;

struct Klasor(tempfile::TempDir);

impl Klasor {
    fn new(ad: &str) -> Self {
        let prefix = format!("vidshrink-artik-{ad}-");
        Self(tempfile::Builder::new().prefix(&prefix).tempdir().unwrap())
    }

    fn path(&self) -> &Path {
        self.0.path()
    }

    fn yaz(&self, ad: &str, metin: &str) {
        let yol = local_path(self.path(), ad);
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
        local_path(self.path(), ad).exists()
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
    let kok = k
        .path()
        .to_string_lossy()
        .to_uppercase()
        .replace('\\', "\\\\");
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
    assert_eq!(remove_dropped(k.path()).unwrap(), 3);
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
    assert_eq!(remove_dropped(k.path()).unwrap(), 0);
    assert!(k.var("Avalonia.dll"));
}

#[test]
fn sonraki_surumun_biraktigi_dosya_da_silinir() {
    let k = Klasor::new("zincir");
    k.paket(&["Uyg.exe", "alt/ara.dat"]);
    assert_eq!(remove_dropped(k.path()).unwrap(), 0);
    k.paket(&["Uyg.exe"]);
    assert_eq!(remove_dropped(k.path()).unwrap(), 1);
    assert!(!k.var("alt"));
}

#[test]
fn yarim_kurulumda_ve_listesiz_pakette_hicbir_sey_silinmez() {
    let k = Klasor::new("yarim");
    eski(&k);
    assert_eq!(remove_dropped(k.path()).unwrap(), 0);
    k.yaz(PACKAGE_LIST, r#"["Uyg.exe","henuz-gelmedi.dll"]"#);
    assert_eq!(remove_dropped(k.path()).unwrap(), 0);
    k.paket(&["Uyg.exe"]);
    for gunluk in [".update-inplace.json", ".update-pending.json"] {
        k.yaz(gunluk, "{}");
        assert_eq!(remove_dropped(k.path()).unwrap(), 0, "{gunluk}");
        fs::remove_file(k.path().join(gunluk)).unwrap();
    }
    assert!(k.var("Avalonia.dll"));
    assert_eq!(remove_dropped(k.path()).unwrap(), 3);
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
    assert_eq!(remove_dropped(&k.path().join("app")).unwrap(), 0);
    assert!(k.var("disarida.txt"));
}

#[cfg(windows)]
#[test]
fn kilitli_eski_ornek_yeni_ornekle_dosya_paylasmaz() {
    use std::os::windows::fs::OpenOptionsExt;

    let eski = Klasor::new("fixture-lock");
    eski.yaz("Uyg.exe", "eski");
    let path = eski.path().join("Uyg.exe");
    let locked = fs::File::options()
        .read(true)
        .share_mode(1)
        .open(&path)
        .unwrap();
    assert!(fs::remove_dir_all(eski.path()).is_err());
    fs::create_dir_all(eski.path()).unwrap();
    assert_eq!(
        fs::write(&path, "yeni").unwrap_err().raw_os_error(),
        Some(32)
    );

    let yeni = Klasor::new("fixture-lock");
    yeni.yaz("Uyg.exe", "yeni");
    assert_ne!(yeni.path(), eski.path());
    drop(locked);
    assert_eq!(fs::read_to_string(path).unwrap(), "eski");
}
