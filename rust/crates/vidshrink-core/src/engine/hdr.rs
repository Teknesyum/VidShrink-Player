use super::codec::args;
use super::plan::{CodecPreference, EncoderAvailability, EncoderProbeState, HdrPolicy};
use super::strategy::CompressionRegime;
use crate::media::MediaInfo;
use crate::sayi::bicim;

pub const TONEMAP_FILTER: &str = "zscale=t=linear:npl=100,tonemap=hable:desat=0,zscale=p=bt709:t=bt709:m=bt709:r=limited,format=yuv420p";
pub const DOLBY_VISION_ARGS: [&str; 2] = ["-dolbyvision", "1"];
pub const MP4_DOLBY_VISION_ARGS: [&str; 2] = ["-strict", "unofficial"];
pub const DARK_MEAN_LUMA_THRESHOLD: f64 = 44.0;
pub const DARK_ENGINE_CODEC: &str = "libsvtav1";
pub const DARK_CODEC: &str = "libx265";

#[derive(Debug, Clone, PartialEq, Default)]
pub struct HdrResolution {
    pub pixel_format: String,
    pub video_filter: Option<String>,
    pub color_args: Vec<String>,
    pub policy_changed: bool,
    pub not_measured: bool,
    pub dolby_vision_carried: bool,
    pub dynamic_metadata_dropped: bool,
    pub hdr10_plus_bridge: bool,
    pub hdr10_plus_on_svt_av1: bool,
}

enum Hdr10Support {
    Yes,
    No,
    NotMeasured,
}

type Availability<'a> = Option<&'a dyn EncoderAvailability>;

fn is_software_hdr10(codec: &str) -> bool {
    is_x265(codec) || is_svt(codec)
}

fn is_x265(codec: &str) -> bool {
    codec.eq_ignore_ascii_case("libx265")
}

fn is_svt(codec: &str) -> bool {
    codec.eq_ignore_ascii_case("libsvtav1")
}

fn supports_hdr10(codec: &str, availability: Availability<'_>) -> Hdr10Support {
    let evet = |v: bool| {
        if v {
            Hdr10Support::Yes
        } else {
            Hdr10Support::No
        }
    };
    if is_software_hdr10(codec) {
        return match availability.map(|a| a.encoder_state(codec)) {
            Some(EncoderProbeState::Unmeasured) => Hdr10Support::NotMeasured,
            state => evet(state.is_none_or(|s| s == EncoderProbeState::Working)),
        };
    }
    if availability.and_then(|a| a.hdr10_state(codec)) == Some(EncoderProbeState::Unmeasured) {
        return Hdr10Support::NotMeasured;
    }
    evet(
        availability
            .and_then(|a| a.hdr10_pixel_format(codec))
            .is_some(),
    )
}

pub fn resolve(
    info: &MediaInfo,
    requested: HdrPolicy,
    codec: &str,
    availability: Availability<'_>,
    dolby_vision_carriable: bool,
) -> HdrResolution {
    if !info.is_hdr {
        return HdrResolution {
            pixel_format: "yuv420p".into(),
            ..HdrResolution::default()
        };
    }
    let support = supports_hdr10(codec, availability);
    let preserve = requested == HdrPolicy::Preserve;
    let not_measured = preserve && matches!(support, Hdr10Support::NotMeasured);
    let policy_changed = preserve && matches!(support, Hdr10Support::No);
    if !preserve || policy_changed {
        return HdrResolution {
            pixel_format: "yuv420p".into(),
            video_filter: Some(TONEMAP_FILTER.into()),
            color_args: args(&[
                "-color_primaries",
                "bt709",
                "-color_trc",
                "bt709",
                "-colorspace",
                "bt709",
            ]),
            policy_changed,
            ..HdrResolution::default()
        };
    }
    let mut color_args = Vec::new();
    for (flag, value) in [
        ("-color_primaries", &info.color_primaries),
        ("-color_trc", &info.color_transfer),
        ("-colorspace", &info.color_space),
    ] {
        if let Some(value) = value {
            color_args.extend(args(&[flag, value]));
        }
    }
    if is_x265(codec) {
        let mut params = "hdr10-opt=1".to_owned();
        for (key, value) in [
            ("colorprim", &info.color_primaries),
            ("transfer", &info.color_transfer),
            ("colormatrix", &info.color_space),
            ("master-display", &info.mastering_display_metadata),
            ("max-cll", &info.content_light_level),
        ] {
            if let Some(value) = value {
                params += &format!(":{key}={value}");
            }
        }
        color_args.extend(["-x265-params".into(), params]);
    } else if is_svt(codec) {
        if let Some(params) = svt_av1_static_params(info) {
            color_args.extend(["-svtav1-params".into(), params]);
        }
    }
    let carried = dolby_vision_carriable && carries_dolby_vision(info, codec);
    let bridge = info.has_hdr10_plus && is_x265(codec);
    HdrResolution {
        pixel_format: availability
            .and_then(|a| a.hdr10_pixel_format(codec))
            .unwrap_or_else(|| "yuv420p10le".into()),
        video_filter: None,
        color_args,
        policy_changed: false,
        not_measured,
        dolby_vision_carried: carried,
        dynamic_metadata_dropped: info.has_hdr10_plus && !bridge
            || info.has_dolby_vision() && !carried,
        hdr10_plus_bridge: bridge,
        hdr10_plus_on_svt_av1: info.has_hdr10_plus && is_svt(codec),
    }
}

pub fn hdr10_plus_codec(
    info: &MediaInfo,
    requested: HdrPolicy,
    codec: &str,
    availability: Availability<'_>,
) -> Option<&'static str> {
    let wanted = info.is_hdr
        && info.has_hdr10_plus
        && requested == HdrPolicy::Preserve
        && !is_x265(codec)
        && availability.is_none_or(|a| a.has_encoder("libx265"));
    (wanted && !matches!(supports_hdr10("libx265", availability), Hdr10Support::No))
        .then_some("libx265")
}

pub fn svt_av1_static_params(info: &MediaInfo) -> Option<String> {
    let mastering = info
        .mastering_display_metadata
        .as_deref()
        .and_then(svt_av1_mastering_display)
        .map(|m| format!("mastering-display={m}"));
    let light = info
        .content_light_level
        .as_deref()
        .filter(|cll| {
            cll.split_once(',')
                .is_some_and(|(a, b)| digits(a) && digits(b))
        })
        .map(|cll| format!("content-light={cll}"));
    let parts: Vec<_> = mastering.into_iter().chain(light).collect();
    (!parts.is_empty()).then(|| parts.join(":"))
}

fn digits(text: &str) -> bool {
    !text.is_empty() && text.bytes().all(|b| b.is_ascii_digit())
}

pub fn svt_av1_mastering_display(x265: &str) -> Option<String> {
    let mut rest = x265;
    let mut parts = Vec::new();
    for (name, scale, format) in [
        ("G", 50000.0, "0.#####"),
        ("B", 50000.0, "0.#####"),
        ("R", 50000.0, "0.#####"),
        ("WP", 50000.0, "0.#####"),
        ("L", 10000.0, "0.####"),
    ] {
        let (inside, after) = rest
            .strip_prefix(name)?
            .strip_prefix('(')?
            .split_once(')')?;
        let (a, b) = inside.split_once(',')?;
        let fraction = |text: &str| {
            digits(text)
                .then(|| text.parse::<i64>().ok())
                .flatten()
                .map(|v| bicim(v as f64 / scale, format))
        };
        parts.push(format!("{name}({},{})", fraction(a)?, fraction(b)?));
        rest = after;
    }
    rest.is_empty().then(|| parts.concat())
}

pub fn carries_dolby_vision(info: &MediaInfo, codec: &str) -> bool {
    info.dolby_vision_profile == Some(8)
        && info.dolby_vision_compatibility_id == Some(1)
        && is_software_hdr10(codec)
}

pub fn is_dark(mean_luma: Option<f64>) -> bool {
    mean_luma.is_some_and(|l| l.is_finite() && l > 0.0 && l < DARK_MEAN_LUMA_THRESHOLD)
}

pub fn is_hdr_source(info: &MediaInfo) -> bool {
    info.is_hdr
        || info.color_transfer.as_deref().is_some_and(|t| {
            t.eq_ignore_ascii_case("smpte2084") || t.eq_ignore_ascii_case("arib-std-b67")
        })
}

pub fn dark_switch_applies(
    requested: CodecPreference,
    locked_codec: Option<&str>,
    regime: CompressionRegime,
    engine_codec: &str,
    mean_luma: Option<f64>,
    hdr_source: bool,
) -> bool {
    requested == CodecPreference::Auto
        && !hdr_source
        && locked_codec.is_none()
        && regime.is_heavy()
        && engine_codec.eq_ignore_ascii_case(DARK_ENGINE_CODEC)
        && is_dark(mean_luma)
}
