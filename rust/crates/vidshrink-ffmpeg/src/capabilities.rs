use std::collections::{HashMap, HashSet};
use std::hash::Hash;
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use vidshrink_core::engine::arguments;
use vidshrink_core::engine::codec::{self, EncoderVendor};
use vidshrink_core::engine::hardware_verdict::EncoderProbeResult;
use vidshrink_core::engine::plan::{EncoderAvailability, EncoderProbeState};

use crate::tools::{Cancel, Captured, ToolError, Tools, run};

pub const NULL_SINK: &str = if cfg!(windows) { "NUL" } else { "/dev/null" };
const SOURCE: [&str; 4] = [
    "-f",
    "lavfi",
    "-i",
    "testsrc2=size=256x256:rate=30:duration=0.1",
];
const PROBE_TIMEOUT: Duration = Duration::from_secs(15);
const CAPTURE_TIMEOUT: Duration = Duration::from_secs(5);
const DROPPED: [&str; 2] = ["error parsing option", "unknown option:"];

pub fn reports_dropped_option(line: &str) -> bool {
    let line = line.to_lowercase();
    DROPPED.iter().any(|d| line.contains(d))
}

pub struct Capabilities {
    tools: Tools,
    encoders: HashSet<String>,
    filters: HashSet<String>,
    version: String,
    probed: Mutex<HashMap<String, (bool, i64)>>,
    hdr10: Mutex<HashMap<String, Option<&'static str>>>,
    options: Mutex<HashMap<(String, String, String), bool>>,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

fn cached<K: Eq + Hash, V: Copy>(cache: &Mutex<HashMap<K, V>>, key: &K) -> Option<V> {
    lock(cache).get(key).copied()
}

fn names(output: &str, min_parts: usize, flags: impl Fn(&str) -> bool) -> HashSet<String> {
    output
        .lines()
        .map(str::trim)
        .filter(|l| !l.starts_with('-') && !l.contains('='))
        .filter_map(|l| {
            let parts: Vec<_> = l.split_whitespace().collect();
            (parts.len() >= min_parts && flags(parts[0])).then(|| parts[1].to_lowercase())
        })
        .collect()
}

pub fn parse_encoders(output: &str) -> HashSet<String> {
    names(output, 2, |f| {
        f.chars().count() == 6 && f.chars().all(|c| c == '.' || c.is_uppercase())
    })
}

pub fn parse_filters(output: &str) -> HashSet<String> {
    names(output, 3, |f| f.chars().all(|c| ".|TSC".contains(c)))
}

pub fn parse_version(output: &str) -> String {
    let line = output.lines().next().unwrap_or_default().trim();
    line.replace("ffmpeg version ", "")
}

fn state(works: bool) -> EncoderProbeState {
    if works {
        EncoderProbeState::Working
    } else {
        EncoderProbeState::NotWorking
    }
}

impl Capabilities {
    pub fn load(tools: &Tools, cancel: &Cancel) -> Result<Self, ToolError> {
        let capture = |args: &[&str]| {
            let args: Vec<_> = args.iter().map(|a| (*a).to_owned()).collect();
            run(&tools.ffmpeg, &args, Some(CAPTURE_TIMEOUT), cancel).map(|c| c.out())
        };
        Ok(Self {
            tools: tools.clone(),
            encoders: parse_encoders(&capture(&["-hide_banner", "-encoders"])?),
            filters: parse_filters(&capture(&["-hide_banner", "-filters"])?),
            version: parse_version(&capture(&["-version"])?),
            probed: Mutex::default(),
            hdr10: Mutex::default(),
            options: Mutex::default(),
        })
    }

    pub fn version(&self) -> &str {
        &self.version
    }

    pub fn has_filter(&self, name: &str) -> bool {
        self.filters.contains(&name.to_lowercase())
    }

    pub fn warm_psychovisual(&self, codec: &str) {
        arguments::psychovisual_args(codec, Some(&Warming(self)));
    }

    fn try_encode(
        &self,
        level: &str,
        before: &[String],
        after: &[&str],
        accepts: impl Fn(&Captured) -> bool,
    ) -> Option<bool> {
        let mut args: Vec<_> = ["-hide_banner", "-loglevel", level]
            .map(str::to_owned)
            .into();
        args.extend_from_slice(before);
        args.extend(SOURCE.iter().chain(after).map(|a| (*a).to_owned()));
        args.extend(["-frames:v", "1", "-f", "null", NULL_SINK].map(str::to_owned));
        run(
            &self.tools.ffmpeg,
            &args,
            Some(PROBE_TIMEOUT),
            &Cancel::default(),
        )
        .ok()
        .map(|c| c.code == 0 && accepts(&c))
    }

    fn probe_encoder(&self, name: &str) -> Option<bool> {
        let format = codec::output_pixel_format(name, "yuv420p");
        let upload = codec::upload_filters(name, &format).join(",");
        let mut after = Vec::new();
        if !upload.is_empty() {
            after.extend(["-vf", upload.as_str()]);
        }
        after.extend(["-c:v", name]);
        if codec::vendor(name) == EncoderVendor::MediaFoundation {
            after.extend(["-hw_encoding", "1", "-pix_fmt", format.as_str()]);
        }
        self.try_encode("error", &codec::device_args(name), &after, |_| true)
    }

    pub fn probe(&self, name: &str) -> EncoderProbeResult {
        let key = name.to_lowercase();
        if !self.has_encoder(name) {
            return EncoderProbeResult::missing(name);
        }
        let (succeeded, elapsed_ms) = match cached(&self.probed, &key) {
            Some(known) => known,
            None => {
                let started = Instant::now();
                let works = self.probe_encoder(name);
                let elapsed = started.elapsed().as_millis() as i64;
                let Some(works) = works else {
                    return EncoderProbeResult::unmeasured(name, elapsed);
                };
                *lock(&self.probed).entry(key).or_insert((works, elapsed))
            }
        };
        EncoderProbeResult {
            codec: name.to_owned(),
            succeeded,
            elapsed_ms,
            measured: true,
        }
    }

    fn probe_hdr10(&self, name: &str) -> (Option<&'static str>, bool) {
        let mut measured = true;
        for format in ["p010le", "yuv420p10le"] {
            let filter = format!("format={format}");
            let after = [
                "-vf",
                &filter,
                "-c:v",
                name,
                "-pix_fmt",
                format,
                "-color_primaries",
                "bt2020",
                "-color_trc",
                "smpte2084",
                "-colorspace",
                "bt2020nc",
            ];
            match self.try_encode("warning", &[], &after, |c| {
                let said = c.err().to_lowercase();
                !said.contains("incompatible pixel format")
                    && !said.contains("auto-selecting format")
            }) {
                Some(true) => return (Some(format), measured),
                Some(false) => {}
                None => measured = false,
            }
        }
        (None, measured)
    }

    fn option_key(codec: &str, option: &str, value: &str) -> (String, String, String) {
        (
            codec.to_lowercase(),
            option.to_lowercase(),
            value.to_lowercase(),
        )
    }

    fn warm_option(&self, codec: &str, option: &str, value: &str) -> bool {
        let key = Self::option_key(codec, option, value);
        if let Some(known) = cached(&self.options, &key) {
            return known;
        }
        let supported = if self.has_encoder(codec) {
            let after = ["-c:v", codec, option, value];
            match self.try_encode("info", &[], &after, |c| !reports_dropped_option(&c.err())) {
                Some(supported) => supported,
                None => return false,
            }
        } else {
            false
        };
        *lock(&self.options).entry(key).or_insert(supported)
    }
}

impl EncoderAvailability for Capabilities {
    fn has_encoder(&self, name: &str) -> bool {
        self.encoders.contains(&name.to_lowercase())
    }

    fn works_as_encoder(&self, codec: &str) -> bool {
        let probe = self.probe(codec);
        if probe.measured {
            probe.succeeded
        } else {
            self.has_encoder(codec)
        }
    }

    fn encoder_state(&self, codec: &str) -> EncoderProbeState {
        self.probe(codec).state()
    }

    fn supports_encoder_option(&self, codec: &str, option: &str, value: &str) -> bool {
        cached(&self.options, &Self::option_key(codec, option, value)).unwrap_or(false)
    }

    fn hdr10_pixel_format(&self, codec: &str) -> Option<String> {
        let key = codec.to_lowercase();
        let known = cached(&self.hdr10, &key).unwrap_or_else(|| {
            if !self.has_encoder(codec) {
                return *lock(&self.hdr10).entry(key).or_insert(None);
            }
            match self.probe_hdr10(codec) {
                (format, true) => *lock(&self.hdr10).entry(key).or_insert(format),
                (format, false) => format,
            }
        });
        known.map(str::to_owned)
    }

    fn hdr10_state(&self, codec: &str) -> Option<EncoderProbeState> {
        self.hdr10_pixel_format(codec);
        Some(match cached(&self.hdr10, &codec.to_lowercase()) {
            Some(format) => state(format.is_some()),
            None if self.has_encoder(codec) => EncoderProbeState::Unmeasured,
            None => EncoderProbeState::NotWorking,
        })
    }
}

struct Warming<'a>(&'a Capabilities);

impl EncoderAvailability for Warming<'_> {
    fn has_encoder(&self, name: &str) -> bool {
        self.0.has_encoder(name)
    }

    fn works_as_encoder(&self, codec: &str) -> bool {
        self.0.works_as_encoder(codec)
    }

    fn supports_encoder_option(&self, codec: &str, option: &str, value: &str) -> bool {
        self.0.warm_option(codec, option, value)
    }
}
