use std::fs;
use std::path::PathBuf;

use vidshrink_instance::window::{
    FLAG, FOLDER_NAME, WindowSession, arguments, requested, snapshot_folder, sweep, without,
};

struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Self {
        let path = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
            .join(format!("pencere-{}-{name}", std::process::id()));
        fs::create_dir_all(&path).unwrap();
        Self(path)
    }

    fn settings(&self) -> PathBuf {
        self.0.join("settings.json")
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn bayrak_taninir_cikarilir_ve_eklenir() {
    assert!(requested(&["--yeni-pencere"]));
    assert!(requested(&["a.mp4", "--new-window"]));
    assert!(!requested(&["--Yeni-Pencere", "a.mp4"]));
    let args = ["--yeni-pencere", "a.mp4", "--new-window", "b.mp4"];
    assert_eq!(
        without(args.map(str::to_owned).to_vec()),
        ["a.mp4", "b.mp4"]
    );
    assert_eq!(arguments(None), [FLAG]);
    assert_eq!(arguments(Some("  ")), [FLAG]);
    assert_eq!(arguments(Some("a.mp4")), [FLAG, "a.mp4"]);
}

#[test]
fn kopya_ayarlari_alir_kuyrugu_ve_alt_klasoru_almaz() {
    let folder = Folder::new("kopya");
    let settings = folder.settings();
    fs::write(&settings, r#"{"a":1}"#).unwrap();
    fs::write(folder.0.join("history.json"), "[]").unwrap();
    fs::write(folder.0.join("queue.json"), "[]").unwrap();
    fs::write(folder.0.join("notlar.txt"), "x").unwrap();
    fs::create_dir(folder.0.join("alt.json")).unwrap();
    let session = WindowSession::enter(&settings, 4242, &["QUEUE.JSON"], |_| true).unwrap();
    let copy = snapshot_folder(&settings, 4242);
    assert_eq!(copy, folder.0.join(FOLDER_NAME).join("4242"));
    assert_eq!(session.settings_file(), copy.join("settings.json"));
    let mut names: Vec<_> = fs::read_dir(&copy)
        .unwrap()
        .map(|e| e.unwrap().file_name())
        .collect();
    names.sort();
    assert_eq!(names, ["history.json", "settings.json"]);
    fs::write(session.settings_file(), r#"{"a":2}"#).unwrap();
    assert_eq!(fs::read_to_string(&settings).unwrap(), r#"{"a":1}"#);
    drop(session);
    assert!(!copy.exists());
    assert!(settings.exists());
}

#[test]
fn ayar_klasoru_yoksa_bos_kopya_kurulur() {
    let folder = Folder::new("bos");
    let settings = folder.0.join("yok").join("settings.json");
    let session = WindowSession::enter(&settings, 7, &[], |_| true).unwrap();
    assert!(session.settings_file().parent().unwrap().is_dir());
    assert!(!session.settings_file().exists());
}

#[test]
fn supurge_yalniz_olmus_surecin_sayisal_klasorunu_siler() {
    let folder = Folder::new("supurge");
    let root = folder.0.join(FOLDER_NAME);
    for name in ["11", "22", "33", "baska", "+44"] {
        fs::create_dir_all(root.join(name)).unwrap();
    }
    assert_eq!(sweep(&folder.settings(), 33, |id| id == 22), 1);
    assert!(!root.join("11").exists());
    for name in ["22", "33", "baska", "+44"] {
        assert!(root.join(name).exists(), "{name}");
    }
    assert_eq!(sweep(&folder.0.join("bos").join("s.json"), 1, |_| false), 0);
}
