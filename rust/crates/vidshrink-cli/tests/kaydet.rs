use std::path::PathBuf;
use std::time::Duration;

use vidshrink_cli::record::{
    CliRecordRequest, RecordMachine, RecordSettings, Recorded, parse, plan, result_json,
};
use vidshrink_core::naming::NameDate;
use vidshrink_recorder::{HostPlatform, RecorderContainer, RecorderTargetKind, TICKS_PER_SECOND};

fn args(text: &[&str]) -> Vec<String> {
    text.iter().map(|t| (*t).to_owned()).collect()
}

fn machine(platform: HostPlatform) -> RecordMachine {
    RecordMachine {
        platform,
        audio: Vec::new(),
        cameras: Vec::new(),
        encoders: Vec::new(),
        cores: 8,
        videos: Some(PathBuf::from("videolar")),
    }
}

fn date() -> NameDate {
    NameDate {
        year: 2027,
        month: 1,
        day: 2,
        hour: 3,
        minute: 4,
        second: 5,
    }
}

#[test]
fn secenekler_okunur() {
    let request = parse(&args(&[
        "--sure",
        "1:30",
        "-o",
        "a.mkv",
        "--ayarlar",
        "b.json",
        "--json",
    ]))
    .unwrap();
    assert_eq!(
        request,
        CliRecordRequest {
            seconds: Some(90.0),
            output: Some("a.mkv".into()),
            settings: Some("b.json".into()),
            json: true,
        }
    );
}

#[test]
fn yanlis_secenekler_reddedilir() {
    for wrong in [
        &["--sure", "0"][..],
        &["--sure", "86401"],
        &["--sure", "abc"],
        &["--sure"],
        &["-o", "a.webm"],
        &["--yok"],
        &["girdi.mp4"],
    ] {
        assert!(parse(&args(wrong)).is_err(), "{wrong:?}");
    }
    assert!(parse(&args(&["--sure", "86400"])).is_ok());
}

#[test]
fn bozuk_ayar_dosyasi_varsayilana_duser() {
    for text in ["", "[]", "{", r#"{"fps":"60","codec":"libx265"}"#] {
        let saved = RecordSettings::from_json(text);
        assert_eq!((saved.fps, saved.codec.as_str()), (30, "libx264"), "{text}");
    }
    let saved = RecordSettings::from_json(r#"{"fps":null,"codec":"libx265"}"#);
    assert_eq!((saved.fps, saved.codec.as_str()), (30, "libx265"));
}

#[test]
fn eski_ayar_alanlari_tasinir() {
    let saved = RecordSettings::from_json(
        r#"{"containerChoice":"mkv","autoMode":false,"webcamCorner":"topleft","webcamX":0.5,
            "webcamSize":9,"deviceMode":"1280x720@30","hdrToSdr":false,
            "privacyMasks":[{"x":1,"y":2,"width":3,"height":4},{"x":1,"y":2,"width":0,"height":4}]}"#,
    );
    assert_eq!(saved.container, RecorderContainer::Mp4);
    assert!(saved.manual && saved.hdr_to_sdr);
    let place = saved.webcam_placement;
    assert_eq!((place.x, place.y, place.size), (0.5, 0.0, 0.2));
    assert_eq!(
        saved.device_mode.map(|m| (m.width, m.height)),
        Some((1280, 720))
    );
    assert_eq!(saved.privacy_masks.len(), 1);
    let saved = RecordSettings::from_json(
        r#"{"containerFormat":"mkv","manualMode":false,"autoMode":false,"hdrToSdrDefaultOn":true,"hdrToSdr":false}"#,
    );
    assert_eq!(saved.container, RecorderContainer::Mkv);
    assert!(!saved.manual && !saved.hdr_to_sdr);
}

#[test]
fn komut_satiri_kabi_ve_sureyi_ezer() {
    let saved = RecordSettings::from_json(
        r#"{"manualMode":true,"maxDurationSeconds":60,"audioCodec":"libopus","containerFormat":"mkv"}"#,
    );
    let own = plan(
        &CliRecordRequest::default(),
        &saved,
        &machine(HostPlatform::Windows),
        date(),
    )
    .unwrap();
    assert_eq!(own.request.max_duration_ticks, Some(60 * TICKS_PER_SECOND));
    assert_eq!(own.request.audio_codec, "libopus");
    assert!(own.output.is_absolute());
    assert_eq!(own.output.extension().unwrap(), "mkv");
    assert!(own.output.parent().unwrap().ends_with("videolar/VidShrink"));

    let cli = CliRecordRequest {
        seconds: Some(2.5),
        output: Some("x.mov".into()),
        ..CliRecordRequest::default()
    };
    let given = plan(&cli, &saved, &machine(HostPlatform::Windows), date()).unwrap();
    assert_eq!(given.request.container, RecorderContainer::Mov);
    assert_eq!(given.request.max_duration_ticks, Some(25_000_000));
    assert_eq!(given.request.audio_codec, "aac");
    assert!(given.output.ends_with("x.mov"));
}

#[test]
fn otomatik_kip_sure_ve_boyut_sinirini_tasir() {
    let saved = RecordSettings::from_json(r#"{"targetSeconds":30,"targetMegabytes":50}"#);
    let plan = plan(
        &CliRecordRequest::default(),
        &saved,
        &machine(HostPlatform::Windows),
        date(),
    )
    .unwrap();
    assert_eq!(plan.request.max_duration_ticks, Some(30 * TICKS_PER_SECOND));
    assert_eq!(plan.request.max_megabytes, Some(50.0));
}

#[test]
fn bulunmayan_aygit_not_dusurur_pencere_hedefi_windows_ister() {
    let saved = RecordSettings::from_json(r#"{"microphoneName":"Mikrofon","webcamName":"Kamera"}"#);
    let silent = plan(
        &CliRecordRequest::default(),
        &saved,
        &machine(HostPlatform::Windows),
        date(),
    )
    .unwrap();
    assert_eq!(silent.notes.len(), 2);
    assert!(silent.request.audio.is_none() && silent.request.webcam.is_none());

    let saved = RecordSettings::from_json(r#"{"target":"window","windowTitle":"Not Defteri"}"#);
    assert_eq!(saved.target, RecorderTargetKind::Window);
    assert!(
        plan(
            &CliRecordRequest::default(),
            &saved,
            &machine(HostPlatform::Linux),
            date()
        )
        .is_err()
    );
    assert!(
        plan(
            &CliRecordRequest::default(),
            &saved,
            &machine(HostPlatform::Windows),
            date()
        )
        .is_ok()
    );
}

#[test]
fn json_sonucu_basariyi_ve_hatayi_ayirir() {
    let plan = plan(
        &CliRecordRequest::default(),
        &RecordSettings::default(),
        &machine(HostPlatform::Windows),
        date(),
    )
    .unwrap();
    let read = |recorded: Option<&Recorded>| -> serde_json::Value {
        serde_json::from_str(&result_json(&plan, recorded, Duration::from_millis(1250))).unwrap()
    };
    let good = read(Some(&Recorded {
        files: vec!["a.mp4".into(), "b.mp4".into()],
        partial: true,
        output_mb: 1.23456,
    }));
    assert_eq!(good["command"], "kaydet");
    assert_eq!(good["output"], "a.mp4");
    assert_eq!(good["target"], "Screen");
    assert_eq!(good["files"].as_array().unwrap().len(), 2);
    assert_eq!(good["result"]["partial"], true);
    assert_eq!(good["result"]["outputMb"], 1.235);
    let bad = read(None);
    assert_eq!(bad["result"]["exitCode"], 1);
    assert_eq!(bad["result"]["success"], false);
    assert!(bad["result"]["outputMb"].is_null());
}
