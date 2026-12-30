use crate::audio::{
    AudioCaptureDevice, AudioSourceRole, CaptureBackend, LOOPBACK_PIPE, ordinal_ignore_case,
    ordinal_uppercase,
};

pub const MINIMUM_BUILD: u32 = 19041;
pub const PLACEHOLDER_NAME: &str = "WASAPI loopback app";
const PREFIX: &str = "WASAPI loopback app:";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppAudioSession {
    pub process_id: i32,
    pub process_name: String,
    pub active: bool,
}

pub fn supported_version(is_windows: bool, version: Option<(u32, u32)>) -> bool {
    is_windows
        && version
            .is_some_and(|(major, build)| major > 10 || (major == 10 && build >= MINIMUM_BUILD))
}

pub fn supported() -> bool {
    supported_version(cfg!(windows), crate::windows_version())
}

fn device(name: String, address: String) -> AudioCaptureDevice {
    AudioCaptureDevice {
        name,
        backend: CaptureBackend::WasapiLoopback,
        role: AudioSourceRole::SystemAudio,
        address: Some(address),
        alternative: None,
    }
}

pub fn placeholder() -> AudioCaptureDevice {
    device(PLACEHOLDER_NAME.to_owned(), LOOPBACK_PIPE.to_owned())
}

pub fn process_name(name: &str) -> Option<&str> {
    name.strip_prefix(PREFIX)
        .filter(|suffix| !suffix.is_empty())
}

pub fn target(name: &str) -> Option<AudioCaptureDevice> {
    usable(name).then(|| {
        let name = name.trim();
        device(
            format!("{PREFIX}{name}"),
            format!("{LOOPBACK_PIPE}-app-{name}"),
        )
    })
}

fn usable(name: &str) -> bool {
    !name.trim().is_empty() && !name.contains(['\\', '/', '"'])
}

pub fn compose(
    devices: &[AudioCaptureDevice],
    supported: bool,
    sessions: &[AppAudioSession],
    own_process_id: i32,
    remembered: Option<&str>,
) -> Vec<AudioCaptureDevice> {
    let mut result: Vec<_> = devices
        .iter()
        .filter(|d| {
            d.backend != CaptureBackend::WasapiLoopback
                || (d.name != PLACEHOLDER_NAME && process_name(&d.name).is_none())
        })
        .cloned()
        .collect();
    if !supported {
        result.push(placeholder());
        return result;
    }
    let mut names: Vec<(String, &str)> = Vec::new();
    for name in sessions
        .iter()
        .filter(|s| s.process_id > 0 && s.process_id != own_process_id)
        .map(|s| s.process_name.as_str())
        .chain(remembered.and_then(process_name))
        .filter(|name| usable(name))
    {
        if !names.iter().any(|(_, old)| ordinal_ignore_case(old, name)) {
            names.push((name.chars().map(ordinal_uppercase).collect(), name));
        }
    }
    names.sort_by(|(a, _), (b, _)| a.cmp(b));
    result.extend(names.into_iter().filter_map(|(_, name)| target(name)));
    result
}

pub fn list() -> Vec<AppAudioSession> {
    #[cfg(windows)]
    if supported() {
        return std::thread::spawn(crate::system_audio::list_sessions)
            .join()
            .unwrap_or_default();
    }
    Vec::new()
}
