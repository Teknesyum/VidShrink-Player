use std::cell::RefCell;
use std::collections::BTreeMap;
use std::fs;
use std::io;

use serde_json::{Value, json};
use vidshrink_core::setup::arguments::{is_silent, parse, use_panel};
use vidshrink_core::setup::panel::{self, Button, Phase, StageState};
use vidshrink_core::setup::paths::{
    command_executable, installed_launcher, normalize, open_target, picked_root, under_programs,
};
use vidshrink_core::setup::registry::{Registry, Value as Kayit};
use vidshrink_core::setup::{
    Arguments, Bundle, ClassesRoot, InstallState, Progress, Request, Texts, association, bulk,
    identity, labels, lists, menu, pins, text, uninstall, user_path,
};

const LAUNCHER: &str = "C:\\R\\VidShrinkPlayer.exe";
const SETUP: &str = "C:\\İ\\vidshrinkplayer-setup.EXE";

fn satirlar(tur: &str) -> Vec<Value> {
    let yol = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/veri/kurulum.jsonl");
    fs::read_to_string(yol)
        .unwrap()
        .lines()
        .map(|s| serde_json::from_str::<Value>(s).unwrap())
        .filter(|v| v["tur"] == tur)
        .collect()
}

fn karsilastir(tur: &str, sayi: usize, islem: impl Fn(&Value) -> (Value, Value)) {
    let satirlar = satirlar(tur);
    assert_eq!(satirlar.len(), sayi);
    let farklar: Vec<String> = satirlar
        .iter()
        .filter_map(|v| {
            let (bulunan, beklenen) = islem(v);
            (bulunan != beklenen).then(|| format!("rust {bulunan}\nc#   {beklenen}"))
        })
        .collect();
    assert!(
        farklar.is_empty(),
        "{} fark\n{}",
        farklar.len(),
        farklar[..farklar.len().min(3)].join("\n")
    );
}

fn yazi(v: &Value) -> &str {
    v.as_str().unwrap_or_default()
}

#[derive(Default)]
struct Anahtar {
    ad: String,
    degerler: BTreeMap<String, (String, Kayit)>,
}

#[derive(Default)]
struct Bellek(RefCell<BTreeMap<String, Anahtar>>);

fn kimlik(yol: &str) -> String {
    yol.to_lowercase()
}

impl Bellek {
    fn ac(&self, yol: &str) {
        let mut hepsi = self.0.borrow_mut();
        let mut ad = String::new();
        for parca in yol.split('\\') {
            if !ad.is_empty() {
                ad.push('\\');
            }
            ad.push_str(parca);
            hepsi.entry(kimlik(&ad)).or_insert_with(|| Anahtar {
                ad: ad.clone(),
                ..Anahtar::default()
            });
        }
    }

    fn dokum(&self, taban: &str) -> Vec<Value> {
        let mut out = vec![json!([""])];
        for (id, anahtar) in &*self.0.borrow() {
            if !id.starts_with(&(kimlik(taban) + "\\")) {
                continue;
            }
            let ad = &anahtar.ad[taban.len() + 1..];
            out.push(json!([ad]));
            for (isim, deger) in anahtar.degerler.values() {
                let (tip, icerik) = match deger {
                    Kayit::Text(t) => ("String", json!(t.replace(taban, "{taban}"))),
                    Kayit::Expand(t) => ("ExpandString", json!(t)),
                    Kayit::Number(n) => ("DWord", json!(n)),
                    Kayit::Empty => ("None", json!("")),
                };
                out.push(json!([ad, isim, tip, icerik]));
            }
        }
        out.sort_by_key(Value::to_string);
        out
    }
}

impl Registry for Bellek {
    fn exists(&self, key: &str) -> bool {
        self.0.borrow().contains_key(&kimlik(key))
    }

    fn subkeys(&self, key: &str) -> Vec<String> {
        let on = kimlik(key) + "\\";
        self.0
            .borrow()
            .iter()
            .filter(|(id, _)| id.strip_prefix(&on).is_some_and(|k| !k.contains('\\')))
            .map(|(_, a)| a.ad[on.len()..].to_owned())
            .collect()
    }

    fn names(&self, key: &str) -> Vec<String> {
        self.0
            .borrow()
            .get(&kimlik(key))
            .map(|a| a.degerler.values().map(|d| d.0.clone()).collect())
            .unwrap_or_default()
    }

    fn get(&self, key: &str, name: &str) -> Option<Kayit> {
        let hepsi = self.0.borrow();
        let deger = hepsi.get(&kimlik(key))?.degerler.get(&kimlik(name))?;
        Some(deger.1.clone())
    }

    fn set(&self, key: &str, name: &str, value: &Kayit) -> io::Result<()> {
        self.ac(key);
        let mut hepsi = self.0.borrow_mut();
        let degerler = &mut hepsi.get_mut(&kimlik(key)).unwrap().degerler;
        degerler.insert(kimlik(name), (name.to_owned(), value.clone()));
        Ok(())
    }

    fn delete_value(&self, key: &str, name: &str) -> io::Result<()> {
        if let Some(a) = self.0.borrow_mut().get_mut(&kimlik(key)) {
            a.degerler.remove(&kimlik(name));
        }
        Ok(())
    }

    fn delete_tree(&self, key: &str) -> io::Result<()> {
        let id = kimlik(key);
        self.0
            .borrow_mut()
            .retain(|k, _| *k != id && !k.starts_with(&(id.clone() + "\\")));
        Ok(())
    }
}

fn beklenen_kayit(v: &Value) -> Vec<Value> {
    let mut out = v["kayit"].as_array().unwrap().clone();
    out.sort_by_key(Value::to_string);
    out
}

#[test]
fn kimlik_ve_uzantilar_ayni() {
    karsilastir("kimlik", 1, |v| {
        let mut b = v.clone();
        b.as_object_mut().unwrap().remove("tur");
        let r = json!({
            "name": identity::NAME, "folderName": identity::FOLDER,
            "legacyFolderName": identity::legacy::FOLDER,
            "launcherExecutable": identity::LAUNCHER, "appExecutable": identity::APP,
            "setupExecutable": identity::SETUP,
            "legacyLauncherExecutable": identity::legacy::LAUNCHER,
            "legacyAppExecutable": identity::legacy::APP,
            "legacySetupExecutable": identity::legacy::SETUP,
            "progId": identity::PROG_ID, "legacyProgId": identity::legacy::PROG_ID,
            "shellPackageName": identity::SHELL_PACKAGE,
            "legacyShellPackageName": identity::legacy::SHELL_PACKAGE,
            "uninstallKeyName": identity::UNINSTALL_KEY,
            "legacyUninstallKeyName": identity::legacy::UNINSTALL_KEY,
            "shortcutName": identity::SHORTCUT,
            "legacyShortcutName": identity::legacy::SHORTCUT,
            "registryVendorPath": identity::VENDOR_PATH,
            "rootUninstaller": identity::ROOT_UNINSTALLER,
            "shim": identity::COMMAND_SHIM,
        });
        (r, b)
    });
    karsilastir("uzanti", 1, |v| {
        let mut b = v.clone();
        b.as_object_mut().unwrap().remove("tur");
        let r = json!({
            "medya": lists::MEDIA, "ses": lists::AUDIO, "liste": lists::PLAYLIST,
            "varsayilan": lists::DEFAULT_APP, "toplu": lists::BULK_DEFAULT,
            "kabul": lists::accepted_shrink_targets(),
        });
        (r, b)
    });
}

#[test]
fn pimler_ayni() {
    karsilastir("pim", 2, |v| {
        let p = pins::pins(yazi(&v["mimari"]));
        let girdiler: Vec<Value> = p
            .ffmpeg
            .files
            .iter()
            .map(|f| json!([f.entry, f.name, f.sha256]))
            .collect();
        let r = json!([
            p.libmpv.url,
            p.libmpv.archive_sha256,
            p.libmpv.files[0].name,
            p.libmpv.files[0].sha256,
            p.vulkan.url,
            p.vulkan.archive_sha256,
            p.vulkan.files[0].sha256,
            p.ffmpeg.url,
            girdiler
        ]);
        let alanlar = [
            "zipUrl",
            "zipSha256",
            "fileName",
            "dllSha256",
            "vulkanUrl",
            "vulkanZip",
            "vulkanDll",
            "ffmpegUrl",
            "girdiler",
        ];
        (r, alanlar.iter().map(|a| v[*a].clone()).collect())
    });
    assert_eq!(pins::pins("ARM64"), pins::pins("arm64"));
    assert_ne!(pins::pins("arm64"), pins::pins("x86"));
}

#[test]
fn yol_degeri_ayni() {
    karsilastir("yol", 55, |v| {
        let (d, k) = (yazi(&v["deger"]), yazi(&v["klasor"]));
        (
            json!([
                user_path::add(d, k),
                user_path::remove(d, k),
                user_path::contains(d, k)
            ]),
            json!([v["ekle"], v["cikar"], v["var"]]),
        )
    });
}

#[test]
fn kayit_kokleri_ayni() {
    karsilastir("kok", 7, |v| {
        let r = ClassesRoot::parse(yazi(&v["kok"]));
        (
            json!([r.as_ref().ok().map(ClassesRoot::path), r.as_ref().err()]),
            json!([v["sonuc"], v["hata"]]),
        )
    });
    karsilastir("anahtar", 5, |v| {
        let r = ClassesRoot::new(yazi(&v["kok"]));
        (
            json!([
                r.uninstall_key(),
                r.environment_key(),
                r.software(),
                r.shell_labels(),
                r.write_allowed(SETUP),
                r.write_allowed("C:\\baska.exe")
            ]),
            json!([
                v["uninstallKey"],
                v["environmentKey"],
                v["yazilim"],
                v["etiket"],
                v["kurucu"],
                v["baska"]
            ]),
        )
    });
}

#[test]
fn yol_kurallari_ayni() {
    karsilastir("komut", 9, |v| {
        (
            json!(command_executable(yazi(&v["komut"]))),
            v["sonuc"].clone(),
        )
    });
    karsilastir("yerlesim", 7, |v| {
        let r = installed_launcher(yazi(&v["yolu"])).is_some_and(|l| l == LAUNCHER);
        (json!(r), v["sonuc"].clone())
    });
    karsilastir("acilis", 4, |v| {
        (json!(open_target(yazi(&v["exe"]))), v["hedef"].clone())
    });
    karsilastir("alti", 6, |v| {
        let r = under_programs(yazi(&v["kok"]), yazi(&v["yerel"]));
        (json!(r), v["sonuc"].clone())
    });
    karsilastir("konum", 8, |v| {
        let r = picked_root(yazi(&v["secilen"]), "C:\\L");
        (json!(r), v["sonuc"].clone())
    });
}

#[test]
fn silme_siniri_programs_klasorunun_kendisini_vermez() {
    for kok in [
        "C:\\L\\Programs\\ ",
        "C:\\L\\Programs\\.",
        "C:\\L\\Programs\\...",
        "C:/L/Programs/",
        "C:\\L\\Programs\\a\\..",
        "C:\\L\\Programs\\..\\Programs\\\\",
        "Programs\\a",
        "",
    ] {
        assert!(!under_programs(kok, "C:\\L"), "{kok}");
    }
    assert!(under_programs("C:/L/Programs//a", "C:\\L"));
    assert_eq!(normalize("C:\\..\\.."), "C:\\");
    assert_eq!(normalize("\\\\s\\p\\..\\a"), "\\\\s\\p\\a");
}

#[test]
fn kaldirma_ve_toplu_atama_komutu_ayni() {
    karsilastir("kaldir", 1, |v| {
        let kok = "C:\\L\\Programs\\V\\";
        (
            json!([
                uninstall::command("C:\\L\\s.exe", kok),
                uninstall::arguments(kok),
                uninstall::setup_copy("C:\\L")
            ]),
            json!([v["komut"], v["sil"], v["kopya"]]),
        )
    });
    karsilastir("toplu", 1, |v| {
        (
            json!(bulk::command(&["mp4", "mkv", "mp3"])),
            v["metin"].clone(),
        )
    });
}

fn evre(v: &Value) -> Phase {
    [Phase::Ready, Phase::Running, Phase::Done, Phase::Failed][v.as_u64().unwrap() as usize]
}

#[test]
fn panel_ayni() {
    karsilastir("asama", 808, |v| {
        let r = panel::stages(
            evre(&v["evre"]),
            v["p"].as_f64().unwrap(),
            v["atla"].as_bool().unwrap(),
        );
        let r: Vec<usize> = r
            .iter()
            .map(|s| {
                [
                    StageState::Pending,
                    StageState::Running,
                    StageState::Done,
                    StageState::Failed,
                    StageState::Skipped,
                ]
                .iter()
                .position(|x| x == s)
                .unwrap()
            })
            .collect();
        (json!(r), v["durum"].clone())
    });
    let sira = |b: &Button| {
        [
            Button::Install,
            Button::Installing,
            Button::OpenApp,
            Button::OpenLog,
            Button::Retry,
            Button::Close,
        ]
        .iter()
        .position(|x| x == b)
        .unwrap()
    };
    karsilastir("secim", 16, |v| {
        let e = evre(&v["evre"]);
        let c = panel::choice(e, v["prova"] == true, v["ac"] == true);
        let dugmeler: Vec<usize> = c.buttons.iter().map(sira).collect();
        (
            json!([
                dugmeler,
                sira(&c.primary),
                c.focus.as_ref().map(sira),
                e.can_close(),
                e.can_change_location()
            ]),
            json!([
                v["dugmeler"],
                v["birincil"],
                v["odak"],
                v["kapat"],
                v["konum"]
            ]),
        )
    });
    karsilastir("bayrak", 9, |v| {
        let a: Vec<String> = yazi(&v["bayrak"])
            .split_whitespace()
            .map(str::to_owned)
            .collect();
        (
            json!([use_panel(&a), is_silent(&a)]),
            json!([v["panel"], v["sessiz"]]),
        )
    });
    karsilastir("satir", 3, |v| {
        (
            json!(panel::line((3, 4, 5), yazi(&v["ileti"]))),
            v["sonuc"].clone(),
        )
    });
}

#[test]
fn diller_ve_etiketler_ayni() {
    karsilastir("dil", 48, |v| {
        let (s, a) = (yazi(&v["secim"]), yazi(&v["arayuz"]));
        (
            json!([Texts::resolve(s, a).language(), labels::resolve(s, a)]),
            json!([v["yalin"], v["tam"]]),
        )
    });
    karsilastir("etiket", 42, |v| {
        let e = labels::labels(yazi(&v["dil"]));
        (
            json!([e.language, e.open, e.shrink, e.enqueue, e.targets]),
            json!([v["dil"], v["ac"], v["kucult"], v["sira"], v["hedefler"]]),
        )
    });
    assert_eq!(text::keys().count(), 109);
    let tr = Texts::new("TR");
    assert_eq!(
        tr.with("setup.version.installing", &[&"1.2.3"]),
        "Kurulacak sürüm: 1.2.3"
    );
    assert_eq!(Texts::new("de").language(), "en");
    assert_eq!(tr.get("yok.boyle"), "yok.boyle");
}

#[test]
fn paket_bildirimi_ayni() {
    karsilastir("bildirim", 1, |v| {
        let r = menu::package_manifest("<a>\n__ITEM_TYPES__\n</a>").replace("\r\n", "\n");
        (json!(r), json!(yazi(&v["metin"]).replace("\r\n", "\n")))
    });
}

#[test]
fn kayit_defterine_yazilan_ve_silinen_ayni() {
    let taban = "Software\\Deneme";
    let kok = ClassesRoot::new("Software\\Deneme\\Classes");
    let b = Bellek::default();
    b.ac(kok.path());
    let menuler = satirlar("menu");
    assert_eq!(menuler.len(), 2);
    let denetle = |sayi: usize, v: &Value, alan: &str| {
        assert_eq!(json!(sayi), v[alan]);
        let (r, c) = (b.dokum(taban), beklenen_kayit(v));
        let fark: Vec<_> = r
            .iter()
            .filter(|x| !c.contains(x))
            .chain(c.iter().filter(|x| !r.contains(x)))
            .take(4)
            .collect();
        assert!(fark.is_empty() && r.len() == c.len(), "{fark:?}");
    };
    for v in &menuler {
        let etiket = labels::labels(yazi(&v["dil"]));
        denetle(
            menu::write(&b, &kok, LAUNCHER, etiket).unwrap(),
            v,
            "yazilan",
        );
    }
    denetle(
        menu::remove(&b, &kok).unwrap(),
        &satirlar("menusil")[0],
        "kaldirilan",
    );
    denetle(
        association::write(&b, &kok, LAUNCHER, &|_| false).unwrap(),
        &satirlar("iliski")[0],
        "yazilan",
    );
    denetle(
        association::remove(&b, &kok).unwrap(),
        &satirlar("iliskisil")[0],
        "kaldirilan",
    );
}

#[test]
fn baskasinin_kaydina_dokunulmaz() {
    let kok = ClassesRoot::new("K\\Classes");
    let b = Bellek::default();
    let el = Kayit::text("el");
    let yabanci = [
        (
            "K\\Classes\\SystemFileAssociations\\.mp4\\shell\\Baska",
            "MUIVerb",
        ),
        ("K\\Classes\\SystemFileAssociations\\.mkv", "PerceivedType"),
        ("K\\Classes\\.mp4\\OpenWithProgids", "Baska.Video"),
        ("K\\Classes\\Applications\\baska.exe", "FriendlyAppName"),
        ("K\\Classes\\Teknesyum\\Baska", "x"),
        ("K\\Classes\\RegisteredApplications", "Baska"),
    ];
    for (k, n) in yabanci {
        b.set(k, n, &el).unwrap();
    }
    let once = b.dokum("K");
    menu::write(&b, &kok, LAUNCHER, labels::labels("tr")).unwrap();
    association::write(&b, &kok, LAUNCHER, &|_| false).unwrap();
    menu::remove(&b, &kok).unwrap();
    association::remove(&b, &kok).unwrap();
    assert_eq!(b.dokum("K"), once);
}

#[test]
fn menu_yeniden_yazilinca_eski_girdiler_kalmaz() {
    let kok = ClassesRoot::new("K\\Classes");
    let b = Bellek::default();
    let eski = [
        "K\\Classes\\SystemFileAssociations\\.mp4\\shell\\VidShrinkPlayerKucult\\shell\\99-eski",
        "K\\Classes\\SystemFileAssociations\\.zzz\\shell\\VidShrinkPlayer",
    ];
    for k in eski {
        b.set(k, "MUIVerb", &Kayit::text("eski")).unwrap();
    }
    menu::write(&b, &kok, LAUNCHER, labels::labels("tr")).unwrap();
    assert!(eski.iter().all(|k| !b.exists(k)));
    assert!(!b.exists("K\\Classes\\SystemFileAssociations\\.zzz"));
}

#[test]
fn eski_uygulama_kaydi_yalniz_kurulum_yoksa_silinir() {
    let kok = ClassesRoot::new("K\\Classes");
    let b = Bellek::default();
    let anahtar = "K\\Classes\\Applications\\VidShrinkPlayer.App.exe";
    let yaz = || {
        b.set(
            &format!("{anahtar}\\shell\\open\\command"),
            "",
            &Kayit::text("\"C:\\R\\app\\VidShrinkPlayer.App.exe\" \"%1\""),
        )
        .unwrap();
    };
    yaz();
    let canli = |yol: &str| yol == LAUNCHER;
    assert!(!association::remove_stale_application(&b, &kok, &canli).unwrap());
    assert!(b.exists(anahtar));
    assert!(association::remove_stale_application(&b, &kok, &|_| false).unwrap());
    assert!(!b.exists("K\\Classes\\Applications"));
}

#[test]
fn path_kaydi_turunu_korur() {
    let b = Bellek::default();
    let oku = || b.get("Environment", "Path");
    assert!(user_path::register(&b, "Environment", "C:\\R\\bin").unwrap());
    assert_eq!(oku(), Some(Kayit::Expand("C:\\R\\bin".into())));
    assert!(!user_path::register(&b, "Environment", "c:\\r\\BIN\\").unwrap());
    assert!(user_path::unregister(&b, "Environment", "C:\\R\\bin").unwrap());
    assert_eq!(oku(), None);
    b.set("Environment", "Path", &Kayit::text("%A%;C:\\B"))
        .unwrap();
    assert!(user_path::register(&b, "Environment", "C:\\R\\bin").unwrap());
    assert_eq!(oku(), Some(Kayit::text("%A%;C:\\B;C:\\R\\bin")));
    b.set("Environment", "Path", &Kayit::Number(1)).unwrap();
    assert!(!user_path::register(&b, "Environment", "C:\\R\\bin").unwrap());
    assert_eq!(oku(), Some(Kayit::Number(1)));
}

#[test]
fn kaldirma_kaydi_yazilir_ve_silinir() {
    let b = Bellek::default();
    let k = "K\\Uninstall\\VidShrinkPlayer";
    uninstall::write(&b, k, "C:\\s.exe", "C:\\R", LAUNCHER, "0.1.0").unwrap();
    let al = |ad| b.get(k, ad).unwrap();
    assert_eq!(
        al("QuietUninstallString"),
        Kayit::text("\"C:\\s.exe\" --uninstall --install-root \"C:\\R\" --silent")
    );
    assert_eq!(al("DisplayIcon"), Kayit::text(format!("{LAUNCHER},0")));
    assert_eq!(al("NoModify"), Kayit::Number(1));
    assert_eq!(b.names(k).len(), 9);
    assert!(uninstall::remove(&b, k).unwrap());
    assert!(!uninstall::remove(&b, k).unwrap());
    assert!(uninstall::is_root_uninstaller(
        "C:\\R\\uninstall vidshrink player.exe"
    ));
}

#[test]
fn secenekler_cozulur() {
    let coz = |s: &str| {
        let a: Vec<String> = s.split(' ').map(str::to_owned).collect();
        parse(&a, Texts::new("en"))
    };
    assert_eq!(coz("--tag v1 -H"), Ok(Request::Help));
    assert_eq!(
        coz("--SILENT --install-root C:\\R --menu-language tr --add-to-path --panel"),
        Ok(Request::Run(Arguments {
            silent: true,
            no_launch: true,
            install_root: Some("C:\\R".into()),
            language: "tr".into(),
            add_to_path: true,
            ..Arguments::default()
        }))
    );
    let en = Texts::new("en");
    assert_eq!(
        coz("--tag"),
        Err(en.with("setup.arg.value-expected", &[&"--tag"]))
    );
    assert_eq!(
        coz("--menu-language de"),
        Err(en.with("setup.arg.bad-menu-language", &[&"de"]))
    );
    assert_eq!(
        coz("--yok"),
        Err(en.with("setup.arg.unknown-option", &[&"--yok"]))
    );
}

#[test]
fn cevrimdisi_isaret_okunur() {
    let b = Bundle::parse("=x\r\n tag = v1 \r\nrid=win-arm64\nrid=win-x64\n").unwrap();
    assert_eq!((b.tag.as_str(), b.rid.as_str()), ("v1", "win-x64"));
    assert_eq!(Bundle::parse("tag=v1\nrid="), None);
    assert_eq!(
        Bundle::archive_name("win-x64"),
        "VidShrinkPlayer-Offline-win-x64.zip"
    );
}

#[test]
fn ilerleme_cubugu_geri_gitmez_ve_tavani_asmaz() {
    let mut p = Progress::default();
    p.step(18.0, 48.0, "a");
    let mut onceki = 0.0;
    for _ in 0..2000 {
        p.advance(16.0);
        assert!(p.bar() >= onceki && p.bar() <= 48.0);
        onceki = p.bar();
    }
    assert!(onceki > 47.9);
    p.step(10.0, f64::NAN, "b");
    assert_eq!((p.percent(), p.ceiling()), (18.0, 18.0));
    p.step(20.0, 60.0, "b2");
    p.finish(false, "c");
    assert_eq!((p.state(), p.bar()), (InstallState::Failed, onceki));
    assert_eq!(p.ceiling(), 20.0);
    p.finish(true, "d");
    assert_eq!((p.bar(), p.history().len()), (100.0, 5));
}
