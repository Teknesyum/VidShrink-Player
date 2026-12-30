use serde_json::Value;
use vidshrink_recorder::devices::{
    parse_av_foundation, parse_direct_show, parse_direct_show_modes, parse_pulse, with_loopback,
};

fn assert_list(expected: &Value, actual: &vidshrink_recorder::devices::CaptureDeviceList) {
    assert_eq!(expected["loaded"], actual.loaded);
    assert_eq!(expected["backend"], serde_json::json!(actual.backend));
    assert_eq!(expected["video"], serde_json::json!(actual.video));
    let expected_audio = expected["audio"].as_array().unwrap();
    assert_eq!(expected_audio.len(), actual.audio.len());
    for (expected, actual) in expected_audio.iter().zip(&actual.audio) {
        let mut expected = expected.clone();
        let reference = expected
            .as_object_mut()
            .unwrap()
            .remove("reference")
            .unwrap();
        assert_eq!(reference, actual.reference());
        assert_eq!(expected, serde_json::to_value(actual).unwrap());
    }
}

#[test]
fn aygit_cevap_anahtari() {
    let mut count = 0;
    for raw in include_str!("veri/kaydedici-aygit.jsonl").lines() {
        let row: Value = serde_json::from_str(raw).unwrap();
        let text = row["metin"].as_str().unwrap();
        let expected = &row["sonuc"];
        match row["tur"].as_str().unwrap() {
            "dshow" => {
                let list = parse_direct_show(text);
                assert_list(expected, &list);
                assert_list(&row["loopback"], &with_loopback(list));
            }
            "avfoundation" => assert_list(expected, &parse_av_foundation(text)),
            "pulse" => assert_list(expected, &parse_pulse(text)),
            "mod" => {
                let modes = parse_direct_show_modes(text);
                let expected = expected.as_array().unwrap();
                assert_eq!(expected.len(), modes.len(), "{}", row["ad"]);
                for (expected, actual) in expected.iter().zip(modes) {
                    assert_eq!(expected["width"], actual.width);
                    assert_eq!(expected["height"], actual.height);
                    assert_eq!(expected["fps"].as_f64(), Some(actual.fps));
                }
            }
            kind => panic!("Unknown capture parser {kind}"),
        }
        count += 1;
    }
    assert!(count > 0);
}

#[test]
fn device_discovery_caches_lists_and_modes_until_invalidated() {
    use vidshrink_recorder::{
        HostPlatform,
        devices::{CaptureDevices, PROBE_TIMEOUT, ProbeProgram, ProbeStream},
    };

    let mut devices = CaptureDevices::default();
    let fallback = devices.list(HostPlatform::Windows, |probe| {
        assert_eq!(probe.timeout, PROBE_TIMEOUT);
        assert_eq!(probe.program, ProbeProgram::Ffmpeg);
        assert_eq!(probe.stream, ProbeStream::Stderr);
        assert!(probe.arguments.contains(&"-list_devices"));
        None
    });
    assert!(!fallback.loaded);
    assert_eq!(fallback.audio.len(), 1);
    assert!(
        !devices
            .list(HostPlatform::Windows, |_| panic!("retry cooled down"))
            .loaded
    );

    devices.invalidate();
    let list = devices.list(HostPlatform::Windows, |_| Some("\"Kamera\" (video)".into()));
    assert!(list.loaded);
    assert_eq!(list.video, ["Kamera"]);
    assert!(
        devices
            .list(HostPlatform::Windows, |_| panic!("successful list cached"))
            .loaded
    );

    let modes = devices.modes_of(HostPlatform::Windows, "Kamera", |probe| {
        assert!(probe.arguments.contains(&"video=Kamera"));
        Some("DirectShow video device options\nmin s=640x480 fps=15 max s=640x480 fps=30".into())
    });
    assert_eq!(modes.len(), 1);
    assert_eq!(
        devices
            .modes_of(HostPlatform::Windows, "KAMERA", |_| panic!("mode cached"))
            .len(),
        1
    );
    devices.invalidate();
    assert!(
        devices
            .modes_of(HostPlatform::Windows, "Kamera", |_| None)
            .is_empty()
    );
}

#[cfg(windows)]
#[test]
#[ignore = "requires ffmpeg, ffprobe and local capture devices"]
fn live_probe_lists_direct_show_devices() -> std::io::Result<()> {
    use vidshrink_ffmpeg::tools::{Cancel, Tools};
    use vidshrink_recorder::{HostPlatform, devices::CaptureDevices, ffmpeg::FfmpegBackend};
    let backend = FfmpegBackend::new(Tools::locate(None).map_err(std::io::Error::other)?);
    let cancel = Cancel::default();
    let mut devices = CaptureDevices::default();
    let list = devices.list(HostPlatform::Windows, |probe| backend.probe(probe, &cancel));
    assert!(list.loaded);
    assert!(list.video.len() + list.audio.len() > 1);
    println!("audio={} video={}", list.audio.len(), list.video.len());
    Ok(())
}
