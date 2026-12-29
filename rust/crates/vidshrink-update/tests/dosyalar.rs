use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, UNIX_EPOCH};

use vidshrink_core::update::{ManifestFile, Moment};
use vidshrink_update::store::{self, APP_VERSION_MARKER};
use vidshrink_update::{Folders, HashCache, changed_files, hash_bytes, hash_file, local_path};

struct Klasor(PathBuf);

impl Klasor {
    fn new(ad: &str) -> Self {
        let yol =
            std::env::temp_dir().join(format!("vidshrink-update-{ad}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&yol);
        fs::create_dir_all(&yol).unwrap();
        Self(yol)
    }

    fn yaz(&self, ad: &str, metin: &str) -> PathBuf {
        let yol = local_path(&self.0, ad);
        fs::create_dir_all(yol.parent().unwrap()).unwrap();
        fs::write(&yol, metin).unwrap();
        yol
    }
}

impl Drop for Klasor {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn dosya(yol: &str, icerik: &str) -> ManifestFile {
    ManifestFile {
        path: yol.to_owned(),
        sha256: hash_bytes(icerik.as_bytes()).to_uppercase(),
        size: icerik.len() as i64,
    }
}

fn degisenler(k: &Klasor, liste: &[ManifestFile], cache: &mut HashCache) -> Vec<String> {
    changed_files(&k.0, liste, cache)
        .unwrap()
        .into_iter()
        .map(|f| f.path)
        .collect()
}

#[test]
fn ozet_bilinen_degere_esit() {
    let k = Klasor::new("ozet");
    let abc = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
    assert_eq!(hash_bytes(b"abc"), abc);
    assert_eq!(hash_file(&k.yaz("a", "abc")).unwrap(), abc);
    let uzun = "x".repeat(200_000);
    assert_eq!(
        hash_file(&k.yaz("b", &uzun)).unwrap(),
        hash_bytes(uzun.as_bytes())
    );
}

#[test]
fn yalniz_degisen_dosyalar_listelenir() {
    let k = Klasor::new("fark");
    for (ad, icerik) in [("ayni", "bir"), ("alt/ozet", "iki"), ("boy", "üç")] {
        k.yaz(ad, icerik);
    }
    let liste = [
        dosya("ayni", "bir"),
        dosya("alt/ozet", "ikı"),
        dosya("alt/ozet", "iKi"),
        dosya("boy", "üçlü"),
        dosya("yok/yok", ""),
    ];
    let mut cache = HashCache::default();
    let bulunan = degisenler(&k, &liste, &mut cache);
    assert_eq!(bulunan, ["alt/ozet", "alt/ozet", "boy", "yok/yok"]);
    assert_eq!((cache.hits, cache.misses), (0, 2));
}

#[test]
fn onbellek_dosya_degisene_kadar_ozeti_yeniden_hesaplamaz() {
    let k = Klasor::new("onbellek");
    let yol = k.yaz("a.dll", "bir");
    let kayit = k.0.join("onbellek.json");
    let liste = [dosya("a.dll", "bir")];

    let mut ilk = HashCache::open(&kayit);
    assert!(degisenler(&k, &liste, &mut ilk).is_empty());
    assert_eq!((ilk.hits, ilk.misses), (0, 1));
    ilk.save().unwrap();

    let mut ikinci = HashCache::open(&kayit);
    assert!(degisenler(&k, &liste, &mut ikinci).is_empty());
    assert_eq!((ikinci.hits, ikinci.misses), (1, 0));

    let eski = fs::metadata(&yol).unwrap().modified().unwrap();
    fs::write(&yol, "iki").unwrap();
    fs::File::options()
        .write(true)
        .open(&yol)
        .unwrap()
        .set_modified(eski + Duration::from_secs(5))
        .unwrap();
    assert_eq!(degisenler(&k, &liste, &mut ikinci), ["a.dll"]);
    assert_eq!((ikinci.hits, ikinci.misses), (1, 1));

    fs::write(&kayit, "{\"a\":{\"size\":1}}").unwrap();
    let mut bozuk = HashCache::open(&kayit);
    assert_eq!(degisenler(&k, &liste, &mut bozuk), ["a.dll"]);
    assert_eq!(bozuk.misses, 1);
}

#[test]
fn eski_surumun_onbellegi_okunur() {
    let k = Klasor::new("eski-onbellek");
    let yol = k.yaz("a.dll", "bir");
    fs::File::options()
        .write(true)
        .open(&yol)
        .unwrap()
        .set_modified(UNIX_EPOCH + Duration::from_secs(1_700_000_000))
        .unwrap();
    let anahtar = yol.to_string_lossy().to_uppercase().replace('\\', "\\\\");
    let kayit = k.yaz(
        "onbellek.json",
        &format!("{{\"{anahtar}\":{{\"size\":3,\"ticks\":638355968000000000,\"sha256\":\"0f\"}}}}"),
    );
    let mut cache = HashCache::open(&kayit);
    assert_eq!(cache.hash(&yol).unwrap(), "0f");
    assert_eq!((cache.hits, cache.misses), (1, 0));
}

#[test]
fn ayar_yazilinca_bilinmeyen_alan_kalir() {
    let k = Klasor::new("ayar");
    let yol = k.yaz(
        "alt/settings.json",
        "\u{feff}{\"benim\":[1],\"targetMb\":9}",
    );
    let mut ayar = store::load_settings(&yol);
    assert_eq!(ayar.target_mb, 9.0);
    ayar.language = Some("tr".to_owned());
    store::save_settings(&yol, &ayar).unwrap();
    assert!(fs::read_to_string(&yol).unwrap().contains("\"benim\": ["));
    assert_eq!(store::load_settings(&yol), ayar);

    let yeni = k.0.join("yeni/settings.json");
    store::save_settings(&yeni, &ayar).unwrap();
    assert_eq!(store::load_settings(&yeni), ayar);
    assert_eq!(fs::read_dir(yeni.parent().unwrap()).unwrap().count(), 1);
}

#[test]
fn ucuncu_dususte_takildi_sayilir() {
    let k = Klasor::new("saglik");
    let yol = k.0.join("update-health.json");
    let ilk = Moment::parse("2026-01-01T00:00:00Z").unwrap();
    for sira in 1..=3 {
        let an = if sira == 1 { ilk } else { store::now() };
        let saglik = store::record_failure(&yol, an, "ağ").unwrap();
        assert_eq!((saglik.failures, saglik.is_stuck()), (sira, sira == 3));
    }
    assert_eq!(store::load_health(&yol).failing_since, Some(ilk));
    store::record_success(&yol, store::now()).unwrap();
    assert_eq!(store::load_health(&yol).failures, 0);
}

#[test]
fn surum_isareti_okunur() {
    let k = Klasor::new("isaret");
    let yol = k.0.join(APP_VERSION_MARKER);
    assert_eq!(store::read_marker(&yol).unwrap(), None);
    store::write_marker(&yol, "0.0.4\r\n").unwrap();
    assert_eq!(store::read_marker(&yol).unwrap().as_deref(), Some("0.0.4"));
}

#[test]
fn klasorler_tasinabilir_kipe_ve_degiskene_uyar() {
    let k = Klasor::new("klasor");
    let kok = if cfg!(windows) { "C:/u" } else { "/u" };
    let bul = |ezme: Option<&'static str>| {
        Folders::resolve(&k.0, |ad| match ad {
            "VIDSHRINK_SETTINGS_PATH" => ezme.map(Into::into),
            _ => Some(format!("{kok}/{ad}").into()),
        })
        .unwrap()
    };
    let normal = bul(Some("  "));
    assert!(normal.roaming.starts_with(kok) && normal.roaming.ends_with("VidShrink Player"));
    assert_eq!(normal.settings_file(), normal.roaming.join("settings.json"));
    assert_eq!(
        normal.health_file(),
        normal.roaming.join("update-health.json")
    );
    assert_eq!(bul(Some("x/a.json")).settings_file(), Path::new("x/a.json"));

    k.yaz("VidShrink.portable", "");
    let tasinir = bul(None);
    assert_eq!(tasinir.roaming, k.0.join("data"));
    assert_eq!(tasinir.local, tasinir.roaming);
}
