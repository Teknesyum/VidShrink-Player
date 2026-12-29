use std::fs;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime};

use vidshrink_core::edit::EditTimeline;
use vidshrink_core::edit::project::EditProject;
use vidshrink_ffmpeg::edit_assets::source_stamp;
use vidshrink_ffmpeg::edit_media::{
    EditMediaError, delete_proxies, find_proxy, preview_folder, preview_name, preview_paths,
    proxy_path, prune_project_stills, prune_stills, still_name, sweep_previews,
};
use vidshrink_ffmpeg::edit_projects;
use vidshrink_ffmpeg::thumbnails::{ThumbnailQueue, ThumbnailSource};
use vidshrink_ffmpeg::tools::Cancel;

struct Klasor(PathBuf);

impl Klasor {
    fn yeni(ad: &str) -> Self {
        let ad = format!("vidshrink_kurgu_{ad}_{}", std::process::id());
        let yol = std::env::temp_dir().join(ad);
        let _ = fs::remove_dir_all(&yol);
        fs::create_dir_all(&yol).unwrap();
        Self(yol)
    }

    fn dosya(&self, ad: &str, saat: u64) -> PathBuf {
        let yol = self.0.join(ad);
        fs::create_dir_all(yol.parent().unwrap()).unwrap();
        fs::write(&yol, ad).unwrap();
        let zaman = SystemTime::now() - Duration::from_secs(saat * 3600);
        let dosya = fs::File::options().write(true).open(&yol).unwrap();
        dosya.set_modified(zaman).unwrap();
        yol
    }
}

impl Drop for Klasor {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn metin(yol: &Path) -> String {
    yol.to_str().unwrap().to_owned()
}

#[test]
fn adlar_sabit_ve_girdiye_bagli() {
    let ad = still_name("renk", &["0xFF0000", "1920", "1080", "30", "2.5"]);
    assert_eq!(ad, "renk-83d969ba760c6659.mp4");
    assert_ne!(
        ad,
        still_name("renk", &["0xFF0000", "1920", "1080", "30", "3"])
    );
    let args = |son: &str| ["-i", "a.mp4", son].map(str::to_owned);
    assert_eq!(preview_name(&args("x.mkv")), "634d642e01004afac85ecf6b.mkv");
    assert_eq!(preview_name(&args("x.mkv")), preview_name(&args("y.mkv")));
}

#[test]
fn eski_ara_klip_silinir_kullanilan_ve_yeni_kalir() {
    let k = Klasor::yeni("budama");
    let eski = k.dosya("eski.mp4", 2);
    let kullanilan = k.dosya("kullanilan.mp4", 2);
    let yeni = k.dosya("yeni.mp4", 0);
    let saat = Duration::from_secs(3600);
    let koru = [String::new(), metin(&kullanilan)];
    assert_eq!(prune_stills(&k.0, &koru, SystemTime::now(), saat), 1);
    assert!(!eski.exists() && kullanilan.exists() && yeni.exists());
    assert_eq!(
        prune_stills(&k.0.join("yok"), &[], SystemTime::now(), saat),
        0
    );
}

#[test]
fn proje_ara_klibini_korur_okunmayan_proje_silmeyi_durdurur() {
    let k = Klasor::yeni("proje");
    let kaynak = k.dosya("ara-klipler/kaynak.mp4", 2);
    let artik = k.dosya("ara-klipler/artik.mp4", 2);
    let damga = source_stamp(&metin(&kaynak)).unwrap();
    let cizgi = EditTimeline::from_source(240_000).unwrap();
    let proje = EditProject::from_timeline(damga, &cizgi, Vec::new()).unwrap();
    edit_projects::write(&k.0.join("a.vsproj.json"), &proje).unwrap();
    let bozuk = k.dosya("b.vsproj.json", 0);
    assert_eq!(prune_project_stills(&k.0, &[]), 0);
    assert!(artik.exists());
    fs::remove_file(bozuk).unwrap();
    assert_eq!(prune_project_stills(&k.0, &[metin(&artik)]), 0);
    assert_eq!(prune_project_stills(&k.0, &[]), 1);
    assert!(kaynak.exists() && !artik.exists());
}

#[test]
fn olu_surecin_gecis_klasoru_silinir() {
    let k = Klasor::yeni("gecis");
    let bizim = preview_folder(&k.0);
    let adlar = ["2147483646", "+5", "baska", "4294967295"];
    for yol in adlar.iter().map(|a| k.0.join(a)).chain([bizim.clone()]) {
        fs::create_dir_all(yol.join("ic")).unwrap();
    }
    assert_eq!(sweep_previews(&k.0), 1);
    assert!(!k.0.join(adlar[0]).exists() && bizim.exists());
    assert!(adlar[1..].iter().all(|a| k.0.join(a).exists()));
    assert_eq!(sweep_previews(&k.0.join("yok")), 0);
}

#[test]
fn vekil_kaynagin_damgasiyla_bulunur() {
    let k = Klasor::yeni("vekil");
    let kaynak = metin(&k.dosya("a.mp4", 5));
    let diger = metin(&k.dosya("b.mp4", 5));
    let klasor = k.0.join("vekiller");
    assert_eq!(find_proxy(&klasor, &kaynak), None);
    let eski = proxy_path(&klasor, &source_stamp(&kaynak).unwrap());
    fs::create_dir_all(&klasor).unwrap();
    fs::write(&eski, "v").unwrap();
    let kaynaklar = [kaynak.clone(), diger.clone()];
    assert_eq!(
        preview_paths(&klasor, &kaynaklar),
        [metin(&eski), diger.clone()]
    );

    k.dosya("a.mp4", 1);
    assert_eq!(find_proxy(&klasor, &kaynak), None);
    let yeni = proxy_path(&klasor, &source_stamp(&kaynak).unwrap());
    fs::write(&yeni, "v").unwrap();
    assert_eq!(delete_proxies(&klasor, &diger, None), 0);
    assert_eq!(delete_proxies(&klasor, &kaynak, Some(&yeni)), 1);
    assert!(!eski.exists() && yeni.exists());
    assert_eq!(delete_proxies(&klasor, &kaynak, None), 1);
}

type Yanit = Result<Option<Vec<u8>>, EditMediaError>;

struct Sahte {
    istek: Sender<(String, i64, Cancel)>,
    yanit: Mutex<Receiver<Yanit>>,
}

impl ThumbnailSource for Sahte {
    fn read(&self, kaynak: &str, an: i64, _: i32, iptal: &Cancel) -> Yanit {
        self.istek
            .send((kaynak.to_owned(), an, iptal.clone()))
            .unwrap();
        self.yanit.lock().unwrap().recv().unwrap()
    }
}

#[test]
fn kucuk_resim_kuyrugu_sirali_iptal_edilir_ve_sinirli() {
    let (istek, istekler) = channel();
    let (yanit, yanitlar) = channel::<Yanit>();
    let hazir = Arc::new(Mutex::new(Vec::new()));
    let kayit = hazir.clone();
    let sahte = Sahte {
        istek,
        yanit: Mutex::new(yanitlar),
    };
    let kuyruk = ThumbnailQueue::new(sahte, 10, move |an| kayit.lock().unwrap().push(an));
    let bekle = Duration::from_secs(20);
    let sira = || istekler.recv_timeout(bekle).unwrap();

    kuyruk.request(&[1]);
    kuyruk.wait_idle();
    kuyruk.open(Some("a"), 40);
    kuyruk.request(&[1, 1, 2, 3]);
    assert_eq!(sira().1, 1);
    yanit.send(Ok(Some(vec![1; 4]))).unwrap();
    let (_, an, iptal) = sira();
    assert_eq!(an, 2);
    kuyruk.request(&[2, 4]);
    assert!(!iptal.is_canceled());
    kuyruk.request(&[4, 5]);
    assert!(iptal.is_canceled());
    yanit.send(Ok(Some(vec![2; 4]))).unwrap();
    assert_eq!(sira().1, 4);
    yanit.send(Ok(None)).unwrap();
    assert_eq!(sira().1, 5);
    yanit.send(Ok(Some(vec![5; 4]))).unwrap();
    kuyruk.wait_idle();
    assert_eq!(*hazir.lock().unwrap(), [1, 5]);
    assert!(kuyruk.get(2).is_none() && kuyruk.get(4).is_none());
    assert_eq!(kuyruk.get(1).as_deref(), Some(&[1; 4][..]));

    kuyruk.request(&[1, 4, 6]);
    assert_eq!(sira().1, 6);
    yanit.send(Ok(Some(vec![6; 4]))).unwrap();
    kuyruk.wait_idle();
    assert!(kuyruk.get(5).is_none() && kuyruk.get(1).is_some());

    kuyruk.request(&[7]);
    let (_, _, iptal) = sira();
    kuyruk.open(Some("b"), 40);
    assert!(iptal.is_canceled());
    yanit.send(Ok(Some(vec![7; 4]))).unwrap();
    kuyruk.wait_idle();
    assert!(kuyruk.get(7).is_none() && kuyruk.get(1).is_none());
    kuyruk.request(&[4]);
    assert_eq!(sira().0, "b");
    yanit.send(Ok(None)).unwrap();
    kuyruk.wait_idle();
}
