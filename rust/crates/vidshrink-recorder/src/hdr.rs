use crate::{
    arguments::{pixel_format_argument, pixel_formats_for, profiles_for, vp9_profile_for},
    geometry::capture_area,
    *,
};
use serde::{Deserialize, Serialize};
use vidshrink_core::{
    engine::{codec, hdr},
    sayi::{bicim, yuvarla},
};

pub const DEFAULT_SDR_WHITE_NITS: f64 = 203.0;
pub const DEFAULT_PEAK_NITS: f64 = 1000.0;
pub const SDR_WHITE_ASSUMED_LOG_LINE: &str =
    "recorder: SDR white level unreadable, assumed 203 nits";
const HDR_FRAME_CHAIN: &str = concat!(
    "scale=out_color_matrix=bt2020:out_range=tv,format=yuv444p10le,",
    "limiter=min=64:max=940:planes=1,limiter=min=64:max=960:planes=6,",
    "setparams=color_primaries=bt2020:color_trc=smpte2084:colorspace=bt2020nc:range=tv",
);

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HdrStaticMetadata {
    pub master_display: String,
    pub content_light: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
pub enum HdrCodecOutcome {
    Unchanged,
    SwitchedToHevc,
    NoHevc,
}

pub fn ddagrab_target(r: &RecorderRequest) -> Option<(&DdaOutput, RecorderRegion)> {
    let area = capture_area(r)?;
    let even = area.even();
    if even.width < 2 || even.height < 2 {
        return None;
    }
    for output in &r.dda_outputs {
        let x = area.x.wrapping_sub(output.x);
        let y = area.y.wrapping_sub(output.y);
        if x >= 0
            && y >= 0
            && x.wrapping_add(even.width) <= output.width
            && y.wrapping_add(even.height) <= output.height
        {
            return Some((output, RecorderRegion { x, y, ..even }));
        }
    }
    if r.target != RecorderTargetKind::Window {
        return None;
    }
    let mut touched = r.dda_outputs.iter().filter_map(|o| {
        area.intersection(RecorderRegion {
            x: o.x,
            y: o.y,
            width: o.width,
            height: o.height,
        })
        .map(|rect| (o, rect))
    });
    let mut best = touched.next()?;
    let mut allow_clip = best.0.hdr;
    let mut count = 1;
    for (output, rect) in touched {
        count += 1;
        allow_clip |= output.hdr;
        if rect.area() > best.1.area() {
            best = (output, rect);
        }
    }
    let (output, rect) = best;
    let local = RecorderRegion {
        x: rect.x.wrapping_sub(output.x),
        y: rect.y.wrapping_sub(output.y),
        ..rect.even()
    };
    (local.width >= 2 && local.height >= 2 && (count == 1 || allow_clip)).then_some((output, local))
}

pub fn window_clipped(r: &RecorderRequest) -> bool {
    r.target == RecorderTargetKind::Window
        && r.window_region
            .zip(ddagrab_target(r))
            .is_some_and(|(window, (_, local))| {
                let window = window.even();
                local.width < window.width || local.height < window.height
            })
}

pub fn ddagrab_blocker(r: &RecorderRequest) -> DdagrabFallback {
    use DdagrabFallback::*;
    if r.platform != HostPlatform::Windows {
        Unavailable
    } else if r.dda_outputs.is_empty() {
        NoOutputs
    } else if r.target == RecorderTargetKind::Window && r.window_region.is_none() {
        NoWindowRect
    } else if ddagrab_target(r).is_none() {
        OutsideOneOutput
    } else {
        None
    }
}

pub fn choose_capture(
    mut r: RecorderRequest,
    ddagrab_works: bool,
) -> (RecorderRequest, DdagrabFallback) {
    use DdagrabFallback::*;
    if r.platform != HostPlatform::Windows
        || matches!(
            r.target,
            RecorderTargetKind::AudioOnly | RecorderTargetKind::Device
        )
    {
        r.capture = RecorderCapture::Gdigrab;
        return (r, None);
    }
    let mut reason = ddagrab_blocker(&r);
    if reason == None && !ddagrab_works {
        reason = Unavailable;
    }
    r.capture = if reason == None {
        RecorderCapture::Ddagrab
    } else {
        RecorderCapture::Gdigrab
    };
    r.capture_fallback = reason;
    (r, reason)
}

pub(crate) fn ddagrab_input(r: &RecorderRequest) -> Vec<String> {
    let (output, local) = ddagrab_target(r).expect("validated Desktop Duplication target");
    let mut source = format!(
        "ddagrab=output_idx={}:framerate={}:draw_mouse={}",
        output.index,
        r.fps,
        u8::from(r.show_cursor)
    );
    if local.x != 0 || local.y != 0 || local.width != output.width || local.height != output.height
    {
        source.push_str(&format!(
            ":offset_x={}:offset_y={}:video_size={}",
            local.x,
            local.y,
            local.size()
        ));
    }
    if hdr_capture(r) {
        source.push_str(":output_fmt=10bit,hwdownload,format=x2bgr10,");
        source.push_str(HDR_FRAME_CHAIN);
    } else if hdr_tonemap_capture(r) {
        source.push_str(":output_fmt=10bit,hwdownload,format=x2bgr10,");
        source.push_str(&hdr_sdr_chain(sdr_white(r), peak_nits(r)));
    } else {
        source.push_str(",hwdownload,format=bgra");
    }
    args(["-f", "lavfi", "-i", &source])
}

fn read_sdr_white(r: &RecorderRequest) -> Option<f64> {
    ddagrab_target(r)
        .and_then(|(o, _)| o.sdr_white_nits)
        .filter(|w| w.is_finite() && *w >= 80.0)
}

pub fn sdr_white(r: &RecorderRequest) -> f64 {
    read_sdr_white(r).unwrap_or(DEFAULT_SDR_WHITE_NITS)
}

pub fn sdr_white_assumed(r: &RecorderRequest) -> bool {
    hdr_tonemap_capture(r) && read_sdr_white(r).is_none()
}

pub fn peak_nits(r: &RecorderRequest) -> f64 {
    ddagrab_target(r)
        .and_then(|(o, _)| o.display)
        .map(|d| d.max_nits)
        .filter(|m| m.is_finite() && *m >= 1.0)
        .unwrap_or(DEFAULT_PEAK_NITS)
}

pub fn hdr_sdr_chain(white: f64, peak: f64) -> String {
    let white = if white.is_finite() && white >= 80.0 {
        white
    } else {
        DEFAULT_SDR_WHITE_NITS
    };
    let peak = if peak.is_finite() {
        peak
    } else {
        DEFAULT_PEAK_NITS
    }
    .max(white * 1.05)
        / white;
    let decimal = |value| bicim(yuvarla(value, 4), "0.####");
    format!(
        concat!(
            "zscale=tin=smpte2084:pin=bt2020:rin=full:t=linear:p=bt709:npl={},format=gbrpf32le,",
            "tonemap=mobius:param=0.99:desat=0:peak={},",
            "zscale=tin=linear:pin=bt709:rin=full:t=iec61966-2-1:p=bt709:r=full,format=gbrp,format=bgra"
        ),
        decimal(white),
        decimal(peak)
    )
}

fn hdr_display(r: &RecorderRequest) -> bool {
    r.platform == HostPlatform::Windows
        && r.capture == RecorderCapture::Ddagrab
        && ddagrab_target(r).is_some_and(|(o, _)| o.hdr)
}

pub fn hdr_capture(r: &RecorderRequest) -> bool {
    hdr_display(r) && !r.hdr_to_sdr && hdr_pixel_format(r).is_some()
}

pub fn hdr_lost(r: &RecorderRequest) -> bool {
    hdr_display(r) && !r.hdr_to_sdr && hdr_pixel_format(r).is_none()
}

pub fn hdr_tonemap_capture(r: &RecorderRequest) -> bool {
    hdr_display(r) && r.hdr_to_sdr && r.can_tonemap
}

pub fn hdr_tonemap_missing(r: &RecorderRequest) -> bool {
    hdr_display(r) && r.hdr_to_sdr && !r.can_tonemap
}

pub fn hdr_on_gdigrab(r: &RecorderRequest) -> bool {
    r.platform == HostPlatform::Windows
        && r.capture == RecorderCapture::Gdigrab
        && !matches!(
            r.target,
            RecorderTargetKind::AudioOnly | RecorderTargetKind::Device
        )
        && ddagrab_target(r).map_or_else(|| r.dda_outputs.iter().any(|o| o.hdr), |(o, _)| o.hdr)
}

pub fn is_h264(codec: &str) -> bool {
    let codec = codec.to_ascii_lowercase();
    codec == "libx264" || codec.starts_with("h264_")
}

pub fn hdr_hevc_order(codec: &str) -> Vec<&'static str> {
    if !is_h264(codec) {
        return Vec::new();
    }
    let same = match codec.to_ascii_lowercase().as_str() {
        "h264_nvenc" => Some("hevc_nvenc"),
        "h264_amf" => Some("hevc_amf"),
        "h264_qsv" => Some("hevc_qsv"),
        _ => None,
    };
    same.into_iter()
        .chain(
            ["hevc_nvenc", "hevc_amf", "hevc_qsv", "libx265"]
                .into_iter()
                .filter(|&c| Some(c) != same),
        )
        .filter(|c| pixel_formats_for(c).contains(&"yuv420p10le"))
        .collect()
}

pub fn hdr_hevc_codec(codec: &str, mut works: impl FnMut(&str) -> bool) -> Option<&'static str> {
    is_h264(codec).then(|| {
        hdr_hevc_order(codec)
            .into_iter()
            .find(|c| works(c))
            .unwrap_or("")
    })
}

pub fn with_hdr_codec(
    mut r: RecorderRequest,
    works: impl FnMut(&str) -> bool,
) -> (RecorderRequest, HdrCodecOutcome) {
    use HdrCodecOutcome::*;
    let choice = if hdr_capture(&r) {
        hdr_hevc_codec(&r.video_codec, works)
    } else {
        None
    };
    let outcome = match choice {
        None => Unchanged,
        Some("") => {
            r.hdr_to_sdr = true;
            NoHevc
        }
        Some(codec) => {
            r.video_codec = codec.into();
            r.profile = None;
            r.tune = None;
            SwitchedToHevc
        }
    };
    (r, outcome)
}

pub(crate) fn sdr_colour(r: &RecorderRequest) -> bool {
    r.platform == HostPlatform::Windows
        && r.target != RecorderTargetKind::AudioOnly
        && !hdr_capture(r)
        && !r.gif_capture
        && r.container != RecorderContainer::Gif
}

pub(crate) fn sdr_color_space(r: &RecorderRequest) -> &str {
    nonblank(r.color_space.as_deref()).unwrap_or("bt709")
}

pub(crate) fn sdr_color_range(r: &RecorderRequest) -> &str {
    nonblank(r.color_range.as_deref()).unwrap_or("tv")
}

pub(crate) fn output_pixel_format(r: &RecorderRequest) -> String {
    codec::output_pixel_format(
        &r.video_codec,
        pixel_format_argument(&r.video_codec, &r.pixel_format),
    )
}

pub(crate) fn sdr_colour_link(r: &RecorderRequest) -> String {
    let (matrix, space) = match sdr_color_space(r).to_ascii_lowercase().as_str() {
        "bt470bg" => ("bt470", "bt470bg"),
        "smpte170m" => ("smpte170m", "smpte170m"),
        "smpte240m" => ("smpte240m", "smpte240m"),
        "bt2020nc" | "bt2020c" => ("bt2020", "bt2020nc"),
        _ => ("bt709", "bt709"),
    };
    let range = if contains_ignore_case(&["pc", "full", "jpeg"], sdr_color_range(r)) {
        "pc"
    } else {
        "tv"
    };
    let format = output_pixel_format(r);
    format!(
        "scale=out_color_matrix={matrix}:out_range={range},format={format},setparams=color_primaries=bt709:color_trc=bt709:colorspace={space}:range={range}"
    )
}

pub(crate) fn hdr_pixel_format(r: &RecorderRequest) -> Option<&'static str> {
    if r.container == RecorderContainer::Gif {
        return None;
    }
    let wanted = match r.pixel_format.to_ascii_lowercase().as_str() {
        "yuv422p" | "yuv422p10le" => "yuv422p10le",
        "yuv444p" | "yuv444p10le" => "yuv444p10le",
        _ => "yuv420p10le",
    };
    let formats = pixel_formats_for(&r.video_codec);
    [wanted, "yuv420p10le"]
        .into_iter()
        .find(|p| formats.contains(p))
}

pub(crate) fn hdr_profile<'a>(r: &'a RecorderRequest, format: &str) -> Option<&'a str> {
    let profile = nonblank(r.profile.as_deref())?;
    let allowed = profiles_for(&r.video_codec);
    if allowed == arguments::VP9_PROFILES {
        return vp9_profile_for(format);
    }
    if allowed == arguments::HEVC_PROFILES && profile == "main" {
        return Some("main10");
    }
    if allowed != arguments::H264_PROFILES {
        return Some(profile);
    }
    Some(match format {
        "yuv420p10le" if matches!(profile, "baseline" | "main" | "high") => "high10",
        "yuv422p10le" if !matches!(profile, "high422" | "high444") => "high422",
        "yuv444p10le" => "high444",
        _ => profile,
    })
}

pub fn hdr_static(r: &RecorderRequest) -> Option<HdrStaticMetadata> {
    if !hdr_capture(r) {
        return None;
    }
    let display = ddagrab_target(r)?.0.display?;
    if !display.max_nits.is_finite() || display.max_nits < 1.0 {
        return None;
    }
    let mut xy = [
        display.green_x,
        display.green_y,
        display.blue_x,
        display.blue_y,
        display.red_x,
        display.red_y,
        display.white_x,
        display.white_y,
    ];
    if xy.iter().any(|v| !v.is_finite() || *v <= 0.0 || *v >= 1.0) {
        xy = [0.170, 0.797, 0.131, 0.046, 0.708, 0.292, 0.3127, 0.3290];
    }
    let [gx, gy, bx, by, rx, ry, wx, wy] = xy.map(|v| yuvarla(v * 50_000.0, 0) as i32);
    let min = if display.min_nits.is_finite() {
        display.min_nits.clamp(0.0, display.max_nits)
    } else {
        0.0
    };
    let max = bicim(yuvarla(display.max_nits * 10_000.0, 0), "0");
    let min = bicim(yuvarla(min * 10_000.0, 0), "0");
    let cll = yuvarla(display.max_nits, 0) as i32;
    let fall = if display.max_full_frame_nits.is_finite() && display.max_full_frame_nits >= 1.0 {
        cll.min(yuvarla(display.max_full_frame_nits, 0) as i32)
    } else {
        cll
    };
    Some(HdrStaticMetadata {
        master_display: format!("G({gx},{gy})B({bx},{by})R({rx},{ry})WP({wx},{wy})L({max},{min})"),
        content_light: format!("{cll},{fall}"),
    })
}

pub(crate) fn hdr_static_args(r: &RecorderRequest) -> Vec<String> {
    let Some(HdrStaticMetadata {
        master_display,
        content_light,
    }) = hdr_static(r)
    else {
        return Vec::new();
    };
    match r.video_codec.to_ascii_lowercase().as_str() {
        "libx265" => args([
            "-x265-params",
            &format!("hdr10=1:master-display={master_display}:max-cll={content_light}"),
        ]),
        "libx264" => args([
            "-x264-params",
            &format!("mastering-display={master_display}:cll={content_light}"),
        ]),
        "libsvtav1" => {
            hdr::svt_av1_mastering_display(&master_display).map_or_else(Vec::new, |svt| {
                args([
                    "-svtav1-params",
                    &format!("mastering-display={svt}:content-light={content_light}"),
                ])
            })
        }
        _ => Vec::new(),
    }
}
