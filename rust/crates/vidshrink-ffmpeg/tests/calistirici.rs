use std::path::Path;
use std::time::Duration;

use vidshrink_core::engine::filters::IdetCounts;
use vidshrink_core::engine::retry::{OutputFault, TrimPlan, TrimSide};
use vidshrink_ffmpeg::command::remaining;
use vidshrink_ffmpeg::runner::{fault_message, pass_through_path};
use vidshrink_ffmpeg::trimmer::{parse_packets, trim_arguments};

#[test]
fn idet_son_dolu_satiri_okur() {
    let text = "[Parsed_idet_0 @ 0x1] Repeated Fields: Neither: 9 Top: 0 Bottom: 0\n\
        [Parsed_idet_0 @ 0x1] Single frame detection: TFF: 1 BFF: 2 Progressive: 3 Undetermined: 4\n\
        [Parsed_idet_0 @ 0x1] Multi frame detection: TFF:   290 BFF:     1 Progressive:     7 Undetermined:     2\n\
        [Parsed_idet_0 @ 0x1] Multi frame detection: TFF: 0 BFF: 0 Progressive: 0 Undetermined: 0\n";
    let counts = IdetCounts::parse(text).expect("satır okunmalı");
    assert_eq!(
        (
            counts.tff,
            counts.bff,
            counts.progressive,
            counts.undetermined
        ),
        (290, 1, 7, 2)
    );
    assert!(IdetCounts::parse("Multi frame detection: TFF: x").is_none());
}

#[test]
fn paketler_ses_ve_goruntuyle_sinirli() {
    let (packets, duration) = parse_packets(
        "codec_type=video|pts_time=1.000000|duration_time=0.040000|size=500|flags=K__\n\
         codec_type=audio|pts_time=0.500000|duration_time=N/A|size=10|flags=K__\n\
         codec_type=video|pts_time=3.000000|duration_time=0.040000|size=90|flags=___\n\
         codec_type=video|pts_time=N/A|size=90|flags=___\n\
         codec_type=subtitle|pts_time=90.0|size=5|flags=K__\n",
    );
    assert_eq!(packets.len(), 3);
    assert_eq!(
        packets.iter().map(|p| p.keyframe).collect::<Vec<_>>(),
        [true, true, false]
    );
    assert!((duration - 2.54).abs() < 1e-9);
}

#[test]
fn kirpma_komutu_yalniz_gereken_uclari_yazar() {
    let plan = |start, end| TrimPlan {
        side: TrimSide::End,
        start_seconds: start,
        end_seconds: end,
        duration_seconds: 10.0,
        kept_bytes: 0,
    };
    let args = |p| trim_arguments(Path::new("a.mp4"), Path::new("b.mp4"), &p).join(" ");
    let tail = "-avoid_negative_ts make_zero -movflags +faststart b.mp4";
    let head = "-hide_banner -v error -y";
    let maps = "-i a.mp4 -map 0:v? -map 0:a? -c copy";
    assert_eq!(args(plan(0.0, 7.5)), format!("{head} {maps} -t 7.5 {tail}"));
    assert_eq!(
        args(plan(2.0, 10.0)),
        format!("{head} -ss 2.001 {maps} {tail}")
    );
}

#[test]
fn kaynak_uzantisi_korunur() {
    let path = |a: &str, b: &str| pass_through_path(Path::new(a), Path::new(b));
    assert_eq!(path("a.mkv", "b.mp4"), Path::new("b.mkv"));
    assert_eq!(path("a.MP4", "b.mp4"), Path::new("b.mp4"));
    assert_eq!(path("a", "b.mp4"), Path::new("b.mp4"));
}

#[test]
fn kalan_sure_yuzde_birden_sonra_verilir() {
    let ten = Duration::from_secs(10);
    assert_eq!(remaining(0.01, ten), None);
    assert_eq!(remaining(0.25, ten), Some(Duration::from_secs(30)));
}

#[test]
fn bozuk_cikti_nedenini_soyler() {
    let message = |read_seconds| {
        fault_message(&OutputFault {
            expected_seconds: 10.0,
            read_seconds,
        })
    };
    assert_eq!(
        message(Some(4.25)),
        "Output check failed: the encoded file lasts 4.25 s, 10 s was expected; the target file was left untouched."
    );
    assert!(message(None).contains("could not be read back"));
}
