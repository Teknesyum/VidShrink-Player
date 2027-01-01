use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use serde_json::{Value, json};
use vidshrink_cli::{convert, parse, watch};
use vidshrink_core::media::MediaInfo;
use vidshrink_core::titles::{SourceTitle, TitleError};

fn parse_shrink(args: &[&str]) -> Result<vidshrink_cli::Request, String> {
    let all = ["kucult", "input.ts", "--hedef", "8"]
        .into_iter()
        .chain(args.iter().copied())
        .map(str::to_owned)
        .collect::<Vec<_>>();
    parse(&all)
}

fn media() -> MediaInfo {
    let title = |number, duration_seconds, width, label: &str| SourceTitle {
        number,
        duration_seconds,
        width,
        height: 360,
        stream_count: 2,
        chapter_count: 0,
        label: Some(label.into()),
        stream_indexes: vec![number - 1],
    };
    MediaInfo {
        titles: vec![
            title(1, 7.0, 480, "Kısa"),
            title(2, 25.123_456, 640, "Uzun"),
        ],
        streams: (0..2)
            .map(|index| {
                vidshrink_core::media::SourceStream::new(
                    index,
                    vidshrink_core::media::StreamKind::Video,
                    "mpeg2video",
                )
            })
            .collect(),
        ..Default::default()
    }
}

#[test]
fn baslik_secenekleri_envanteri_ve_secimi_belirler() {
    let request = parse_shrink(&[
        "--scan",
        "--json",
        "--min-duration",
        "7,5",
        "--max-duration",
        "26",
    ])
    .unwrap();
    let json: Value = serde_json::from_str(&request.titles.inventory(&media())).unwrap();
    assert_eq!(
        json,
        json!({"command":"scan","titles":[{"number":2,"durationSeconds":25.123,"width":640,"height":360,"streams":2,"chapters":0,"label":"Uzun"}]})
    );
    let request = parse_shrink(&["--tarama", "--asgari-sure", "0", "--azami-sure", "7"]).unwrap();
    assert_eq!(
        request.titles.inventory(&media()),
        "Başlıklar: 1\n  1  00:00:07  480x360  2 akış  Kısa\n"
    );

    for (flags, index) in [
        (&["--title", "2"][..], 1),
        (&["--main-feature"][..], 1),
        (&["--ana-icerik", "--azami-sure", "7"][..], 0),
        (&[][..], 0),
    ] {
        let selected = parse_shrink(flags).unwrap().titles.apply(media()).unwrap();
        assert_eq!(selected.streams.len(), 1);
        assert_eq!(selected.streams[0].index, index);
    }
    assert!(matches!(
        parse_shrink(&["--baslik", "3"])
            .unwrap()
            .titles
            .apply(media()),
        Err(TitleError::Unknown)
    ));
    assert!(matches!(
        parse_shrink(&["--asgari-sure", "26"])
            .unwrap()
            .titles
            .apply(media()),
        Err(TitleError::NoneInRange)
    ));
    for (flags, message) in [
        (
            &["--baslik", "0"][..],
            "Başlık numarası geçersiz ya da kaynakta yok",
        ),
        (
            &["--ana-icerik", "--baslik", "1"][..],
            "--baslik ile --ana-icerik birlikte verilemez",
        ),
        (
            &["--baslik", "1", "--ana-icerik"][..],
            "--baslik ile --ana-icerik birlikte verilemez",
        ),
        (
            &["--asgari-sure", "NaN"][..],
            "Asgari süre saniye cinsinden bir sayı olmalı",
        ),
        (
            &["--asgari-sure", "-1"][..],
            "Asgari süre saniye cinsinden bir sayı olmalı",
        ),
        (
            &["--azami-sure", "0"][..],
            "Azami süre sıfırdan büyük ve --asgari-sure değerinden küçük olmayan bir saniye sayısı olmalı",
        ),
        (
            &["--azami-sure", "86401"][..],
            "Azami süre sıfırdan büyük ve --asgari-sure değerinden küçük olmayan bir saniye sayısı olmalı",
        ),
        (
            &["--asgari-sure", "10", "--azami-sure", "8"][..],
            "Azami süre sıfırdan büyük ve --asgari-sure değerinden küçük olmayan bir saniye sayısı olmalı",
        ),
    ] {
        assert!(parse_shrink(flags).unwrap_err().contains(message));
    }

    let request =
        convert::parse(&["input.mp4", "--tag-title", "A film"].map(str::to_owned)).unwrap();
    assert_eq!(request.plan.title.as_deref(), Some("A film"));
    assert!(
        watch::parse(&["folder", "--scan"].map(str::to_owned))
            .unwrap_err()
            .contains("izle")
    );
}

struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Self {
        let folder = std::env::temp_dir().join(format!(
            "vidshrink-cli-support-{}-{name}",
            std::process::id()
        ));
        fs::create_dir(&folder).unwrap();
        Self(folder)
    }

    fn command(&self) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_vidshrink"));
        command
            .args(["--dil", "tr"])
            .env("VIDSHRINK_SETTINGS_PATH", self.0.join("settings.json"))
            .env("APPDATA", &self.0)
            .env("LOCALAPPDATA", &self.0)
            .env("XDG_CONFIG_HOME", &self.0)
            .env("XDG_DATA_HOME", &self.0)
            .env("HOME", &self.0);
        command
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn stdout(output: Output) -> String {
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).unwrap()
}

#[test]
fn komut_satiri_gunlugu_ayar_klasorunden_okur() {
    let folder = Folder::new("log");
    assert!(stdout(folder.command().arg("--gunluk").output().unwrap()).contains("Günlük boş"));
    let log = folder.0.join("gunluk");
    fs::create_dir(&log).unwrap();
    fs::write(log.join("vidshrink.log"), "hata /home/deneme/clip.mp4\n").unwrap();
    assert_eq!(
        stdout(folder.command().arg("--log").output().unwrap()),
        "hata clip.mp4\n"
    );
}

fn make_source(output: &Path, extra: &[&str]) {
    let result = Command::new("ffmpeg")
        .args([
            "-v",
            "error",
            "-y",
            "-f",
            "lavfi",
            "-i",
            "testsrc2=s=640x360:r=25:d=3",
        ])
        .args(extra)
        .arg(output)
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
}

#[test]
#[ignore = "ffmpeg ister"]
fn gercek_envanter_ve_kucultme_gunlugu() {
    let folder = Folder::new("real");
    let programs = folder.0.join("programs.ts");
    make_source(
        &programs,
        &[
            "-f",
            "lavfi",
            "-i",
            "testsrc2=s=320x180:r=25:d=3",
            "-map",
            "0:v",
            "-map",
            "1:v",
            "-c:v",
            "mpeg2video",
            "-program",
            "program_num=1:st=0",
            "-program",
            "program_num=2:st=1",
        ],
    );
    let run = folder
        .command()
        .arg("kucult")
        .arg(&programs)
        .args(["--hedef", "8", "--scan", "--json"])
        .output()
        .unwrap();
    let rows: Value = serde_json::from_str(&stdout(run)).unwrap();
    assert_eq!(rows["titles"].as_array().unwrap().len(), 2);
    assert_eq!(rows["titles"][0]["width"], 640);
    assert_eq!(rows["titles"][1]["width"], 320);
    assert!(!folder.0.join("programs_shrunk.mp4").exists());

    let input = folder.0.join("private test source.mp4");
    make_source(
        &input,
        &["-c:v", "libx264", "-preset", "ultrafast", "-crf", "12"],
    );
    let output = folder.0.join("output.mp4");
    let run = folder
        .command()
        .arg("kucult")
        .arg(&input)
        .args(["--hedef", "0.4", "--kodek", "h264", "--olcumsuz", "--cikti"])
        .arg(&output)
        .output()
        .unwrap();
    assert!(
        matches!(run.status.code(), Some(0..=2)),
        "{}\n{}",
        String::from_utf8_lossy(&run.stdout),
        String::from_utf8_lossy(&run.stderr)
    );
    assert!(output.exists());
    let log = stdout(folder.command().arg("--gunluk").output().unwrap());
    assert!(
        log.contains("komut: ffmpeg")
            && log.contains("cikis: 0")
            && log.contains("private test source.mp4"),
        "{log}"
    );
    assert!(!log.contains(&*folder.0.to_string_lossy()), "{log}");
}
