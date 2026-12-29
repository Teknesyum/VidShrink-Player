use std::time::Instant;

use super::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProbeProgram {
    Ffmpeg,
    Pactl,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProbeStream {
    Stdout,
    Stderr,
}

#[derive(Debug, Clone, Copy)]
pub struct DeviceProbe<'a> {
    pub program: ProbeProgram,
    pub arguments: &'a [&'a str],
    pub stream: ProbeStream,
    pub timeout: Duration,
}

#[derive(Debug, Default)]
pub struct CaptureDevices {
    cached: Option<CaptureDeviceList>,
    last_attempt: Option<Instant>,
    modes: Vec<(String, Vec<CameraMode>)>,
}

impl CaptureDevices {
    pub fn list(
        &mut self,
        platform: HostPlatform,
        mut run: impl FnMut(DeviceProbe<'_>) -> Option<String>,
    ) -> &CaptureDeviceList {
        let now = Instant::now();
        let current_backend = backend(platform);
        let same_backend = self
            .cached
            .as_ref()
            .is_some_and(|list| list.backend == current_backend);
        if !same_backend
            || !self.cached.as_ref().is_some_and(|list| list.loaded)
                && !self
                    .last_attempt
                    .is_some_and(|last| now.duration_since(last) < RETRY_AFTER_FAILURE)
        {
            let list = discover(platform, &mut run);
            self.last_attempt = Some(now);
            if list.loaded || !same_backend {
                self.cached = Some(list);
            }
        }
        self.cached
            .as_ref()
            .expect("device list is initialized on first use")
    }

    pub fn invalidate(&mut self) {
        *self = Self::default();
    }

    pub fn modes_of(
        &mut self,
        platform: HostPlatform,
        device: &str,
        mut run: impl FnMut(DeviceProbe<'_>) -> Option<String>,
    ) -> &[CameraMode] {
        if platform != HostPlatform::Windows {
            return &[];
        }
        if let Some(index) = self
            .modes
            .iter()
            .position(|(name, _)| crate::audio::ordinal_ignore_case(name, device))
        {
            return &self.modes[index].1;
        }
        let Some(arguments) = direct_show_mode_arguments(device) else {
            return &[];
        };
        let arguments: Vec<_> = arguments.iter().map(String::as_str).collect();
        let Some(text) = run(DeviceProbe {
            program: ProbeProgram::Ffmpeg,
            arguments: &arguments,
            stream: ProbeStream::Stderr,
            timeout: PROBE_TIMEOUT,
        }) else {
            return &[];
        };
        self.modes
            .push((device.into(), parse_direct_show_modes(&text)));
        &self.modes.last().expect("mode list appended above").1
    }
}

fn discover(
    platform: HostPlatform,
    run: &mut impl FnMut(DeviceProbe<'_>) -> Option<String>,
) -> CaptureDeviceList {
    use ProbeProgram::{Ffmpeg, Pactl};
    use ProbeStream::{Stderr, Stdout};
    let (program, arguments, stream) = match platform {
        HostPlatform::Windows => (Ffmpeg, DIRECT_SHOW_ARGUMENTS, Stderr),
        HostPlatform::MacOs => (Ffmpeg, AV_FOUNDATION_ARGUMENTS, Stderr),
        HostPlatform::Linux => (Pactl, PULSE_ARGUMENTS, Stdout),
    };
    let mut list = match run(DeviceProbe {
        program,
        arguments,
        stream,
        timeout: PROBE_TIMEOUT,
    }) {
        Some(text) => match platform {
            HostPlatform::Windows => with_loopback(parse_direct_show(&text)),
            HostPlatform::MacOs => parse_av_foundation(&text),
            HostPlatform::Linux => parse_pulse(&text),
        },
        None => unloaded(platform),
    };
    if platform == HostPlatform::Linux {
        list.video = list_v4l2();
    }
    list
}
