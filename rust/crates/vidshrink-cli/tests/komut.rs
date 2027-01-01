use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use vidshrink_cli::{Codec, CropMode, carried_output, parse, parse_size, unique_output};
use vidshrink_core::engine::strategy::SpeedMode;
use vidshrink_core::engine::streams::OutputContainer;

fn words(line: &str) -> Vec<String> {
    line.split_whitespace().map(str::to_owned).collect()
}

#[test]
fn boyut_birimleri() {
    assert_eq!(parse_size("25"), Some(25.0));
    assert_eq!(parse_size("25 MB"), Some(25.0));
    assert_eq!(parse_size("8m"), Some(8.0));
    assert_eq!(parse_size("1,5GB"), Some(1536.0));
    for bad in ["0", "-3", "abc", "", "inf"] {
        assert_eq!(parse_size(bad), None, "{bad}");
    }
}

#[test]
fn istek_iki_dilde_okunur() {
    let request = parse(&words("kucult a.mp4 --hedef 10 --kodek hevc --cikti b.mkv")).unwrap();
    assert_eq!(
        request,
        parse(&words("shrink a.mp4 --target 10MB --codec x265 -o b.mkv")).unwrap()
    );
    assert_eq!(request.codec, Codec::Hevc);
    let options = request.plan_options();
    assert_eq!(options.locked_codec.as_deref(), Some("libx265"));
    assert_eq!(options.delivered_container, Some(OutputContainer::Mkv));
}

#[test]
fn olcum_ve_kirpma_secenekleri() {
    let yalin = parse(&words("kucult a.mp4 --hedef 10")).unwrap();
    assert!(yalin.measure);
    assert_eq!((yalin.speed, yalin.crop), (SpeedMode::Quality, None));
    let request = parse(&words(
        "kucult a.mp4 --hedef 10 --hizli --olcumsuz --kirpma-kipi temkinli --kirp",
    ))
    .unwrap();
    assert!(!request.measure);
    assert_eq!(request.crop, Some(CropMode::Conservative));
    assert_eq!(request.plan_options().speed_mode, SpeedMode::Fast);
    assert!(parse(&words("kucult a.mp4 --hedef 10 --kirpma-kipi elle")).is_err());
}

#[test]
fn eksik_ya_da_yanlis_istek_reddedilir() {
    for line in [
        "",
        "donustur a.mp4 --hedef 10",
        "kucult --hedef 10",
        "kucult a.mp4",
        "kucult a.mp4 --hedef",
        "kucult a.mp4 --hedef 10 --cikti b.avi",
        "kucult a.mp4 --hedef 10 --kodek mpeg2",
        "kucult a.mp4 b.mp4 --hedef 10",
        "kucult a.mp4 --hedef 10 --olmayan 20",
    ] {
        assert!(parse(&words(line)).is_err(), "{line}");
    }
}

#[test]
fn cikti_adi_kimseyi_ezmez() {
    let name = |input: &str, taken: &[&str]| {
        unique_output(Path::new(input), "_shrunk", "mp4", |p| {
            taken.iter().any(|t| p == Path::new(t))
        })
    };
    assert_eq!(name("a.mkv", &[]), Path::new("a_shrunk.mp4"));
    assert_eq!(
        name("a.mkv", &["a_shrunk.mp4"]),
        Path::new("a_shrunk_2.mp4")
    );
    assert_eq!(name("a_Shrunk.mp4", &[]), Path::new("a_shrunk.mp4"));
    assert_eq!(name("a_shrunk.mp4", &[]), Path::new("a_shrunk_2.mp4"));
    assert_eq!(name("çğış.mp4", &[]), Path::new("çğış_shrunk.mp4"));
}

#[test]
fn webm_tasiyamadigi_kodegi_adlandirmaz() {
    let output = Path::new("b.webm");
    assert_eq!(
        carried_output(output, OutputContainer::Mp4),
        Path::new("b.mp4")
    );
    assert_eq!(carried_output(output, OutputContainer::WebM), output);
}

struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Self {
        let path =
            std::env::temp_dir().join(format!("vidshrink_cli_{name}_{}", std::process::id()));
        std::fs::create_dir_all(&path).unwrap();
        Self(path)
    }

    fn files(&self) -> Vec<String> {
        let mut names: Vec<_> = std::fs::read_dir(&self.0)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        names
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn source(folder: &Folder) -> PathBuf {
    let path = folder.0.join("kaynak dosya.mp4");
    let made = Command::new("ffmpeg")
        .args(["-v", "error", "-y", "-f", "lavfi", "-i"])
        .arg("testsrc2=s=640x360:r=30:d=8,noise=alls=20:allf=t")
        .args(["-f", "lavfi", "-i", "sine=d=8", "-c:v", "libx264"])
        .args([
            "-preset",
            "ultrafast",
            "-crf",
            "18",
            "-c:a",
            "aac",
            "-shortest",
        ])
        .arg(&path)
        .status()
        .expect("ffmpeg PATH'te olmalı");
    assert!(made.success());
    path
}

fn shrink(input: &Path, rest: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_vidshrink"))
        .args(["--dil", "tr"])
        .arg("kucult")
        .arg(input)
        .args(rest)
        .output()
        .unwrap()
}

#[test]
#[ignore = "ffmpeg ister"]
fn gercek_dosya_hedef_banda_girer() {
    let folder = Folder::new("bant");
    let input = source(&folder);
    let before = std::fs::read(&input).unwrap();
    assert!(
        before.len() > 2 * 1024 * 1024,
        "kaynak hedeften büyük olmalı"
    );
    let run = shrink(&input, &["--hedef", "1", "--kodek", "h264"]);
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&run.stdout),
        String::from_utf8_lossy(&run.stderr)
    );
    assert_eq!(run.status.code(), Some(0), "{text}");
    let output = folder.0.join("kaynak dosya_shrunk.mp4");
    let bytes = std::fs::metadata(&output).unwrap().len();
    assert!(bytes <= 1024 * 1024, "{bytes} bayt\n{text}");
    assert!(bytes >= 900 * 1024, "{bytes} bayt\n{text}");
    assert_eq!(std::fs::read(&input).unwrap(), before);
    assert_eq!(
        folder.files(),
        ["kaynak dosya.mp4", "kaynak dosya_shrunk.mp4"]
    );
}

#[test]
#[ignore = "ffmpeg ister"]
fn kaynagin_ustune_yazmaz() {
    let folder = Folder::new("ust");
    let input = source(&folder);
    let before = std::fs::read(&input).unwrap();
    let run = shrink(
        &input,
        &["--hedef", "1", "--cikti", input.to_str().unwrap()],
    );
    assert_eq!(run.status.code(), Some(64));
    assert_eq!(std::fs::read(&input).unwrap(), before);
}
