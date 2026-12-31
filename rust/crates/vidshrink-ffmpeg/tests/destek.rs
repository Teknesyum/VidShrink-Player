use std::fs::{self, File, FileTimes};
use std::path::PathBuf;
use std::time::{Duration, UNIX_EPOCH};

use serde_json::Value;
use vidshrink_core::diagnostics::{LOG_BACKUP, LOG_FILE, RECORDER_LOG, ROTATE_AT};
use vidshrink_ffmpeg::diagnostic_log;
use vidshrink_ffmpeg::source_dates::copy_source_dates;

struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Self {
        let folder =
            std::env::temp_dir().join(format!("vidshrink-log-{}-{name}", std::process::id()));
        fs::create_dir(&folder).unwrap();
        Self(folder)
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn kaynak_tarihi_csharp_ile_ayni() {
    let folder = Folder::new("dates");
    let source = folder.0.join("source.mp4");
    let output = folder.0.join("output.mp4");
    fs::write(&source, "source").unwrap();
    fs::write(&output, "output").unwrap();
    let file = File::options().write(true).open(&source).unwrap();
    let modified = UNIX_EPOCH + Duration::from_secs(1_700_000_000);
    let times = FileTimes::new().set_modified(modified);
    #[cfg(windows)]
    let times = {
        use std::os::windows::fs::FileTimesExt;
        times.set_created(modified - Duration::from_secs(86400))
    };
    file.set_times(times).unwrap();
    drop(file);

    let expected = include_str!("../../vidshrink-core/tests/veri/destek.jsonl")
        .lines()
        .map(|line| serde_json::from_str::<Value>(line).unwrap())
        .find(|row| row["ad"] == "cikti-tarihi")
        .unwrap();
    let expected = &expected["sonuc"];
    assert_eq!(
        copy_source_dates(&source, &output).is_ok(),
        expected["tasindi"]
    );
    let info = fs::metadata(&output).unwrap();
    assert_eq!(info.modified().unwrap() == modified, expected["degistirme"]);
    #[cfg(windows)]
    assert_eq!(
        info.created().unwrap() == modified - Duration::from_secs(86400),
        expected["olusturma"]
    );
    assert_eq!(
        copy_source_dates(&source, &folder.0.join("absent")).is_ok(),
        expected["eksikHedef"]
    );
    assert!(copy_source_dates(&folder.0.join("absent"), &output).is_err());
    assert_eq!(fs::read_to_string(&output).unwrap(), "output");
}

#[test]
fn gunluk_esikte_doner_ve_son_kayit_ustu_yazilir() {
    let folder = Folder::new("log");
    assert!(diagnostic_log::read(&folder.0).is_empty());
    diagnostic_log::append(&folder.0, &"x".repeat(ROTATE_AT as usize - 1)).unwrap();
    diagnostic_log::append(&folder.0, "x").unwrap();
    assert!(!folder.0.join(LOG_BACKUP).exists());
    diagnostic_log::append(&folder.0, "/home/deneme/girdi.mov\n").unwrap();
    assert_eq!(
        fs::metadata(folder.0.join(LOG_BACKUP)).unwrap().len(),
        ROTATE_AT
    );
    assert_eq!(
        fs::read_to_string(folder.0.join(LOG_FILE)).unwrap(),
        "girdi.mov\n"
    );
    fs::write(folder.0.join(LOG_FILE), "y".repeat(ROTATE_AT as usize)).unwrap();
    diagnostic_log::append(&folder.0, "last\n").unwrap();
    assert_eq!(fs::read(folder.0.join(LOG_BACKUP)).unwrap()[0], b'y');

    let path = diagnostic_log::write_recording(&folder.0, "previous").unwrap();
    assert_eq!(path, folder.0.join(RECORDER_LOG));
    diagnostic_log::write_recording(&folder.0, r#"error: "C:\Users\Özel Kullanıcı\clip.mkv""#)
        .unwrap();
    let text = fs::read_to_string(path).unwrap();
    assert_eq!(text, r#"error: "clip.mkv""#);
}

#[test]
#[ignore = "ffmpeg ister"]
fn gercek_teslim_tarihi_yalniz_secenek_acikken_korur() {
    use std::process::Command;
    use vidshrink_core::engine::calculator;
    use vidshrink_core::engine::options::PlanOptions;
    use vidshrink_core::engine::plan::EncodeMode;
    use vidshrink_ffmpeg::attempts::EncodeJob;
    use vidshrink_ffmpeg::capabilities::Capabilities;
    use vidshrink_ffmpeg::runner::{RunOptions, Runner};
    use vidshrink_ffmpeg::tools::{Cancel, Tools};

    let folder = Folder::new("real-dates");
    let tools = Tools::locate(None).unwrap();
    let cancel = Cancel::default();
    let source = folder.0.join("synthetic.mp4");
    let run = Command::new(&tools.ffmpeg)
        .args([
            "-v",
            "error",
            "-f",
            "lavfi",
            "-i",
            "testsrc2=s=320x180:r=25:d=2",
            "-c:v",
            "libx264",
            "-preset",
            "ultrafast",
        ])
        .arg(&source)
        .output()
        .unwrap();
    assert!(
        run.status.success(),
        "{}",
        String::from_utf8_lossy(&run.stderr)
    );
    let modified = UNIX_EPOCH + Duration::from_secs(1_700_000_000);
    File::options()
        .write(true)
        .open(&source)
        .unwrap()
        .set_times(FileTimes::new().set_modified(modified))
        .unwrap();

    let info = vidshrink_ffmpeg::probe_media(&tools, &source, false, &cancel).unwrap();
    let capabilities = Capabilities::load(&tools, &cancel).unwrap();
    let options = PlanOptions {
        locked_codec: Some("libx264".into()),
        locked_mode: Some(EncodeMode::Crf),
        locked_crf: Some(23.0),
        locked_preset: Some("ultrafast".into()),
        ..PlanOptions::default()
    };
    let plan = calculator::build(&info, &options, None, Some(&capabilities))
        .unwrap()
        .plan;
    assert_ne!(plan.mode, EncodeMode::PassThrough);
    let runner = Runner {
        tools: &tools,
        cancel: &cancel,
        capabilities: &capabilities,
    };
    for (name, keep_source_dates) in [("kept.mp4", true), ("new.mp4", false)] {
        let output = folder.0.join(name);
        let job = EncodeJob {
            info: &info,
            output: &output,
            target_mb: options.target_mb,
            fill_policy: options.fill_policy,
            scene_seconds: None,
        };
        let delivery = runner
            .encode_with_options(
                &job,
                plan.clone(),
                None,
                None,
                RunOptions {
                    keep_source_dates,
                    log_folder: Some(&folder.0),
                },
            )
            .unwrap();
        assert!(delivery.result.success, "{:?}", delivery.result.error);
        assert_eq!(
            fs::metadata(output).unwrap().modified().unwrap() == modified,
            keep_source_dates
        );
    }
    assert!(diagnostic_log::read(&folder.0).contains("cikis: 0"));
}
