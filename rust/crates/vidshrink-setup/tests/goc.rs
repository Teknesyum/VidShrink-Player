#![cfg(windows)]

use std::cell::{Cell, RefCell};
use std::fs;
use std::os::windows::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Duration;

use vidshrink_setup::legacy::*;
use vidshrink_update::UpdateLock;
use vidshrink_update::store::load_health;

struct Sahne {
    kok: PathBuf,
    kayit: Rc<Cell<bool>>,
    acik: Rc<Cell<u32>>,
    cagri: Rc<RefCell<Vec<String>>>,
    kod: Rc<Cell<Option<i32>>>,
    kilit_var: Rc<Cell<bool>>,
    hedef: Rc<RefCell<Option<String>>>,
}

impl Drop for Sahne {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.kok);
    }
}

fn yaz(yol: &Path, metin: &str) {
    fs::create_dir_all(yol.parent().unwrap()).unwrap();
    fs::write(yol, metin).unwrap();
}

fn oku(yol: &Path) -> String {
    fs::read_to_string(yol).unwrap()
}

impl Sahne {
    fn new(ad: &str) -> Self {
        let kok = std::env::temp_dir().join(format!("vidshrink-goc-{ad}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&kok);
        fs::create_dir_all(kok.join("roaming")).unwrap();
        fs::create_dir_all(kok.join("local")).unwrap();
        Self {
            kok,
            kayit: Rc::default(),
            acik: Rc::default(),
            cagri: Rc::default(),
            kod: Rc::new(Cell::new(Some(0))),
            kilit_var: Rc::new(Cell::new(true)),
            hedef: Rc::default(),
        }
    }

    fn yol(&self, alt: &str) -> PathBuf {
        self.kok.join(alt.replace('/', "\\"))
    }

    fn yerel(&self) -> String {
        self.yol("local").to_string_lossy().into_owned()
    }

    fn saglik(&self) -> PathBuf {
        self.yol("saglik.json")
    }

    fn neden(&self) -> Option<String> {
        Some(load_health(&self.saglik()).last_error).filter(|e| !e.is_empty())
    }

    fn klasorler(&self) -> Vec<DataFolder> {
        data_folders(&self.yol("roaming"), &self.yol("local"))
    }

    fn eski(&self) -> PathBuf {
        self.yol("local/Programs/VidShrink")
    }

    fn eski_kur(&self) -> LegacyInstall {
        yaz(&self.eski().join("VidShrink.exe"), "b");
        yaz(&self.eski().join("app/VidShrink.App.exe"), "u");
        yaz(&self.eski().join("app/tools/ffmpeg.exe"), "f");
        yaz(&self.yol("roaming/VidShrink/moved-to.txt"), "yeni");
        find(false, None, &self.yerel()).unwrap()
    }

    fn kaldirici(&self) {
        yaz(&self.yol("local/VidShrink/VidShrink-Setup.exe"), "k");
    }

    fn temizlik(&self) -> Cleanup {
        let (kayit, acik, kod) = (self.kayit.clone(), self.acik.clone(), self.kod.clone());
        let (cagri, bekleme) = (self.cagri.clone(), self.cagri.clone());
        let (hedef, kilit_var) = (self.hedef.clone(), self.kilit_var.clone());
        let taban = self.yol("kilit");
        let ad = format!(
            r"Local\vidshrink-goc-{}",
            self.kok.file_name().unwrap().display()
        );
        Cleanup {
            local: self.yerel(),
            app_folder: self
                .yol("local/Programs/VidShrink Player/app")
                .to_string_lossy()
                .into_owned(),
            moved_marker: self.yol("roaming/VidShrink/moved-to.txt"),
            health: self.saglik(),
            shortcuts: vec![
                self.yol("masaustu/VidShrink.lnk"),
                self.yol("programlar/VidShrink/VidShrink.lnk"),
            ],
            process_wait: Duration::from_secs(3),
            key_exists: Box::new(move || kayit.get()),
            running: Box::new(move || {
                let kalan = acik.get();
                acik.set(kalan.saturating_sub(1));
                kalan > 0
            }),
            delay: Box::new(move |_| bekleme.borrow_mut().push("bekle".into())),
            lock: Box::new(move || {
                kilit_var
                    .get()
                    .then(|| UpdateLock::take_named(&taban, &ad, Duration::ZERO).unwrap())
                    .flatten()
            }),
            run: Box::new(move |_, arguments| {
                cagri.borrow_mut().push(arguments.join("|"));
                kod.get()
            }),
            target: Box::new(move |_| hedef.borrow().clone()),
        }
    }
}

#[test]
fn veri_kopyalanir_haric_dosyalar_kalir_ikinci_kez_tekrarlanmaz() {
    let s = Sahne::new("veri");
    let eski = s.yol("roaming/VidShrink");
    let yeni = s.yol("roaming/VidShrink Player");
    yaz(&eski.join("settings.json"), "eski");
    yaz(&eski.join("presets/a.json"), "a");
    yaz(&eski.join("sira.json"), "eski");
    yaz(&yeni.join("sira.json"), "yeni");
    for ad in [
        "update-health.json",
        "test.Update-Health.json",
        ".update-applied",
        "VidShrink-Setup.exe",
    ] {
        yaz(&eski.join(ad), "x");
    }
    assert_eq!(s.klasorler().len(), 2);
    assert_eq!(data_folders(&s.kok, &s.kok).len(), 1);
    assert!(migrate_data(&s.klasorler(), &s.saglik()));
    assert_eq!(oku(&yeni.join("settings.json")), "eski");
    assert_eq!(oku(&yeni.join("presets/a.json")), "a");
    assert_eq!(oku(&yeni.join("sira.json")), "yeni");
    assert_eq!(fs::read_dir(&yeni).unwrap().count(), 3);
    assert_eq!(oku(&eski.join("moved-to.txt")), yeni.to_string_lossy());
    assert_eq!(oku(&eski.join("settings.json")), "eski");
    assert!(!s.yol("local/VidShrink Player").exists());

    fs::remove_file(yeni.join("settings.json")).unwrap();
    assert!(migrate_data(&s.klasorler(), &s.saglik()));
    assert!(!yeni.join("settings.json").exists());
    assert_eq!(s.neden(), None);
}

#[test]
fn bir_klasor_duserse_oteki_tasinir_ve_sayilir() {
    let s = Sahne::new("dusus");
    yaz(&s.yol("roaming/VidShrink/a.txt"), "a");
    yaz(&s.yol("local/VidShrink/b.txt"), "b");
    yaz(&s.yol("roaming/VidShrink Player"), "dosya");
    assert!(!migrate_data(&s.klasorler(), &s.saglik()));
    assert_eq!(oku(&s.yol("local/VidShrink Player/b.txt")), "b");
    assert!(!s.yol("roaming/VidShrink/moved-to.txt").exists());
    assert!(s.neden().unwrap().starts_with("goc-veri-dustu="));
}

#[test]
fn eski_kurulum_kayittan_ya_da_varsayilan_klasorden_bulunur() {
    let s = Sahne::new("bul");
    assert_eq!(find(false, None, &s.yerel()), None);
    let kayitli = find(true, Some(" \"D:\\Eski\\VidShrink\" "), &s.yerel()).unwrap();
    assert_eq!(kayitli.root, r"D:\Eski\VidShrink");
    assert!(kayitli.runs(r"d:\eski\vidshrink\app\"));
    assert!(!kayitli.runs(r"D:\Eski\VidShrink Player\app"));
    let bos = find(true, Some("  "), &s.yerel()).unwrap();
    assert_eq!(
        (bos.root, bos.registered),
        (legacy_default_root(&s.yerel()), None)
    );
    assert!(s.eski_kur().registered.is_none());
}

#[test]
fn eski_kaldirici_surec_kapaninca_kokle_cagrilir() {
    let s = Sahne::new("kaldir");
    let kurulum = s.eski_kur();
    s.kaldirici();
    s.acik.set(2);
    assert!(s.temizlik().uninstall(&kurulum));
    let beklenen = format!("--uninstall|--install-root|{}", kurulum.root);
    assert_eq!(*s.cagri.borrow(), ["bekle", "bekle", &beklenen]);
    assert_eq!(s.neden(), None);
}

#[test]
fn kaldirma_dususleri_adiyla_sayilir() {
    let s = Sahne::new("sayim");
    let kurulum = s.eski_kur();
    assert!(!s.temizlik().uninstall(&kurulum));
    assert_eq!(s.neden().unwrap(), UNINSTALLER_MISSING);
    s.kaldirici();
    s.acik.set(99);
    assert!(!s.temizlik().uninstall(&kurulum));
    assert_eq!(s.neden().unwrap(), PROCESSES_STILL_RUNNING);
    s.acik.set(0);
    s.kilit_var.set(false);
    assert!(!s.temizlik().uninstall(&kurulum));
    assert_eq!(s.neden().unwrap(), UPDATE_LOCK_BUSY);
    assert!(!s.cagri.borrow().iter().any(|c| c.starts_with("--")));
    s.kilit_var.set(true);
    s.kod.set(Some(3));
    assert!(!s.temizlik().uninstall(&kurulum));
    assert_eq!(s.neden().unwrap(), "goc-kaldirma-dustu=3");
    s.kod.set(None);
    assert!(!s.temizlik().uninstall(&kurulum));
    assert_eq!(s.neden().unwrap(), "goc-kaldirma-dustu=yok");
}

#[test]
fn artik_silinir_salt_okunur_dosya_ve_baglanti_hedefi_dahil() {
    let s = Sahne::new("artik");
    let kurulum = s.eski_kur();
    let salt = s.eski().join("app/salt.txt");
    yaz(&salt, "x");
    let mut izin = fs::metadata(&salt).unwrap().permissions();
    izin.set_readonly(true);
    fs::set_permissions(&salt, izin).unwrap();
    yaz(&s.yol("disarida/kalsin.txt"), "k");
    let bagli = std::process::Command::new("cmd")
        .args(["/c", "mklink", "/J"])
        .arg(s.eski().join("bag"))
        .arg(s.yol("disarida"))
        .output()
        .unwrap();
    assert!(bagli.status.success());
    assert!(s.temizlik().run(&kurulum));
    assert!(!s.eski().exists());
    assert_eq!(oku(&s.yol("disarida/kalsin.txt")), "k");
    assert!(s.cagri.borrow().is_empty());
    assert_eq!(s.neden(), None);
}

#[test]
fn kilitli_dosya_kimligi_korur_sonraki_acilista_biter() {
    let s = Sahne::new("kilitli");
    let kurulum = s.eski_kur();
    let dosya = s.eski().join("app/tools/ffmpeg.exe");
    let tutan = fs::OpenOptions::new()
        .read(true)
        .share_mode(1)
        .open(&dosya)
        .unwrap();
    assert!(!s.temizlik().run(&kurulum));
    assert_eq!(s.neden().unwrap(), "goc-artik-kilitli=1");
    assert!(s.eski().join("VidShrink.exe").is_file());
    assert!(s.eski().join("app/VidShrink.App.exe").is_file());
    drop(tutan);
    assert!(s.temizlik().run(&kurulum));
    assert!(!s.eski().exists());
}

#[test]
fn guvenli_olmayan_kok_silinmez() {
    let s = Sahne::new("guvenli");
    let kurulum = s.eski_kur();
    assert!(s.temizlik().leftover_root(&kurulum).is_some());

    s.kayit.set(true);
    assert_eq!(s.temizlik().leftover_root(&kurulum), None);
    s.kayit.set(false);

    for uygulama in ["VidShrink", "VidShrink/app", "VidShrink/app/ic"] {
        let mut t = s.temizlik();
        t.app_folder = s
            .yol(&format!("local/Programs/{uygulama}"))
            .to_string_lossy()
            .into_owned();
        assert_eq!(t.leftover_root(&kurulum), None, "{uygulama}");
    }

    let baska = LegacyInstall {
        root: s.yol("local/Programs/Baska").to_string_lossy().into_owned(),
        ..kurulum.clone()
    };
    yaz(&s.yol("local/Programs/Baska/VidShrink.exe"), "b");
    assert_eq!(s.temizlik().leftover_root(&baska), None);
    let kayitli = LegacyInstall {
        registered: Some(baska.root.clone()),
        ..baska
    };
    assert!(s.temizlik().leftover_root(&kayitli).is_some());

    let disarida = s.yol("disarida").to_string_lossy().into_owned();
    yaz(&s.yol("disarida/VidShrink.exe"), "b");
    let disarida = LegacyInstall {
        root: disarida.clone(),
        registered: Some(disarida),
        ..kurulum.clone()
    };
    assert_eq!(s.temizlik().leftover_root(&disarida), None);

    s.acik.set(1);
    assert!(!s.temizlik().clear(&kurulum));
    assert_eq!(s.neden().unwrap(), LEFTOVER_PROCESS_RUNNING);

    fs::remove_file(s.yol("roaming/VidShrink/moved-to.txt")).unwrap();
    assert_eq!(s.temizlik().leftover_root(&kurulum), None);
    yaz(&s.yol("roaming/VidShrink/moved-to.txt"), "yeni");
    fs::remove_file(s.eski().join("VidShrink.exe")).unwrap();
    assert!(s.temizlik().leftover_root(&kurulum).is_some());
    fs::remove_file(s.eski().join("app/VidShrink.App.exe")).unwrap();
    assert_eq!(s.temizlik().leftover_root(&kurulum), None);
    assert!(s.temizlik().clear(&kurulum));
    assert!(s.eski().join("app/tools/ffmpeg.exe").is_file());
}

#[test]
fn yalniz_eski_koke_giden_kisayol_silinir() {
    let s = Sahne::new("kisayol");
    let kurulum = s.eski_kur();
    let masa = s.yol("masaustu/VidShrink.lnk");
    let baslat = s.yol("programlar/VidShrink/VidShrink.lnk");
    yaz(&masa, "l");
    yaz(&baslat, "l");
    *s.hedef.borrow_mut() = Some(
        s.yol("local/Programs/VidShrink Player/a.exe")
            .to_string_lossy()
            .into_owned(),
    );
    assert!(s.temizlik().run(&kurulum));
    assert!(masa.is_file() && baslat.is_file());

    s.eski_kur();
    *s.hedef.borrow_mut() = Some(
        s.eski()
            .join("VidShrink.exe")
            .to_string_lossy()
            .into_owned(),
    );
    assert!(s.temizlik().run(&kurulum));
    assert!(!masa.exists() && !s.yol("programlar/VidShrink").exists());
    assert!(s.yol("programlar").is_dir() && s.yol("masaustu").is_dir());

    s.eski_kur();
    yaz(&baslat, "l");
    yaz(&s.yol("programlar/VidShrink/baska.txt"), "b");
    assert!(s.temizlik().run(&kurulum));
    assert!(!baslat.exists() && s.yol("programlar/VidShrink/baska.txt").is_file());
}
