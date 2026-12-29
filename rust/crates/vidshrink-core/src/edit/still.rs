use crate::media::MediaInfo;
use crate::sayi::{bicim, yuvarla};

use super::{EditError, export::graph::shape, filters::Size};

pub const BLACK: &str = "#000000";
pub const WHITE: &str = "#FFFFFF";
pub const IMAGE_SECONDS: f64 = 5.0;
pub const FREEZE_SECONDS: f64 = 2.0;
pub const FOLDER_NAME: &str = "ara-klipler";
pub const FALLBACK_SIZE: Size = (1920, 1080);
pub const FALLBACK_FPS: f64 = 30.0;
pub const MIN_SECONDS: f64 = 0.5;
pub const MAX_SECONDS: f64 = 60.0;
pub const PRUNE_GRACE_SECONDS: u64 = 3600;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Hsl {
    pub hue: f64,
    pub saturation: f64,
    pub lightness: f64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StillShape {
    pub size: Size,
    pub fps: f64,
    pub seconds: f64,
}

fn measured(info: Option<&MediaInfo>) -> Option<&MediaInfo> {
    info.filter(|i| i.width > 0 && i.height > 0)
}

fn even(value: i32) -> i32 {
    (value / 2 * 2).max(2)
}

pub fn frame(info: Option<&MediaInfo>) -> Size {
    measured(info).map_or(FALLBACK_SIZE, |i| {
        (even(shape(i).display_width()), even(i.height))
    })
}

pub fn rate(info: Option<&MediaInfo>) -> f64 {
    info.map(|i| i.fps)
        .filter(|fps| *fps > 0.0)
        .unwrap_or(FALLBACK_FPS)
}

pub fn clamp_seconds(seconds: f64) -> f64 {
    if seconds.is_finite() {
        yuvarla(seconds.clamp(MIN_SECONDS, MAX_SECONDS), 2)
    } else {
        IMAGE_SECONDS
    }
}

pub fn image_frame(info: Option<&MediaInfo>) -> Size {
    let Some(info) = measured(info) else {
        return FALLBACK_SIZE;
    };
    let (long, short) = FALLBACK_SIZE;
    let (width, height) = if info.height > info.width {
        (short, long)
    } else {
        (long, short)
    };
    let scale = (f64::from(width) / f64::from(info.width))
        .min(f64::from(height) / f64::from(info.height))
        .min(1.0);
    let fit = |side: i32| even(yuvarla(f64::from(side) * scale, 0) as i32);
    (fit(info.width), fit(info.height))
}

pub fn from_hsl(hsl: Hsl) -> String {
    let finite = |v: f64| if v.is_finite() { v } else { 0.0 };
    let h = (finite(hsl.hue) % 360.0 + 360.0) % 360.0 / 60.0;
    let s = finite(hsl.saturation).clamp(0.0, 1.0);
    let l = finite(hsl.lightness).clamp(0.0, 1.0);
    let c = (1.0 - (2.0 * l - 1.0).abs()) * s;
    let x = c * (1.0 - (h % 2.0 - 1.0).abs());
    let (r, g, b) = match h as i32 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    let m = l - c / 2.0;
    let byte = |v: f64| yuvarla((v + m).clamp(0.0, 1.0) * 255.0, 0) as u8;
    format!("#{:02X}{:02X}{:02X}", byte(r), byte(g), byte(b))
}

pub fn to_hsl(text: &str) -> Option<Hsl> {
    let rgb = u32::from_str_radix(&color(text)?[2..], 16).ok()?;
    let part = |shift: u32| f64::from(rgb >> shift & 0xFF) / 255.0;
    let (r, g, b) = (part(16), part(8), part(0));
    let max = r.max(g).max(b);
    let delta = max - r.min(g).min(b);
    let lightness = (max + r.min(g).min(b)) / 2.0;
    if delta == 0.0 {
        return Some(Hsl {
            hue: 0.0,
            saturation: 0.0,
            lightness,
        });
    }
    let hue = if max == r {
        60.0 * ((g - b) / delta % 6.0)
    } else if max == g {
        60.0 * ((b - r) / delta + 2.0)
    } else {
        60.0 * ((r - g) / delta + 4.0)
    };
    Some(Hsl {
        hue: if hue < 0.0 { hue + 360.0 } else { hue },
        saturation: delta / (1.0 - (2.0 * lightness - 1.0).abs()),
        lightness,
    })
}

pub fn color(text: &str) -> Option<String> {
    let hex = text.trim().trim_start_matches('#');
    (hex.len() == 6 && hex.bytes().all(|b| b.is_ascii_hexdigit()))
        .then(|| format!("0x{}", hex.to_ascii_uppercase()))
}

fn number(value: f64) -> String {
    bicim(value, "0.###")
}

fn encode(output: &str, fps: f64) -> Vec<String> {
    let gop = (yuvarla(fps, 0) as i32).max(1).to_string();
    [
        "-r",
        &number(fps),
        "-c:v",
        "libx264",
        "-preset",
        "veryfast",
        "-tune",
        "stillimage",
        "-crf",
        "18",
        "-g",
        &gop,
        "-pix_fmt",
        "yuv420p",
        "-threads",
        "2",
        "-an",
        "-movflags",
        "+faststart",
        "-f",
        "mp4",
        output,
    ]
    .map(str::to_owned)
    .to_vec()
}

const HEAD: [&str; 4] = ["-hide_banner", "-loglevel", "error", "-y"];

fn command(rest: &[&str]) -> Vec<String> {
    HEAD.iter().chain(rest).map(|s| (*s).to_owned()).collect()
}

pub fn from_image(image: &str, output: &str, shape: StillShape) -> Vec<String> {
    let (width, height) = shape.size;
    let filter = format!(
        "scale={width}:{height}:force_original_aspect_ratio=decrease,\
         pad={width}:{height}:(ow-iw)/2:(oh-ih)/2:color=black,setsar=1,format=yuv420p"
    );
    let mut args = command(&[
        "-f",
        "image2",
        "-pattern_type",
        "none",
        "-loop",
        "1",
        "-framerate",
        &number(shape.fps),
        "-i",
        image,
        "-t",
        &number(shape.seconds),
        "-vf",
        &filter,
    ]);
    args.extend(encode(output, shape.fps));
    args
}

pub fn from_color(text: &str, output: &str, shape: StillShape) -> Result<Vec<String>, EditError> {
    let value = color(text).ok_or(EditError::Color)?;
    let input = format!(
        "color=c={value}:s={}x{}:r={}:d={}",
        shape.size.0,
        shape.size.1,
        number(shape.fps),
        number(shape.seconds)
    );
    let mut args = command(&[
        "-f",
        "lavfi",
        "-i",
        &input,
        "-vf",
        "setsar=1,format=yuv420p",
    ]);
    args.extend(encode(output, shape.fps));
    Ok(args)
}

pub fn grab_frame(source: &str, seconds: f64, output: &str) -> Vec<String> {
    command(&[
        "-ss",
        &number(seconds.max(0.0)),
        "-i",
        source,
        "-map",
        "0:v:0",
        "-frames:v",
        "1",
        "-an",
        "-threads",
        "2",
        "-f",
        "image2",
        "-update",
        "1",
        output,
    ])
}
