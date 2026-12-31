use serde_json::{Value, json};
use vidshrink_core::diagnostics::{self, reduce_paths};
use vidshrink_core::engine::retry::check_output;
use vidshrink_core::shrink_request::{ShrinkRequest, check, resolve, shell_arguments};
use vidshrink_core::support::{self, SystemInfo};
use vidshrink_core::update::{Health, Moment};

const VERSION: &str = " V0.0.3-beta+build ";
const OS: &str = "Windows & Türkçe (X64)";
const HOME: &str = r"C:\Users\Deneme";
const LOG: &str = r"C:\Users\Deneme\AppData\gunluk\vidshrink.log";
const FILE: &str = "media title.mp4";

#[test]
fn csharp_destek_ve_istek() {
    let time = Moment::parse("2026-12-31T10:12:34+03:00").unwrap();
    let earlier = Moment::parse("2026-12-30T10:12:34+03:00").unwrap();
    let hidden = support::hide_home(LOG, HOME, true);
    let base = Health::succeeded(earlier);
    let health = (0..3).fold(base, |health, _| {
        health.failed(time, r"açılmadı C:\Users\Deneme\manifest.json")
    });
    let summary = |health| {
        support::system_info(&SystemInfo {
            version: VERSION,
            os: OS,
            rid: "win-x64",
            runtime: ".NET 8.0.0",
            culture: "tr-TR",
            log_path: &hidden,
            health,
        })
    };
    let request = ShrinkRequest {
        target_megabytes: 8,
        path: FILE.into(),
    };
    let args = |input: &[&str]| {
        let input = input.iter().map(|s| (*s).into()).collect::<Vec<_>>();
        match resolve(&input, &[8, 25], |p| p == FILE) {
            Ok(request) => json!(shell_arguments(&request)),
            Err(problem) => json!(format!("{problem:?}")),
        }
    };
    let tail = (0..17)
        .map(|i| format!("hata {i}: /home/deneme/clip.mp4"))
        .collect::<Vec<_>>();
    let record_args = ["-i".into(), "desktop".into(), LOG.into()];
    let recording = diagnostics::RecordingDiagnostic {
        timestamp: "2026-12-31 10:12:34 +03:00",
        app_version: "0.0.3",
        platform: "Windows",
        target: "Screen",
        capture: "gdigrab",
        fallback: "None",
        outputs: &[],
        target_output: None,
        window_clipped: false,
        hdr_capture: false,
        hdr_static: None,
        hdr_to_sdr: false,
        tonemap: None,
        tonemap_missing: false,
        hdr_lost: false,
        hdr_on_gdigrab: false,
        container: "mkv",
        encoder: "libx264",
        pixel_format: "yuv420p",
        color_space: None,
        color_range: None,
        fps: 25,
        args: Some(&record_args),
        error: None,
    };
    let failed_recording = diagnostics::RecordingDiagnostic {
        args: None,
        error: Some(r"açılmadı C:\Users\Deneme\clip.mkv"),
        ..recording
    };
    let rows = [
        ("surum-notu", json!(support::release_notes(VERSION))),
        (
            "hata-adresi",
            json!(support::issue_url(VERSION, OS, &hidden)),
        ),
        ("paket-adi", json!(support::package_name(time))),
        ("gizli-yol", json!(hidden)),
        (
            "komsu-yol",
            json!(support::hide_home(r"C:\Users\Deneme2\clip.mp4", HOME, true)),
        ),
        ("bos-ev", json!(support::hide_home(LOG, "", true))),
        (
            "yol-indirge",
            json!(reduce_paths(
                r"C:\Users\Deneme\girdi.mp4 /home/deneme/out.mkv \\sunucu\share\clip.mov -map 0:v:0"
            )),
        ),
        (
            "gunluk-blok",
            json!(diagnostics::block(
                "2026-12-31 10:12:34 +03:00",
                r"ffmpeg -i C:\Users\Deneme\girdi.mp4",
                "0.0.3",
                "8.0",
                1,
                1.25,
                &tail
            )),
        ),
        ("sistem", json!(summary(&health))),
        ("sistem-bos", json!(summary(&Health::default()))),
        (
            "istek-ayrik",
            args(&[
                "--other",
                "--kucult",
                "  +8 ",
                "media",
                "title.mp4",
                "--other",
            ]),
        ),
        (
            "istek-tirnak",
            args(&["--kucult", "25", "\"media title.mp4\""]),
        ),
        ("istek-hedefsiz", args(&["--kucult"])),
        ("istek-harf", args(&["--kucult", "eight"])),
        ("istek-sifir", args(&["--kucult", "0"])),
        ("istek-listede-yok", args(&["--kucult", "16"])),
        ("istek-dosya-yok", args(&["--kucult", "8", "absent.mp4"])),
        (
            "istek-kontrol",
            json!(
                check(&request, &[8, 25], |_| true)
                    .err()
                    .map(|p| format!("{p:?}"))
            ),
        ),
        (
            "istek-kontrol-yok",
            json!(
                check(&request, &[8, 25], |_| false)
                    .err()
                    .map(|p| format!("{p:?}"))
            ),
        ),
        ("kayit", json!(diagnostics::recording_text(&recording))),
        (
            "kayit-hata",
            json!(diagnostics::recording_text(&failed_recording)),
        ),
    ];
    let expected = include_str!("veri/destek.jsonl")
        .lines()
        .map(|line| serde_json::from_str::<Value>(line).unwrap());
    let expected = expected
        .map(|row| (row["ad"].as_str().unwrap().to_owned(), row["sonuc"].clone()))
        .collect::<std::collections::BTreeMap<_, _>>();
    for (name, actual) in &rows {
        assert_eq!(&expected[*name], actual, "{name}");
    }
    assert_eq!(
        include_str!("veri/destek.jsonl").lines().count(),
        rows.len() + 9
    );
}

#[test]
fn gunlukte_tam_yol_ve_kullanici_adi_yok() {
    let command = diagnostics::command_line(
        "ffmpeg",
        &[
            "-i".into(),
            r"C:\Users\Özel Kullanıcı\Video Folder\my clip.mp4".into(),
            "/home/secret person/Movies/final output.mp4".into(),
        ],
    );
    let error =
        r#"error: '\\server\share\Personal Folder\private.mp4' C:\Users\Özel Kullanıcı\a.mov"#;
    let block = diagnostics::block("time", &command, "0.0.3", "8.0", 1, 0.0, &[error.into()]);
    for private in [
        "Özel Kullanıcı",
        "secret person",
        "Video Folder",
        "Personal Folder",
        r"C:\",
        "/home/",
        "server",
    ] {
        assert!(!block.contains(private), "{private}: {block}");
    }
    for name in ["my clip.mp4", "final output.mp4", "private.mp4", "a.mov"] {
        assert!(block.contains(name), "{block}");
    }
}

#[test]
fn mevcut_sure_dogrulamasi_kisa_ve_okunamayan_ciktiyi_ayirir() {
    for (expected, read, bad) in [
        (100.0, Some(95.0), false),
        (100.0, Some(94.999), true),
        (5.0, Some(4.0), false),
        (5.0, Some(3.999), true),
        (0.0, Some(0.1), false),
        (0.0, Some(0.0), true),
        (12.0, Some(f64::NAN), true),
        (12.0, None, true),
    ] {
        assert_eq!(check_output(expected, read).is_some(), bad);
    }
}
