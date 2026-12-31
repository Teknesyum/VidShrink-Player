use super::codec::args;
use super::plan::{EncodeMode, EncodePlan, FrameRateMode};
use super::streams::{is_image_subtitle, is_text_subtitle};
use crate::media::{MediaInfo, SourceStream, StreamKind};
use crate::sayi::bicim;
use serde::{Deserialize, Serialize};
use std::fmt;

pub const DEINTERLACE_CHAIN: &str = "idet,bwdif=mode=send_frame:parity=auto:deint=interlaced";
pub const DETELECINE_CHAIN: &str = "fieldmatch,yadif=deint=interlaced,decimate";
pub const GRAYSCALE_FILTER: &str = "hue=s=0";
pub const DEBLOCK_FILTER: &str = "deblock=filter=strong:block=8";
pub const DEBAND_FILTER: &str = "deband";
pub const INTERPOLATE_FILTER_NAME: &str = "minterpolate";
pub const BURN_FILTER_NAME: &str = "subtitles";
pub const BURN_FONT_SIZE_MIN: i32 = 6;
pub const BURN_FONT_SIZE_MAX: i32 = 200;
pub const BURN_FONT_CHOICES: [&str; 7] = [
    "Arial",
    "Verdana",
    "Tahoma",
    "Segoe UI",
    "Times New Roman",
    "Courier New",
    "Georgia",
];
pub const BURN_FILE_EXTENSIONS: [&str; 3] = ["srt", "ass", "ssa"];
pub const SQUARE_PIXEL_FILTER: &str = "setsar=1";
pub const DETELECINE_FPS_FACTOR: f64 = 4.0 / 5.0;
pub const IDET_DOMINANT_SHARE: f64 = 0.25;
pub const IDET_PARITY_DOMINANCE: i32 = 10;
pub const OVERLAY_OUTPUT: &str = "[v]";

macro_rules! secim {
    ($ad:ident { $ilk:ident $(, $diger:ident)* }) => {
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
        pub enum $ad {
            #[default]
            $ilk,
            $($diger),*
        }
    };
}

secim!(DeinterlaceMode { Auto, Off, On });
secim!(DenoiseFilter {
    Off,
    NlMeans,
    Hqdn3d
});
secim!(FilterStrength {
    Medium,
    Light,
    Strong
});
secim!(SharpenMode {
    Off,
    Light,
    Medium,
    Strong
});
secim!(ChromaSmoothMode {
    Off,
    Light,
    Medium,
    Strong
});
secim!(TransposeMode {
    None,
    Clockwise,
    CounterClockwise,
    UpsideDown,
    FlipHorizontal,
    FlipVertical
});
secim!(ColorMatrixTarget {
    Keep,
    Bt709,
    Bt601,
    Bt2020
});
secim!(ColorRangeTarget {
    Keep,
    Limited,
    Full
});
secim!(ScaleAlgorithm {
    Lanczos,
    Bicubic,
    Bilinear,
    Spline,
    Neighbor
});

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CropRect {
    pub width: i32,
    pub height: i32,
    pub x: i32,
    pub y: i32,
}

impl fmt::Display for CropRect {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}:{}:{}:{}", self.width, self.height, self.x, self.y)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PadBorders {
    pub top: i32,
    pub bottom: i32,
    pub left: i32,
    pub right: i32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct IdetCounts {
    pub tff: i32,
    pub bff: i32,
    pub progressive: i32,
    pub undetermined: i32,
}

impl IdetCounts {
    pub fn parse(output: &str) -> Option<Self> {
        output
            .lines()
            .filter_map(|line| Self::parse_line(line.split_once("Multi frame detection:")?.1))
            .rfind(|counts| counts.total() > 0)
    }

    fn parse_line(line: &str) -> Option<Self> {
        let mut words = line.split(|c: char| c.is_whitespace() || c == ':');
        let mut next = |label: &str| {
            words
                .by_ref()
                .find(|w| !w.is_empty())
                .filter(|w| *w == label)?;
            words.by_ref().find(|w| !w.is_empty())?.parse().ok()
        };
        Some(Self {
            tff: next("TFF")?,
            bff: next("BFF")?,
            progressive: next("Progressive")?,
            undetermined: next("Undetermined")?,
        })
    }

    pub fn total(&self) -> i32 {
        self.tff + self.bff + self.progressive + self.undetermined
    }

    pub fn says_interlaced(&self) -> bool {
        let dominant = self.tff.max(self.bff);
        let minority = self.tff.min(self.bff);
        self.total() > 0
            && f64::from(dominant) >= IDET_DOMINANT_SHARE * f64::from(self.total())
            && minority * IDET_PARITY_DOMINANCE <= dominant
    }
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct VideoFilterOptions {
    pub deinterlace: DeinterlaceMode,
    pub detelecine: bool,
    pub denoise: DenoiseFilter,
    pub denoise_strength: FilterStrength,
    pub sharpen: SharpenMode,
    pub chroma_smooth: ChromaSmoothMode,
    pub deblock: bool,
    pub transpose: TransposeMode,
    pub pad: Option<PadBorders>,
    pub grayscale: bool,
    pub color_matrix: ColorMatrixTarget,
    pub deband: bool,
    pub crop: Option<CropRect>,
    pub scaler: ScaleAlgorithm,
    pub burn_subtitle: Option<i32>,
    pub burn_file: Option<String>,
    pub burn_font: Option<String>,
    pub burn_font_size: Option<i32>,
    pub burn_box: bool,
    pub burn_color: Option<String>,
}

impl VideoFilterOptions {
    pub fn changes_picture(&self) -> bool {
        self.deinterlace == DeinterlaceMode::On
            || self.detelecine
            || self.denoise != DenoiseFilter::Off
            || self.sharpen != SharpenMode::Off
            || self.chroma_smooth != ChromaSmoothMode::Off
            || self.deblock
            || self.transpose != TransposeMode::None
            || self.pad.is_some()
            || self.grayscale
            || self.color_matrix != ColorMatrixTarget::Keep
            || self.deband
            || self.crop.is_some()
            || self.burn_subtitle.is_some()
            || self.burn_file.is_some()
    }

    pub fn changes_picture_for(&self, info: &MediaInfo) -> bool {
        self.changes_picture() || deinterlaces(info, self)
    }
}

pub fn interpolate(fps: f64) -> String {
    format!("{INTERPOLATE_FILTER_NAME}=fps={}", bicim(fps, "0.###"))
}

pub fn field_order_says_progressive(field_order: Option<&str>) -> bool {
    field_order.is_some_and(|f| f.eq_ignore_ascii_case("progressive"))
}

pub fn needs_interlace_probe(info: &MediaInfo, options: &VideoFilterOptions) -> bool {
    options.deinterlace == DeinterlaceMode::Auto
        && !options.detelecine
        && !info.is_interlaced
        && !field_order_says_progressive(info.field_order.as_deref())
        && ["h264", "mpeg2video", "dvvideo"]
            .iter()
            .any(|c| c.eq_ignore_ascii_case(&info.video_codec))
}

pub fn resolve_interlace(
    options: &VideoFilterOptions,
    info: &MediaInfo,
    probe: Option<IdetCounts>,
) -> VideoFilterOptions {
    let mut sonuc = options.clone();
    if options.deinterlace == DeinterlaceMode::Auto {
        if info.is_interlaced {
            sonuc.deinterlace = DeinterlaceMode::On;
        } else if let Some(counts) = probe {
            sonuc.deinterlace = if counts.says_interlaced() {
                DeinterlaceMode::On
            } else {
                DeinterlaceMode::Off
            };
        }
    }
    sonuc
}

pub fn deinterlaces(info: &MediaInfo, options: &VideoFilterOptions) -> bool {
    !options.detelecine
        && match options.deinterlace {
            DeinterlaceMode::On => true,
            DeinterlaceMode::Off => false,
            DeinterlaceMode::Auto => info.is_interlaced,
        }
}

pub fn planned_source(info: &MediaInfo, options: &VideoFilterOptions) -> MediaInfo {
    let mut sonuc = info.clone();
    if let Some(crop) = options.crop {
        sonuc.width = crop.width;
        sonuc.height = crop.height;
    }
    if matches!(
        options.transpose,
        TransposeMode::Clockwise | TransposeMode::CounterClockwise
    ) {
        std::mem::swap(&mut sonuc.width, &mut sonuc.height);
    }
    if options.detelecine {
        sonuc.fps = info.fps * DETELECINE_FPS_FACTOR;
    }
    sonuc
}

fn subtitle_at(info: &MediaInfo, ordinal: i32) -> Option<&SourceStream> {
    info.streams
        .iter()
        .filter(|s| s.kind == StreamKind::Subtitle)
        .nth(usize::try_from(ordinal).ok()?)
}

pub fn validate(info: &MediaInfo, options: &VideoFilterOptions) -> Vec<&'static str> {
    let mut problems = Vec::new();
    if let Some(c) = options.crop {
        if c.width <= 0 || c.height <= 0 {
            problems.push("crop: size must be positive");
        }
        if c.width % 2 != 0 || c.height % 2 != 0 {
            problems.push("crop: size must be even");
        }
        if c.x < 0 || c.y < 0 || c.x + c.width > info.width || c.y + c.height > info.height {
            problems.push("crop: rectangle leaves the source frame");
        }
    }
    if let Some(p) = options.pad {
        if p.top < 0 || p.bottom < 0 || p.left < 0 || p.right < 0 {
            problems.push("pad: borders must not be negative");
        }
        if (p.top + p.bottom) % 2 != 0 || (p.left + p.right) % 2 != 0 {
            problems.push("pad: added size must be even");
        }
    }
    if let Some(burn) = options.burn_subtitle {
        match subtitle_at(info, burn) {
            None => problems.push("burn: the source has no such subtitle"),
            Some(s) if !is_text_subtitle(&s.codec) && !is_image_subtitle(&s.codec) => {
                problems.push("burn: the subtitle is neither text nor image");
            }
            Some(_) => {}
        }
    }
    if let Some(file) = &options.burn_file {
        if options.burn_subtitle.is_some() {
            problems.push("burn: only one subtitle can be burned");
        }
        let uzanti = std::path::Path::new(file)
            .extension()
            .map(|e| e.to_string_lossy().to_lowercase());
        if !uzanti.is_some_and(|u| BURN_FILE_EXTENSIONS.contains(&u.as_str())) {
            problems.push("burn: the file is not .srt, .ass or .ssa");
        }
    }
    if options
        .burn_font
        .as_ref()
        .is_some_and(|f| !is_burn_font_name(f))
    {
        problems.push("burn style: font name has characters the filter cannot carry");
    }
    if options
        .burn_font_size
        .is_some_and(|s| !(BURN_FONT_SIZE_MIN..=BURN_FONT_SIZE_MAX).contains(&s))
    {
        problems.push("burn style: font size must be 6 to 200");
    }
    if options
        .burn_color
        .as_ref()
        .is_some_and(|c| !is_burn_color(c))
    {
        problems.push("burn style: color must be RRGGBB");
    }
    problems
}

pub fn is_burn_font_name(name: &str) -> bool {
    !name.trim().is_empty()
        && name
            .chars()
            .all(|c| c.is_alphanumeric() || matches!(c, ' ' | '-' | '_' | '.'))
}

pub fn is_burn_color(color: &str) -> bool {
    color.len() == 6 && color.chars().all(|c| c.is_ascii_hexdigit())
}

pub fn burn_style(options: &VideoFilterOptions) -> Option<String> {
    let mut parts = Vec::new();
    if let Some(font) = options.burn_font.as_deref().filter(|f| !f.is_empty()) {
        parts.push(format!("FontName={font}"));
    }
    if let Some(size) = options.burn_font_size {
        parts.push(format!("FontSize={size}"));
    }
    if let Some(color) = options.burn_color.as_deref().filter(|c| is_burn_color(c)) {
        let bgr = format!("{}{}{}", &color[4..6], &color[2..4], &color[0..2]);
        parts.push(format!("PrimaryColour=&H00{}", bgr.to_uppercase()));
    }
    if options.burn_box {
        parts.push("BorderStyle=3".into());
    }
    (!parts.is_empty()).then(|| parts.join(","))
}

pub fn burn_filter(
    info: &MediaInfo,
    options: &VideoFilterOptions,
    lead_seconds: f64,
) -> Option<String> {
    let style = burn_style(options)
        .map(|s| format!(":force_style='{s}'"))
        .unwrap_or_default();
    let filter = if let Some(file) = options.burn_file.as_deref().filter(|f| !f.is_empty()) {
        format!("{BURN_FILTER_NAME}=filename='{}'{style}", filter_path(file))
    } else {
        let burn = options.burn_subtitle?;
        subtitle_at(info, burn).filter(|s| is_text_subtitle(&s.codec))?;
        format!(
            "{BURN_FILTER_NAME}=filename='{}':si={burn}{style}",
            filter_path(&info.file_path)
        )
    };
    if lead_seconds <= 0.0 {
        return Some(filter);
    }
    let lead = bicim(lead_seconds, "0.###");
    Some(format!(
        "setpts=PTS+{lead}/TB,{filter},setpts=PTS-{lead}/TB"
    ))
}

pub fn filter_path(path: &str) -> String {
    path.replace('\\', "/")
        .replace(':', "\\:")
        .replace('\'', r"'\\\''")
}

pub fn image_burn_stream<'a>(
    info: &'a MediaInfo,
    options: &VideoFilterOptions,
) -> Option<&'a SourceStream> {
    if options.burn_file.as_ref().is_some_and(|f| !f.is_empty()) {
        return None;
    }
    subtitle_at(info, options.burn_subtitle?).filter(|s| is_image_subtitle(&s.codec))
}

pub fn overlay_graph(info: &MediaInfo, plan: &EncodePlan, video_map: &str) -> Option<String> {
    let (before, after) = split(info, plan);
    overlay_graph_of(info, &plan.filters, video_map, &before, &after)
}

pub fn overlay_graph_of(
    info: &MediaInfo,
    options: &VideoFilterOptions,
    video_map: &str,
    before: &[String],
    after: &[String],
) -> Option<String> {
    let subtitle = image_burn_stream(info, options)?;
    let width = planned_source(info, options).width;
    let mut graph = String::new();
    let mut video = format!("[{video_map}]");
    if !before.is_empty() {
        graph = format!("{video}{}[b];", before.join(","));
        video = "[b]".into();
    }
    graph += &format!(
        "[0:{}]scale={width}:-1[s];{video}[s]{}",
        subtitle.index,
        overlay_step(info)
    );
    for filter in after {
        graph.push(',');
        graph += filter;
    }
    Some(graph + OVERLAY_OUTPUT)
}

fn overlay_step(info: &MediaInfo) -> String {
    let format = if info.bit_depth > 8 {
        ":format=yuv420p10"
    } else {
        ""
    };
    format!("overlay=x=(W-w)/2:y=H-h:eof_action=pass{format}")
}

pub fn filters(info: &MediaInfo, plan: &EncodePlan) -> Vec<String> {
    let (mut before, after) = split(info, plan);
    before.extend(after);
    before
}

pub fn steps(info: &MediaInfo, plan: &EncodePlan) -> Vec<String> {
    let (mut before, after) = split(info, plan);
    if image_burn_stream(info, &plan.filters).is_some() {
        before.push(overlay_step(info));
    }
    before.extend(after);
    before
}

pub fn picture_filters(info: &MediaInfo, options: &VideoFilterOptions) -> Vec<String> {
    let mut filters: Vec<String> = Vec::new();
    if options.detelecine {
        filters.push(DETELECINE_CHAIN.into());
    }
    if deinterlaces(info, options) {
        filters.push(DEINTERLACE_CHAIN.into());
    }
    if let Some(crop) = options.crop {
        filters.push(format!("crop={crop}"));
    }
    if options.deblock {
        filters.push(DEBLOCK_FILTER.into());
    }
    filters.extend(denoise_text(options).map(str::to_owned));
    if options.deband {
        filters.push(DEBAND_FILTER.into());
    }
    filters.extend(args(transpose_filters(options.transpose)));
    filters
}

pub fn scale_flags(scaler: ScaleAlgorithm) -> &'static str {
    match scaler {
        ScaleAlgorithm::Bicubic => "bicubic",
        ScaleAlgorithm::Bilinear => "bilinear",
        ScaleAlgorithm::Spline => "spline",
        ScaleAlgorithm::Neighbor => "neighbor",
        ScaleAlgorithm::Lanczos => "lanczos",
    }
}

pub fn letterbox_filters(w: i32, h: i32, scaler: ScaleAlgorithm) -> Vec<String> {
    vec![
        format!(
            "scale={w}:{h}:force_original_aspect_ratio=decrease:force_divisible_by=2:flags={}",
            scale_flags(scaler)
        ),
        format!("pad={w}:{h}:(ow-iw)/2:(oh-ih)/2:color=black"),
        SQUARE_PIXEL_FILTER.into(),
    ]
}

fn hdr_filter(plan: &EncodePlan) -> Option<&str> {
    plan.hdr_video_filter.as_deref().filter(|f| !f.is_empty())
}

fn split(info: &MediaInfo, plan: &EncodePlan) -> (Vec<String>, Vec<String>) {
    let options = &plan.filters;
    let source = planned_source(info, options);
    let mut before = picture_filters(info, options);
    let lead = plan.trim.map_or(0.0, |t| t.lead_seconds());
    before.extend(burn_filter(info, options, lead));
    let mut after: Vec<String> = Vec::new();
    if plan.width != source.width || plan.height != source.height {
        after.push(format!(
            "scale={}:{}:flags={}",
            plan.width,
            plan.height,
            scale_flags(options.scaler)
        ));
    }
    if info.is_anamorphic() {
        after.push(SQUARE_PIXEL_FILTER.into());
    }
    after.extend(chroma_smooth_text(options.chroma_smooth).map(str::to_owned));
    after.extend(sharpen_text(options.sharpen).map(str::to_owned));
    after.extend(
        hdr_filter(plan)
            .map(str::to_owned)
            .or_else(|| color_matrix_filter(info, options.color_matrix)),
    );
    if options.grayscale {
        after.push(GRAYSCALE_FILTER.into());
    }
    if let Some(pad) = options.pad {
        after.push(format!(
            "pad=w=iw+{}:h=ih+{}:x={}:y={}:color=black",
            pad.left + pad.right,
            pad.top + pad.bottom,
            pad.left,
            pad.top
        ));
    }
    if plan.frame_rate != FrameRateMode::Peak && plan.fps < source.fps - 0.01 {
        after.push(format!("fps={}", bicim(plan.fps, "0.###")));
    }
    (before, after)
}

pub fn peak_ceiling(info: &MediaInfo, plan: &EncodePlan) -> f64 {
    let source = planned_source(info, &plan.filters).fps;
    let ceiling = plan
        .frame_rate_ceiling
        .filter(|v| *v > 0.0)
        .unwrap_or(source);
    if plan.fps < source.min(ceiling) - 0.01 {
        plan.fps
    } else {
        ceiling
    }
}

pub fn plan_frame_rate_args(info: &MediaInfo, plan: &EncodePlan, specifier: &str) -> Vec<String> {
    frame_rate_args(
        plan.frame_rate,
        plan.fps,
        peak_ceiling(info, plan),
        specifier,
    )
}

pub fn frame_rate_args(
    mode: FrameRateMode,
    fps: f64,
    ceiling: f64,
    specifier: &str,
) -> Vec<String> {
    match mode {
        FrameRateMode::Constant => vec![
            format!("-r{specifier}"),
            bicim(fps, "0.###"),
            format!("-fps_mode{specifier}"),
            "cfr".into(),
        ],
        FrameRateMode::Peak => vec![
            format!("-enc_time_base{specifier}"),
            format!("1/{}", bicim(ceiling, "0.###")),
            format!("-fps_mode{specifier}"),
            "vfr".into(),
        ],
        FrameRateMode::Auto => Vec::new(),
    }
}

pub fn frame_rate_note(info: &MediaInfo, plan: &EncodePlan) -> Option<(FrameRateMode, f64)> {
    match (plan.mode, plan.frame_rate) {
        (EncodeMode::PassThrough, _) | (_, FrameRateMode::Auto) => None,
        (_, FrameRateMode::Constant) => Some((FrameRateMode::Constant, plan.fps)),
        (_, FrameRateMode::Peak) => Some((FrameRateMode::Peak, peak_ceiling(info, plan))),
    }
}

pub fn color_args(plan: &EncodePlan) -> Vec<String> {
    if hdr_filter(plan).is_some() || !plan.hdr_color_args.is_empty() {
        return Vec::new();
    }
    matrix_tags(plan.filters.color_matrix)
}

fn matrix_tags(target: ColorMatrixTarget) -> Vec<String> {
    let (space, primaries, transfer) = match target {
        ColorMatrixTarget::Bt709 => ("bt709", "bt709", "bt709"),
        ColorMatrixTarget::Bt601 => ("smpte170m", "smpte170m", "smpte170m"),
        ColorMatrixTarget::Bt2020 => ("bt2020nc", "bt2020", "bt2020-10"),
        ColorMatrixTarget::Keep => return Vec::new(),
    };
    args(&[
        "-colorspace",
        space,
        "-color_primaries",
        primaries,
        "-color_trc",
        transfer,
    ])
}

type Matrix = (&'static str, &'static str, &'static str);

fn target_matrix(target: ColorMatrixTarget) -> Matrix {
    match target {
        ColorMatrixTarget::Bt709 => ("709", "709", "709"),
        ColorMatrixTarget::Bt2020 => ("2020_ncl", "2020_10", "2020"),
        _ => ("170m", "601", "170m"),
    }
}

fn source_matrix(info: &MediaInfo) -> Matrix {
    match info
        .color_space
        .as_deref()
        .map(str::to_lowercase)
        .as_deref()
    {
        Some("bt709") => ("709", "709", "709"),
        Some("smpte170m") => ("170m", "601", "170m"),
        Some("bt470bg") => ("470bg", "601", "470bg"),
        Some("bt2020nc") => ("2020_ncl", "2020_10", "2020"),
        _ if info.height >= 720 => ("709", "709", "709"),
        _ => ("170m", "601", "170m"),
    }
}

fn source_range(info: &MediaInfo) -> &'static str {
    match info
        .color_range
        .as_deref()
        .map(str::to_lowercase)
        .as_deref()
    {
        Some("pc" | "full" | "jpeg") => "full",
        _ => "limited",
    }
}

pub fn color_matrix_filter(info: &MediaInfo, target: ColorMatrixTarget) -> Option<String> {
    if target == ColorMatrixTarget::Keep {
        return None;
    }
    let (min, tin, pin) = source_matrix(info);
    let (m, t, p) = target_matrix(target);
    (min != m)
        .then(|| format!("zscale=min={min}:tin={tin}:pin={pin}:m={m}:t={t}:p={p}:filter=lanczos"))
}

pub fn conversion_color_filter(
    info: &MediaInfo,
    target: ColorMatrixTarget,
    range: ColorRangeTarget,
) -> Option<String> {
    let source = source_matrix(info);
    let (min, tin, pin) = source;
    let (m, t, p) = if target == ColorMatrixTarget::Keep {
        source
    } else {
        target_matrix(target)
    };
    let rin = source_range(info);
    let r = match range {
        ColorRangeTarget::Limited => "limited",
        ColorRangeTarget::Full => "full",
        ColorRangeTarget::Keep => rin,
    };
    (m != min || r != rin).then(|| {
        format!(
            "zscale=min={min}:tin={tin}:pin={pin}:rin={rin}:m={m}:t={t}:p={p}:r={r}:filter=lanczos"
        )
    })
}

pub fn conversion_color_args(target: ColorMatrixTarget, range: ColorRangeTarget) -> Vec<String> {
    let mut a = matrix_tags(target);
    match range {
        ColorRangeTarget::Limited => a.extend(args(&["-color_range", "tv"])),
        ColorRangeTarget::Full => a.extend(args(&["-color_range", "pc"])),
        ColorRangeTarget::Keep => {}
    }
    a
}

pub fn denoise_text(options: &VideoFilterOptions) -> Option<&'static str> {
    use FilterStrength::{Light, Medium, Strong};
    Some(match (options.denoise, options.denoise_strength) {
        (DenoiseFilter::Off, _) => return None,
        (DenoiseFilter::NlMeans, Light) => "nlmeans=s=1.0:p=7:r=9",
        (DenoiseFilter::NlMeans, Medium) => "nlmeans=s=2.0:p=7:r=9",
        (DenoiseFilter::NlMeans, Strong) => "nlmeans=s=4.0:p=7:r=15",
        (DenoiseFilter::Hqdn3d, Light) => "hqdn3d=2:1:2:3",
        (DenoiseFilter::Hqdn3d, Medium) => "hqdn3d=3:2:2:3",
        (DenoiseFilter::Hqdn3d, Strong) => "hqdn3d=7:7:5:5",
    })
}

pub fn chroma_smooth_text(mode: ChromaSmoothMode) -> Option<&'static str> {
    Some(match mode {
        ChromaSmoothMode::Off => return None,
        ChromaSmoothMode::Light => "unsharp=lx=3:ly=3:la=0:cx=3:cy=3:ca=-0.5",
        ChromaSmoothMode::Medium => "unsharp=lx=3:ly=3:la=0:cx=5:cy=5:ca=-1.0",
        ChromaSmoothMode::Strong => "unsharp=lx=3:ly=3:la=0:cx=7:cy=7:ca=-1.5",
    })
}

pub fn sharpen_text(mode: SharpenMode) -> Option<&'static str> {
    Some(match mode {
        SharpenMode::Off => return None,
        SharpenMode::Light => "unsharp=5:5:0.5:3:3:0.0",
        SharpenMode::Medium => "unsharp=5:5:1.0:3:3:0.0",
        SharpenMode::Strong => "unsharp=5:5:1.5:3:3:0.0",
    })
}

pub fn transpose_filters(mode: TransposeMode) -> &'static [&'static str] {
    match mode {
        TransposeMode::Clockwise => &["transpose=clock"],
        TransposeMode::CounterClockwise => &["transpose=cclock"],
        TransposeMode::UpsideDown => &["hflip", "vflip"],
        TransposeMode::FlipHorizontal => &["hflip"],
        TransposeMode::FlipVertical => &["vflip"],
        TransposeMode::None => &[],
    }
}

pub fn parse_options(spec: &str) -> Result<VideoFilterOptions, String> {
    let mut options = VideoFilterOptions::default();
    for raw in spec.split(',').map(str::trim).filter(|s| !s.is_empty()) {
        apply_option(&mut options, raw).ok_or_else(|| raw.to_owned())?;
    }
    Ok(options)
}

fn apply_option(options: &mut VideoFilterOptions, raw: &str) -> Option<()> {
    let lower = raw.to_lowercase();
    let (key, value) = lower.split_once('=').unwrap_or((&lower, ""));
    match key {
        "deinterlace" => {
            options.deinterlace = match value {
                "auto" => DeinterlaceMode::Auto,
                "on" => DeinterlaceMode::On,
                "off" => DeinterlaceMode::Off,
                _ => return None,
            }
        }
        "detelecine" => options.detelecine = true,
        "denoise" => {
            let (filter, strength) = value.split_once(':').unwrap_or((value, "medium"));
            options.denoise = match filter {
                "nlmeans" => DenoiseFilter::NlMeans,
                "hqdn3d" => DenoiseFilter::Hqdn3d,
                _ => return None,
            };
            options.denoise_strength = match strength {
                "light" => FilterStrength::Light,
                "medium" => FilterStrength::Medium,
                "strong" => FilterStrength::Strong,
                _ => return None,
            };
        }
        "sharpen" => {
            options.sharpen = match value {
                "light" => SharpenMode::Light,
                "medium" => SharpenMode::Medium,
                "strong" => SharpenMode::Strong,
                _ => return None,
            }
        }
        "chroma-smooth" => {
            options.chroma_smooth = match value {
                "light" => ChromaSmoothMode::Light,
                "medium" => ChromaSmoothMode::Medium,
                "strong" => ChromaSmoothMode::Strong,
                _ => return None,
            }
        }
        "deblock" => options.deblock = true,
        "deband" => options.deband = true,
        "gray" => options.grayscale = true,
        "rotate" => {
            options.transpose = match value {
                "clock" => TransposeMode::Clockwise,
                "cclock" => TransposeMode::CounterClockwise,
                "180" => TransposeMode::UpsideDown,
                "hflip" => TransposeMode::FlipHorizontal,
                "vflip" => TransposeMode::FlipVertical,
                _ => return None,
            }
        }
        "pad" => {
            let [top, bottom, left, right] = four(value)?;
            options.pad = Some(PadBorders {
                top,
                bottom,
                left,
                right,
            });
        }
        "colorspace" => {
            options.color_matrix = match value {
                "bt709" => ColorMatrixTarget::Bt709,
                "bt601" => ColorMatrixTarget::Bt601,
                "bt2020" => ColorMatrixTarget::Bt2020,
                _ => return None,
            }
        }
        "crop" => {
            let [width, height, x, y] = four(value)?;
            options.crop = Some(CropRect {
                width,
                height,
                x,
                y,
            });
        }
        "scaler" => {
            options.scaler = match value {
                "lanczos" => ScaleAlgorithm::Lanczos,
                "bicubic" => ScaleAlgorithm::Bicubic,
                "bilinear" => ScaleAlgorithm::Bilinear,
                "spline" => ScaleAlgorithm::Spline,
                "neighbor" => ScaleAlgorithm::Neighbor,
                _ => return None,
            }
        }
        _ => return None,
    }
    Some(())
}

fn four(value: &str) -> Option<[i32; 4]> {
    let numbers: Option<Vec<i32>> = value.split(':').map(|n| n.trim().parse().ok()).collect();
    numbers?.try_into().ok()
}
