use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use vidshrink_cli::convert::{Moment, parse, parse_range, sequence_folder};
use vidshrink_core::engine::conversion::{ConversionPlan, ConversionQualityMode};
use vidshrink_core::engine::ticks::Ticks;
use vidshrink_ffmpeg::attempts::EncodeError;
use vidshrink_ffmpeg::capabilities::Capabilities;
use vidshrink_ffmpeg::command::EncodeProgress;
use vidshrink_ffmpeg::probe_media;
use vidshrink_ffmpeg::runner::Runner;
use vidshrink_ffmpeg::tools::{Cancel, Tools};

fn plan(line: &str) -> ConversionPlan {
    let words: Vec<_> = line.split_whitespace().map(str::to_owned).collect();
    parse(&words).unwrap_or_else(|e| panic!("{line}: {e}")).plan
}

fn refused(line: &str) -> String {
    let words: Vec<_> = line.split_whitespace().map(str::to_owned).collect();
    parse(&words)
        .err()
        .unwrap_or_else(|| panic!("{line} kabul edildi"))
}

#[test]
fn varsayilan_secim() {
    let plan = plan("a.avi");
    assert_eq!(plan, ConversionPlan::default());
    assert_eq!(
        (plan.container.as_str(), plan.video_codec.as_str()),
        ("mp4", "libx264")
    );
}

#[test]
fn kap_ciktidan_okunur() {
    assert_eq!(plan("a.avi -o b.webm").container, "webm");
    assert_eq!(plan("a.avi -o b.AIF").container, "aiff");
    assert_eq!(plan("a.avi --kap MKV -o b.mkv").container, "mkv");
    assert_eq!(plan("a.avi --kap png -o kareler").container, "png");
    assert_eq!(plan("a.avi --onar").container, "mkv");
    refused("a.avi -o b.png");
    refused("a.avi -o b.xyz");
    refused("a.avi --kap mkv -o b.mp4");
    refused("a.avi --kap xyz");
}

#[test]
fn kodek_ve_kalite() {
    let p = plan("a.avi --kap mov --kodek prores --ses-kodek pcm");
    assert_eq!(p.video_codec, "prores_ks");
    assert_eq!(p.video_profile.as_deref(), Some("standard"));
    assert_eq!(p.audio_codec.as_deref(), Some("pcm_s16le"));
    assert_eq!(plan("a.avi --kodek h265 --crf 30").crf, 30);
    let p = plan("a.avi --bit-hizi 900");
    assert_eq!(
        (p.quality_mode, p.video_bitrate_k),
        (ConversionQualityMode::Bitrate, 900)
    );
    assert_eq!(plan("a.avi --ses-kodek yok").audio_codec, None);
    assert_eq!(
        plan("a.avi --kap mp3").audio_codec.as_deref(),
        Some("libmp3lame")
    );
    let p = plan("a.avi --onar");
    assert_eq!(
        (p.video_codec.as_str(), p.audio_codec.as_deref()),
        ("copy", Some("copy"))
    );
    assert_eq!(plan("a.avi --onar --kodek vp9").video_codec, "libvpx-vp9");
    assert_eq!(plan("a.avi --kodek av1 --crf 55").crf, 55);
    for bad in [
        "a.avi --crf 60",
        "a.avi --crf 20.5",
        "a.avi --crf 20 --bit-hizi 900",
        "a.avi --bit-hizi 49",
        "a.avi --bit-hizi +900",
        "a.avi --kodek xyz",
        "a.avi --ses-bit-hizi 7",
    ] {
        refused(bad);
    }
}

#[test]
fn boyut_ve_kare_hizi() {
    let size = |line: &str| {
        let p = plan(line);
        (p.width, p.height)
    };
    assert_eq!(size("a --cozunurluk 720"), (None, Some(720)));
    assert_eq!(size("a --cozunurluk 1280X720"), (Some(1280), Some(720)));
    assert_eq!(size("a --cozunurluk kaynak"), (None, None));
    assert_eq!(plan("a --kare-hizi 29,97").fps, Some(29.97));
    assert_eq!(plan("a --kare-hizi source").fps, None);
    for bad in [
        "a --cozunurluk 15",
        "a --cozunurluk 99999x720",
        "a --cozunurluk 1x2x3",
        "a --kare-hizi 0.5",
        "a --kare-hizi 241",
    ] {
        refused(bad);
    }
}

#[test]
fn aralik() {
    let s = Moment::Seconds;
    assert_eq!(parse_range("10-25"), Some((s(10.0), Some(s(25.0)))));
    assert_eq!(
        parse_range("1:05-1:02:03,5"),
        Some((s(65.0), Some(s(3723.5))))
    );
    assert_eq!(parse_range("10-"), Some((s(10.0), None)));
    assert_eq!(
        parse_range("100f-250f"),
        Some((Moment::Frame(100), Some(Moment::Frame(250))))
    );
    for bad in [
        "10",
        "-10",
        "25-10",
        "10-10",
        "1:60-2:00",
        "5f-5f",
        "1-2-3",
        "a-b",
        "nan-5",
    ] {
        assert_eq!(parse_range(bad), None, "{bad}");
    }
}

#[test]
fn bolum_ve_ek_arguman() {
    let words = [
        "a.avi",
        "--bolum-ekle",
        "1:30=İkinci bölüm",
        "--ek-arguman",
        "-tune film",
    ];
    let p = parse(&words.map(str::to_owned)).unwrap().plan;
    let chapters = p.chapters.unwrap();
    assert_eq!(chapters[0].start, Ticks::from_seconds(90.0));
    assert_eq!(chapters[0].title, "İkinci bölüm");
    assert_eq!(p.extra_args, ["-tune", "film"]);
    assert_eq!(plan("a.avi --bolumsuz").chapters, Some(Vec::new()));
    refused("a.avi --bolumsuz --bolum-ekle 5=x");
    refused("a.avi --kap webm --bolum-ekle 5=x");
    refused("a.avi --bolum-ekle x=5");
    assert!(refused("a.avi --ek-arguman -y").contains("-y"));
    refused("a.avi --yok-boyle");
    refused("a.avi b.avi");
    refused("--onar");
    refused("a.avi --kap");
}

#[test]
fn kare_klasoru_bos_ad_secer() {
    let taken = |p: &Path| p.ends_with("a_frames") || p.ends_with("a_frames_2");
    assert_eq!(
        sequence_folder(Path::new("k/a.mp4"), taken),
        Path::new("k/a_frames_3")
    );
}

struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Self {
        let path =
            std::env::temp_dir().join(format!("vidshrink_donustur_{name}_{}", std::process::id()));
        std::fs::create_dir_all(&path).unwrap();
        Self(path)
    }

    fn files(&self) -> Vec<String> {
        names(&self.0)
    }
}

fn names(folder: &Path) -> Vec<String> {
    let mut names: Vec<_> = std::fs::read_dir(folder)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn ffmpeg(args: &[&str], output: &Path) {
    let made = Command::new("ffmpeg")
        .args(["-v", "error", "-y"])
        .args(args)
        .arg(output)
        .output()
        .unwrap();
    assert!(
        made.status.success(),
        "{}",
        String::from_utf8_lossy(&made.stderr)
    );
}

fn source(folder: &Folder) -> PathBuf {
    let path = folder.0.join("100% kaynak.mp4");
    let args = "-f lavfi -i testsrc2=s=320x180:r=25:d=4 -f lavfi -i sine=d=4 \
                -c:v libx264 -preset ultrafast -c:a aac -shortest";
    ffmpeg(&args.split_whitespace().collect::<Vec<_>>(), &path);
    path
}

fn convert(input: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_vidshrink"))
        .args(["--dil", "tr"])
        .arg("donustur")
        .arg(input)
        .args(args)
        .output()
        .unwrap()
}

fn succeeds(input: &Path, args: &[&str]) {
    let run = convert(input, args);
    assert_eq!(
        run.status.code(),
        Some(0),
        "{args:?}: {}",
        String::from_utf8_lossy(&run.stderr)
    );
}

fn ffprobe(path: &Path, entries: &str) -> String {
    let run = Command::new("ffprobe")
        .args(["-v", "error", "-of", "csv=p=0", "-show_entries", entries])
        .arg(path)
        .output()
        .unwrap();
    String::from_utf8_lossy(&run.stdout).trim().to_owned()
}

#[test]
#[ignore = "ffmpeg ister"]
fn kesit_boyut_bolum_ve_etiket() {
    let folder = Folder::new("kesit");
    let input = source(&folder);
    let before = std::fs::read(&input).unwrap();
    succeeds(
        &input,
        &[
            "--kes",
            "25f-75f",
            "--cozunurluk",
            "90",
            "--bolum-ekle",
            "2=Orta",
            "--etiket-baslik",
            "Ad",
            "--bit-hizi",
            "200",
        ],
    );
    let output = folder.0.join("100% kaynak_converted.mp4");
    let seconds: f64 = ffprobe(&output, "format=duration").parse().unwrap();
    assert!((seconds - 2.0).abs() < 0.1, "{seconds}");
    assert!(ffprobe(&output, "stream=width,height").contains("160,90"));
    assert_eq!(ffprobe(&output, "format_tags=title"), "Ad");
    assert!(ffprobe(&output, "chapter_tags=title").contains("Orta"));
    assert_eq!(std::fs::read(&input).unwrap(), before);
    assert_eq!(
        folder.files(),
        ["100% kaynak.mp4", "100% kaynak_converted.mp4"]
    );
    assert_eq!(
        convert(&input, &["-o", input.to_str().unwrap()])
            .status
            .code(),
        Some(64)
    );
    assert_eq!(std::fs::read(&input).unwrap(), before);
}

#[test]
#[ignore = "ffmpeg ister"]
fn kaplar_ve_kare_dizisi() {
    let folder = Folder::new("kaplar%05d");
    let input = source(&folder);
    succeeds(&input, &["--kap", "gif", "--kare-hizi", "10"]);
    succeeds(&input, &["--kap", "mp3"]);
    succeeds(
        &input,
        &["--kap", "mkv", "--kodek", "copy", "--ses-kodek", "copy"],
    );
    succeeds(&input, &["--kap", "png", "--kes", "0-1"]);
    let codec = |name: &str| ffprobe(&folder.0.join(name), "stream=codec_name");
    assert_eq!(codec("100% kaynak_converted.gif"), "gif");
    assert_eq!(codec("100% kaynak_converted.mp3"), "mp3");
    assert_eq!(codec("100% kaynak_converted.mkv").lines().count(), 2);
    let frames = names(&folder.0.join("100% kaynak_frames"));
    assert_eq!(frames.len(), 25, "{frames:?}");
    assert_eq!(frames[0], "100% kaynak_frames_00001.png");
    assert_eq!(folder.files().len(), 5, "{:?}", folder.files());
}

#[test]
#[ignore = "ffmpeg ister"]
fn gif_hedefe_iner() {
    let folder = Folder::new("gif");
    let input = folder.0.join("a.gif");
    ffmpeg(
        &["-f", "lavfi", "-i", "testsrc2=s=320x180:r=25:d=3"],
        &input,
    );
    let output = folder.0.join("b.gif");
    let source_bytes = std::fs::metadata(&input).unwrap().len();
    let target = source_bytes / 3;
    let plan = ConversionPlan {
        container: "gif".into(),
        target_bytes: Some(target.try_into().unwrap()),
        ..ConversionPlan::default()
    };
    let bytes = run(&input, &plan, &output, &Cancel::default(), &mut |_| {}).unwrap();
    assert!(bytes <= target, "{bytes} > {target}");
    assert_eq!(std::fs::metadata(&output).unwrap().len(), bytes);
    assert_eq!(folder.files(), ["a.gif", "b.gif"]);
}

#[test]
#[ignore = "ffmpeg ister"]
fn iptal_ve_hata_iz_birakmaz() {
    let folder = Folder::new("iptal");
    let input = source(&folder);
    let output = folder.0.join("b.mp4");
    std::fs::write(&output, "eski").unwrap();
    for container in ["mp4", "png", "gif"] {
        let target = if container == "png" {
            folder.0.join("kareler")
        } else {
            output.clone()
        };
        let plan = ConversionPlan {
            container: container.into(),
            ..ConversionPlan::default()
        };
        let cancel = Cancel::default();
        let stop = cancel.clone();
        let result = run(&input, &plan, &target, &cancel, &mut |_| stop.cancel());
        assert!(matches!(result, Err(EncodeError::Canceled)), "{container}");
        assert_eq!(std::fs::read(&output).unwrap(), b"eski", "{container}");
        assert_eq!(folder.files(), ["100% kaynak.mp4", "b.mp4"], "{container}");
    }
    let broken = ConversionPlan {
        extra_args: vec!["-boyle-secenek-yok".into(), "1".into()],
        ..ConversionPlan::default()
    };
    assert!(run(&input, &broken, &output, &Cancel::default(), &mut |_| {}).is_err());
    assert_eq!(std::fs::read(&output).unwrap(), b"eski");
    assert_eq!(folder.files(), ["100% kaynak.mp4", "b.mp4"]);
}

fn run(
    input: &Path,
    plan: &ConversionPlan,
    output: &Path,
    cancel: &Cancel,
    progress: &mut dyn FnMut(&EncodeProgress),
) -> Result<u64, EncodeError> {
    let tools = Tools::locate(None).unwrap();
    let free = Cancel::default();
    let capabilities = Capabilities::load(&tools, &free).unwrap();
    let info = probe_media(&tools, input, false, &free).unwrap();
    Runner {
        tools: &tools,
        capabilities: &capabilities,
        cancel,
    }
    .convert(&info, plan, output, Some(progress))
}

#[test]
#[ignore = "ffmpeg ister"]
fn json_sonucu_ve_hatasi() {
    let folder = Folder::new("json");
    let input = source(&folder);
    let read = |args: &[&str], code: i32| -> serde_json::Value {
        let run = convert(&input, args);
        assert_eq!(run.status.code(), Some(code), "{args:?}");
        serde_json::from_slice(&run.stdout).unwrap()
    };
    let done = read(&["--json", "--kap", "mkv", "--ses-kodek", "yok"], 0);
    let output = folder.0.join("100% kaynak_converted.mkv");
    assert_eq!(done["command"], "donustur");
    assert_eq!(done["output"], output.to_str().unwrap());
    assert_eq!(done["container"], "mkv");
    assert!(done["audioCodec"].is_null());
    assert_eq!(done["result"]["success"], true);
    assert!(done["result"]["outputMb"].as_f64().unwrap() > 0.0);
    let arguments = done["arguments"].as_array().unwrap();
    assert_eq!(arguments.last().unwrap(), output.to_str().unwrap());

    let frames = read(&["--json", "--kap", "png", "--kes", "0-0.2"], 0);
    let pattern = frames["arguments"].as_array().unwrap().last().unwrap();
    assert!(
        pattern
            .as_str()
            .unwrap()
            .ends_with("100%% kaynak_frames_%05d.png"),
        "{pattern}"
    );

    let failed = read(&["--json", "--ek-arguman", "-boyle-secenek-yok 1"], 1);
    assert_eq!(failed["result"]["exitCode"], 1);
    assert_eq!(failed["result"]["success"], false);
    assert!(failed["result"]["outputMb"].is_null());
}
