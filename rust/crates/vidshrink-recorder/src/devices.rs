use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
use std::time::Duration;

use crate::{
    CameraMode, HostPlatform,
    audio::{AudioCaptureDevice, AudioSourceRole, CaptureBackend, LOOPBACK_NAME, LOOPBACK_PIPE},
};

mod discovery;
pub use discovery::{CaptureDevices, DeviceProbe, ProbeProgram, ProbeStream};

pub const PROBE_TIMEOUT: Duration = Duration::from_secs(10);
pub const RETRY_AFTER_FAILURE: Duration = Duration::from_secs(5);
pub const DIRECT_SHOW_ARGUMENTS: &[&str] = &[
    "-hide_banner",
    "-list_devices",
    "true",
    "-f",
    "dshow",
    "-i",
    "dummy",
];
pub const AV_FOUNDATION_ARGUMENTS: &[&str] = &[
    "-hide_banner",
    "-f",
    "avfoundation",
    "-list_devices",
    "true",
    "-i",
    "",
];
pub const PULSE_ARGUMENTS: &[&str] = &["list", "short", "sources"];
const SYSTEM_AUDIO_MARKERS: &[&str] = &[
    "stereo mix",
    "stereo miks",
    "what u hear",
    "loopback",
    "geri dongu",
    "monitor of",
    ".monitor",
    "wave out mix",
];
const COMMON_CAMERA_FPS: f64 = 30.0;
const V4L2_BY_ID: &str = "/dev/v4l/by-id";
const V4L2_SYS: &str = "/sys/class/video4linux";

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CaptureDeviceList {
    pub audio: Vec<AudioCaptureDevice>,
    pub video: Vec<String>,
    pub backend: CaptureBackend,
    pub loaded: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Audio,
    Video,
}

pub fn backend(platform: HostPlatform) -> CaptureBackend {
    match platform {
        HostPlatform::Windows => CaptureBackend::DirectShow,
        HostPlatform::MacOs => CaptureBackend::AvFoundation,
        HostPlatform::Linux => CaptureBackend::PulseAudio,
    }
}

pub fn unloaded(platform: HostPlatform) -> CaptureDeviceList {
    let backend = backend(platform);
    let audio = match backend {
        CaptureBackend::DirectShow => vec![loopback_device()],
        CaptureBackend::AvFoundation => {
            vec![addressed("default", backend, AudioSourceRole::Microphone)]
        }
        CaptureBackend::PulseAudio => vec![
            addressed("default", backend, AudioSourceRole::Microphone),
            addressed("@DEFAULT_MONITOR@", backend, AudioSourceRole::SystemAudio),
        ],
        CaptureBackend::WasapiLoopback => unreachable!(),
    };
    CaptureDeviceList {
        audio,
        video: Vec::new(),
        backend,
        loaded: false,
    }
}

fn loopback_device() -> AudioCaptureDevice {
    AudioCaptureDevice {
        name: LOOPBACK_NAME.into(),
        backend: CaptureBackend::WasapiLoopback,
        role: AudioSourceRole::SystemAudio,
        address: Some(LOOPBACK_PIPE.into()),
        alternative: None,
    }
}

fn addressed(name: &str, backend: CaptureBackend, role: AudioSourceRole) -> AudioCaptureDevice {
    AudioCaptureDevice {
        name: name.into(),
        backend,
        role,
        address: Some(name.into()),
        alternative: None,
    }
}

pub fn with_loopback(mut list: CaptureDeviceList) -> CaptureDeviceList {
    list.audio.push(loopback_device());
    list
}

pub fn parse_direct_show(text: &str) -> CaptureDeviceList {
    let mut list = loaded(CaptureBackend::DirectShow);
    let mut section = None;
    let mut last_was_audio = false;
    for line in text.split('\n').map(strip_log_prefix) {
        if let Some(kind) = header(line, "DirectShow ", " devices") {
            section = Some(kind);
            last_was_audio = false;
            continue;
        }
        if let Some(name) = alternative_name(line) {
            if last_was_audio && let Some(device) = list.audio.last_mut() {
                device.alternative = Some(name.into());
            }
            continue;
        }
        let Some((name, kind)) = quoted_device(line) else {
            continue;
        };
        match kind.or(section) {
            Some(Kind::Audio) => {
                list.audio.push(AudioCaptureDevice {
                    name: name.into(),
                    backend: list.backend,
                    role: classify_role(name),
                    address: None,
                    alternative: None,
                });
                last_was_audio = true;
            }
            Some(Kind::Video) => {
                list.video.push(name.into());
                last_was_audio = false;
            }
            None => {}
        }
    }
    list
}

pub fn parse_av_foundation(text: &str) -> CaptureDeviceList {
    let mut list = loaded(CaptureBackend::AvFoundation);
    let mut section = None;
    for line in text.split('\n').map(strip_log_prefix) {
        if let Some(kind) = header(line, "AVFoundation ", " devices") {
            section = Some(kind);
            continue;
        }
        let Some((index, name)) = av_device(line) else {
            continue;
        };
        match section {
            Some(Kind::Audio) => list.audio.push(AudioCaptureDevice {
                name: name.into(),
                backend: list.backend,
                role: classify_role(name),
                address: Some(index.into()),
                alternative: None,
            }),
            Some(Kind::Video) if !name.starts_with("Capture screen ") => {
                list.video.push(name.into())
            }
            _ => {}
        }
    }
    list
}

pub fn parse_pulse(text: &str) -> CaptureDeviceList {
    let mut list = loaded(CaptureBackend::PulseAudio);
    list.audio = text
        .split('\n')
        .filter_map(|line| {
            let name = line.split('\t').nth(1)?.trim();
            (!name.is_empty()).then(|| addressed(name, list.backend, classify_role(name)))
        })
        .collect();
    list
}

pub fn classify_role(name: &str) -> AudioSourceRole {
    let name = name.to_ascii_lowercase();
    if SYSTEM_AUDIO_MARKERS
        .iter()
        .any(|marker| name.contains(marker))
    {
        AudioSourceRole::SystemAudio
    } else {
        AudioSourceRole::Microphone
    }
}

fn loaded(backend: CaptureBackend) -> CaptureDeviceList {
    CaptureDeviceList {
        audio: Vec::new(),
        video: Vec::new(),
        backend,
        loaded: true,
    }
}

fn strip_log_prefix(raw: &str) -> &str {
    raw.strip_prefix('[')
        .and_then(|line| line.split_once(']'))
        .map_or(raw, |(_, rest)| rest)
        .trim()
}

fn lowercase_prefix<'a>(line: &'a str, prefix: &str) -> Option<&'a str> {
    line.get(..prefix.len())?
        .eq_ignore_ascii_case(prefix)
        .then(|| &line[prefix.len()..])
}

fn header(line: &str, prefix: &str, suffix: &str) -> Option<Kind> {
    let tail = lowercase_prefix(line, prefix)?;
    for (name, kind) in [("video", Kind::Video), ("audio", Kind::Audio)] {
        if lowercase_prefix(tail, name)
            .and_then(|tail| lowercase_prefix(tail, suffix))
            .is_some()
        {
            return Some(kind);
        }
    }
    None
}

fn alternative_name(line: &str) -> Option<&str> {
    let tail = lowercase_prefix(line, "Alternative name")?;
    let quoted = tail.trim_start();
    if tail.len() == quoted.len() {
        return None;
    }
    quoted
        .strip_prefix('"')?
        .strip_suffix('"')
        .filter(|name| !name.is_empty())
}

fn quoted_device(line: &str) -> Option<(&str, Option<Kind>)> {
    let line = line.strip_prefix('"')?;
    let (name, suffix) = line.rsplit_once('"')?;
    let kind = match suffix.trim_start() {
        "" => None,
        "(audio)" => Some(Kind::Audio),
        "(video)" => Some(Kind::Video),
        _ => return None,
    };
    (!name.is_empty()).then_some((name, kind))
}

fn av_device(line: &str) -> Option<(&str, &str)> {
    let (index, tail) = line.strip_prefix('[')?.split_once(']')?;
    let name = tail.trim_start();
    if index.is_empty()
        || !index.bytes().all(|c| c.is_ascii_digit())
        || name.len() == tail.len()
        || name.is_empty()
    {
        return None;
    }
    Some((index, name))
}

pub fn direct_show_mode_arguments(device: &str) -> Option<Vec<String>> {
    if device.trim().is_empty() || device.contains('"') {
        return None;
    }
    Some(crate::args([
        "-hide_banner",
        "-f",
        "dshow",
        "-list_options",
        "true",
        "-i",
        &format!("video={device}"),
    ]))
}

pub fn parse_direct_show_modes(text: &str) -> Vec<CameraMode> {
    let mut section = None;
    let mut sizes = BTreeMap::<(i32, i32), (f64, bool)>::new();
    for line in text.split('\n').map(strip_log_prefix) {
        if let Some(kind) = header(line, "DirectShow ", " device options") {
            section = Some(kind);
            continue;
        }
        if section != Some(Kind::Video) {
            continue;
        }
        let Some((width, height, min, max)) = mode_range(line) else {
            continue;
        };
        let (top, common) = sizes.entry((width, height)).or_default();
        *top = top.max(max);
        *common |= min <= COMMON_CAMERA_FPS && COMMON_CAMERA_FPS <= max;
    }
    let mut modes = Vec::new();
    for ((width, height), (fps, common)) in sizes {
        modes.push(CameraMode { width, height, fps });
        if common && fps > COMMON_CAMERA_FPS {
            modes.push(CameraMode {
                width,
                height,
                fps: COMMON_CAMERA_FPS,
            });
        }
    }
    modes.sort_by(|a, b| {
        let area = |mode: &CameraMode| i64::from(mode.width) * i64::from(mode.height);
        area(b)
            .cmp(&area(a))
            .then_with(|| b.width.cmp(&a.width))
            .then_with(|| b.fps.total_cmp(&a.fps))
    });
    modes
}

fn mode_range(line: &str) -> Option<(i32, i32, f64, f64)> {
    line.match_indices("min s=").find_map(|(at, prefix)| {
        let (_, _, min, rest) = mode_tuple(&line[at + prefix.len()..])?;
        let rest = rest.strip_prefix(char::is_whitespace)?.trim_start();
        let (width, height, max, _) = mode_tuple(rest.strip_prefix("max s=")?)?;
        let width = width.parse::<i32>().ok()?;
        let height = height.parse::<i32>().ok()?;
        (width > 0 && height > 0 && max > 0.0).then_some((width, height, min.min(max), max))
    })
}

fn mode_tuple(text: &str) -> Option<(&str, &str, f64, &str)> {
    let take_digits = |s: &str| s.find(|c: char| !c.is_ascii_digit()).unwrap_or(s.len());
    let (width, rest) = text.split_at(take_digits(text));
    let rest = rest.strip_prefix('x')?;
    let (height, rest) = rest.split_at(take_digits(rest));
    let rest = rest.strip_prefix(" fps=")?;
    let (fps, rest) = rest.split_at(
        rest.find(|c: char| !c.is_ascii_digit() && c != '.')
            .unwrap_or(rest.len()),
    );
    if width.is_empty() || height.is_empty() {
        return None;
    }
    Some((width, height, fps.parse().ok()?, rest))
}

pub fn list_v4l2() -> Vec<String> {
    list_v4l2_at(Path::new(V4L2_BY_ID), Path::new(V4L2_SYS)).unwrap_or_default()
}

fn list_v4l2_at(by_id: &Path, sys: &Path) -> std::io::Result<Vec<String>> {
    if by_id.is_dir() {
        let entries = fs::read_dir(by_id)?.collect::<Result<Vec<_>, _>>()?;
        let mut cameras: Vec<_> = entries
            .into_iter()
            .filter_map(|entry| {
                let name = entry.file_name().into_string().ok()?;
                name.ends_with("-video-index0")
                    .then(|| format!("{V4L2_BY_ID}/{name}"))
            })
            .collect();
        cameras.sort();
        if !cameras.is_empty() {
            return Ok(cameras);
        }
    }
    if !sys.is_dir() {
        return Ok(Vec::new());
    }
    let mut cameras = Vec::new();
    for entry in fs::read_dir(sys)? {
        let entry = entry?;
        let Ok(name) = entry.file_name().into_string() else {
            continue;
        };
        let Some(number) = name
            .strip_prefix("video")
            .and_then(|n| n.parse::<i32>().ok())
            .filter(|n| *n >= 0)
        else {
            continue;
        };
        if entry.path().is_dir() {
            let index = entry.path().join("index");
            if !index.exists() || fs::read_to_string(index)?.trim().parse::<i32>() == Ok(0) {
                cameras.push((number, name));
            }
        }
    }
    cameras.sort_by_key(|(number, _)| *number);
    Ok(cameras
        .into_iter()
        .map(|(_, name)| format!("/dev/{name}"))
        .collect())
}
