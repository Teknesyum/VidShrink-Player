use std::fs::{self, File};
use std::io::{BufRead, BufReader, Cursor, Write};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use vidshrink_update::stage::{APP_FOLDER, parse_checksums};
use vidshrink_update::store::load_health;
use vidshrink_update::{
    Install, InstallError, Outcome, Progress, Request, Source, StageError, Staged, Throttle,
    UpdateLock, hash_bytes, local_path, stage,
};
use zip::write::SimpleFileOptions;

const RID: &str = "win-x64";
const PAKET: &str = "vidshrink-update-win-x64.zip";

struct Klasor(PathBuf);

impl Drop for Klasor {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

type Dosyalar = Vec<(&'static str, String)>;

struct Yayin {
    app: Dosyalar,
    launcher: Dosyalar,
    shell: Dosyalar,
}

fn yayin() -> Yayin {
    let buyuk = (0..60_000).fold(String::new(), |s, n: u32| {
        s + &n.wrapping_mul(2_654_435_761).to_string()
    });
    Yayin {
        app: vec![
            ("oynatici.exe", "yeni uygulama".to_owned()),
            ("alt/veri.bin", buyuk),
            ("ayni.txt", "degismeyen".to_owned()),
        ],
        launcher: vec![("VidShrink.exe", "yeni baslatici".to_owned())],
        shell: vec![("shell/menu.dll", "yeni menu".to_owned())],
    }
}

fn yaz(yol: &Path, metin: &str) {
    fs::create_dir_all(yol.parent().unwrap()).unwrap();
    fs::write(yol, metin).unwrap();
}

fn manifest(y: &Yayin, surum: &str) -> String {
    let liste = |dosyalar: &Dosyalar| {
        dosyalar
            .iter()
            .map(|(yol, metin)| {
                format!(
                    r#"{{"path":"{yol}","sha256":"{}","size":{}}}"#,
                    hash_bytes(metin.as_bytes()),
                    metin.len()
                )
            })
            .collect::<Vec<_>>()
            .join(",")
    };
    format!(
        r#"{{"version":"{surum}","rid":"{RID}","files":[{}],"launcher":[{}],"shell":[{}]}}"#,
        liste(&y.app),
        liste(&y.launcher),
        liste(&y.shell)
    )
}

fn paket(y: &Yayin) -> Vec<u8> {
    let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
    for (klasor, dosyalar) in [
        ("app", &y.app),
        ("launcher", &y.launcher),
        ("launcher", &y.shell),
    ] {
        for (yol, metin) in dosyalar {
            zip.start_file(
                format!("{klasor}/{yol}"),
                SimpleFileOptions::default().unix_permissions(0o755),
            )
            .unwrap();
            zip.write_all(metin.as_bytes()).unwrap();
        }
    }
    zip.finish().unwrap().into_inner()
}

fn yayimla(klasor: &Path, manifest: &str, paket: &[u8]) {
    fs::create_dir_all(klasor).unwrap();
    fs::write(klasor.join("manifest-win-x64.json"), manifest).unwrap();
    fs::write(klasor.join(PAKET), paket).unwrap();
    let ozet = format!("{} *{PAKET}\r\n", hash_bytes(paket).to_uppercase());
    fs::write(klasor.join("checksums-win-x64.txt"), ozet).unwrap();
}

fn kur(ad: &str) -> (Klasor, Install, PathBuf) {
    let kok = std::env::temp_dir().join(format!("vidshrink-indir-{ad}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&kok);
    let base = kok.join("kurulu");
    let install = Install {
        app: base.join("app"),
        base,
    };
    yaz(&install.app.join("oynatici.exe"), "eski uygulama");
    yaz(&install.app.join("ayni.txt"), "degismeyen");
    yaz(&install.app.join(".update-version"), "1.0.0");
    yaz(&install.base.join("VidShrink.exe"), "eski baslatici");
    let kaynak = kok.join("yayin");
    yayimla(&kaynak, &manifest(&yayin(), "1.1.0+abc"), &paket(&yayin()));
    (Klasor(kok), install, kaynak)
}

fn saglik(install: &Install) -> PathBuf {
    install.base.with_file_name("saglik.json")
}

fn dusus(install: &Install) -> i64 {
    i64::from(load_health(&saglik(install)).failures)
}

fn sahnele(
    install: &Install,
    source: &Source,
    cancel: &AtomicBool,
    report: &mut dyn FnMut(Progress),
) -> Result<Outcome, StageError> {
    let kilit = kilitle(install).unwrap();
    let request = Request {
        install,
        rid: RID,
        source,
        throttle: None,
        cancel,
        health: &saglik(install),
    };
    stage(&kilit, request, report)
}

fn hazir(install: &Install, source: &Source) -> Box<Staged> {
    match sahnele(install, source, &AtomicBool::new(false), &mut |_| {}).unwrap() {
        Outcome::Ready(staged) => staged,
        Outcome::Current(surum) => panic!("güncel: {surum}"),
    }
}

fn oku(yol: PathBuf) -> String {
    fs::read_to_string(&yol).unwrap_or_else(|e| panic!("{}: {e}", yol.display()))
}

#[test]
fn klasordeki_paket_iner_kurulur_ve_guncel_sayilir() {
    let (_k, install, kaynak) = kur("tam");
    let source = Source::Folder(kaynak);
    let mut paylar = Vec::new();
    let sonuc = sahnele(&install, &source, &AtomicBool::new(false), &mut |p| {
        paylar.push(p.part());
    });
    let Ok(Outcome::Ready(staged)) = sonuc else {
        panic!("{sonuc:?}");
    };
    assert!(paylar.is_sorted(), "{paylar:?}");
    assert_eq!(paylar.last(), Some(&1.0));
    let adlar: Vec<_> = staged.app.iter().map(|f| f.path.as_str()).collect();
    assert_eq!(adlar, ["oynatici.exe", "alt/veri.bin"]);
    assert_eq!(oku(install.app.join("oynatici.exe")), "eski uygulama");

    let kilit = kilitle(&install).unwrap();
    fs::write(saglik(&install), r#"{"failures":2}"#).unwrap();
    assert_eq!(dusus(&install), 2);
    let kurulan = install.apply(&kilit, &staged, &saglik(&install)).unwrap();
    drop(kilit);
    assert_eq!(dusus(&install), 0);
    assert_eq!(kurulan.version, "1.1.0+abc");
    assert!(kurulan.shell_pending.is_empty());
    let y = yayin();
    for (yol, metin) in &y.app {
        assert_eq!(&oku(local_path(&install.app, yol)), metin);
    }
    for (yol, metin) in y.launcher.iter().chain(&y.shell) {
        assert_eq!(&oku(local_path(&install.base, yol)), metin);
    }
    assert_eq!(oku(install.app.join(".update-version")), "1.1.0+abc");
    assert_eq!(oku(install.app.join(".update-applied")), "1.1.0+abc");
    assert_eq!(oku(install.base.join(".launcher-version")), "1.1.0");
    assert!(!install.stage_folder().exists());
    assert_eq!(install.sweep_retired(), 3);
    let tekrar = sahnele(&install, &source, &AtomicBool::new(false), &mut |_| {}).unwrap();
    assert_eq!(tekrar, Outcome::Current("1.1.0+abc".to_owned()));
}

#[test]
fn dosyalar_ayniysa_yalniz_surum_isareti_yazilir() {
    let (_k, install, kaynak) = kur("ayni");
    let y = yayin();
    for (yol, metin) in &y.app {
        yaz(&local_path(&install.app, yol), metin);
    }
    for (yol, metin) in y.launcher.iter().chain(&y.shell) {
        yaz(&local_path(&install.base, yol), metin);
    }
    let sonuc = sahnele(
        &install,
        &Source::Folder(kaynak),
        &AtomicBool::new(false),
        &mut |_| {},
    );
    assert_eq!(sonuc.unwrap(), Outcome::Current("1.1.0+abc".to_owned()));
    assert_eq!(oku(install.app.join(".update-version")), "1.1.0+abc");
    assert_eq!(oku(install.base.join(".launcher-version")), "1.1.0");
}

#[test]
fn bozuk_yayin_kurulu_surume_dokunmaz() {
    type Durum = (&'static str, fn(&Path), fn(&StageError) -> bool);
    let durumlar: [Durum; 6] = [
        (
            "manifestsiz",
            |k| fs::remove_file(k.join("manifest-win-x64.json")).unwrap(),
            |e| matches!(e, StageError::NoManifest),
        ),
        (
            "bos",
            |k| yayimla(k, r#"{"version":"2","files":[]}"#, b""),
            |e| matches!(e, StageError::EmptyManifest),
        ),
        (
            "ozetsiz",
            |k| fs::write(k.join("checksums-win-x64.txt"), "").unwrap(),
            |e| matches!(e, StageError::NoPackage(_)),
        ),
        (
            "bozuk-paket",
            |k| fs::write(k.join(PAKET), "bozuk").unwrap(),
            |e| matches!(e, StageError::PackageHash(_)),
        ),
        (
            "eksik-dosya",
            |k| {
                let mut y = yayin();
                y.app.remove(1);
                yayimla(k, &manifest(&yayin(), "1.1.0"), &paket(&y));
            },
            |e| matches!(e, StageError::MissingInPackage(ad) if ad == "app/alt/veri.bin"),
        ),
        (
            "baska-icerik",
            |k| {
                let mut y = yayin();
                y.app[0].1 = "yeni uygulamA".to_owned();
                yayimla(k, &manifest(&yayin(), "1.1.0"), &paket(&y));
            },
            |e| matches!(e, StageError::FileHash(ad) if ad == "app/oynatici.exe"),
        ),
    ];
    for (ad, boz, beklenen) in durumlar {
        let (_k, install, kaynak) = kur(ad);
        boz(&kaynak);
        let hata = sahnele(
            &install,
            &Source::Folder(kaynak),
            &AtomicBool::new(false),
            &mut |_| {},
        )
        .unwrap_err();
        assert!(beklenen(&hata), "{ad}: {hata:?}");
        assert_eq!(dusus(&install), 1, "{ad}");
        assert_eq!(oku(install.app.join("oynatici.exe")), "eski uygulama");
        assert_eq!(oku(install.app.join(".update-version")), "1.0.0");
    }
}

#[test]
fn sahnede_bozulan_dosya_kurulmaz() {
    let (_k, install, kaynak) = kur("mismatch");
    let source = Source::Folder(kaynak);
    let staged = hazir(&install, &source);
    let yol = staged.folder.join(APP_FOLDER).join("oynatici.exe");
    fs::write(yol, "yeni uygulama!").unwrap();
    let kilit = kilitle(&install).unwrap();
    let sonuc = install.apply(&kilit, &staged, &saglik(&install));
    drop(kilit);
    assert!(matches!(sonuc, Err(InstallError::Mismatch(ad)) if ad == "oynatici.exe"));
    assert_eq!(oku(install.app.join("oynatici.exe")), "eski uygulama");
    assert!(!staged.folder.exists());
    assert_eq!(dusus(&install), 1);
    hazir(&install, &source);
    assert_eq!(dusus(&install), 1);
}

#[cfg(unix)]
#[test]
fn calistirma_izni_korunur() {
    use std::os::unix::fs::PermissionsExt;
    let (_k, install, kaynak) = kur("izin");
    let staged = hazir(&install, &Source::Folder(kaynak));
    let bilgi = fs::metadata(staged.folder.join("app/oynatici.exe")).unwrap();
    assert_eq!(bilgi.permissions().mode() & 0o777, 0o755);
}

#[cfg(windows)]
#[test]
fn kullanilan_menu_dosyasi_yana_alinip_yenilenir() {
    use std::os::windows::fs::OpenOptionsExt;
    let (_k, install, kaynak) = kur("menu");
    let menu = install.base.join("shell/menu.dll");
    yaz(&menu, "eski menu");
    let staged = hazir(&install, &Source::Folder(kaynak));
    let kur = |paylasim| {
        let _tutan = File::options()
            .read(true)
            .share_mode(paylasim)
            .open(&menu)
            .unwrap();
        let kilit = kilitle(&install).unwrap();
        install.apply(&kilit, &staged, &saglik(&install)).unwrap()
    };
    assert!(kur(5).shell_pending.is_empty());
    assert_eq!(oku(menu.clone()), "yeni menu");
}

#[cfg(windows)]
#[test]
fn hic_acilmayan_menu_dosyasi_kurulumu_dusurmez() {
    use std::os::windows::fs::OpenOptionsExt;
    let (_k, install, kaynak) = kur("menu-kilit");
    let menu = install.base.join("shell/menu.dll");
    yaz(&menu, "eski menu");
    let staged = hazir(&install, &Source::Folder(kaynak));
    let tutan = File::options()
        .read(true)
        .share_mode(1)
        .open(&menu)
        .unwrap();
    let kilit = kilitle(&install).unwrap();
    let kurulan = install.apply(&kilit, &staged, &saglik(&install)).unwrap();
    drop(tutan);
    assert_eq!(kurulan.shell_pending, ["shell/menu.dll"]);
    assert_eq!(oku(menu), "eski menu");
    assert_eq!(oku(install.app.join("oynatici.exe")), "yeni uygulama");
}

#[test]
fn iptal_indirmeyi_durdurur_ve_kalan_yerden_surer() {
    let (_k, install, kaynak) = kur("iptal");
    let source = Source::Folder(kaynak);
    let cancel = AtomicBool::new(false);
    let sonuc = sahnele(&install, &source, &cancel, &mut |p| {
        if matches!(p, Progress::Receiving { received, .. } if received > 0) {
            cancel.store(true, Ordering::Relaxed);
        }
    });
    assert!(matches!(sonuc, Err(StageError::Cancelled)));
    assert_eq!(dusus(&install), 0);
    let mut ilk = None;
    sahnele(&install, &source, &AtomicBool::new(false), &mut |p| {
        if let Progress::Receiving { received, .. } = p {
            ilk.get_or_insert(received);
        }
    })
    .unwrap();
    assert_eq!(ilk, Some(64 * 1024));
}

#[test]
fn hazir_sahne_yeniden_indirilmez_yeni_surum_sahneyi_yeniler() {
    let (_k, install, kaynak) = kur("hazir");
    let source = Source::Folder(kaynak.clone());
    hazir(&install, &source);
    fs::remove_file(kaynak.join(PAKET)).unwrap();
    hazir(&install, &source);

    let artik = install.stage_folder().join("app/artik.txt");
    yaz(&artik, "eski surumden");
    let mut y = yayin();
    y.app[0].1 = "daha yeni".to_owned();
    yayimla(&kaynak, &manifest(&y, "1.2.0"), &paket(&y));
    let staged = hazir(&install, &source);
    assert_eq!(oku(staged.folder.join("app/oynatici.exe")), "daha yeni");
    assert!(!artik.exists());
}

#[test]
fn kilit_tek_kisiliktir() {
    let (_k, install, _) = kur("kilit");
    let ilk = kilitle(&install);
    assert!(ilk.is_some());
    assert!(kilitle(&install).is_none());
    drop(ilk);
    assert!(kilitle(&install).is_some());
}

fn sunucu(klasor: PathBuf, kes: Option<usize>, aralik: bool) -> (Source, Arc<Mutex<Vec<String>>>) {
    let dinleyen = TcpListener::bind("127.0.0.1:0").unwrap();
    let adres = format!("http://{}/", dinleyen.local_addr().unwrap());
    let istekler = Arc::new(Mutex::new(Vec::new()));
    let defter = Arc::clone(&istekler);
    std::thread::spawn(move || {
        let mut kes = kes;
        for baglanti in dinleyen.incoming() {
            let mut baglanti = baglanti.unwrap();
            let mut satirlar = BufReader::new(baglanti.try_clone().unwrap()).lines();
            let ilk = satirlar.next().unwrap().unwrap();
            let ad = ilk.split(' ').nth(1).unwrap()[1..].to_owned();
            let mut bas = 0;
            for satir in satirlar.map_while(Result::ok).take_while(|s| !s.is_empty()) {
                let satir = satir.to_ascii_lowercase();
                if let Some(deger) = satir.strip_prefix("range: bytes=") {
                    bas = deger.trim_end_matches('-').parse::<usize>().unwrap();
                }
            }
            defter.lock().unwrap().push(format!("{ad}@{bas}"));
            let Ok(govde) = fs::read(klasor.join(&ad)) else {
                let yok = "HTTP/1.1 404 Yok\r\nContent-Length: 0\r\nConnection: close\r\n\r\n";
                baglanti.write_all(yok.as_bytes()).unwrap();
                continue;
            };
            let (durum, govde) = match bas {
                0 => ("200 OK", &govde[..]),
                _ if !aralik => ("200 OK", &govde[..]),
                bas if bas >= govde.len() => ("416 Aralik", &govde[..0]),
                bas => ("206 Parca", &govde[bas..]),
            };
            let boy = govde.len();
            let son = match kes {
                Some(sinir) if ad == PAKET => {
                    kes = None;
                    sinir
                }
                _ => boy,
            };
            let _ = write!(
                baglanti,
                "HTTP/1.1 {durum}\r\nContent-Length: {boy}\r\nConnection: close\r\n\r\n"
            );
            let _ = baglanti.write_all(&govde[..son]);
        }
    });
    (Source::web(Some(&adres)), istekler)
}

#[test]
fn kopan_indirme_kaldigi_yerden_surer() {
    for aralik in [true, false] {
        let (_k, install, kaynak) = kur("kopan");
        let (source, istekler) = sunucu(kaynak, Some(100_000), aralik);
        let kopan = sahnele(&install, &source, &AtomicBool::new(false), &mut |_| {});
        assert!(kopan.is_err(), "{kopan:?}");
        let staged = hazir(&install, &source);
        assert_eq!(oku(staged.folder.join("app/oynatici.exe")), "yeni uygulama");
        let istekler = istekler.lock().unwrap();
        let paketler: Vec<_> = istekler.iter().filter(|i| i.starts_with(PAKET)).collect();
        assert_eq!(
            paketler,
            [&format!("{PAKET}@0"), &format!("{PAKET}@100000")]
        );
    }
}

#[test]
fn fazla_uzun_yarim_dosya_bastan_iner() {
    let (_k, install, kaynak) = kur("uzun");
    let source = Source::Folder(kaynak.clone());
    let cancel = AtomicBool::new(true);
    assert!(sahnele(&install, &source, &cancel, &mut |_| {}).is_err());
    let yarim = install.stage_folder().join(format!("{PAKET}.download"));
    File::create(&yarim).unwrap().set_len(5_000_000).unwrap();
    let (source, istekler) = sunucu(kaynak, None, true);
    hazir(&install, &source);
    let son = istekler.lock().unwrap().last().cloned();
    assert_eq!(son, Some(format!("{PAKET}@0")));
}

#[test]
fn sunucuda_olmayan_manifest_ve_kapali_sunucu_ayri_hatadir() {
    let (_k, install, kaynak) = kur("sunucu");
    let (source, _) = sunucu(kaynak.join("yok"), None, true);
    let hata = sahnele(&install, &source, &AtomicBool::new(false), &mut |_| {});
    assert!(matches!(hata, Err(StageError::NoManifest)));
    let kapi = TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap();
    let source = Source::web(Some(&format!("http://{kapi}")));
    let hata = sahnele(&install, &source, &AtomicBool::new(false), &mut |_| {});
    assert!(matches!(hata, Err(StageError::Unreachable(_))));
}

#[test]
fn hiz_siniri_yalniz_acikken_bekletir() {
    let acik = Arc::new(AtomicBool::new(true));
    let kopya = Arc::clone(&acik);
    let mut sinir = Throttle::new(1000, move || kopya.load(Ordering::Relaxed));
    let t = Instant::now();
    assert_eq!(sinir.account(t, 500), Duration::from_millis(500));
    let sonra = t + Duration::from_millis(400);
    assert_eq!(sinir.account(sonra, 500), Duration::from_millis(600));
    acik.store(false, Ordering::Relaxed);
    assert_eq!(sinir.account(sonra, 9000), Duration::ZERO);
    acik.store(true, Ordering::Relaxed);
    assert_eq!(sinir.account(sonra, 100), Duration::from_millis(100));
}

#[test]
fn ozet_satirlari() {
    let h = "AB".repeat(32);
    let tablo = parse_checksums(&format!(
        "{h}  a.zip\n{h} *b c.zip \r\n{h}d.zip\nzz{} e.zip\nkisa f.zip\n",
        "0".repeat(62)
    ));
    let adlar: Vec<_> = tablo.keys().map(String::as_str).collect();
    assert_eq!(adlar, ["a.zip", "b c.zip"]);
    assert_eq!(tablo["a.zip"], "ab".repeat(32));
}

#[test]
#[ignore = "ağ ister"]
fn gercek_yayinin_manifesti_okunur() {
    let (_k, install, _) = kur("gercek");
    let cancel = AtomicBool::new(false);
    let mut bulunan = None;
    let sonuc = sahnele(&install, &Source::web(None), &cancel, &mut |p| {
        if let Progress::Found { version, .. } = p {
            bulunan = Some(version);
            cancel.store(true, Ordering::Relaxed);
        }
    });
    assert!(matches!(sonuc, Err(StageError::Cancelled)), "{sonuc:?}");
    assert!(bulunan.is_some());
}

fn kilitle(install: &Install) -> Option<UpdateLock> {
    let ad = install.base.to_string_lossy().replace(['\\', ':'], "_");
    UpdateLock::take_named(&install.base, &format!(r"Local\{ad}"), Duration::ZERO).unwrap()
}
