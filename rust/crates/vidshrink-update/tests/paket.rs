use std::cell::RefCell;
use std::fs;
use std::io::{Cursor, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

use tempfile::TempDir;
use vidshrink_update::bundle::{BUNDLE_SCRIPT, Bundle, Fetched, HOST_EXECUTABLE, Wanted};
use vidshrink_update::{Progress, Source, StageError, hash_bytes};
use zip::write::SimpleFileOptions;

const RID: &str = "osx-arm64";

type Dosyalar = Vec<(&'static str, Vec<u8>)>;

struct Ortam {
    _kok: TempDir,
    yayin: PathBuf,
    paket: Bundle,
}

fn yaz(yol: &Path, veri: &[u8]) {
    fs::create_dir_all(yol.parent().unwrap()).unwrap();
    fs::write(yol, veri).unwrap();
}

fn dosyalar() -> Dosyalar {
    vec![
        (HOST_EXECUTABLE, b"yeni uygulama".to_vec()),
        (BUNDLE_SCRIPT, b"#!/bin/sh\n".to_vec()),
        ("alt/veri.bin", vec![7; 200_000]),
    ]
}

fn yayimla(klasor: &Path, surum: &str, liste: &Dosyalar, arsiv: &Dosyalar) {
    let satirlar: Vec<_> = liste
        .iter()
        .map(|(yol, veri)| {
            format!(
                r#"{{"path":"{yol}","sha256":"{}","size":{}}}"#,
                hash_bytes(veri),
                veri.len()
            )
        })
        .collect();
    let manifest = format!(
        r#"{{"version":"{surum}","rid":"{RID}","files":[{}]}}"#,
        satirlar.join(",")
    );
    let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
    for (yol, veri) in arsiv {
        zip.start_file(*yol, SimpleFileOptions::default().unix_permissions(0o755))
            .unwrap();
        zip.write_all(veri).unwrap();
    }
    let zip = zip.finish().unwrap().into_inner();
    let ad = format!("vidshrink-{RID}.zip");
    yaz(
        &klasor.join(format!("manifest-{RID}.json")),
        manifest.as_bytes(),
    );
    yaz(
        &klasor.join(format!("checksums-{RID}.txt")),
        format!("{}  {ad}\n", hash_bytes(&zip)).as_bytes(),
    );
    yaz(&klasor.join(ad), &zip);
}

fn kur() -> Ortam {
    let kok = tempfile::tempdir().unwrap();
    let uygulama = kok.path().join("Uygulamalar/VidShrink Player.app");
    let ikili = uygulama.join("Contents/MacOS").join(HOST_EXECUTABLE);
    yaz(&ikili, b"eski uygulama");
    Ortam {
        yayin: kok.path().join("yayin"),
        paket: Bundle::of(&ikili).unwrap(),
        _kok: kok,
    }
}

fn getir(ortam: &Ortam, surum: &str) -> Result<Fetched, StageError> {
    ortam.paket.fetch(
        Wanted {
            rid: RID,
            current_version: surum,
            source: &Source::Folder(ortam.yayin.clone()),
            cancel: &AtomicBool::new(false),
        },
        &mut |_| (),
    )
}

#[test]
fn yalniz_paketin_icindeki_ikili_paket_sayilir() {
    let paket = Bundle::of(Path::new("/A/VidShrink Player.app/Contents/MacOS/x")).unwrap();
    assert_eq!(paket.path(), Path::new("/A/VidShrink Player.app"));
    assert_eq!(
        paket.staged(),
        Path::new("/A/.vidshrink-update/VidShrink Player.app")
    );
    for yol in [
        "/usr/local/bin/x",
        "/A/VidShrink.app/Contents/Resources/x",
        "/A/VidShrink.app/MacOS/x",
        "/A/VidShrink/Contents/MacOS/x",
        "x",
    ] {
        assert_eq!(Bundle::of(Path::new(yol)), None, "{yol}");
    }
}

#[test]
fn tasinmis_ya_da_yazilamayan_yerde_takas_yok() {
    let ortam = kur();
    assert!(ortam.paket.can_swap());
    let ust = ortam.paket.path().parent().unwrap();
    assert_eq!(fs::read_dir(ust).unwrap().count(), 1);

    let tasinmis = ust.join("AppTranslocation/1/d/V.app/Contents/MacOS/x");
    fs::create_dir_all(tasinmis.parent().unwrap()).unwrap();
    assert!(!Bundle::of(&tasinmis).unwrap().can_swap());
    let yok = Bundle::of(Path::new("/olmayan-klasor/V.app/Contents/MacOS/x")).unwrap();
    assert!(!yok.can_swap());
}

#[test]
fn yeni_surum_paketin_yanina_iner_ve_libmpv_tasinir() {
    let ortam = kur();
    let eski = ortam.paket.path().join("Contents/MacOS");
    yaz(
        &eski.join("tools/libmpv/libmpv.2.dylib"),
        b"kurucunun libmpv",
    );
    yaz(&eski.join("tools/ortak.txt"), b"eski");
    let mut yeni = dosyalar();
    yeni.push(("tools/ortak.txt", b"yeni".to_vec()));
    yayimla(&ortam.yayin, "2.0.0", &yeni, &yeni);
    yaz(&ortam.paket.stage_folder().join("artik"), b"onceki tur");

    let adimlar = RefCell::new(Vec::new());
    let sonuc = ortam
        .paket
        .fetch(
            Wanted {
                rid: RID,
                current_version: "1.0.0",
                source: &Source::Folder(ortam.yayin.clone()),
                cancel: &AtomicBool::new(false),
            },
            &mut |adim| adimlar.borrow_mut().push(adim),
        )
        .unwrap();
    let Fetched::Payload { version, folder } = sonuc else {
        panic!("{sonuc:?}");
    };
    assert_eq!(version, "2.0.0");
    let oku = |yol: &str| fs::read(folder.join(yol)).unwrap();
    assert_eq!(oku(HOST_EXECUTABLE), b"yeni uygulama");
    assert_eq!(oku("tools/libmpv/libmpv.2.dylib"), b"kurucunun libmpv");
    assert_eq!(oku("tools/ortak.txt"), b"yeni");
    assert_eq!(oku(".update-version").trim_ascii(), b"2.0.0");
    assert_eq!(
        fs::read(eski.join(HOST_EXECUTABLE)).unwrap(),
        b"eski uygulama"
    );
    assert_eq!(fs::read_dir(ortam.paket.stage_folder()).unwrap().count(), 1);
    let adimlar = adimlar.into_inner();
    assert_eq!(adimlar.first(), Some(&Progress::Checking));
    assert_eq!(
        adimlar.last(),
        Some(&Progress::Unpacked { done: 4, total: 4 })
    );
}

#[test]
fn ayni_ya_da_eski_surum_hicbir_sey_indirmez() {
    let ortam = kur();
    yayimla(&ortam.yayin, "2.0.0", &dosyalar(), &dosyalar());
    for surum in ["2.0.0", "2.1.0"] {
        assert_eq!(
            getir(&ortam, surum).unwrap(),
            Fetched::Current("2.0.0".to_owned())
        );
    }
    assert!(!ortam.paket.stage_folder().exists());
}

#[test]
fn bozuk_yayin_reddedilir() {
    let ortam = kur();
    assert!(matches!(getir(&ortam, "1"), Err(StageError::NoManifest)));

    yayimla(&ortam.yayin, "2.0.0", &Vec::new(), &dosyalar());
    assert!(matches!(getir(&ortam, "1"), Err(StageError::EmptyManifest)));

    let mut bozuk = dosyalar();
    bozuk[2].1[0] = 8;
    yayimla(&ortam.yayin, "2.0.0", &dosyalar(), &bozuk);
    assert!(matches!(getir(&ortam, "1"), Err(StageError::FileHash(yol)) if yol == "alt/veri.bin"));

    yayimla(
        &ortam.yayin,
        "2.0.0",
        &dosyalar(),
        &dosyalar()[..2].to_vec(),
    );
    assert!(matches!(
        getir(&ortam, "1"),
        Err(StageError::MissingInPackage(yol)) if yol == "alt/veri.bin"
    ));

    let betiksiz = vec![dosyalar().remove(0)];
    yayimla(&ortam.yayin, "2.0.0", &betiksiz, &betiksiz);
    assert!(matches!(
        getir(&ortam, "1"),
        Err(StageError::MissingInPackage(yol)) if yol == BUNDLE_SCRIPT
    ));

    yayimla(&ortam.yayin, "2.0.0", &dosyalar(), &dosyalar());
    yaz(&ortam.yayin.join(format!("vidshrink-{RID}.zip")), b"baska");
    assert!(matches!(
        getir(&ortam, "1"),
        Err(StageError::PackageHash(_))
    ));
}

#[cfg(target_os = "macos")]
mod gercek {
    use std::process::Command;
    use std::time::Duration;

    use vidshrink_update::UpdateLock;
    use vidshrink_update::mac::{MacError, Prepared, commit, prepare, signature_valid};
    use vidshrink_update::store::load_health;

    use super::*;

    #[test]
    fn paket_uretilir_imzalanir_ve_yer_degistirir() {
        let betik = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../macos-app-bundle.sh");
        let yeni = vec![
            (
                HOST_EXECUTABLE,
                fs::read(std::env::current_exe().unwrap()).unwrap(),
            ),
            (BUNDLE_SCRIPT, fs::read(betik).unwrap()),
        ];
        let ortam = kur();
        let eski = ortam.paket.path().join("Contents/MacOS");
        yaz(&eski.join("tools/libmpv/libmpv.2.dylib"), &yeni[0].1);
        yayimla(&ortam.yayin, "2.0.0", &yeni, &yeni);
        let ayar = tempfile::tempdir().unwrap();
        let saglik = ayar.path().join("saglik.json");
        let kilit = UpdateLock::take(ayar.path(), Duration::ZERO)
            .unwrap()
            .unwrap();
        let kaynak = Source::Folder(ortam.yayin.clone());
        let vazgec = AtomicBool::new(false);
        let istek = Wanted {
            rid: RID,
            current_version: "1.0.0",
            source: &kaynak,
            cancel: &vazgec,
        };
        let hazirla = || prepare(&kilit, &ortam.paket, istek, &saglik, &mut |_| ());

        assert!(matches!(
            commit(&kilit, &ortam.paket, &saglik),
            Err(MacError::NotStaged)
        ));
        assert_eq!(load_health(&saglik).failures, 1);

        assert_eq!(hazirla().unwrap(), Prepared::Ready("2.0.0".to_owned()));
        let hazir = ortam.paket.staged();
        yaz(&hazir.join("Contents/Info.plist"), b"bozuldu");
        assert!(matches!(
            commit(&kilit, &ortam.paket, &saglik),
            Err(MacError::Signature)
        ));
        assert!(!ortam.paket.stage_folder().exists());
        assert_eq!(
            fs::read(eski.join(HOST_EXECUTABLE)).unwrap(),
            b"eski uygulama"
        );

        assert_eq!(hazirla().unwrap(), Prepared::Ready("2.0.0".to_owned()));
        commit(&kilit, &ortam.paket, &saglik).unwrap();
        assert!(signature_valid(ortam.paket.path()).unwrap());
        let ikili = eski.join(HOST_EXECUTABLE);
        assert!(
            Command::new(&ikili)
                .arg("--list")
                .output()
                .unwrap()
                .status
                .success()
        );
        assert!(eski.join("tools/libmpv/libmpv.2.dylib").is_file());
        assert_eq!(
            fs::read(hazir.join("Contents/MacOS").join(HOST_EXECUTABLE)).unwrap(),
            b"eski uygulama"
        );
        assert_eq!(load_health(&saglik).failures, 0);
        ortam.paket.discard().unwrap();
        assert_eq!(Bundle::of(&ikili), Some(ortam.paket.clone()));
    }
}
