use std::collections::BTreeMap;
use std::panic::{AssertUnwindSafe, catch_unwind};

use super::*;

type Icerik = BTreeMap<String, String>;

const DEGISEN: [(&str, Option<&str>); 4] = [
    ("app/a.exe", Some("eski a")),
    ("app/alt/yeni.dll", None),
    ("app/b.dll", Some("eski b")),
    ("baslat.exe", Some("eski baslat")),
];

fn kur(ad: &str) -> (tempfile::TempDir, Vec<Replacement>) {
    let prefix = format!("vidshrink-takas-{ad}-");
    let klasor = tempfile::Builder::new().prefix(&prefix).tempdir().unwrap();
    let kok = klasor.path();
    let yaz = |yol: &Path, metin: &str| {
        fs::create_dir_all(yol.parent().unwrap()).unwrap();
        fs::write(yol, metin).unwrap();
    };
    yaz(&kok.join("app/dokunulmayan.txt"), "kalan");
    let items = DEGISEN
        .iter()
        .map(|(yol, eski)| {
            let item = Replacement {
                target: kok.join(yol),
                staged: kok.join("sahne").join(yol),
            };
            if let Some(eski) = eski {
                yaz(&item.target, eski);
            }
            yaz(&item.staged, &format!("yeni {yol}"));
            item
        })
        .collect();
    (klasor, items)
}

fn oku(kok: &Path) -> Icerik {
    fn gez(kok: &Path, klasor: &Path, out: &mut Icerik) {
        for entry in fs::read_dir(klasor).unwrap() {
            let yol = entry.unwrap().path();
            if yol.is_dir() {
                gez(kok, &yol, out);
                continue;
            }
            let ad = yol.strip_prefix(kok).unwrap().to_str().unwrap();
            let ad = ad.replace('\\', "/");
            if !ad.starts_with("sahne/") && !ad.ends_with(RETIRED_SUFFIX) {
                out.insert(ad, fs::read_to_string(&yol).unwrap());
            }
        }
    }
    let mut out = Icerik::new();
    gez(kok, kok, &mut out);
    out
}

fn surum(yeni: bool) -> Icerik {
    let mut out = Icerik::from([("app/dokunulmayan.txt".to_owned(), "kalan".to_owned())]);
    for (yol, eski) in DEGISEN {
        let metin = if yeni {
            Some(format!("yeni {yol}"))
        } else {
            eski.map(str::to_owned)
        };
        if let Some(metin) = metin {
            out.insert(yol.to_owned(), metin);
        }
    }
    out
}

fn sahne_tam(items: &[Replacement]) -> bool {
    items.iter().all(|i| i.staged.exists())
}

fn takas(k: &tempfile::TempDir, items: &[Replacement], tick: Tick<'_>) -> Result<(), SwapError> {
    swap_with(&k.path().join("app"), &k.path().join("sahne"), items, tick)
}

fn kesilen(at: usize, sayac: &mut usize) -> impl FnMut() -> io::Result<()> + '_ {
    move || {
        assert!(*sayac != at, "kesildi");
        *sayac += 1;
        Ok(())
    }
}

fn adim_sayisi(ad: &str) -> usize {
    let (k, items) = kur(ad);
    let mut sayac = 0;
    takas(&k, &items, &mut || {
        sayac += 1;
        Ok(())
    })
    .unwrap();
    sayac
}

#[test]
fn takas_yeni_surumu_koyar_ve_gunlugu_siler() {
    let (k, items) = kur("tam");
    takas(&k, &items, &mut || Ok(())).unwrap();
    assert_eq!(oku(k.path()), surum(true));
    assert!(!has_pending(&k.path().join("app")));
    assert_eq!(recover(&k.path().join("app")), Recovery::Nothing);
    assert_eq!(
        sweep(&k.path().join("app"), true) + sweep(k.path(), false),
        3
    );
    assert!(!k.path().join("baslat.exe.old").exists());
}

#[test]
fn surec_her_adimda_olse_de_klasor_eski_surume_doner() {
    let adimlar = adim_sayisi("say1");
    assert_eq!(adimlar, 8);
    for at in 0..adimlar {
        let (k, items) = kur("olum");
        let mut sayac = 0;
        let sonuc = catch_unwind(AssertUnwindSafe(|| {
            takas(&k, &items, &mut kesilen(at, &mut sayac))
        }));
        assert!(sonuc.is_err(), "{at}");
        let app = k.path().join("app");
        assert!(has_pending(&app), "{at}");
        assert_eq!(recover(&app), Recovery::RolledBack, "{at}");
        assert_eq!(oku(k.path()), surum(false), "{at}");
        assert!(sahne_tam(&items), "{at}");
        takas(&k, &items, &mut || Ok(())).unwrap();
        assert_eq!(oku(k.path()), surum(true), "{at}");
    }
}

#[test]
fn geri_alma_da_yarida_kesilse_sonraki_acilis_tamamlar() {
    let mut denenen = 0;
    for at in 0..adim_sayisi("say2") {
        for geri_at in 0.. {
            let (k, items) = kur("cift");
            let app = k.path().join("app");
            let mut sayac = 0;
            let _ = catch_unwind(AssertUnwindSafe(|| {
                takas(&k, &items, &mut kesilen(at, &mut sayac))
            }));
            let mut geri = 0;
            let kesildi = catch_unwind(AssertUnwindSafe(|| {
                recover_with(&app, &mut kesilen(geri_at, &mut geri))
            }))
            .is_err();
            if kesildi {
                denenen += 1;
                assert_eq!(recover(&app), Recovery::RolledBack, "{at}/{geri_at}");
            }
            assert_eq!(oku(k.path()), surum(false), "{at}/{geri_at}");
            assert!(sahne_tam(&items), "{at}/{geri_at}");
            if !kesildi {
                break;
            }
        }
    }
    assert!(denenen > 20, "{denenen}");
}

#[test]
fn hata_veren_adim_kendi_kendine_geri_alinir() {
    for at in 0..adim_sayisi("say3") {
        let (k, items) = kur("hata");
        let mut sayac = 0;
        let sonuc = takas(&k, &items, &mut || {
            sayac += 1;
            if sayac == at + 1 {
                return Err(io::Error::other("disk"));
            }
            Ok(())
        });
        assert!(matches!(sonuc, Err(SwapError::RolledBack(_))), "{at}");
        assert_eq!(oku(k.path()), surum(false), "{at}");
        assert!(!has_pending(&k.path().join("app")), "{at}");
    }
}

#[test]
fn yarim_kalan_takasin_ustune_yeni_takas_once_geri_alir() {
    for at in 0..adim_sayisi("say4") {
        let (k, items) = kur("ustune");
        let mut sayac = 0;
        let _ = catch_unwind(AssertUnwindSafe(|| {
            takas(&k, &items, &mut kesilen(at, &mut sayac))
        }));
        takas(&k, &items, &mut || Ok(())).unwrap();
        assert_eq!(oku(k.path()), surum(true), "{at}");
    }
}

#[test]
fn takasin_koymadigi_dosyaya_geri_alma_dokunmaz() {
    let (k, items) = kur("yabanci");
    let mut sayac = 0;
    let _ = catch_unwind(AssertUnwindSafe(|| {
        takas(&k, &items, &mut kesilen(2, &mut sayac))
    }));
    fs::write(&items[1].target, "baskasinin").unwrap();
    assert_eq!(recover(&k.path().join("app")), Recovery::RolledBack);
    assert_eq!(fs::read_to_string(&items[1].target).unwrap(), "baskasinin");
}

#[test]
fn sahne_silinmis_olsa_da_geri_alinir() {
    let (k, items) = kur("sahnesiz");
    let mut sayac = 0;
    let _ = catch_unwind(AssertUnwindSafe(|| {
        takas(&k, &items, &mut kesilen(5, &mut sayac))
    }));
    fs::remove_dir_all(k.path().join("sahne")).unwrap();
    assert_eq!(recover(&k.path().join("app")), Recovery::RolledBack);
    for (yol, eski) in DEGISEN.iter().filter(|(_, eski)| eski.is_some()) {
        assert_eq!(
            fs::read_to_string(k.path().join(yol)).unwrap(),
            eski.unwrap()
        );
    }
}

#[test]
fn bozuk_gunluk_dosyalara_dokunmaz() {
    for metin in ["", "{\"stage\":\"x\",\"st", "{\"steps\":[{\"target\":1}]}"] {
        let (k, _) = kur("bozuk");
        let app = k.path().join("app");
        fs::write(app.join(JOURNAL_NAME), metin).unwrap();
        assert_eq!(recover(&app), Recovery::Nothing);
        assert!(!has_pending(&app));
        assert_eq!(oku(k.path()), surum(false));
    }
}

#[cfg(windows)]
#[test]
fn kilitli_dosya_takasi_dusurur_eski_surum_kalir() {
    use std::os::windows::fs::OpenOptionsExt;
    let (k, items) = kur("kilit");
    let tutan = File::options()
        .read(true)
        .share_mode(1)
        .open(&items[2].target)
        .unwrap();
    let sonuc = takas(&k, &items, &mut || Ok(()));
    assert!(matches!(sonuc, Err(SwapError::RolledBack(_))));
    drop(tutan);
    assert_eq!(oku(k.path()), surum(false));
}

#[cfg(windows)]
#[test]
fn kosan_program_takas_edilir() {
    use std::process::{Command, Stdio};
    let (k, items) = kur("kosan");
    let sistem = PathBuf::from(std::env::var_os("SystemRoot").unwrap());
    fs::copy(sistem.join("System32/PING.EXE"), &items[0].target).unwrap();
    let mut surec = Command::new(&items[0].target)
        .args(["-n", "30", "127.0.0.1"])
        .stdout(Stdio::null())
        .spawn()
        .unwrap();
    let sonuc = takas(&k, &items, &mut || Ok(()));
    let yasiyor = surec.try_wait().unwrap().is_none();
    surec.kill().unwrap();
    surec.wait().unwrap();
    sonuc.unwrap();
    assert!(yasiyor);
    assert_eq!(oku(k.path()), surum(true));
}

#[cfg(windows)]
#[test]
fn gecici_kilit_cozulunce_yarim_takas_geri_alinir() {
    use std::os::windows::fs::OpenOptionsExt;

    let (k, items) = kur("kurtarma-kilit");
    let app = k.path().join("app");
    let mut sayac = 0;
    let kesildi = catch_unwind(AssertUnwindSafe(|| {
        takas(&k, &items, &mut kesilen(2, &mut sayac))
    }));
    assert!(kesildi.is_err());

    let target = &items[0].target;
    let tutan = File::options()
        .read(true)
        .share_mode(1)
        .open(target)
        .unwrap();
    assert_eq!(
        fs::rename(target, &items[0].staged)
            .unwrap_err()
            .raw_os_error(),
        Some(32)
    );
    assert_eq!(recover(&app), Recovery::Stuck);
    assert!(has_pending(&app));
    drop(tutan);
    assert_eq!(recover(&app), Recovery::RolledBack);
    assert_eq!(oku(k.path()), surum(false));
    assert!(sahne_tam(&items));
    assert!(!has_pending(&app));
}
