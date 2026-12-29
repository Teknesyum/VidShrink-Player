use std::fs;
use std::path::PathBuf;
use std::time::Duration;

use vidshrink_core::edit::lut::LutCube;
use vidshrink_ffmpeg::attempts::EncodeError;
use vidshrink_ffmpeg::command::EncodeProgress;
use vidshrink_ffmpeg::edit_assets::{
    lut_for_mix, memory_budget_bytes, prepare_fonts, source_stamp,
};
use vidshrink_ffmpeg::edit_batch::{
    EditBatch, EditBatchState, EditBatchSummary, EditDeliveryError,
};
use vidshrink_ffmpeg::edit_export::{EditExportError, segment_progress};
use vidshrink_ffmpeg::tools::Cancel;

struct Klasor(PathBuf);

impl Klasor {
    fn yeni(ad: &str) -> Self {
        let ad = format!("vidshrink_varlik_{ad}_{}", std::process::id());
        let yol = std::env::temp_dir().join(ad);
        fs::create_dir_all(&yol).unwrap();
        Self(yol)
    }
}

impl Drop for Klasor {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn metinler<const N: usize>(yollar: [&str; N]) -> [String; N] {
    yollar.map(str::to_owned)
}

fn iptal() -> EditDeliveryError {
    EditExportError::Encode(EncodeError::Canceled).into()
}

#[test]
fn toplu_teslim_sirayla_yurur_ve_hatayi_gecer() {
    let mut toplu = EditBatch::default();
    assert_eq!(toplu.add(metinler(["a", "b", "a", "c"])).len(), 3);
    assert!(toplu.add(metinler(["b"])).is_empty());
    let mut degisim = Vec::new();
    let ozet = toplu.run(
        &Cancel::default(),
        |yol| match yol {
            "b" => Err(EditDeliveryError::Empty(yol.to_owned())),
            _ => Ok(format!("{yol}.mp4")),
        },
        |oge| degisim.push(oge.path().to_owned()),
    );
    assert_eq!(
        ozet,
        EditBatchSummary {
            done: 2,
            failed: 1,
            canceled: 0
        }
    );
    assert_eq!(degisim, ["a", "a", "b", "b", "c", "c"]);
    assert!(matches!(toplu.items()[2].state(), EditBatchState::Done(y) if y == "c.mp4"));
    let tekrar = toplu.run(&Cancel::default(), |_| panic!("bitmiş iş"), |_| {});
    assert_eq!(tekrar, ozet);
}

#[test]
fn iptal_kalan_isleri_de_iptal_eder() {
    let mut toplu = EditBatch::default();
    toplu.add(metinler(["a", "b", "c"]));
    let cancel = Cancel::default();
    let ozet = toplu.run(
        &cancel,
        |yol| {
            if yol == "a" {
                return Ok(String::new());
            }
            cancel.cancel();
            Err(iptal())
        },
        |_| {},
    );
    assert_eq!((ozet.done, ozet.failed, ozet.canceled), (1, 0, 2));
}

#[test]
fn parca_ilerlemesi_butune_oranlanir() {
    let ic = |fraction| EncodeProgress {
        fraction,
        elapsed: Duration::ZERO,
        remaining: None,
        output_mb: 3.0,
        stage: "export".into(),
    };
    let on = Duration::from_secs(10);
    let yari = segment_progress(&ic(0.5), 0.25, 0.5, on);
    assert_eq!((yari.fraction, yari.remaining), (0.5, Some(on)));
    assert_eq!((yari.elapsed, yari.output_mb), (on, 3.0));
    assert_eq!(segment_progress(&ic(0.0), 0.0, 0.5, on).remaining, None);
    let son = segment_progress(&ic(7.0), 0.5, 0.5, on);
    assert_eq!((son.fraction, son.remaining), (1.0, Some(Duration::ZERO)));
}

#[test]
fn damga_dosyayla_degisir() {
    let k = Klasor::yeni("damga");
    let yol = k.0.join("a.mp4");
    let metin = yol.to_str().unwrap();
    assert!(source_stamp(metin).is_none());
    assert!(source_stamp(k.0.to_str().unwrap()).is_none());
    fs::write(&yol, "abc").unwrap();
    let damga = source_stamp(metin).unwrap();
    assert_eq!((damga.path.as_str(), damga.size), (metin, 3));
    let yil = damga.modified_utc_ticks / (365 * 864_000_000_000);
    assert!((2025..2200).contains(&yil), "{yil}");
}

#[test]
fn lut_karisimi_bir_kez_yazilir() {
    let k = Klasor::yeni("lut");
    let yol = k.0.join("a.cube");
    let metin = yol.to_str().unwrap();
    let onbellek = k.0.join("lut");
    assert_eq!(lut_for_mix(&onbellek, metin, 100).as_deref(), Some(metin));
    assert_eq!(lut_for_mix(&onbellek, metin, 50), None);
    fs::write(&yol, "bozuk").unwrap();
    assert_eq!(lut_for_mix(&onbellek, metin, 50), None);
    let kup = "LUT_3D_SIZE 2\n".to_owned() + &"1 1 1\n".repeat(8);
    fs::write(&yol, &kup).unwrap();
    let yari = lut_for_mix(&onbellek, metin, 50).unwrap();
    assert_eq!(lut_for_mix(&onbellek, metin, 50).unwrap(), yari);
    assert_ne!(lut_for_mix(&onbellek, metin, 25).unwrap(), yari);
    let beklenen = LutCube::parse(&kup).unwrap().blended(50).to_text();
    assert_eq!(fs::read_to_string(yari).unwrap(), beklenen);
    assert_eq!(fs::read_dir(onbellek).unwrap().count(), 2);
}

#[test]
fn bellek_siniri_makineden_okunur() {
    assert!(memory_budget_bytes() > 256 << 20);
}

#[test]
fn yazi_tipi_yalniz_kurulu_olandan_kopyalanir() {
    let k = Klasor::yeni("yazitipi");
    let yok = prepare_fonts(&k.0, &metinler(["Boyle Bir Yazi Tipi Yok"])).unwrap();
    assert_eq!(yok, None);
    if cfg!(windows) {
        let arial = metinler(["Arial"]);
        let klasor = prepare_fonts(&k.0, &arial).unwrap().unwrap();
        assert!(fs::read_dir(&klasor).unwrap().count() > 0);
        assert_eq!(prepare_fonts(&k.0, &arial).unwrap(), Some(klasor));
    }
}
