use std::fs;
use std::io::Read;
use std::path::PathBuf;

use vidshrink_core::update::Moment;
use vidshrink_update::applied_notice::{APPLIED_MARKER, AppliedUpdateNotice};
use vidshrink_update::manual_check::{FetchError, Status, check, manifest_url};
use vidshrink_update::{store, support};

struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Self {
        let folder =
            std::env::temp_dir().join(format!("vidshrink-support-{}-{name}", std::process::id()));
        fs::create_dir(&folder).unwrap();
        Self(folder)
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn answer(name: &str) -> vidshrink_core::json::Json {
    include_str!("../../vidshrink-core/tests/veri/destek.jsonl")
        .lines()
        .map(|line| vidshrink_core::json::Json::parse(line).unwrap())
        .find(|row| row.get("ad").and_then(|v| v.as_str()) == Some(name))
        .unwrap()
        .get("sonuc")
        .unwrap()
        .clone()
}

#[test]
fn csharp_bildirim_dosyasiyla_uyumlu() {
    let folder = Folder::new("notice");
    let path = folder.0.join(APPLIED_MARKER);
    AppliedUpdateNotice::write(&folder.0, "0.0.3").unwrap();
    let hex: String = fs::read(&path)
        .unwrap()
        .iter()
        .map(|byte| format!("{byte:02X}"))
        .collect();
    assert_eq!(Some(hex.as_str()), answer("bildirim-bayt").as_str());
    let mut notice = AppliedUpdateNotice::new(&folder.0);
    assert!(!notice.is_pending());
    assert!(notice.load());
    assert_eq!(notice.version(), answer("bildirim").as_str());
    notice.shown();
    assert_eq!(
        !path.exists(),
        answer("bildirim-silindi").as_bool().unwrap()
    );

    fs::write(&path, "\u{feff} 0.0.4\r\n").unwrap();
    assert!(notice.load());
    assert_eq!(notice.version(), Some("0.0.4"));
    AppliedUpdateNotice::write(&folder.0, "0.0.5").unwrap();
    notice.shown();
    assert!(notice.load());
    assert_eq!(notice.version(), Some("0.0.5"));
    fs::write(&path, " \r\n").unwrap();
    assert!(!AppliedUpdateNotice::new(&folder.0).load());
}

#[test]
fn csharp_elle_denetim_sonuclari_ve_saglik() {
    let folder = Folder::new("check");
    let path = folder.0.join("health.json");
    let time = Moment::parse("2026-12-31T10:12:34+03:00").unwrap();
    for (name, content) in [
        ("denetim-yok", None),
        ("denetim-yeni", Some(r#"{"version":"0.0.4","files":[]}"#)),
        ("denetim-guncel", Some(r#"{"version":"0.0.3","files":[]}"#)),
        ("denetim-bozuk", Some("{bozuk")),
    ] {
        let result = check(
            || Ok(content.map(str::to_owned)),
            "0.0.3",
            Some(&path),
            time,
        )
        .unwrap();
        let code = match result.status {
            Status::Current => "Guncel",
            Status::NewVersion => "YeniSurum",
            Status::Failed => "Dustu",
        };
        let health = store::load_health(&path);
        let row = answer(name);
        let field = |name| row.get(name).and_then(|v| v.as_str());
        assert_eq!(Some(code), field("durum"));
        assert_eq!(result.version.as_deref(), field("surum"));
        assert_eq!(result.reason.as_deref(), field("sebep"));
        assert_eq!(
            Some(health.failures),
            row.get("failures").and_then(|v| v.as_i32())
        );
        assert_eq!(Some(health.last_error.as_str()), field("lastError"));
        assert_eq!(result.time, time);
    }
    let result = check(
        || Err(FetchError::Failed("IOException: bağlantı".into())),
        "0.0.3",
        Some(&path),
        time,
    )
    .unwrap();
    assert_eq!(result.status, Status::Failed);
    assert_eq!(store::load_health(&path).failures, 2);
    let before = fs::read(&path).unwrap();
    assert!(matches!(
        check(|| Err(FetchError::Canceled), "0.0.3", Some(&path), time),
        Err(FetchError::Canceled)
    ));
    assert_eq!(fs::read(&path).unwrap(), before);
    assert!(manifest_url("win-x64").ends_with("/latest/download/manifest-win-x64.json"));
}

#[test]
fn paket_yalniz_sistem_ve_mevcut_gunlukleri_alir() {
    let folder = Folder::new("zip");
    let target = folder.0.join("destek.zip");
    support::write_package(&target, &folder.0, "sistem\n").unwrap();
    let zip = zip::ZipArchive::new(fs::File::open(&target).unwrap()).unwrap();
    assert_eq!(zip.len(), 1);
    drop(zip);
    fs::write(folder.0.join("vidshrink.log"), "yeni\n").unwrap();
    fs::write(folder.0.join("vidshrink.1.log"), "x".repeat(1024 * 1024)).unwrap();
    fs::write(folder.0.join("recorder-last.log"), "excluded").unwrap();
    support::write_package(&target, &folder.0, "sistem\n").unwrap();
    let mut zip = zip::ZipArchive::new(fs::File::open(&target).unwrap()).unwrap();
    let expected = answer("paket");
    let entries = expected.items().unwrap();
    assert_eq!(zip.len(), entries.len());
    for (index, expected) in entries.iter().enumerate() {
        let entry = zip.by_index(index).unwrap();
        assert_eq!(
            Some(entry.name().unwrap().as_ref()),
            expected.get("name").and_then(|v| v.as_str())
        );
        assert_eq!(
            Some(entry.size() as i32),
            expected.get("length").and_then(|v| v.as_i32())
        );
    }
    drop(zip);
    fs::write(
        folder.0.join("vidshrink.log"),
        r#"hata: "C:\Users\Özel Kullanıcı\source.mkv""#,
    )
    .unwrap();
    support::write_package(
        &target,
        &folder.0,
        "log: ~/gunluk/vidshrink.log\nerror: /home/test/secret.mp4\n",
    )
    .unwrap();
    let mut zip = zip::ZipArchive::new(fs::File::open(&target).unwrap()).unwrap();
    let mut text = String::new();
    zip.by_name("sistem.txt")
        .unwrap()
        .read_to_string(&mut text)
        .unwrap();
    zip.by_name("vidshrink.log")
        .unwrap()
        .read_to_string(&mut text)
        .unwrap();
    assert!(
        !text.contains("Özel Kullanıcı") && !text.contains("/home/test") && !text.contains(r"C:\")
    );
    assert!(
        text.contains("~/gunluk/vidshrink.log")
            && text.contains("secret.mp4")
            && text.contains("source.mkv")
    );
}
