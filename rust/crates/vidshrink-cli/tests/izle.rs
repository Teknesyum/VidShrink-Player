use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use vidshrink_cli::watch::parse;

fn words(line: &str) -> Vec<String> {
    line.split_whitespace().map(str::to_owned).collect()
}

struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Self {
        let path =
            std::env::temp_dir().join(format!("vidshrink_cli_izle_{name}_{}", std::process::id()));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(path.join("gelen")).unwrap();
        Self(path)
    }

    fn watch(&self, rest: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_vidshrink"))
            .args(["--dil", "tr"])
            .current_dir(&self.0)
            .env("VIDSHRINK_SETTINGS_PATH", self.0.join("ayar/settings.json"))
            .args([
                "izle",
                "gelen",
                "--bir-kez",
                "--aralik",
                "0.1",
                "--hedef",
                "1",
            ])
            .args(rest)
            .output()
            .unwrap()
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn errors(run: &Output) -> String {
    String::from_utf8_lossy(&run.stderr).into_owned()
}

#[test]
fn izle_istegi_okunur() {
    let request = parse(&words(
        "gelen --cikti giden --hedef 10 --hizli --aralik 1,5 --bir-kez",
    ))
    .unwrap();
    assert_eq!(request.folder, Path::new("gelen"));
    assert_eq!(request.output, Path::new("giden"));
    assert_eq!((request.interval_ticks, request.once), (15_000_000, true));
    assert_eq!(
        (request.shrink.target_mb, request.shrink.output),
        (Some(10.0), None)
    );
    let plain = parse(&words("gelen -o giden --target 10")).unwrap();
    assert_eq!((plain.interval_ticks, plain.once), (20_000_000, false));
    for (line, reason) in [
        ("--cikti giden --hedef 10", "klasör verilmedi"),
        ("gelen --hedef 10", "çıktı klasörü"),
        ("gelen --cikti giden", "--hedef"),
        ("gelen --cikti giden --hedef 10 --aralik 0", "aralık"),
        ("gelen --cikti giden --hedef 10 --aralik nan", "aralık"),
        ("gelen --cikti giden --hedef 10 --aralik 86401", "aralık"),
        ("gelen --cikti giden --hedef 10 --kirp", "--kirp"),
    ] {
        let error = parse(&words(line)).unwrap_err();
        assert!(error.contains(reason), "{line}: {error}");
    }
    let shrink = words("kucult a.mp4 --hedef 10 --bir-kez");
    assert!(vidshrink_cli::parse(&shrink).is_err());
}

#[test]
fn klasor_sorunlari_ayri_kodla_biter() {
    let folder = Folder::new("kod");
    assert_eq!(
        folder.watch(&["--cikti", "gelen/."]).status.code(),
        Some(64)
    );
    let empty = folder.watch(&["--cikti", "giden"]);
    assert_eq!(empty.status.code(), Some(0), "{}", errors(&empty));
    assert!(folder.0.join("giden").is_dir());
    fs::remove_dir_all(folder.0.join("gelen")).unwrap();
    let missing = folder.watch(&["--cikti", "giden"]);
    assert_eq!(missing.status.code(), Some(1));
    assert!(errors(&missing).contains("izlenecek klasör yok"));
}

#[test]
#[ignore = "ffmpeg ister"]
fn klasordeki_video_kucultulur_bozuk_olan_not_edilir() {
    let folder = Folder::new("gercek");
    let made = Command::new("ffmpeg")
        .args(["-v", "error", "-y", "-f", "lavfi", "-i"])
        .arg("testsrc2=s=640x360:r=30:d=8,noise=alls=20:allf=t")
        .args(["-c:v", "libx264", "-preset", "ultrafast", "-crf", "18"])
        .arg(folder.0.join("gelen/tatil.mp4"))
        .status()
        .expect("ffmpeg PATH'te olmalı");
    assert!(made.success());
    fs::write(folder.0.join("gelen/bozuk.mp4"), "video değil").unwrap();
    let options = ["--cikti", "giden", "--kodek", "h264", "--olcumsuz"];

    let run = folder.watch(&options);
    let text = errors(&run);
    assert_eq!(run.status.code(), Some(4), "{text}");
    assert!(text.contains("başarısız, not edildi: bozuk.mp4"), "{text}");
    let output = folder.0.join("giden/tatil_shrunk.mp4");
    let bytes = fs::metadata(&output).unwrap().len();
    assert!(bytes <= 1024 * 1024, "{bytes} bayt\n{text}");
    let state = fs::read_to_string(folder.0.join("gelen/.vidshrink-izle.json")).unwrap();
    assert!(
        state.contains("\"output\": \"tatil_shrunk.mp4\""),
        "{state}"
    );

    fs::remove_file(folder.0.join("gelen/bozuk.mp4")).unwrap();
    let again = folder.watch(&options);
    assert_eq!(again.status.code(), Some(0), "{}", errors(&again));
    assert!(!errors(&again).contains("küçültülüyor"));
}
