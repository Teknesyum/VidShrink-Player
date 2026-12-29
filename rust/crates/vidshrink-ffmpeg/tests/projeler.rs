use std::path::PathBuf;
use std::time::{Duration, SystemTime};
use std::{env, fs};

use serde_json::Value;
use vidshrink_core::edit::project::{EXTENSION, EditProject};
use vidshrink_ffmpeg::edit_projects::{self, EditProjectStore, file_name, find_lut};

struct Klasor(PathBuf);

impl Klasor {
    fn yeni(ad: &str) -> Self {
        let yol = env::temp_dir().join(format!("vidshrink-proje-{ad}-{}", std::process::id()));
        fs::create_dir_all(&yol).unwrap();
        Self(yol)
    }

    fn adlar(&self) -> Vec<String> {
        let mut adlar: Vec<_> = fs::read_dir(&self.0)
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .collect();
        adlar.sort();
        adlar
    }
}

impl Drop for Klasor {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

const ETKI: &str = r#""cropLeft":0,"cropTop":0,"cropRight":0,"cropBottom":0,"rotation":0,"flipH":false,"flipV":false,"volumeDb":0,"muted":false,"brightness":0,"contrast":1,"saturation":1,"temperature":6500,"denoise":false,"loudnorm":false,"compressor":false,"limiter":false,"bassDb":0,"midDb":0,"trebleDb":0,"fadeIn":0,"fadeOut":0"#;

fn proje(kaynak: &str, lut: &str) -> EditProject {
    let kaynak = Value::from(kaynak);
    let lut = Value::from(lut);
    let metin = format!(
        r#"{{"version":2,"source":{{"path":{kaynak},"size":1,"modifiedUtcTicks":2}},"sourceDuration":9,"clips":[{{"start":0,"end":9,"speed":1,"reversed":false,"effects":{{{ETKI},"lut":{lut},"lutMix":40}}}}]}}"#
    );
    EditProject::parse(&metin, |s| Some(s.to_owned())).unwrap()
}

#[test]
fn dosya_adlari_csharp_ile_ayni() {
    let veri = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../vidshrink-core/tests/veri/proje.jsonl"
    );
    let metin = fs::read_to_string(veri).unwrap();
    let mut sayi = 0;
    for satir in metin
        .lines()
        .filter(|l| l.starts_with(r#"{"tur":"dosyaadi""#))
    {
        let v: Value = serde_json::from_str(satir).unwrap();
        let yol = v["yol"].as_str().unwrap();
        assert_eq!(file_name(yol, true), v["s"].as_str().unwrap(), "{yol}");
        sayi += 1;
    }
    assert_eq!(sayi, 12);
    assert_ne!(file_name("/a/B", false), file_name("/a/b", false));
}

#[test]
fn kaydedilen_proje_geri_acilir() {
    let k = Klasor::yeni("kayit");
    let depo = EditProjectStore::new(k.0.join("alt"), 5).unwrap();
    let kaynak = k.0.join("video.mp4").to_str().unwrap().to_owned();
    assert!(depo.load(&kaynak).is_none());

    let lut = k.0.join("renk.cube").to_str().unwrap().to_owned();
    fs::write(&lut, "").unwrap();
    let p = proje(&kaynak, &lut);
    depo.save(&p).unwrap();
    depo.save(&p).unwrap();
    assert_eq!(depo.load(&kaynak), Some(p));
    let adlar = Klasor(depo.folder().to_owned()).adlar();
    assert_eq!(adlar.len(), 1, "{adlar:?}");
    assert!(adlar[0].ends_with(EXTENSION));
}

#[test]
fn baska_kaynagin_dosyasi_acilmaz() {
    let k = Klasor::yeni("baska");
    let depo = EditProjectStore::new(k.0.clone(), 5).unwrap();
    let a = k.0.join("a.mp4").to_str().unwrap().to_owned();
    let b = k.0.join("b.mp4").to_str().unwrap().to_owned();
    edit_projects::write(&depo.path_for(&a).unwrap(), &proje(&b, "x")).unwrap();
    assert!(depo.load(&a).is_none());
    fs::write(depo.path_for(&b).unwrap(), "{").unwrap();
    assert!(depo.load(&b).is_none());
}

#[test]
fn renk_dosyasi_bulunamazsa_proje_yanina_bakilir() {
    let k = Klasor::yeni("lut");
    let var = k.0.join("var.cube");
    fs::write(&var, "").unwrap();
    let var = var.to_str().unwrap();
    let klasor = Some(k.0.as_path());
    let yok = k.0.join("yok").join("var.cube");
    for aranan in [
        "var.cube",
        "alt/var.cube",
        r"D:\baska\var.cube",
        yok.to_str().unwrap(),
        var,
    ] {
        assert_eq!(find_lut(aranan, klasor).as_deref(), Some(var), "{aranan}");
    }
    for aranan in ["", "  ", "yok.cube", "alt/"] {
        assert_eq!(find_lut(aranan, klasor), None, "{aranan}");
    }
    assert_eq!(find_lut(var, None).as_deref(), Some(var));
    assert_eq!(find_lut("var.cube", None), None);

    let dosya = k.0.join("p.vsproj.json");
    edit_projects::write(&dosya, &proje("a", "D:/baska/var.cube")).unwrap();
    let p = edit_projects::read(&dosya).unwrap();
    assert!(p.missing_luts.is_empty());
    edit_projects::write(&dosya, &proje("a", "D:/baska/yok.cube")).unwrap();
    let p = edit_projects::read(&dosya).unwrap();
    assert_eq!(p.missing_luts, ["D:/baska/yok.cube"]);
}

#[test]
fn tavani_asan_en_eski_projeler_silinir() {
    let k = Klasor::yeni("tavan");
    let depo = EditProjectStore::new(k.0.clone(), 2).unwrap();
    let taban = SystemTime::now() - Duration::from_secs(1000);
    for (ad, saniye) in [("d", 30), ("c", 10), ("b", 20), ("a", 20)] {
        let dosya = fs::File::create(k.0.join(format!("{ad}{EXTENSION}"))).unwrap();
        dosya
            .set_modified(taban + Duration::from_secs(saniye))
            .unwrap();
    }
    fs::write(k.0.join("baska.txt"), "").unwrap();
    assert_eq!(depo.prune(), 2);
    let kalan = [
        format!("a{EXTENSION}"),
        "baska.txt".to_owned(),
        format!("d{EXTENSION}"),
    ];
    assert_eq!(k.adlar(), kalan);
}

#[test]
fn yazilamayan_yerde_gecici_dosya_kalmaz() {
    let k = Klasor::yeni("gecici");
    let hedef = k.0.join("dolu");
    fs::create_dir_all(hedef.join("ic")).unwrap();
    assert!(edit_projects::write(&hedef, &proje("a", "x")).is_err());
    assert_eq!(k.adlar(), ["dolu"]);
}

#[test]
fn bos_klasor_ve_sifir_tavan_reddedilir() {
    assert!(EditProjectStore::new(PathBuf::from("  "), 5).is_err());
    assert!(EditProjectStore::new(PathBuf::from("a"), 0).is_err());
    assert!(EditProjectStore::new(PathBuf::from("a"), 1).is_ok());
}
