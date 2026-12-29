#![cfg(windows)]

use std::fs;
use std::io::{BufRead, BufReader, Cursor, Write};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::process::{Child, Command};
use std::sync::atomic::AtomicBool;
use std::time::Duration;

use vidshrink_update::run::{Job, Ran, RunError, Waits, install_vacant, update};
use vidshrink_update::store::load_health;
use vidshrink_update::{
    FolderGate, Install, Outcome, Request, Source, UpdateLock, hash_bytes, stage,
};
use zip::write::SimpleFileOptions;

const YENI: &str = "yeni uygulama";
const KISA: Duration = Duration::from_millis(300);
const BEKLEME: Waits = Waits {
    slot: KISA,
    download_lock: KISA,
    budget: Duration::from_secs(30),
    vacancy: KISA,
    install_lock: KISA,
};

struct Kurulum {
    install: Install,
    source: Source,
    kok: PathBuf,
    mutex: String,
}

impl Drop for Kurulum {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.kok);
    }
}

impl Kurulum {
    fn yeni(ad: &str) -> Self {
        let kok = std::env::temp_dir().join(format!("vidshrink-kosu-{ad}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&kok);
        let base = kok.join("kurulu");
        let install = Install {
            app: base.join("app"),
            base,
        };
        let yayin = kok.join("yayin");
        fs::create_dir_all(&install.app).unwrap();
        fs::create_dir_all(&yayin).unwrap();
        fs::write(install.app.join("a.txt"), "eski").unwrap();
        fs::write(install.app.join(".update-version"), "1.0.0").unwrap();
        fs::write(
            yayin.join("manifest-win-x64.json"),
            format!(
                r#"{{"version":"1.1.0","rid":"win-x64","files":[{{"path":"a.txt","sha256":"{}","size":{}}}],"launcher":[]}}"#,
                hash_bytes(YENI.as_bytes()),
                YENI.len()
            ),
        )
        .unwrap();
        let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
        zip.start_file("app/a.txt", SimpleFileOptions::default())
            .unwrap();
        zip.write_all(YENI.as_bytes()).unwrap();
        let paket = zip.finish().unwrap().into_inner();
        let ad = "vidshrink-update-win-x64.zip";
        fs::write(yayin.join(ad), &paket).unwrap();
        fs::write(
            yayin.join("checksums-win-x64.txt"),
            format!("{} *{ad}\n", hash_bytes(&paket)),
        )
        .unwrap();
        let mutex = format!(r"Local\{}", kok.file_name().unwrap().to_string_lossy());
        Self {
            install,
            source: Source::Folder(yayin),
            kok,
            mutex,
        }
    }

    fn kos(&self, waits: Waits, rehearse: bool) -> Result<Ran, RunError> {
        let job = Job {
            install: &self.install,
            rid: "win-x64",
            source: &self.source,
            health: &self.saglik(),
            mutex: &self.mutex,
            rehearse,
        };
        update(&job, waits)
    }

    fn saglik(&self) -> PathBuf {
        self.kok.join("saglik.json")
    }

    fn uygulama(&self) -> String {
        fs::read_to_string(self.install.app.join("a.txt")).unwrap()
    }

    fn dusus(&self) -> i64 {
        i64::from(load_health(&self.saglik()).failures)
    }
}

fn baska<T: Send>(is: impl FnOnce() -> T + Send) -> T {
    std::thread::scope(|s| s.spawn(is).join().unwrap())
}

fn kosan_uygulama(app: &Path) -> Child {
    let exe = app.join("VidShrinkPlayer.App.exe");
    let sistem = PathBuf::from(std::env::var_os("SystemRoot").unwrap()).join("System32");
    fs::copy(sistem.join("PING.EXE"), &exe).unwrap();
    Command::new(exe)
        .args(["-n", "60", "127.0.0.1"])
        .stdout(std::process::Stdio::null())
        .spawn()
        .unwrap()
}

#[test]
fn bos_klasore_kurulur_ikinci_kosu_guncel_der() {
    let k = Kurulum::yeni("kur");
    assert!(matches!(k.kos(BEKLEME, false), Ok(Ran::Installed(_))));
    assert_eq!(k.uygulama(), YENI);
    assert!(matches!(k.kos(BEKLEME, false), Ok(Ran::Current)));
    assert_eq!(k.dusus(), 0);
}

#[test]
fn prova_yalniz_indirir() {
    let k = Kurulum::yeni("prova");
    assert!(matches!(k.kos(BEKLEME, true), Ok(Ran::Rehearsed)));
    assert_eq!(k.uygulama(), "eski");
}

#[test]
fn kosan_uygulamanin_ustune_kurulmaz_kapaninca_kurulur() {
    let k = Kurulum::yeni("kosan");
    let mut surec = kosan_uygulama(&k.install.app);
    let sonuc = k.kos(BEKLEME, false);
    let eski = k.uygulama();
    surec.kill().unwrap();
    surec.wait().unwrap();
    assert!(matches!(sonuc, Err(RunError::FolderBusy)), "{sonuc:?}");
    assert_eq!(eski, "eski");
    assert_eq!(k.dusus(), 1);
    assert!(matches!(k.kos(BEKLEME, false), Ok(Ran::Installed(_))));
}

#[test]
fn beklerken_kapanan_uygulamadan_sonra_kurulur() {
    let k = Kurulum::yeni("kapanan");
    let mut surec = kosan_uygulama(&k.install.app);
    let sonuc = std::thread::scope(|s| {
        s.spawn(move || {
            std::thread::sleep(Duration::from_millis(500));
            surec.kill().unwrap();
            surec.wait().unwrap();
        });
        let sabirli = Waits {
            vacancy: Duration::from_secs(20),
            ..BEKLEME
        };
        k.kos(sabirli, false)
    });
    assert!(matches!(sonuc, Ok(Ran::Installed(_))), "{sonuc:?}");
}

#[test]
fn baska_klasorun_uygulamasi_beklenmez() {
    let k = Kurulum::yeni("baska");
    let oteki = k.kok.join("oteki");
    fs::create_dir_all(&oteki).unwrap();
    let mut surec = kosan_uygulama(&oteki);
    let sonuc = k.kos(BEKLEME, false);
    surec.kill().unwrap();
    surec.wait().unwrap();
    assert!(matches!(sonuc, Ok(Ran::Installed(_))), "{sonuc:?}");
}

#[test]
fn kapi_ve_kilit_tutulurken_kurulmaz() {
    let k = Kurulum::yeni("tutulan");
    let kapi = FolderGate::take(&k.install.app, Duration::ZERO).unwrap();
    assert!(kapi.is_some());
    let sonuc = baska(|| k.kos(BEKLEME, false));
    assert!(matches!(sonuc, Err(RunError::FolderBusy)), "{sonuc:?}");
    drop(kapi);
    let baska_klasor = k.kok.join("baska-kurulum");
    let kilit = UpdateLock::take_named(&baska_klasor, &k.mutex, Duration::ZERO).unwrap();
    assert!(kilit.is_some());
    let sonuc = baska(|| k.kos(BEKLEME, false));
    assert!(matches!(sonuc, Err(RunError::LockBusy)), "{sonuc:?}");
    assert_eq!(k.dusus(), 2);
    assert_eq!(k.uygulama(), "eski");
}

#[test]
fn hazir_sahne_ikinci_kez_kurulmaz() {
    let k = Kurulum::yeni("ikinci");
    let kilit = UpdateLock::take_named(&k.install.base, &k.mutex, KISA)
        .unwrap()
        .unwrap();
    let saglik = k.saglik();
    let istek = Request {
        install: &k.install,
        rid: "win-x64",
        source: &k.source,
        throttle: None,
        cancel: &AtomicBool::new(false),
        health: &saglik,
    };
    let Outcome::Ready(sahne) = stage(&kilit, istek, &mut |_| ()).unwrap() else {
        panic!("sahne hazırlanmadı");
    };
    drop(kilit);
    let job = Job {
        install: &k.install,
        rid: "win-x64",
        source: &k.source,
        health: &saglik,
        mutex: &k.mutex,
        rehearse: false,
    };
    let ilk = install_vacant(&job, &sahne, KISA, KISA);
    assert!(matches!(ilk, Ok(Ran::Installed(_))), "{ilk:?}");
    let ikinci = install_vacant(&job, &sahne, KISA, KISA);
    assert!(matches!(ikinci, Ok(Ran::Current)), "{ikinci:?}");
}

#[test]
fn suresinde_inmeyen_guncelleme_birakilir() {
    let mut k = Kurulum::yeni("yavas");
    let Source::Folder(yayin) = k.source.clone() else {
        unreachable!()
    };
    let dinleyen = TcpListener::bind("127.0.0.1:0").unwrap();
    k.source = Source::web(Some(&format!("http://{}", dinleyen.local_addr().unwrap())));
    std::thread::spawn(move || {
        for baglanti in dinleyen.incoming() {
            let mut baglanti = baglanti.unwrap();
            let mut satirlar = BufReader::new(baglanti.try_clone().unwrap()).lines();
            let ilk = satirlar.next().unwrap().unwrap();
            let ad = ilk.split(' ').nth(1).unwrap()[1..].to_owned();
            satirlar
                .map_while(Result::ok)
                .take_while(|s| !s.is_empty())
                .for_each(drop);
            let govde = fs::read(yayin.join(&ad)).unwrap();
            let bas = format!(
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                govde.len()
            );
            baglanti.write_all(bas.as_bytes()).unwrap();
            for parca in govde.chunks(10) {
                if baglanti.write_all(parca).is_err() {
                    break;
                }
                if ad.ends_with(".zip") {
                    std::thread::sleep(Duration::from_millis(100));
                }
            }
        }
    });
    let aceleci = Waits {
        budget: Duration::from_millis(500),
        ..BEKLEME
    };
    let sonuc = k.kos(aceleci, false);
    assert!(matches!(sonuc, Err(RunError::TooSlow)), "{sonuc:?}");
    assert_eq!(k.dusus(), 1);
    assert_eq!(k.uygulama(), "eski");
}
