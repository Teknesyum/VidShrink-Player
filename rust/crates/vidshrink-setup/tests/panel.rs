#![cfg(windows)]

use std::path::PathBuf;
use std::sync::Arc;
use std::{env, fs, process};

use vidshrink_core::setup::{ClassesRoot, InstallState, Texts};
use vidshrink_setup::panel::{CreateHost, Work, rehearse};
use vidshrink_setup::{Options, SetupError};

const SCRATCH: &str = r"C:\Gecici\vidshrink-prova-0a1b2c3d";

fn options() -> Options {
    Options {
        install_root: r"C:\Gercek\Programs\VidShrink Player".into(),
        local_app_data: r"C:\Gercek".into(),
        work_root: PathBuf::from(r"C:\Gecici\is"),
        classes: ClassesRoot::new(r"Software\Classes"),
        language: "tr".into(),
        skip_shortcuts: false,
        no_launch: false,
        shortcut_folder: Some(r"C:\Gercek\Masaustu".into()),
        asset_source: None,
        tag: Some("v1.2.3".into()),
        download_ffmpeg: true,
        offline_tools: None,
        offline_rid: None,
        pins: None,
        register_uninstall: true,
        add_to_path: true,
        remove_settings: true,
        settings_folder: None,
    }
}

#[test]
fn prova_gercek_kuruluma_dokunmaz() {
    let real = options();
    let trial = rehearse(real.clone(), SCRATCH);
    assert_eq!(trial.local_app_data, SCRATCH);
    assert_eq!(
        trial.install_root,
        format!(r"{SCRATCH}\Programs\VidShrink Player")
    );
    assert_ne!(
        format!("{:?}", trial.classes),
        format!("{:?}", real.classes)
    );
    assert!(trial.skip_shortcuts && trial.no_launch);
    assert!(trial.shortcut_folder.is_none());
    assert!(!trial.register_uninstall && !trial.add_to_path && !trial.remove_settings);
    assert_eq!((trial.tag, trial.language), (real.tag, real.language));
}

fn failing(name: &str, create: Arc<CreateHost>) -> (Vec<String>, String) {
    let folder = env::temp_dir().join(format!("vidshrink-panel-{name}-{}", process::id()));
    fs::create_dir_all(&folder).unwrap();
    let path = folder.join("kurulum.log");
    let texts = Texts::resolve("tr", "tr");
    let work = Work::new(&path);
    work.start(options(), create, texts).join().unwrap();
    work.step(90, 95, "gec kalan adim");
    let end = work.advance(16.0);
    assert_eq!(end.state, InstallState::Failed);
    assert!(work.launch_target().is_none());
    let reason = texts.with("setup.panel.failed", &[&name]);
    assert_eq!(end.step, reason);
    let written = fs::read_to_string(&path).unwrap();
    fs::remove_dir_all(&folder).unwrap();
    assert_eq!(written, end.lines.join("\r\n") + "\r\n");
    assert!(end.lines[end.lines.len() - 2].ends_with(&reason));
    assert!(end.lines[end.lines.len() - 1].ends_with(&path.display().to_string()));
    (end.lines, reason)
}

#[test]
fn dusen_kurulum_nedeni_ve_gunlugu_yazar() {
    let (lines, _) = failing(
        "ag yok",
        Arc::new(|log, step| {
            log("hazirlaniyor");
            step(10, 20, "hazirlik");
            Err(SetupError::Message("ag yok".into()))
        }),
    );
    assert_eq!(lines.len(), 3);
    assert_eq!(&lines[0][8..], "  hazirlaniyor");
}

#[test]
fn panik_paneli_calisir_halde_birakmaz() {
    let (lines, _) = failing("beklenmedik", Arc::new(|_, _| panic!("beklenmedik")));
    assert_eq!(lines.len(), 2);
}
