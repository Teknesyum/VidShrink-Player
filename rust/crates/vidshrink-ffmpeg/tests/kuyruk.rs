use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use std::{fs, thread};

use vidshrink_core::engine::presets::{ConversionPreset, PresetProfile, built_in};
use vidshrink_core::engine::queue::JournalJob;
use vidshrink_ffmpeg::journal::{QueueJournal, is_alive};
use vidshrink_ffmpeg::preset_files;
use vidshrink_ffmpeg::queue::{EncoderSlots, JobEnd, JobPump, PumpEvent};
use vidshrink_ffmpeg::tools::Cancel;

const SURE: Duration = Duration::from_secs(10);

struct Klasor(PathBuf);

impl Klasor {
    fn yeni(ad: &str) -> Self {
        let yol =
            std::env::temp_dir().join(format!("vidshrink-kuyruk-{ad}-{}", std::process::id()));
        fs::create_dir_all(&yol).unwrap();
        Self(yol)
    }
}

impl Drop for Klasor {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn bekle(kosul: impl Fn() -> bool) {
    let basla = Instant::now();
    while !kosul() {
        assert!(basla.elapsed() < SURE, "koşul zamanında sağlanmadı");
        thread::sleep(Duration::from_millis(2));
    }
}

fn iptali_bekle(iptal: &Cancel) -> JobEnd {
    let basla = Instant::now();
    while !iptal.is_canceled() && basla.elapsed() < SURE {
        thread::sleep(Duration::from_millis(2));
    }
    JobEnd::Canceled
}

fn bosalana_dek(rx: &Receiver<PumpEvent<u32>>) -> Vec<String> {
    let mut hatalar = Vec::new();
    loop {
        match rx.recv_timeout(SURE).unwrap() {
            PumpEvent::Drained => return hatalar,
            PumpEvent::Failed(is, ileti) => hatalar.push(format!("{is}:{ileti}")),
            PumpEvent::Changed => {}
        }
    }
}

#[test]
fn siniri_asmadan_hepsini_kosar_ve_bir_kez_bosalir() {
    let (simdi, tavan) = (Arc::new(AtomicUsize::new(0)), Arc::new(AtomicUsize::new(0)));
    let sira = Arc::new(Mutex::new(Vec::new()));
    let (tx, rx) = channel();
    let (s, t, l) = (simdi.clone(), tavan.clone(), sira.clone());
    let pompa = JobPump::new(
        2,
        move |is: &u32, _| {
            t.fetch_max(s.fetch_add(1, Ordering::SeqCst) + 1, Ordering::SeqCst);
            l.lock().unwrap().push(*is);
            thread::sleep(Duration::from_millis(20));
            s.fetch_sub(1, Ordering::SeqCst);
            match is {
                3 => JobEnd::Failed("bozuk".into()),
                4 => panic!("deneme"),
                5 => JobEnd::Canceled,
                _ => JobEnd::Done,
            }
        },
        move |olay| drop(tx.send(olay)),
    );
    pompa.set_paused(true);
    (1..=7).for_each(|i| pompa.enqueue(Arc::new(i)));
    assert_eq!((pompa.pending().len(), pompa.running().len()), (7, 0));
    pompa.set_paused(false);
    let mut hatalar = bosalana_dek(&rx);
    hatalar.sort();
    assert_eq!(hatalar, ["3:bozuk", "4:iş beklenmedik biçimde durdu"]);
    assert_eq!(tavan.load(Ordering::SeqCst), 2);
    let mut kosan = sira.lock().unwrap().clone();
    kosan.sort_unstable();
    assert_eq!(kosan, [1, 2, 3, 4, 5, 6, 7]);
    pompa.set_limit(3);
    assert!(rx.recv_timeout(Duration::from_millis(100)).is_err());
}

#[test]
fn siradaki_isler_tasinir_degisir_cikarilir() {
    let pompa = JobPump::new(1, |_: &u32, _| JobEnd::Done, |_| {});
    pompa.set_paused(true);
    let isler: Vec<Arc<u32>> = (0..4).map(Arc::new).collect();
    isler.iter().for_each(|i| pompa.enqueue(i.clone()));
    let sira = || pompa.pending().iter().map(|i| **i).collect::<Vec<_>>();

    assert!(pompa.move_pending(&isler[2], -1));
    assert_eq!(sira(), [0, 2, 1, 3]);
    assert!(!pompa.move_pending(&isler[0], -1));
    assert!(!pompa.move_pending(&isler[3], 1));
    assert!(pompa.remove_pending(&isler[2]));
    assert!(!pompa.remove_pending(&isler[2]));
    assert!(pompa.replace_pending(&isler[1], Arc::new(9)));
    assert!(!pompa.replace_pending(&isler[1], Arc::new(8)));
    assert_eq!(sira(), [0, 9, 3]);
}

#[test]
fn iptal_yalniz_o_isi_durdurur_hepsini_iptal_sirayi_bosaltir() {
    let (tx, rx) = channel();
    let pompa = JobPump::new(
        2,
        |_: &u32, iptal: &Cancel| iptali_bekle(iptal),
        move |olay| drop(tx.send(olay)),
    );
    let isler: Vec<Arc<u32>> = (0..4).map(Arc::new).collect();
    isler.iter().for_each(|i| pompa.enqueue(i.clone()));
    assert!(!pompa.cancel(&isler[3]));
    assert!(pompa.cancel(&isler[0]));
    let kosan = || pompa.running().iter().map(|i| **i).collect::<Vec<_>>();
    bekle(|| kosan() == [1, 2]);
    pompa.cancel_all();
    assert!(pompa.pending().is_empty());
    assert!(bosalana_dek(&rx).is_empty());
    assert!(kosan().is_empty());
}

#[test]
fn pompa_birakilinca_kosan_is_durur() {
    let (tx, rx) = channel();
    let pompa = JobPump::new(
        1,
        move |_: &u32, iptal: &Cancel| {
            tx.send(false).unwrap();
            iptali_bekle(iptal);
            tx.send(iptal.is_canceled()).unwrap();
            JobEnd::Canceled
        },
        |_| {},
    );
    pompa.enqueue(Arc::new(1));
    assert!(!rx.recv_timeout(SURE).unwrap());
    drop(pompa);
    assert!(rx.recv_timeout(SURE).unwrap());
}

#[test]
fn donanim_yuvasi_ikiyle_sinirli_ve_iptal_edilebilir() {
    let yuvalar = EncoderSlots::new();
    let iptal = Cancel::default();
    let ilk = yuvalar.enter("h264_nvenc", &iptal).unwrap();
    let _ikinci = yuvalar.enter("hevc_qsv", &iptal).unwrap();
    assert!(yuvalar.enter("libx264", &iptal).is_some());

    thread::scope(|s| {
        let vazgecen = Cancel::default();
        let ucuncu = s.spawn({
            let (yuvalar, vazgecen) = (&yuvalar, vazgecen.clone());
            move || yuvalar.enter("av1_amf", &vazgecen).is_none()
        });
        thread::sleep(Duration::from_millis(120));
        assert!(!ucuncu.is_finished());
        vazgecen.cancel();
        assert!(ucuncu.join().unwrap());
    });
    drop(ilk);
    assert!(yuvalar.enter("av1_amf", &iptal).is_some());
}

fn is(yol: &str) -> JournalJob {
    JournalJob {
        path: yol.into(),
        target_mb: 8.0,
        ceiling: false,
        options: None,
    }
}

#[test]
fn defter_yazar_siler_ve_sahipsizi_bir_kez_alir() {
    let klasor = Klasor::yeni("defter");
    let olen = QueueJournal::new(klasor.0.clone(), 10);
    olen.update("a", vec![is("bir.mp4"), is("yok.mp4")])
        .unwrap();
    olen.update("b", vec![is("BIR.mp4"), is("iki.mp4")])
        .unwrap();
    let yasayan = QueueJournal::new(klasor.0.clone(), 20);
    yasayan.update("a", vec![is("uc.mp4")]).unwrap();
    fs::write(klasor.0.join("ayar.json"), "{}").unwrap();
    fs::write(klasor.0.join("30.json"), "bozuk").unwrap();

    let ben = QueueJournal::new(klasor.0.clone(), 40);
    ben.update("a", vec![is("dort.mp4")]).unwrap();
    let al = || ben.take_orphans(|id| id == 20, |yol| yol != Path::new("yok.mp4"));
    assert_eq!(al(), [is("bir.mp4"), is("iki.mp4")]);
    assert!(al().is_empty());
    assert!(yasayan.file().exists() && ben.file().exists());
    assert!(klasor.0.join("ayar.json").exists());
    assert!(!klasor.0.join("30.json").exists());

    ben.update("a", Vec::new()).unwrap();
    ben.update("a", Vec::new()).unwrap();
    assert!(!ben.file().exists());
}

#[test]
fn surec_canliligi() {
    assert!(is_alive(std::process::id()));
    #[cfg(windows)]
    let mut cocuk = std::process::Command::new("cmd")
        .args(["/c", "exit"])
        .spawn()
        .unwrap();
    #[cfg(not(windows))]
    let mut cocuk = std::process::Command::new("true").spawn().unwrap();
    cocuk.wait().unwrap();
    assert!(!is_alive(cocuk.id()));
}

#[test]
fn kullanici_onayarlari_dosyada_kalir() {
    let klasor = Klasor::yeni("onayar");
    assert!(preset_files::load_user(&klasor.0).unwrap().is_empty());
    let benim = PresetProfile {
        id: "benim".into(),
        ..built_in()[1].clone()
    };
    preset_files::save_user(&klasor.0, benim).unwrap();
    let dosya = klasor.0.join("presets.json");
    let yazi = fs::read_to_string(&dosya).unwrap();
    fs::write(&dosya, format!("\u{feff}{yazi}")).unwrap();
    assert_eq!(preset_files::load_user(&klasor.0).unwrap()[0].id, "benim");
    assert_eq!(preset_files::import(&dosya).unwrap().len(), 1);

    fs::write(&dosya, "bozuk").unwrap();
    assert!(preset_files::save_user(&klasor.0, built_in()[1].clone()).is_err());
    assert_eq!(fs::read_to_string(&dosya).unwrap(), "bozuk");

    let donustur = ConversionPreset {
        id: "d".into(),
        ..ConversionPreset::default()
    };
    preset_files::save_conversion(&klasor.0, donustur.clone()).unwrap();
    assert_eq!(
        preset_files::load_conversion(&klasor.0).unwrap(),
        [donustur]
    );
    assert_eq!(fs::read_dir(&klasor.0).unwrap().count(), 2);
}
