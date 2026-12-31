use std::fs;
#[cfg(windows)]
use std::fs::File;
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::thread;
use std::time::Duration;

use vidshrink_core::engine::watch::{
    StateFiles, WatchEnd, WatchEvent, WatchEventKind, WatchFiles, WatchFolder, WatchOptions,
    WatchOutcome, WatchState,
};
use vidshrink_ffmpeg::tools::Cancel;
use vidshrink_ffmpeg::watch::{
    Disk, DiskHost, IGNORE_CASE, QueueWatch, SHORT_PATH_LENGTH, is_own, mark_own, open_disk_state,
    same_folder, shorten, state_candidates, state_key,
};

struct Klasor(PathBuf);

impl Klasor {
    fn yeni(ad: &str) -> Self {
        let yol = std::env::temp_dir().join(format!("vidshrink_izle_{ad}_{}", std::process::id()));
        let _ = fs::remove_dir_all(&yol);
        fs::create_dir_all(&yol).unwrap();
        Self(yol)
    }

    fn koy(&self, ad: &str, icerik: &str) -> PathBuf {
        let yol = self.0.join(ad);
        fs::write(&yol, icerik).unwrap();
        yol
    }
}

impl Drop for Klasor {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn metin(yol: &Path) -> String {
    yol.to_string_lossy().into_owned()
}

fn secenek(klasor: &Path, durum: String) -> WatchOptions {
    WatchOptions {
        folder: metin(klasor),
        state_path: durum,
        interval_ticks: 50_000,
        stable_ticks: 50_000,
        once: true,
        ignore_case: IGNORE_CASE,
    }
}

fn turler(olaylar: &[WatchEvent]) -> Vec<WatchEventKind> {
    olaylar.iter().map(|o| o.kind).collect()
}

fn bitti(cikti: &str) -> WatchOutcome {
    WatchOutcome {
        exit_code: 0,
        success: true,
        output: Some(cikti.to_owned()),
        error: None,
    }
}

#[cfg(windows)]
#[test]
fn durum_anahtari_csharp_ile_ayni() {
    let veri = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../vidshrink-core/tests/veri/izleme.jsonl"
    );
    let satirlar: Vec<serde_json::Value> = fs::read_to_string(veri)
        .unwrap()
        .lines()
        .filter(|s| s.contains("\"anahtar\""))
        .map(|s| serde_json::from_str(s).unwrap())
        .collect();
    assert_eq!(satirlar.len(), 5);
    for s in satirlar {
        let klasor = Path::new(s["klasor"].as_str().unwrap());
        for (alan, duyarsiz) in [("duyarsiz", true), ("duyarli", false)] {
            assert_eq!(state_key(klasor, duyarsiz).unwrap(), s[alan], "{s}");
        }
    }
}

#[test]
fn ayni_klasor_farkli_yazilsa_da_taninir() {
    let k = Klasor::yeni("ayni");
    let ust = k.0.join("alt").join("..");
    let sonek = PathBuf::from(format!("{}{}", k.0.display(), std::path::MAIN_SEPARATOR));
    let buyuk = PathBuf::from(metin(&k.0).to_uppercase());
    assert!(same_folder(&k.0, &ust).unwrap());
    assert!(same_folder(&k.0, &sonek).unwrap());
    assert_eq!(same_folder(&k.0, &buyuk).unwrap(), IGNORE_CASE);
    assert!(!same_folder(&k.0, &k.0.join("alt")).unwrap());
}

#[test]
fn durum_yazilabilen_ilk_yere_acilir_ve_iz_birakmaz() {
    let k = Klasor::yeni("durum");
    let (izle, cikti, yedek) = (k.0.join("izle"), k.0.join("cikti"), k.0.join("a/b"));
    fs::create_dir_all(&izle).unwrap();
    let adaylar = state_candidates(&izle, &cikti, Some(&yedek)).unwrap();
    assert_eq!(adaylar.len(), 3);

    let yer = open_disk_state(&izle, &cikti, Some(&yedek)).unwrap();
    assert_eq!(
        (yer.path.as_str(), yer.writable),
        (adaylar[0].as_str(), true)
    );
    assert_eq!(fs::read_dir(&izle).unwrap().count(), 0);

    fs::create_dir(format!("{}.yoklama", adaylar[0])).unwrap();
    let yer = open_disk_state(&izle, &cikti, Some(&yedek)).unwrap();
    assert_eq!(
        (yer.path.as_str(), yer.writable),
        (adaylar[1].as_str(), true)
    );

    fs::write(&adaylar[1], "bozuk").unwrap();
    let yer = open_disk_state(&izle, &cikti, Some(&yedek)).unwrap();
    let saklanan = yer.corrupt_backup.unwrap();
    assert!(saklanan.starts_with(&format!("{}.bozuk-", adaylar[1])));
    assert_eq!(fs::read_to_string(saklanan).unwrap(), "bozuk");
    assert_eq!(yer.state, WatchState::default());

    fs::write(&adaylar[1], [0xff, 0xfe, 0x00]).unwrap();
    let yer = open_disk_state(&izle, &cikti, Some(&yedek)).unwrap();
    assert!(yer.corrupt_backup.is_some());
}

#[test]
fn klasor_islenir_yeniden_baslayinca_tekrarlanmaz() {
    let k = Klasor::yeni("kosu");
    let video = k.koy("tatil.mp4", "video");
    k.koy("not.txt", "metin");
    let durum = metin(&k.0.join(".vidshrink-izle.json"));
    let iptal = Cancel::default();
    let host = DiskHost { cancel: &iptal };
    let kos = |ilk: WatchState| {
        let mut izleyici = WatchFolder::new(secenek(&k.0, durum.clone()), ilk);
        let (mut olaylar, mut islenen) = (Vec::new(), Vec::new());
        let son = izleyici.run(
            &host,
            |yol| {
                islenen.push(PathBuf::from(yol));
                bitti("/cikti/tatil_shrunk.mp4")
            },
            &mut |o| olaylar.push(o),
        );
        assert_eq!(son, WatchEnd::Finished);
        (turler(&olaylar), islenen)
    };
    use WatchEventKind::{Done, Processing, Waiting};
    assert_eq!(
        kos(WatchState::default()),
        (vec![Waiting, Processing, Done], vec![video])
    );
    assert!(!Path::new(&format!("{durum}.tmp")).exists());
    let kayit = WatchState::parse(&Disk.read(&durum).unwrap()).unwrap();
    assert_eq!(kayit.processed[0].name, "tatil.mp4");
    assert_eq!(
        kayit.processed[0].output.as_deref(),
        Some("tatil_shrunk.mp4")
    );
    assert_eq!(kos(kayit), (vec![], vec![]));
}

#[test]
fn islenirken_degisen_dosyanin_ciktisi_silinir() {
    let k = Klasor::yeni("degisen");
    let video = k.koy("a.mp4", "ilk");
    let cikti = k.koy("cikti.bin", "yarım");
    let iptal = Cancel::default();
    let host = DiskHost { cancel: &iptal };
    let mut izleyici = WatchFolder::new(
        secenek(&k.0, metin(&k.0.join("d.json"))),
        WatchState::default(),
    );
    let mut olaylar = Vec::new();
    let mut sira = 0;
    izleyici.run(
        &host,
        |_| {
            sira += 1;
            if sira == 1 {
                fs::write(&video, "daha uzun").unwrap();
            } else {
                assert!(!cikti.exists());
            }
            bitti(&metin(&cikti))
        },
        &mut |o| olaylar.push(o),
    );
    use WatchEventKind::{Changed, Done, Processing, Waiting};
    assert_eq!(
        turler(&olaylar),
        [Waiting, Processing, Changed, Processing, Done]
    );
}

#[test]
fn iptal_beklemeyi_hemen_keser() {
    let k = Klasor::yeni("iptal");
    let iptal = Cancel::default();
    let secenek = WatchOptions {
        interval_ticks: 600_000_000,
        once: false,
        ..secenek(&k.0, String::new())
    };
    let (gonder, al) = mpsc::channel();
    let diger = iptal.clone();
    thread::spawn(move || {
        let host = DiskHost { cancel: &diger };
        let mut izleyici = WatchFolder::new(secenek, WatchState::default());
        let son = izleyici.run(&host, |_| bitti(""), &mut |_| {});
        gonder.send(son).unwrap();
    });
    thread::sleep(Duration::from_millis(100));
    iptal.cancel();
    let son = al.recv_timeout(Duration::from_secs(10)).unwrap();
    assert_eq!(son, WatchEnd::Canceled);
}

#[cfg(windows)]
#[test]
fn yazilmakta_olan_dosya_kilitli_sayilir() {
    let k = Klasor::yeni("kilit");
    let yol = k.koy("a.mp4", "video");
    let acik = File::options().append(true).open(&yol).unwrap();
    assert!(Disk.is_locked(&metin(&yol)));
    drop(acik);
    let okuyan = File::open(&yol).unwrap();
    assert!(!Disk.is_locked(&metin(&yol)));
    drop(okuyan);
}

#[test]
fn kuyruk_yalniz_yeni_dusen_videoyu_bir_kez_alir() {
    let k = Klasor::yeni("kuyruk");
    k.koy("eski.mp4", "duran");
    let mut izleyici = QueueWatch::with_interval(&k.0, 10).unwrap();
    let mut adim = |an: i64| izleyici.step(an).unwrap();
    let mut an = 0;
    let mut uc_adim = |adim: &mut dyn FnMut(i64) -> Vec<PathBuf>| {
        let mut verilen = Vec::new();
        for _ in 0..3 {
            an += 10;
            verilen.extend(adim(an));
        }
        verilen
    };
    assert!(uc_adim(&mut adim).is_empty());

    let yeni = k.koy("yeni.mp4", "düşen");
    k.koy("not.txt", "metin");
    k.koy("VidShrink_Partial_1.mp4", "ara");
    let cikti = k.koy("yeni_shrunk.mp4", "çıktı");
    mark_own(&cikti);
    assert!(is_own(&cikti) && !is_own(&yeni));
    assert_eq!(uc_adim(&mut adim), std::slice::from_ref(&yeni));
    assert!(uc_adim(&mut adim).is_empty());

    fs::write(&yeni, "yeniden kaydedildi").unwrap();
    assert_eq!(uc_adim(&mut adim), [yeni]);

    fs::remove_dir_all(&k.0).unwrap();
    assert!(izleyici.step(1_000).is_none());
}

#[test]
fn kuyruk_dongusu_bulur_ve_kaybi_bir_kez_duyurur() {
    let k = Klasor::yeni("dongu");
    let izleyici = QueueWatch::with_interval(&k.0, 100_000).unwrap();
    let yeni = k.koy("yeni.mkv", "düşen");
    let (gonder, al) = mpsc::channel();
    let kayip = gonder.clone();
    let is = thread::spawn(move || {
        izleyici.run(
            &Cancel::default(),
            |yol| gonder.send(Some(yol)).unwrap(),
            || kayip.send(None).unwrap(),
        );
    });
    let sure = Duration::from_secs(10);
    assert_eq!(al.recv_timeout(sure).unwrap(), Some(yeni));
    fs::remove_dir_all(&k.0).unwrap();
    assert_eq!(al.recv_timeout(sure).unwrap(), None);
    is.join().unwrap();
    assert!(al.recv().is_err());
}

#[test]
fn uzun_yol_kisaltilir() {
    let kok = if cfg!(windows) { "C:\\" } else { "/" };
    let ayrac = std::path::MAIN_SEPARATOR;
    let parcalar = "Kullanicilar Birisi Videolar Arsiv 2026 Ekim Gelenler";
    let uzun = format!("{kok}{}", parcalar.replace(' ', &ayrac.to_string()));
    let sonuc = shorten(&uzun, SHORT_PATH_LENGTH);
    assert!(sonuc.encode_utf16().count() <= SHORT_PATH_LENGTH, "{sonuc}");
    assert!(sonuc.starts_with(&format!("{kok}…{ayrac}")), "{sonuc}");
    assert!(sonuc.ends_with(&format!("Ekim{ayrac}Gelenler")), "{sonuc}");
    let kisa = format!("{kok}Gelenler");
    assert_eq!(shorten(&kisa, SHORT_PATH_LENGTH), kisa);
    let tek = "a".repeat(80);
    assert_eq!(
        shorten(&format!("{kok}{tek}"), SHORT_PATH_LENGTH),
        format!("{kok}…{ayrac}{tek}")
    );
    #[cfg(windows)]
    assert_eq!(
        shorten(&format!("\\\\sunucu\\pay\\{tek}"), SHORT_PATH_LENGTH),
        format!("\\\\sunucu\\pay…\\{tek}")
    );
}
