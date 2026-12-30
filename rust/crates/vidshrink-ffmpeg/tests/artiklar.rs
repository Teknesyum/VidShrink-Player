use std::fs::{self, File};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use vidshrink_ffmpeg::leftovers::{cleanup_in, lease_name, live_owner_floor, own_start_ticks};

const GUN: Duration = Duration::from_secs(86_400);

struct Klasor(PathBuf);

impl Klasor {
    fn yeni(ad: &str) -> Self {
        let yol = std::env::temp_dir().join(format!("vidshrink-artik-{ad}-{}", std::process::id()));
        fs::create_dir_all(&yol).unwrap();
        Self(yol)
    }

    fn yaz(&self, ad: &str, zaman: SystemTime) -> PathBuf {
        let yol = self.0.join(ad);
        let dosya = File::create(&yol).unwrap();
        yaslandir(&dosya, zaman);
        yol
    }
}

impl Drop for Klasor {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[cfg(windows)]
fn yaslandir(dosya: &File, zaman: SystemTime) {
    use std::os::windows::fs::FileTimesExt;
    dosya
        .set_times(fs::FileTimes::new().set_modified(zaman).set_created(zaman))
        .unwrap();
}

#[cfg(target_os = "macos")]
fn yaslandir(dosya: &File, zaman: SystemTime) {
    use std::os::darwin::fs::FileTimesExt;
    dosya
        .set_times(fs::FileTimes::new().set_modified(zaman).set_created(zaman))
        .unwrap();
}

#[cfg(not(any(windows, target_os = "macos")))]
fn yaslandir(dosya: &File, zaman: SystemTime) {
    dosya
        .set_times(fs::FileTimes::new().set_modified(zaman))
        .unwrap();
}

fn kendi_kiram() -> String {
    lease_name(std::process::id(), own_start_ticks())
}

fn var(yol: &Path) -> bool {
    yol.exists()
}

#[cfg(any(windows, target_os = "macos"))]
#[test]
fn yalniz_eski_vidshrink_dosyalari_silinir() {
    let k = Klasor::yeni("eski");
    let eski = SystemTime::now() - 2 * GUN;
    let gunluk = k.yaz("vidshrink_abc123-0.log", eski);
    let resim = k.yaz("vidshrink_abc.png", eski);
    let baska = k.yaz("baska-program.partial", eski);
    let taze = k.yaz("vidshrink_taze.png", SystemTime::now());
    cleanup_in(&k.0);
    assert!(!var(&gunluk) && !var(&resim));
    assert!(var(&baska) && var(&taze));
}

#[cfg(any(windows, target_os = "macos"))]
#[test]
fn canli_sahibin_yazabilecegi_durur_oncesi_gider() {
    let k = Klasor::yeni("canli");
    let kira = k.yaz(&kendi_kiram(), SystemTime::now() - 3 * GUN);
    let taban = live_owner_floor(&k.0);
    let saniye = Duration::from_secs(1);
    let canli = k.yaz("vidshrink_canli-0.log", taban + saniye);
    let oksuz = k.yaz("vidshrink_oksuz-0.log", taban - saniye);
    cleanup_in(&k.0);
    assert!(var(&canli) && var(&kira));
    assert!(!var(&oksuz));
}

#[test]
fn olu_sahibin_kirasi_toplanir_tabani_tutmaz() {
    let k = Klasor::yeni("olu");
    k.yaz(&kendi_kiram(), SystemTime::now());
    let taban = live_owner_floor(&k.0);
    let olu = k.yaz(
        &lease_name(u32::MAX / 2, own_start_ticks() - 10_000_000),
        SystemTime::now(),
    );
    assert_eq!(live_owner_floor(&k.0), taban);
    assert!(!var(&olu));
    assert!(taban <= SystemTime::now() && taban > SystemTime::now() - GUN);
}
