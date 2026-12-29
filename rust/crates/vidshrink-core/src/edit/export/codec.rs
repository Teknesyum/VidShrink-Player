use crate::media::MediaInfo;

use super::FULL_CRF;

pub const TRANSPORT_STREAM: &str = "mpegts";
pub const MP4: &str = "mp4";
pub const INTERMEDIATE_TIMESCALE: &str = "90000";
pub const DTS_HEURISTIC_SECONDS: f64 = 3.0 / 23.0;
pub const CODECS: [&str; 5] = ["h264", "hevc", "av1", "vp9", "mpeg2video"];
const SEEK_NUDGE_SECONDS: f64 = 0.001;
const EIGHT_BIT: &str = "yuv420p";
const TEN_BIT: &str = "yuv420p10le";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SmartCutEncoding {
    pub encoder: &'static str,
    pub video_args: Vec<String>,
    pub container: &'static str,
    pub extension: &'static str,
    pub output_tag: Option<&'static str>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SmartCutPacket {
    pub time: f64,
    pub key: bool,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SmartCutPoint {
    pub time: f64,
    pub packet: usize,
}

pub fn resolve(
    info: &MediaInfo,
    has_encoder: Option<&dyn Fn(&str) -> bool>,
) -> Option<SmartCutEncoding> {
    let codec = info.video_codec.to_lowercase();
    if info.is_interlaced && codec != "mpeg2video" {
        return None;
    }
    let pixel = match info.pixel_format.as_deref()? {
        EIGHT_BIT => EIGHT_BIT,
        TEN_BIT => TEN_BIT,
        _ => return None,
    };
    if (pixel == TEN_BIT) != (info.bit_depth > 8) {
        return None;
    }
    let encoding = match codec.as_str() {
        "h264" => h264(info, pixel),
        "hevc" => hevc(info, pixel),
        "av1" => av1(info, pixel),
        "vp9" => vp9(info, pixel),
        "mpeg2video" => mpeg2(info, pixel),
        _ => None,
    }?;
    has_encoder
        .is_none_or(|has| has(encoding.encoder))
        .then_some(encoding)
}

pub fn copy_seek_nudge(info: &MediaInfo) -> f64 {
    if seeks_by_pts(info.format_name.as_deref()) || info.video_delay_frames == 0 {
        SEEK_NUDGE_SECONDS
    } else {
        DTS_HEURISTIC_SECONDS + SEEK_NUDGE_SECONDS
    }
}

pub fn seek_overshoots(format_name: Option<&str>) -> bool {
    names_any(format_name, &["mpegts"])
}

pub fn seeks_by_pts(format_name: Option<&str>) -> bool {
    names_any(format_name, &["mov", "mp4", "mpegts"])
}

fn names_any(format_name: Option<&str>, wanted: &[&str]) -> bool {
    format_name.is_some_and(|names| names.split(',').any(|n| wanted.contains(&n.trim())))
}

pub fn clean_cuts(packets: &[SmartCutPacket], start_time: f64) -> Vec<SmartCutPoint> {
    if packets.iter().any(|p| !p.time.is_finite()) {
        return Vec::new();
    }
    let mut earliest_after = vec![f64::INFINITY; packets.len() + 1];
    for (i, packet) in packets.iter().enumerate().rev() {
        earliest_after[i] = earliest_after[i + 1].min(packet.time);
    }
    let mut points = Vec::new();
    let mut latest_before = f64::NEG_INFINITY;
    for (i, packet) in packets.iter().enumerate() {
        if packet.key
            && latest_before < packet.time - 1e-6
            && earliest_after[i + 1] > packet.time + 1e-6
        {
            points.push(SmartCutPoint {
                time: (packet.time - start_time).max(0.0),
                packet: i,
            });
        }
        latest_before = latest_before.max(packet.time);
    }
    points
}

pub fn parse_packets(csv: &str) -> Vec<SmartCutPacket> {
    csv.split('\n')
        .filter_map(|raw| {
            let mut fields = raw.trim().split(',');
            let time = fields.next()?;
            let flags = fields.next()?;
            Some(SmartCutPacket {
                time: time.trim().parse().unwrap_or(f64::NAN),
                key: flags.starts_with('K'),
            })
        })
        .collect()
}

fn owned(args: &[&str]) -> Vec<String> {
    args.iter().map(|a| (*a).to_owned()).collect()
}

fn profile_is(info: &MediaInfo, expected: &str) -> bool {
    info.video_profile
        .as_deref()
        .is_none_or(|p| p.is_empty() || p == expected)
}

fn h264(info: &MediaInfo, pixel: &str) -> Option<SmartCutEncoding> {
    let profile = match (info.video_profile.as_deref().unwrap_or(""), pixel) {
        ("", _) => None,
        ("Constrained Baseline" | "Baseline", EIGHT_BIT) => Some("baseline"),
        ("Main", EIGHT_BIT) => Some("main"),
        ("High", EIGHT_BIT) => Some("high"),
        ("High 10", TEN_BIT) => Some("high10"),
        _ => return None,
    };
    let mut video_args = owned(&[
        "-c:v", "libx264", "-preset", "medium", "-crf", FULL_CRF, "-pix_fmt", pixel,
    ]);
    if let Some(profile) = profile {
        video_args.extend(owned(&["-profile:v", profile]));
    }
    Some(SmartCutEncoding {
        encoder: "libx264",
        video_args,
        container: TRANSPORT_STREAM,
        extension: ".ts",
        output_tag: None,
    })
}

fn hevc(info: &MediaInfo, pixel: &str) -> Option<SmartCutEncoding> {
    let expected = if pixel == TEN_BIT { "Main 10" } else { "Main" };
    if !profile_is(info, expected) {
        return None;
    }
    let tagged = info
        .video_codec_tag
        .as_deref()
        .is_some_and(|tag| tag.eq_ignore_ascii_case("hvc1"));
    Some(SmartCutEncoding {
        encoder: "libx265",
        video_args: owned(&[
            "-c:v", "libx265", "-preset", "medium", "-crf", FULL_CRF, "-pix_fmt", pixel,
        ]),
        container: TRANSPORT_STREAM,
        extension: ".ts",
        output_tag: tagged.then_some("hvc1"),
    })
}

fn av1(info: &MediaInfo, pixel: &str) -> Option<SmartCutEncoding> {
    if !profile_is(info, "Main") {
        return None;
    }
    Some(SmartCutEncoding {
        encoder: "libsvtav1",
        video_args: owned(&[
            "-c:v",
            "libsvtav1",
            "-preset",
            "10",
            "-crf",
            FULL_CRF,
            "-pix_fmt",
            pixel,
        ]),
        container: MP4,
        extension: ".mp4",
        output_tag: None,
    })
}

fn mpeg2(info: &MediaInfo, pixel: &str) -> Option<SmartCutEncoding> {
    if pixel != EIGHT_BIT {
        return None;
    }
    let profile = match info.video_profile.as_deref().unwrap_or("") {
        "" => None,
        "Main" => Some("4"),
        "Simple" => Some("5"),
        _ => return None,
    };
    let mut video_args = owned(&["-c:v", "mpeg2video"]);
    let bitrate = info.total_bitrate_bps - info.audio_bitrate_bps;
    if bitrate >= 200_000 {
        video_args.extend(["-b:v".to_owned(), bitrate.to_string()]);
    } else {
        video_args.extend(owned(&["-q:v", "2"]));
    }
    if let Some(profile) = profile {
        video_args.extend(owned(&["-profile:v", profile]));
        if profile == "5" {
            video_args.extend(owned(&["-bf", "0"]));
        }
    }
    video_args.extend(owned(&["-pix_fmt", pixel]));
    if info.is_interlaced {
        video_args.extend(owned(&["-flags", "+ildct+ilme"]));
    }
    Some(SmartCutEncoding {
        encoder: "mpeg2video",
        video_args,
        container: TRANSPORT_STREAM,
        extension: ".ts",
        output_tag: None,
    })
}

fn vp9(info: &MediaInfo, pixel: &str) -> Option<SmartCutEncoding> {
    let expected = if pixel == TEN_BIT {
        "Profile 2"
    } else {
        "Profile 0"
    };
    if !profile_is(info, expected) {
        return None;
    }
    Some(SmartCutEncoding {
        encoder: "libvpx-vp9",
        video_args: owned(&[
            "-c:v",
            "libvpx-vp9",
            "-crf",
            FULL_CRF,
            "-b:v",
            "0",
            "-deadline",
            "good",
            "-cpu-used",
            "4",
            "-row-mt",
            "1",
            "-pix_fmt",
            pixel,
        ]),
        container: MP4,
        extension: ".mp4",
        output_tag: None,
    })
}
