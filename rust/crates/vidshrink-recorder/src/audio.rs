use serde::{Deserialize, Serialize};
use vidshrink_core::sayi::bicim;

use crate::args;

pub const LOOPBACK_NAME: &str = "WASAPI loopback";
pub const LOOPBACK_PIPE: &str = r"\\.\pipe\vidshrink-loopback";
pub const LOOPBACK_SAMPLE_RATE: i32 = 48_000;
pub const LOOPBACK_CHANNELS: i32 = 2;
pub const PUSH_TO_TALK_TARGET: &str = "volume@ptt";
pub const MIN_GAIN_DB: f64 = -60.0;
pub const MAX_GAIN_DB: f64 = 30.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
pub enum CaptureBackend {
    DirectShow,
    AvFoundation,
    PulseAudio,
    WasapiLoopback,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
pub enum AudioSourceRole {
    Microphone,
    SystemAudio,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AudioCaptureDevice {
    pub name: String,
    pub backend: CaptureBackend,
    pub role: AudioSourceRole,
    pub address: Option<String>,
    pub alternative: Option<String>,
}

impl AudioCaptureDevice {
    pub fn reference(&self) -> &str {
        if self.backend == CaptureBackend::DirectShow {
            &self.name
        } else {
            self.address.as_deref().unwrap_or(&self.name)
        }
    }
}

#[derive(Debug, Default, Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AudioCaptureSelection {
    pub microphone: Option<AudioCaptureDevice>,
    pub system_audio: Option<AudioCaptureDevice>,
}

impl AudioCaptureSelection {
    pub fn count(&self) -> usize {
        usize::from(self.microphone.is_some()) + usize::from(self.system_audio.is_some())
    }
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
pub enum AudioTrackLayout {
    #[default]
    MixedSingleTrack,
    SeparateTracks,
}

#[derive(Debug, Default, Clone, Copy, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", default)]
pub struct AudioFilterOptions {
    pub gain_db: f64,
    pub noise_gate: bool,
    pub noise_suppression: bool,
    pub compressor: bool,
    pub limiter: bool,
    pub push_to_talk: bool,
}

impl AudioFilterOptions {
    pub fn is_set(self) -> bool {
        self.gain_db != 0.0
            || self.noise_gate
            || self.noise_suppression
            || self.compressor
            || self.limiter
    }
}

#[derive(Debug, Default, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AudioCapturePlan {
    pub inputs: Vec<String>,
    pub filter_complex: Option<String>,
    pub maps: Vec<String>,
    pub input_count: i32,
}

#[derive(Debug, PartialEq, Eq)]
pub enum AudioError {
    FirstInputIndex(i32),
    Gain(String),
    UnknownDevice { name: String, message: String },
    InputIndexOverflow,
}

impl std::fmt::Display for AudioError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::FirstInputIndex(index) => write!(
                f,
                "girdi sirasi negatif olamaz. (Parameter 'firstInputIndex')\nActual value was {index}."
            ),
            Self::Gain(gain) => write!(
                f,
                "kazanc -60 ile 30 dB arasinda olmali; arguman uretilmedi. (Parameter 'filters')\nActual value was {gain}."
            ),
            Self::UnknownDevice { message, .. } => f.write_str(message),
            Self::InputIndexOverflow => f.write_str(
                "Specified argument was out of the range of valid values. (Parameter 'count')",
            ),
        }
    }
}

impl std::error::Error for AudioError {}

pub fn push_to_talk_command(open: bool) -> String {
    format!("c{PUSH_TO_TALK_TARGET} -1 volume {}\n", u8::from(open))
}

pub fn uses_push_to_talk(plan: Option<&AudioCapturePlan>) -> bool {
    plan.and_then(|p| p.filter_complex.as_deref())
        .is_some_and(|graph| graph.contains(PUSH_TO_TALK_TARGET))
}

pub fn uses_loopback(plan: Option<&AudioCapturePlan>) -> bool {
    plan.is_some_and(|p| {
        p.inputs.iter().any(|arg| {
            arg.strip_prefix(LOOPBACK_PIPE).is_some_and(|rest| {
                rest.is_empty()
                    || rest
                        .strip_prefix("-app-")
                        .is_some_and(|name| !name.is_empty())
            })
        })
    })
}

pub fn build(
    selection: &AudioCaptureSelection,
    listed: &[AudioCaptureDevice],
    first: i32,
    layout: AudioTrackLayout,
    filters: AudioFilterOptions,
) -> Result<AudioCapturePlan, AudioError> {
    if first < 0 {
        return Err(AudioError::FirstInputIndex(first));
    }
    if filters.gain_db < MIN_GAIN_DB || filters.gain_db > MAX_GAIN_DB {
        let gain = if filters.gain_db == f64::INFINITY {
            "Infinity".into()
        } else if filters.gain_db == f64::NEG_INFINITY {
            "-Infinity".into()
        } else {
            bicim(filters.gain_db, "0.###############")
        };
        return Err(AudioError::Gain(gain));
    }

    let selected = [
        (selection.microphone.as_ref(), AudioSourceRole::Microphone),
        (
            selection.system_audio.as_ref(),
            AudioSourceRole::SystemAudio,
        ),
    ];
    let chosen: Vec<_> = selected
        .into_iter()
        .filter_map(|(device, role)| device.map(|d| verify(d, role, listed)))
        .collect::<Result<_, _>>()?;
    let count = chosen.len() as i32;
    if count == 0 {
        return Ok(AudioCapturePlan::default());
    }
    let mut inputs = Vec::new();
    for device in chosen {
        inputs.extend(input_arguments(device)?);
    }

    let chain = filter_chain(filters);
    let separate = layout == AudioTrackLayout::SeparateTracks && count > 1;
    let mut mic = chain.clone();
    let ptt = filters.push_to_talk && selection.microphone.is_some();
    if ptt {
        mic = Some(match &chain {
            Some(chain) => format!("{PUSH_TO_TALK_TARGET}=0,{chain}"),
            None => format!("{PUSH_TO_TALK_TARGET}=0"),
        });
    }
    if count == 2 && first == i32::MAX && chain.is_none() && !ptt {
        return Err(AudioError::InputIndexOverflow);
    }

    let mut branches = Vec::new();
    let mut maps = Vec::new();
    for track in 0..count {
        let source = format!("{}:a", first.wrapping_add(track));
        let chain = if track == 0 { &mic } else { &chain };
        if let Some(chain) = chain {
            let output = if count == 1 {
                "[aout]".to_owned()
            } else if separate {
                format!("[aout{track}]")
            } else {
                format!("[amix{track}]")
            };
            branches.push(format!("[{source}]{chain}{output}"));
            maps.push(output);
        } else {
            maps.push(source);
        }
    }

    if count > 1 && !separate {
        let labels: String = maps
            .iter()
            .map(|map| {
                if map.starts_with('[') {
                    map.clone()
                } else {
                    format!("[{map}]")
                }
            })
            .collect();
        branches.push(format!(
            "{labels}amix=inputs={count}:duration=longest:dropout_transition=0[aout]"
        ));
        maps = vec!["[aout]".into()];
    }
    Ok(AudioCapturePlan {
        inputs,
        filter_complex: (!branches.is_empty()).then(|| branches.join(";")),
        maps,
        input_count: count,
    })
}

pub fn filter_chain(options: AudioFilterOptions) -> Option<String> {
    let mut links = Vec::new();
    if options.gain_db != 0.0 {
        let gain = if options.gain_db.is_nan() {
            "NaN".into()
        } else {
            bicim(options.gain_db, "0.##")
        };
        links.push(format!("volume={gain}dB"));
    }
    for (enabled, name) in [
        (options.noise_gate, "agate"),
        (options.noise_suppression, "afftdn"),
        (options.compressor, "acompressor"),
        (options.limiter, "alimiter"),
    ] {
        if enabled {
            links.push(name.into());
        }
    }
    (!links.is_empty()).then(|| links.join(","))
}

pub fn input_arguments(device: &AudioCaptureDevice) -> Result<Vec<String>, AudioError> {
    let reference = device.reference();
    if reference.trim().is_empty() {
        return Err(unknown(device, "cihazin ffmpeg referansi bos.".into()));
    }
    Ok(match device.backend {
        CaptureBackend::DirectShow => args([
            "-f",
            "dshow",
            "-i",
            &format!("audio={}", escape_direct_show(reference)),
        ]),
        CaptureBackend::AvFoundation => {
            args(["-f", "avfoundation", "-i", &format!(":{reference}")])
        }
        CaptureBackend::PulseAudio => args(["-f", "pulse", "-i", reference]),
        CaptureBackend::WasapiLoopback => args([
            "-f",
            "s16le",
            "-ar",
            &LOOPBACK_SAMPLE_RATE.to_string(),
            "-ac",
            &LOOPBACK_CHANNELS.to_string(),
            "-i",
            reference,
        ]),
    })
}

pub fn escape_direct_show(value: &str) -> String {
    value.replace('\\', "\\\\").replace(':', "\\:")
}

fn unknown(device: &AudioCaptureDevice, message: String) -> AudioError {
    AudioError::UnknownDevice {
        name: device.name.clone(),
        message,
    }
}

fn verify<'a>(
    device: &AudioCaptureDevice,
    expected: AudioSourceRole,
    listed: &'a [AudioCaptureDevice],
) -> Result<&'a AudioCaptureDevice, AudioError> {
    let mut named = listed
        .iter()
        .filter(|d| d.backend == device.backend && ordinal_ignore_case(&d.name, &device.name));
    let first = named.next().ok_or_else(|| {
        unknown(
            device,
            format!(
                "\"{}\" {:?} listesinde yok ({} cihaz listelendi); arguman uretilmedi.",
                device.name,
                device.backend,
                listed.len()
            ),
        )
    })?;
    std::iter::once(first).chain(named).find(|d| d.role == expected)
        .ok_or_else(|| unknown(device, format!(
            "\"{}\" {:?} olarak listelendi, {expected:?} olarak secildi; arguman uretilmedi.",
            device.name, first.role
        )))
}

pub(crate) fn ordinal_uppercase(c: char) -> char {
    let mut upper = c.to_uppercase();
    let first = upper.next().unwrap_or(c);
    if upper.next().is_some() || (first.is_ascii() && !c.is_ascii()) {
        c
    } else {
        first
    }
}

pub(crate) fn ordinal_ignore_case(a: &str, b: &str) -> bool {
    a.chars()
        .map(ordinal_uppercase)
        .eq(b.chars().map(ordinal_uppercase))
}
