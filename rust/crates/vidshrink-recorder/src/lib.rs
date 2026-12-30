pub mod arguments;
pub mod audio;
pub mod auto_plan;
pub mod chapters;
pub mod devices;
pub mod ffmpeg;
pub mod geometry;
pub mod hdr;
pub mod replay;
pub mod session;
pub mod snapshot;
pub mod system_audio;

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
