pub mod app_audio;
pub mod arguments;
pub mod audio;
pub mod auto_plan;
pub mod chapters;
pub mod desktop;
pub mod devices;
pub mod displays;
pub mod ffmpeg;
pub mod geometry;
pub mod hdr;
pub mod hotkeys;
pub mod input;
pub mod level;
pub mod region;
pub mod replay;
pub mod schedule;
pub mod session;
pub mod snapshot;
pub mod system_audio;

#[cfg(windows)]
mod message_worker;
mod request;

pub use request::*;
pub use vidshrink_core::engine::codec::HostPlatform;

fn args<const N: usize>(values: [&str; N]) -> Vec<String> {
    values.into_iter().map(str::to_owned).collect()
}

fn contains_ignore_case(values: &[&str], value: &str) -> bool {
    values.iter().any(|v| v.eq_ignore_ascii_case(value))
}

fn nonblank(value: Option<&str>) -> Option<&str> {
    value.filter(|s| !s.trim().is_empty())
}

#[cfg(windows)]
fn windows_version() -> Option<(u32, u32)> {
    use windows::Wdk::System::SystemServices::RtlGetVersion;
    use windows::Win32::System::SystemInformation::OSVERSIONINFOW;

    let mut version = OSVERSIONINFOW {
        dwOSVersionInfoSize: size_of::<OSVERSIONINFOW>() as u32,
        ..Default::default()
    };
    // SAFETY: Sürüm yapısı çağrı boyunca yazılabilir ve API için doğru boyuttadır.
    unsafe { RtlGetVersion(&mut version).ok().ok()? };
    Some((version.dwMajorVersion, version.dwBuildNumber))
}

#[cfg(not(windows))]
fn windows_version() -> Option<(u32, u32)> {
    None
}
