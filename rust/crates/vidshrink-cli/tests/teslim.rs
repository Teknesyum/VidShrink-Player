use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::time::Duration;

use serde_json::Value;
use vidshrink_cli::edit::{EditRequest, clock, elapsed_text, mode_name, parse, parse_mode};
use vidshrink_core::edit::export::{EditExportSettings, ExportMode};
use vidshrink_core::edit::project::EditProject;
use vidshrink_core::edit::{EditTimeline, TICKS_PER_SECOND};
use vidshrink_ffmpeg::capabilities::Capabilities;
use vidshrink_ffmpeg::edit_assets::source_stamp;
use vidshrink_ffmpeg::edit_batch::{EditBatch, EditBatchState, open_project};
use vidshrink_ffmpeg::edit_export::{EditExport, SegmentNaming};
use vidshrink_ffmpeg::edit_projects;
use vidshrink_ffmpeg::runner::Runner;
use vidshrink_ffmpeg::tools::{Cancel, Tools};

fn oku(satir: &str) -> Result<EditRequest, String> {
    let kelimeler: Vec<_> = satir.split_whitespace().map(str::to_owned).collect();
    parse(&kelimeler)
}

#[test]
fn istek_iki_dilde_okunur() {
    let istek = oku("a.vsproj --kip akilli --meta-yok --json --cikti b.mp4").unwrap();
    assert_eq!(
        istek,
        oku("--mode SMART a.vsproj --no-metadata --json -o b.mp4").unwrap()
    );
    assert_eq!(istek.mode, Some(ExportMode::Smart));
    assert_eq!(oku("a.vsproj").unwrap().mode, None);
    for (yazi, kip) in [
        ("hizli", ExportMode::Fast),
        (" fast ", ExportMode::Fast),
        ("tam", ExportMode::Full),
        ("Full", ExportMode::Full),
    ] {
        assert_eq!(parse_mode(yazi), Some(kip), "{yazi}");
    }
    for kip in ExportMode::ALL {
        assert_eq!(parse_mode(mode_name(kip)), Some(kip));
    }
}

#[test]
fn yanlis_istek_geri_cevrilir() {
    for satir in [
        "",
        "--json",
        "a b",
        "a --kip",
        "a --kip yavas",
        "a -o",
        "a --hedef 5",
    ] {
        assert!(oku(satir).is_err(), "{satir}");
    }
}

#[test]
fn sure_yazimi() {
    assert_eq!(clock(59.9), "00:59");
    assert_eq!(clock(3599.0), "59:59");
    assert_eq!(clock(3600.0), "01:00:00");
    assert_eq!(elapsed_text(Duration::from_millis(1250)), "1,3 s");
    assert_eq!(elapsed_text(Duration::from_secs(60)), "01:00");
}

struct Klasor(PathBuf);

impl Klasor {
    fn yeni(ad: &str) -> Self {
        let yol =
            std::env::temp_dir().join(format!("vidshrink_teslim_{ad}_{}", std::process::id()));
        std::fs::create_dir_all(&yol).unwrap();
        Self(yol)
    }

    fn adlar(&self) -> Vec<String> {
        let mut adlar: Vec<_> = std::fs::read_dir(&self.0)
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .collect();
        adlar.sort();
        adlar
    }

    fn kaynak(&self, ad: &str) -> String {
        let yol = self.0.join(ad);
        let args = "-v error -y -f lavfi -i testsrc2=s=320x180:r=25:d=4 -f lavfi -i sine=d=4 \
                    -c:v libx264 -preset ultrafast -g 25 -pix_fmt yuv420p -c:a aac -shortest";
        let cikti = Command::new("ffmpeg")
            .args(args.split_whitespace())
            .arg(&yol)
            .output()
            .unwrap();
        assert!(cikti.status.success(), "{}", yazi(&cikti.stderr));
        yol.to_str().unwrap().to_owned()
    }

    fn proje(&self, kaynak: &str, kes: impl FnOnce(&mut EditTimeline)) -> PathBuf {
        let mut kurgu = EditTimeline::from_source(4 * TICKS_PER_SECOND).unwrap();
        kes(&mut kurgu);
        let damga = source_stamp(kaynak).unwrap();
        let proje = EditProject::from_timeline(damga, &kurgu, Vec::new()).unwrap();
        let yol = self.0.join("proje.vsproj.json");
        edit_projects::write(&yol, &proje).unwrap();
        yol
    }
}

impl Drop for Klasor {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn yazi(bayt: &[u8]) -> String {
    String::from_utf8_lossy(bayt).into_owned()
}

fn teslim(proje: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_vidshrink"))
        .args(["--dil", "tr"])
        .arg("teslim")
        .arg(proje)
        .args(args)
        .output()
        .unwrap()
}

fn sure(yol: &Path) -> f64 {
    let cikti = Command::new("ffprobe")
        .args("-v error -of csv=p=0 -show_entries format=duration".split(' '))
        .arg(yol)
        .output()
        .unwrap();
    yazi(&cikti.stdout).trim().parse().unwrap()
}

fn ortadan_kes(kurgu: &mut EditTimeline) {
    kurgu
        .delete_range(TICKS_PER_SECOND, 2 * TICKS_PER_SECOND)
        .unwrap();
}

#[test]
fn okunmayan_ve_olmayan_proje_hata_verir() {
    let k = Klasor::yeni("okunmaz");
    let yol = k.0.join("bozuk.vsproj.json");
    assert_eq!(teslim(&yol, &[]).status.code(), Some(1));
    std::fs::write(&yol, "{").unwrap();
    let cikti = teslim(&yol, &[]);
    assert_eq!(cikti.status.code(), Some(1));
    assert!(yazi(&cikti.stderr).contains("okunabilir bir düzenleyici projesi değil"));
}

#[test]
fn degisen_kaynak_ve_kaynagin_ustu_reddedilir() {
    let k = Klasor::yeni("bayat");
    let kaynak = k.0.join("a.mp4");
    std::fs::write(&kaynak, "video").unwrap();
    let metin = kaynak.to_str().unwrap();
    let proje = k.proje(metin, |_| {});
    for hedef in [metin, proje.to_str().unwrap()] {
        assert_eq!(teslim(&proje, &["-o", hedef]).status.code(), Some(64));
    }
    assert_eq!(std::fs::read(&kaynak).unwrap(), b"video");
    std::fs::write(&kaynak, "daha uzun video").unwrap();
    let cikti = teslim(&proje, &[]);
    assert_eq!(cikti.status.code(), Some(1));
    assert!(yazi(&cikti.stderr).contains("değişmiş ya da kaybolmuş"));
}

#[test]
#[ignore = "ffmpeg ister"]
fn proje_uc_kipte_teslim_edilir() {
    let k = Klasor::yeni("kipler");
    let kaynak = k.kaynak("100% kaynak ş.mp4");
    let once = std::fs::read(&kaynak).unwrap();
    let proje = k.proje(&kaynak, ortadan_kes);
    for (kip, ad) in [("hizli", "Fast"), ("akilli", "Smart"), ("tam", "Full")] {
        let hedef = k.0.join(format!("alt/{kip}.mp4"));
        let cikti = teslim(
            &proje,
            &["--kip", kip, "--json", "-o", hedef.to_str().unwrap()],
        );
        assert!(cikti.status.success(), "{kip}: {}", yazi(&cikti.stderr));
        let sonuc: Value = serde_json::from_slice(&cikti.stdout).unwrap();
        assert_eq!(sonuc["effectiveMode"], ad);
        assert_eq!(sonuc["clips"], 2);
        assert_eq!(sonuc["result"]["success"], true);
        assert!(sonuc["result"]["outputMb"].as_f64().unwrap() > 0.0);
        assert!((sure(&hedef) - 3.0).abs() < 0.15, "{kip}: {}", sure(&hedef));
    }
    assert_eq!(std::fs::read(&kaynak).unwrap(), once);
    assert_eq!(std::fs::read_dir(k.0.join("alt")).unwrap().count(), 3);
}

#[test]
#[ignore = "ffmpeg ister"]
fn varsayilan_cikti_kaynagin_yanina_yazilir() {
    let k = Klasor::yeni("yan");
    let kaynak = k.kaynak("a.mp4");
    let proje = k.proje(&kaynak, ortadan_kes);
    let cikti = teslim(&proje, &[]);
    assert!(cikti.status.success(), "{}", yazi(&cikti.stderr));
    assert_eq!(
        k.adlar(),
        ["a-duzenlenmis.mp4", "a.mp4", "proje.vsproj.json"]
    );
}

#[test]
#[ignore = "ffmpeg ister"]
fn parcalar_ayri_dosyalara_yazilir_ve_iptal_iz_birakmaz() {
    let k = Klasor::yeni("parca");
    let kaynak = k.kaynak("a.mp4");
    let proje = k.proje(&kaynak, ortadan_kes);
    let is = open_project(proje.to_str().unwrap()).unwrap();
    let (tools, cancel) = (Tools::locate(None).unwrap(), Cancel::default());
    let capabilities = Capabilities::load(&tools, &cancel).unwrap();
    let runner = Runner {
        tools: &tools,
        capabilities: &capabilities,
        cancel: &cancel,
    };
    let ayar = EditExportSettings::default();
    let istek = EditExport {
        mode: ExportMode::Full,
        ..EditExport::of(&is, &ayar)
    };
    let hedef = k.0.join("cikti.mp4");
    let planlar = runner
        .prepare_edit_segments(&istek, &hedef, &SegmentNaming::default(), |y| {
            Path::new(y).exists()
        })
        .unwrap();
    assert_eq!(planlar.len(), 2);

    let once = k.adlar();
    let mut dur = |_: &_| cancel.cancel();
    let hata = runner
        .export_edit_segments(&planlar, Some(&mut dur))
        .unwrap_err();
    assert!(hata.is_canceled(), "{hata}");
    assert_eq!(k.adlar(), once);

    let cancel = Cancel::default();
    let runner = Runner {
        cancel: &cancel,
        ..runner
    };
    let mut oranlar = Vec::new();
    let mut yaz = |p: &vidshrink_ffmpeg::command::EncodeProgress| oranlar.push(p.fraction);
    runner
        .export_edit_segments(&planlar, Some(&mut yaz))
        .unwrap();
    assert!(oranlar.is_sorted(), "{oranlar:?}");
    assert!(oranlar.last().unwrap() > &0.99);
    for (plan, beklenen) in planlar.iter().zip([1.0, 2.0]) {
        let gercek = sure(Path::new(&plan.output_path));
        assert!((gercek - beklenen).abs() < 0.1, "{gercek}");
    }
    assert_eq!(k.adlar().len(), once.len() + 2);
}

#[test]
fn slayt_projesi_ciktisi_projenin_yanina_yazilir() {
    use vidshrink_core::edit::project::EditProjectJob;
    use vidshrink_ffmpeg::edit_batch::default_output;
    let k = Klasor::yeni("slayt");
    let proje = k.0.join("slayt.vsproj.json");
    let job = |kaynak: std::path::PathBuf| EditProjectJob {
        timeline: vidshrink_core::edit::EditTimeline::from_source(10_000_000).unwrap(),
        sources: vec![kaynak.to_string_lossy().into_owned()],
        mode: vidshrink_core::edit::export::ExportMode::Smart,
        audio_track: Default::default(),
    };
    let ara =
        k.0.join("depo")
            .join(vidshrink_core::edit::still::FOLDER_NAME)
            .join("resim.mp4");
    let klasor = |job: EditProjectJob| {
        Path::new(&default_output(&job, proje.to_str().unwrap()))
            .parent()
            .unwrap()
            .to_path_buf()
    };
    assert_eq!(klasor(job(ara)), k.0);
    assert_eq!(
        klasor(job(k.0.join("tatil").join("a.mp4"))),
        k.0.join("tatil")
    );
}

#[test]
#[ignore = "ffmpeg ister"]
fn toplu_teslim_bozuk_projeyi_atlayip_surer() {
    let k = Klasor::yeni("toplu");
    let kaynak = k.kaynak("a.mp4");
    let proje = k.proje(&kaynak, |_| {});
    let bozuk = k.0.join("bozuk.vsproj.json");
    std::fs::write(&bozuk, "{").unwrap();
    let (tools, cancel) = (Tools::locate(None).unwrap(), Cancel::default());
    let capabilities = Capabilities::load(&tools, &cancel).unwrap();
    let runner = Runner {
        tools: &tools,
        capabilities: &capabilities,
        cancel: &cancel,
    };
    let mut toplu = EditBatch::default();
    toplu.add([bozuk, proje].map(|y| y.to_str().unwrap().to_owned()));
    let ozet = toplu.run(&cancel, |y| runner.deliver_project(y, None), |_| {});
    assert_eq!((ozet.done, ozet.failed, ozet.canceled), (1, 1, 0));
    let EditBatchState::Done(cikti) = toplu.items()[1].state() else {
        panic!("{:?}", toplu.items()[1]);
    };
    assert!((sure(Path::new(cikti)) - 4.0).abs() < 0.15);
}
