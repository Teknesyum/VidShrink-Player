use super::PlanError;
use super::arguments;
use super::codec::{self, HostPlatform};
use super::complexity::ComplexityProfile;
use super::hdr;
use super::options::{AdviceCode, PlanOptions};
use super::plan::{
    AudioCodecChoice, CodecPreference, EncoderAvailability, EncoderFallbackCause,
    EncoderProbeState, Intent,
};
use super::strategy::{CompressionRegime, SpeedMode};
use crate::media::MediaInfo;
use crate::sayi::yuvarla;

const LOCKABLE_CODECS: [&str; 21] = [
    "libx264",
    "libx265",
    "libsvtav1",
    "h264_nvenc",
    "hevc_nvenc",
    "av1_nvenc",
    "h264_qsv",
    "hevc_qsv",
    "av1_qsv",
    "h264_amf",
    "hevc_amf",
    "av1_amf",
    "h264_mf",
    "hevc_mf",
    "av1_mf",
    "h264_videotoolbox",
    "hevc_videotoolbox",
    "h264_vaapi",
    "hevc_vaapi",
    "av1_vaapi",
    "libvpx-vp9",
];

#[derive(Debug, Clone, Copy)]
pub struct ProbeState {
    pub not_measured: bool,
    pub codec_not_measured: bool,
    pub preferred_in_build: bool,
    pub preferred_state: EncoderProbeState,
}

impl Default for ProbeState {
    fn default() -> Self {
        Self {
            not_measured: false,
            codec_not_measured: false,
            preferred_in_build: true,
            preferred_state: EncoderProbeState::NotWorking,
        }
    }
}

impl ProbeState {
    fn mark_unmeasured(&mut self) {
        self.not_measured = true;
        self.codec_not_measured = true;
    }

    pub fn fallback_cause(&self) -> EncoderFallbackCause {
        if !self.preferred_in_build {
            EncoderFallbackCause::NotInBuild
        } else if self.preferred_state == EncoderProbeState::Unmeasured {
            EncoderFallbackCause::NotMeasured
        } else {
            EncoderFallbackCause::NotWorking
        }
    }
}

type Availability<'a> = Option<&'a dyn EncoderAvailability>;

pub fn preferred_codec(pref: CodecPreference) -> &'static str {
    match pref {
        CodecPreference::MaxCompression => "libsvtav1",
        CodecPreference::Fast => "h264_nvenc",
        _ => "libx264",
    }
}

fn fallback_codec(pref: CodecPreference) -> &'static str {
    match pref {
        CodecPreference::MaxCompression => "libx265",
        _ => "libx264",
    }
}

pub fn is_lockable_codec_on(name: &str, platform: HostPlatform) -> bool {
    let name = name.trim();
    LOCKABLE_CODECS.iter().any(|c| c.eq_ignore_ascii_case(name))
        && codec::is_offered_on(name, platform)
}

pub fn normalize_locked_codec(
    locked: Option<&str>,
    platform: HostPlatform,
) -> Result<Option<&'static str>, PlanError> {
    let Some(name) = locked.map(str::trim).filter(|l| !l.is_empty()) else {
        return Ok(None);
    };
    LOCKABLE_CODECS
        .iter()
        .find(|c| c.eq_ignore_ascii_case(name) && codec::is_offered_on(c, platform))
        .map(|c| Some(*c))
        .ok_or_else(|| PlanError::UnknownLockedCodec(name.to_owned()))
}

pub fn locked_fallback_codec(name: &str) -> &'static str {
    let fallback = match codec::family(name).as_str() {
        "av1" => "libsvtav1",
        "hevc" => "libx265",
        _ => "libx264",
    };
    if fallback.eq_ignore_ascii_case(name) {
        "libx264"
    } else {
        fallback
    }
}

pub fn pick_locked_codec(
    locked: &str,
    availability: Availability,
    probe: &mut ProbeState,
) -> String {
    let Some(availability) = availability else {
        return locked.to_owned();
    };
    if !availability.has_encoder(locked) {
        probe.preferred_in_build = false;
        return locked_fallback_codec(locked).to_owned();
    }
    let state = availability.encoder_state(locked);
    probe.preferred_state = state;
    match state {
        EncoderProbeState::Unmeasured => {
            probe.mark_unmeasured();
            locked.to_owned()
        }
        EncoderProbeState::Working => locked.to_owned(),
        EncoderProbeState::NotWorking => locked_fallback_codec(locked).to_owned(),
    }
}

pub fn suggested_codec(
    info: &MediaInfo,
    regime: CompressionRegime,
    preference: CodecPreference,
    availability: Availability,
    mean_luma: Option<f64>,
) -> String {
    let suggested = pick_codec(preference, availability, &mut ProbeState::default());
    if hdr::dark_switch_applies(
        CodecPreference::Auto,
        None,
        regime,
        suggested,
        mean_luma,
        hdr::is_hdr_source(info),
    ) && dark_codec_usable(availability, &mut ProbeState::default())
    {
        hdr::DARK_CODEC.to_owned()
    } else {
        suggested.to_owned()
    }
}

pub fn dark_codec_usable(availability: Availability, probe: &mut ProbeState) -> bool {
    let Some(availability) = availability else {
        return true;
    };
    if !availability.has_encoder(hdr::DARK_CODEC) {
        return false;
    }
    match availability.encoder_state(hdr::DARK_CODEC) {
        EncoderProbeState::Unmeasured => {
            probe.mark_unmeasured();
            true
        }
        state => state == EncoderProbeState::Working,
    }
}

pub fn pick_codec(
    pref: CodecPreference,
    availability: Availability,
    probe: &mut ProbeState,
) -> &'static str {
    let preferred = preferred_codec(pref);
    let Some(availability) = availability.filter(|_| {
        matches!(
            pref,
            CodecPreference::MaxCompression | CodecPreference::Fast
        )
    }) else {
        return preferred;
    };
    if !availability.has_encoder(preferred) {
        probe.preferred_in_build = false;
        return fallback_codec(pref);
    }
    let state = availability.encoder_state(preferred);
    probe.preferred_state = state;
    match state {
        EncoderProbeState::Unmeasured => {
            probe.mark_unmeasured();
            preferred
        }
        EncoderProbeState::Working => preferred,
        EncoderProbeState::NotWorking => fallback_codec(pref),
    }
}

pub fn pick_fast_codec(
    pref: CodecPreference,
    order: &[&'static str],
    availability: Availability,
    probe: &mut ProbeState,
) -> &'static str {
    let Some(availability) = availability else {
        return order[0];
    };
    probe.preferred_in_build = availability.has_encoder(order[0]);
    let mut unmeasured = None;
    for (index, &candidate) in order.iter().enumerate() {
        let state = availability.encoder_state(candidate);
        if index == 0 {
            probe.preferred_state = state;
        }
        match state {
            EncoderProbeState::Unmeasured => {
                unmeasured.get_or_insert(candidate);
            }
            EncoderProbeState::Working => return candidate,
            EncoderProbeState::NotWorking => {}
        }
    }
    match unmeasured {
        Some(candidate) => {
            probe.mark_unmeasured();
            candidate
        }
        None => fallback_codec(pref),
    }
}

pub fn hardware_bitrate_yield(
    name: &str,
    complexity: &ComplexityProfile,
    scale: f64,
    fps: f64,
) -> f64 {
    if codec::is_hardware(name) && !complexity.applies_to(name, scale, fps) {
        codec::HARDWARE_BITRATE_YIELD
    } else {
        1.0
    }
}

pub fn hardware_delivery_bias(measured_efficiency: Option<f64>) -> f64 {
    match measured_efficiency {
        Some(y) if y.is_finite() && y > 0.0 => (1.0 / y).clamp(
            codec::HARDWARE_BITRATE_YIELD,
            1.0 / codec::HARDWARE_BITRATE_YIELD,
        ),
        _ => 1.0,
    }
}

pub fn pick_audio_codec(choice: AudioCodecChoice) -> &'static str {
    match choice {
        AudioCodecChoice::Ac3 => "ac3",
        AudioCodecChoice::Eac3 => "eac3",
        AudioCodecChoice::Flac => "flac",
        _ => "aac",
    }
}

pub fn pick_audio(
    info: &MediaInfo,
    options: &PlanOptions,
    regime: CompressionRegime,
    total_k: f64,
    notes: &mut Vec<AdviceCode>,
) -> (i32, Option<i32>) {
    if !info.has_audio() && options.external_audio.is_none() {
        return (0, None);
    }
    let from_source =
        info.has_audio() && !options.external_audio.as_ref().is_some_and(|a| a.replace);
    let stereo = !from_source || info.audio_channels >= 2;
    let mut base_k = match (options.intent == Intent::Archive, stereo) {
        (true, true) => 160,
        (true, false) => 112,
        (false, true) => 128,
        (false, false) => 96,
    };
    if from_source && info.audio_bitrate_bps > 0 {
        base_k = base_k.min(yuvarla(info.audio_bitrate_bps as f64 / 1000.0, 0) as i32);
    }
    let cap = total_k * regime.audio_budget_share();
    let mut audio_k = base_k;
    if f64::from(audio_k) > cap {
        audio_k = yuvarla(cap, 0) as i32;
    }
    audio_k = audio_k.max(24);
    if audio_k < base_k {
        notes.push(AdviceCode::AudioReduced);
    }
    let mut channels = None;
    if stereo && audio_k <= 56 {
        channels = Some(1);
        notes.push(AdviceCode::AudioMono);
    }
    (audio_k, channels)
}

pub fn pick_preset(name: &str, pref: CodecPreference, speed: SpeedMode, intent: Intent) -> String {
    let fast = speed == SpeedMode::Fast;
    if codec::is_hardware(name) {
        let default = arguments::default_preset(name);
        let preset = if fast {
            one_step_faster(name, default)
        } else {
            default.to_owned()
        };
        return if arguments::is_valid_preset(name, &preset) {
            preset
        } else {
            default.to_owned()
        };
    }
    if name == "libsvtav1" {
        return if intent == Intent::SocialMedia && !fast {
            "4"
        } else {
            "6"
        }
        .to_owned();
    }
    if codec::is_vp9(name) {
        return if fast || pref == CodecPreference::Fast {
            "4"
        } else {
            arguments::default_preset(name)
        }
        .to_owned();
    }
    if pref == CodecPreference::Fast {
        "medium"
    } else {
        "slow"
    }
    .to_owned()
}

fn one_step_faster(name: &str, preset: &str) -> String {
    let Some(level) = preset.strip_prefix('p').and_then(|l| l.parse::<i32>().ok()) else {
        return preset.to_owned();
    };
    let faster = format!("p{}", (level - 1).max(1));
    if arguments::is_valid_preset(name, &faster) {
        faster
    } else {
        preset.to_owned()
    }
}
