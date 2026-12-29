#[cfg(not(windows))]
fn main() {}

#[cfg(windows)]
fn main() {
    if std::env::var_os("VIDSHRINK_BASLATICIDAN").is_some() {
        return deneme::uygulama();
    }
    deneme::hepsi();
}

#[cfg(windows)]
mod deneme {
    use sha2::{Digest, Sha256};
    use std::env;
    use std::fs;
    use std::io::{Cursor, Write};
    use std::os::windows::fs::OpenOptionsExt;
    use std::path::{Path, PathBuf};
    use std::process::Command;
    use std::time::{Duration, Instant};
    use vidshrink_update::FolderGate;

    type Test = fn(&Path);

    const KAYIT: &str = "kayit.txt";

    pub fn uygulama() {
        let argumanlar: Vec<String> = env::args().skip(1).collect();
        let yol = env::var("PATH").unwrap();
        let metin = format!(
            "{}\n{}\n{}",
            argumanlar.join("|"),
            env::current_dir().unwrap().display(),
            yol.split(';').next().unwrap()
        );
        fs::write("kayit.gecici", metin).unwrap();
        fs::rename("kayit.gecici", KAYIT).unwrap();
        if let Ok(ms) = env::var("DENEME_UYGULAMA_MS") {
            std::thread::sleep(Duration::from_millis(ms.parse().unwrap()));
        }
    }

    pub fn hepsi() {
        let testler: [(&str, Test); 12] = [
            ("dosyayla_acilis", dosyayla_acilis),
            ("bos_acilis_ve_arac_yolu", bos_acilis),
            ("kapi_tutulurken_bekler", kapi_tutulurken_bekler),
            ("yarim_takas_geri_alinir", yarim_takas),
            ("eski_kopya_gunlugu_tamamlanir", eski_kopya),
            ("bozuk_kopya_uygulanmaz", bozuk_kopya),
            ("baslatici_takasi", baslatici_takasi),
            ("bakim_uygulamayi_acmaz", bakim),
            ("geri_alinamayan_takas_yazilir", geri_alinamayan),
            ("arac_yoksa_uygulama_acilmaz", arac_yok),
            ("simdi_guncelle_kurar_ve_acar", simdi_guncelle),
            ("cikista_kurar_acmaz", cikista_kur),
        ];
        let suzgec = env::args().nth(1).filter(|a| !a.starts_with('-'));
        for (ad, test) in testler {
            if suzgec.as_ref().is_some_and(|s| !ad.contains(s.as_str())) {
                continue;
            }
            let kok = env::temp_dir().join(format!("vidshrink-acilis-{}-{ad}", std::process::id()));
            kur(&kok);
            test(&kok);
            println!("test {ad} ... ok");
            for _ in 0..50 {
                if fs::remove_dir_all(&kok).is_ok() {
                    break;
                }
                std::thread::sleep(Duration::from_millis(100));
            }
        }
    }

    fn kur(kok: &Path) {
        fs::create_dir_all(kok.join("app")).unwrap();
        fs::create_dir_all(kok.join("tools/ffmpeg")).unwrap();
        fs::copy(
            env!("CARGO_BIN_EXE_VidShrinkPlayer"),
            kok.join("VidShrinkPlayer.exe"),
        )
        .unwrap();
        fs::copy(
            env::current_exe().unwrap(),
            kok.join("app/VidShrinkPlayer.App.exe"),
        )
        .unwrap();
        for arac in ["ffmpeg.exe", "ffprobe.exe"] {
            fs::write(kok.join("tools/ffmpeg").join(arac), "").unwrap();
        }
        fs::write(kok.join("app/.update-version"), "1.0.0").unwrap();
    }

    fn baslat(kok: &Path, argumanlar: &[&str]) -> Command {
        let mut komut = Command::new(kok.join("VidShrinkPlayer.exe"));
        komut
            .args(argumanlar)
            .env_remove("VIDSHRINK_BASLATICIDAN")
            .env("VIDSHRINK_SETTINGS_PATH", kok.join("ayar/settings.json"))
            .env("VIDSHRINK_UPDATE_DISABLED", "1");
        komut
    }

    fn kosul(neden: &str, mut hazir: impl FnMut() -> bool) {
        let son = Instant::now() + Duration::from_secs(20);
        while !hazir() {
            assert!(Instant::now() < son, "{neden}");
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    fn kayit(kok: &Path) -> Vec<String> {
        let yol = kok.join("app").join(KAYIT);
        kosul("uygulama açılmadı", || yol.exists());
        let metin = fs::read_to_string(yol).unwrap();
        metin.lines().map(str::to_owned).collect()
    }

    fn satir(ad: &str, icerik: &str) -> String {
        let ozet: String = Sha256::digest(icerik)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        format!(
            r#"{{"path":"{ad}","sha256":"{ozet}","size":{}}}"#,
            icerik.len()
        )
    }

    fn json_yolu(yol: &Path) -> String {
        yol.display().to_string().replace('\\', "\\\\")
    }

    fn dosyayla_acilis(kok: &Path) {
        let video = kok.join("bir video ğüş.mp4");
        fs::write(&video, "x").unwrap();
        fs::remove_dir_all(kok.join("tools")).unwrap();
        let video = video.to_str().unwrap();
        let cikis = baslat(kok, &[video, "ikinci"]).status().unwrap();
        assert_eq!(cikis.code(), Some(0));
        assert_eq!(kayit(kok)[0], format!("{video}|ikinci"));
    }

    fn bos_acilis(kok: &Path) {
        assert_eq!(baslat(kok, &[]).status().unwrap().code(), Some(0));
        let kayit = kayit(kok);
        assert_eq!(kayit[0], "");
        assert_eq!(PathBuf::from(&kayit[1]), kok.join("app"));
        assert_eq!(PathBuf::from(&kayit[2]), kok.join("tools").join("ffmpeg"));
        assert!(!kok.join("app/.update-applied").exists());
    }

    fn kapi_tutulurken_bekler(kok: &Path) {
        let kapi = FolderGate::take(&kok.join("app"), Duration::ZERO).unwrap();
        assert!(kapi.is_some());
        let mut surec = baslat(kok, &[]).spawn().unwrap();
        std::thread::sleep(Duration::from_millis(700));
        assert!(!kok.join("app").join(KAYIT).exists());
        assert!(surec.try_wait().unwrap().is_none());
        drop(kapi);
        assert!(surec.wait().unwrap().success());
        kayit(kok);
    }

    fn yarim_takas_yaz(kok: &Path) -> PathBuf {
        let app = kok.join("app");
        let (hedef, eski) = (app.join("a.dll"), app.join("a.dll.old"));
        fs::write(&hedef, "yeni").unwrap();
        fs::write(&eski, "eski").unwrap();
        let sahne = kok.join("update-stage");
        fs::write(
            app.join(".update-inplace.json"),
            format!(
                r#"{{"stage":"{}","steps":[{{"target":"{}","retired":"{}","staged":"{}","existed":true}}]}}"#,
                json_yolu(&sahne),
                json_yolu(&hedef),
                json_yolu(&eski),
                json_yolu(&sahne.join("a.dll")),
            ),
        )
        .unwrap();
        hedef
    }

    fn yarim_takas(kok: &Path) {
        let app = kok.join("app");
        let hedef = yarim_takas_yaz(kok);
        assert!(baslat(kok, &[]).status().unwrap().success());
        kayit(kok);
        assert_eq!(fs::read_to_string(hedef).unwrap(), "eski");
        assert!(!app.join(".update-inplace.json").exists());
        assert!(!app.join(".bakim-hatasi").exists());
    }

    fn kopya_gunlugu(kok: &Path, sahnedeki: &str) {
        let sahne = kok.join("update-stage");
        fs::create_dir_all(sahne.join("alt")).unwrap();
        fs::write(sahne.join("alt/a.dll"), sahnedeki).unwrap();
        fs::write(sahne.join(".update-version"), "2.0.0").unwrap();
        fs::create_dir_all(kok.join("app/alt")).unwrap();
        fs::write(kok.join("app/alt/a.dll"), "eski").unwrap();
        fs::write(
            kok.join("app/.update-pending.json"),
            format!(
                r#"{{"stage":"{}","files":[{},{}]}}"#,
                json_yolu(&sahne),
                satir("alt/a.dll", "yeni"),
                satir(".update-version", "2.0.0")
            ),
        )
        .unwrap();
        assert!(baslat(kok, &[]).status().unwrap().success());
        kayit(kok);
        assert!(!kok.join("app/.update-pending.json").exists());
    }

    fn eski_kopya(kok: &Path) {
        kopya_gunlugu(kok, "yeni");
        let oku = |ad: &str| fs::read_to_string(kok.join("app").join(ad)).unwrap();
        assert_eq!(oku("alt/a.dll"), "yeni");
        assert_eq!(oku(".update-applied"), "2.0.0");
        assert!(!kok.join("update-stage").exists());
    }

    fn bozuk_kopya(kok: &Path) {
        kopya_gunlugu(kok, "yarı");
        let oku = |ad: &str| fs::read_to_string(kok.join("app").join(ad)).unwrap();
        assert_eq!(oku("alt/a.dll"), "eski");
        assert_eq!(oku(".update-version"), "1.0.0");
    }

    fn baslatici_takasi(kok: &Path) {
        let kendisi = fs::read(kok.join("VidShrinkPlayer.exe")).unwrap();
        let mut yeni = kendisi;
        yeni.extend_from_slice(b"yeni surum");
        fs::write(kok.join("VidShrinkPlayer.new.exe"), &yeni).unwrap();
        let ozet: String = Sha256::digest(&yeni)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        fs::write(
            kok.join(".launcher-pending.json"),
            format!(
                r#"{{"version":"2.0.0+abc","files":[{{"path":"VidShrinkPlayer.exe","sha256":"{ozet}","size":{}}}]}}"#,
                yeni.len()
            ),
        )
        .unwrap();
        assert!(baslat(kok, &[]).status().unwrap().success());
        kosul("başlatıcı takas edilmedi", || {
            !kok.join(".launcher-pending.json").exists()
        });
        assert_eq!(fs::read(kok.join("VidShrinkPlayer.exe")).unwrap(), yeni);
        assert_eq!(
            fs::read_to_string(kok.join(".launcher-version")).unwrap(),
            "2.0.0"
        );
        assert!(!kok.join("VidShrinkPlayer.new.exe").exists());
        let cikis = baslat(kok, &["--commit-launcher", "1"]).status().unwrap();
        assert_eq!(cikis.code(), Some(3));
    }

    fn bakim(kok: &Path) {
        let app = kok.join("app");
        for artik in ["eski.dll", "a.dll.old", "benim.txt"] {
            fs::write(app.join(artik), "x").unwrap();
        }
        fs::write(kok.join("VidShrinkPlayer.exe.old"), "x").unwrap();
        fs::write(
            app.join("manifest.json"),
            format!(
                r#"{{"version":"0.9.0","files":[{}]}}"#,
                satir("eski.dll", "x")
            ),
        )
        .unwrap();
        fs::write(
            app.join("package-files.json"),
            r#"["VidShrinkPlayer.App.exe","package-files.json"]"#,
        )
        .unwrap();
        assert!(baslat(kok, &["--bakim"]).status().unwrap().success());
        std::thread::sleep(Duration::from_millis(300));
        assert!(!app.join(KAYIT).exists());
        assert!(!app.join("eski.dll").exists());
        assert!(!app.join("a.dll.old").exists());
        assert!(!kok.join("VidShrinkPlayer.exe.old").exists());
        assert!(app.join("benim.txt").exists());
    }

    fn geri_alinamayan(kok: &Path) {
        let hedef = yarim_takas_yaz(kok);
        let tutulan = fs::OpenOptions::new()
            .read(true)
            .share_mode(0)
            .open(hedef)
            .unwrap();
        assert!(baslat(kok, &[]).status().unwrap().success());
        drop(tutulan);
        kayit(kok);
        assert!(kok.join("app/.update-inplace.json").exists());
        let neden = fs::read_to_string(kok.join("app/.bakim-hatasi")).unwrap();
        assert!(neden.contains("geri alınamadı"), "{neden}");
    }

    fn arac_yok(kok: &Path) {
        fs::remove_dir_all(kok.join("tools")).unwrap();
        let mut surec = baslat(kok, &[]).env("PATH", "").spawn().unwrap();
        std::thread::sleep(Duration::from_millis(700));
        let bekliyor = surec.try_wait().unwrap().is_none();
        surec.kill().unwrap();
        surec.wait().unwrap();
        assert!(bekliyor);
        assert!(!kok.join("app").join(KAYIT).exists());
    }

    fn yayin(kok: &Path) -> PathBuf {
        let yayin = kok.join("yayin");
        fs::create_dir_all(&yayin).unwrap();
        let rid = format!(
            "win-{}",
            if cfg!(target_arch = "aarch64") {
                "arm64"
            } else {
                "x64"
            }
        );
        fs::write(
            yayin.join(format!("manifest-{rid}.json")),
            format!(
                r#"{{"version":"1.1.0","rid":"{rid}","files":[{}],"launcher":[]}}"#,
                satir("a.txt", "yeni")
            ),
        )
        .unwrap();
        let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
        zip.start_file("app/a.txt", zip::write::SimpleFileOptions::default())
            .unwrap();
        zip.write_all(b"yeni").unwrap();
        let paket = zip.finish().unwrap().into_inner();
        let ad = format!("vidshrink-update-{rid}.zip");
        let ozet: String = Sha256::digest(&paket)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        fs::write(yayin.join(&ad), paket).unwrap();
        fs::write(
            yayin.join(format!("checksums-{rid}.txt")),
            format!("{ozet} *{ad}\n"),
        )
        .unwrap();
        yayin
    }

    fn guncelle(kok: &Path, komut: &str) {
        let mut eski = Command::new("ping")
            .args(["-n", "3", "127.0.0.1"])
            .stdout(std::process::Stdio::null())
            .spawn()
            .unwrap();
        let t = Instant::now();
        let durum = baslat(kok, &[komut, &eski.id().to_string()])
            .env("VIDSHRINK_UPDATE_DISABLED", "")
            .env("VIDSHRINK_UPDATE_SOURCE", yayin(kok))
            .status()
            .unwrap();
        assert!(durum.success());
        assert!(eski.try_wait().unwrap().is_some());
        assert!(t.elapsed() > Duration::from_secs(1));
        let oku = |ad: &str| fs::read_to_string(kok.join("app").join(ad)).unwrap();
        assert_eq!(oku("a.txt"), "yeni");
        assert_eq!(oku(".update-version"), "1.1.0");
        assert_eq!(oku(".update-applied"), "1.1.0");
        assert!(!kok.join("app/.bakim-hatasi").exists());
    }

    fn simdi_guncelle(kok: &Path) {
        guncelle(kok, "--update-now");
        assert_eq!(kayit(kok)[0], "");
    }

    fn cikista_kur(kok: &Path) {
        guncelle(kok, "--install-on-exit");
        std::thread::sleep(Duration::from_millis(300));
        assert!(!kok.join("app").join(KAYIT).exists());
    }
}
