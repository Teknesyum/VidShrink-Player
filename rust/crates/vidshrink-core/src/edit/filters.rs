use std::f64::consts::PI;

use super::effects::Rect;
use super::{
    ClipEffects, CropKey, EditClip, EditFrame, KeyframeTrack, TransformKey, color_match, even,
    even_up, grade, lut, motion, number, seconds,
};
use crate::engine::streams::{DEFAULT_SAMPLE_RATE, LOUDNORM_FILTER, NOISE_SUPPRESSION_FILTER};
use crate::sayi::yuvarla;

pub const COMPRESSOR_FILTER: &str = "acompressor=threshold=0.125:ratio=4:attack=20:release=250";
pub const LIMITER_FILTER: &str = "alimiter=limit=0.89:level=0";

pub type Size = (i32, i32);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SourceShape {
    pub width: i32,
    pub height: i32,
    pub par_num: i32,
    pub par_den: i32,
}

impl SourceShape {
    pub fn display_width(&self) -> i32 {
        if self.par_num == self.par_den || self.par_num <= 0 || self.par_den <= 0 {
            return self.width;
        }
        let width = f64::from(self.width) * f64::from(self.par_num) / f64::from(self.par_den);
        (yuvarla(width, 0) as i32).max(1)
    }
}

pub fn canvas(clips: &[EditClip], source: &SourceShape, frame: EditFrame) -> Option<Size> {
    let width = source.display_width();
    if !frame.is_source() {
        return Some(frame.size(width, source.height));
    }
    if !clips.iter().any(|c| c.effects.has_geometry()) {
        return None;
    }
    let mut sizes = clips
        .iter()
        .map(|c| c.effects.output_size(width, source.height));
    let first = sizes.next()?;
    if sizes.all(|s| s == first) {
        Some(first)
    } else {
        Some(((width / 2 * 2).max(2), (source.height / 2 * 2).max(2)))
    }
}

pub fn geometry(
    effects: &ClipEffects,
    source: &SourceShape,
    canvas: Option<Size>,
    time: &str,
) -> String {
    let Some(target) = canvas else {
        return String::new();
    };
    let mut parts = Vec::new();
    let (width, height) = (source.display_width(), source.height);
    if width != source.width {
        parts.push(format!("scale={width}:{height}"));
    }
    let rect = effects.crop_rect(width, height);
    let whole = Rect {
        x: 0,
        y: 0,
        width,
        height,
    };
    if effects.has_moving_crop() {
        parts.push(moving_crop(
            &effects.crop_keys,
            (rect.width, rect.height),
            time,
        ));
    } else if rect != whole {
        parts.push(format!(
            "crop={}:{}:{}:{}",
            rect.width, rect.height, rect.x, rect.y
        ));
    }
    match effects.rotation {
        90 => parts.push("transpose=1".to_owned()),
        270 => parts.push("transpose=2".to_owned()),
        _ => {}
    }
    let half = effects.rotation == 180;
    if half != effects.flip_h {
        parts.push("hflip".to_owned());
    }
    if half != effects.flip_v {
        parts.push("vflip".to_owned());
    }
    let size = effects.output_size(width, height);
    if effects.has_fit() {
        let bare = ClipEffects {
            fit_num: 0,
            fit_den: 0,
            ..effects.clone()
        };
        if size != bare.output_size(width, height) {
            let (scale, pad) = contain(size);
            parts.push(scale);
            parts.push(format!("{pad}:color=0x{}", effects.pad_color));
        }
    }
    if effects.has_moving_transform() {
        parts.extend(motion::filters(&effects.transform_keys, size, target, time));
    } else if effects.has_transform() {
        parts.extend(transform(&effects.still_transform(), size, target));
    } else if size != target {
        let (scale, pad) = contain(target);
        parts.push(scale);
        parts.push(pad);
    }
    parts.push("setsar=1".to_owned());
    parts.join(",")
}

fn contain((width, height): Size) -> (String, String) {
    (
        format!("scale={width}:{height}:force_original_aspect_ratio=decrease:force_divisible_by=2"),
        format!("pad={width}:{height}:(ow-iw)/2:(oh-ih)/2"),
    )
}

fn transform(key: &TransformKey, size: Size, target: Size) -> Vec<String> {
    let (tw, th) = (f64::from(target.0), f64::from(target.1));
    let (w, h) = (f64::from(size.0), f64::from(size.1));
    let fit = (tw / w).min(th / h);
    let sw = even(w * fit * key.scale).max(2);
    let sh = even(h * fit * key.scale).max(2);
    let mut parts = vec![format!("scale={sw}:{sh}")];
    let (mut rw, mut rh) = (sw, sh);
    if key.angle != 0.0 {
        let radians = key.angle * PI / 180.0;
        let (cos, sin) = (radians.cos().abs(), radians.sin().abs());
        let (fw, fh) = (f64::from(sw), f64::from(sh));
        rw = even_up(fw * cos + fh * sin);
        rh = even_up(fw * sin + fh * cos);
        parts.push(format!(
            "rotate={}:ow={rw}:oh={rh}:c=black",
            number(radians)
        ));
    }
    let px = even(tw / 2.0 + key.offset_x * tw - f64::from(rw) / 2.0);
    let py = even(th / 2.0 + key.offset_y * th - f64::from(rh) / 2.0);
    let ix = px.clamp(0, target.0 - 2);
    let iy = py.clamp(0, target.1 - 2);
    let iw = (target.0.min(px + rw) - ix).max(2);
    let ih = (target.1.min(py + rh) - iy).max(2);
    if (ix - px, iy - py, iw, ih) != (0, 0, rw, rh) {
        parts.push(format!("crop={iw}:{ih}:{}:{}", ix - px, iy - py));
    }
    if (iw, ih) != target {
        parts.push(format!("pad={}:{}:{ix}:{iy}", target.0, target.1));
    }
    parts
}

pub fn moving_crop(keys: &KeyframeTrack<CropKey>, (w, h): Size, time: &str) -> String {
    let left = keys.expression(|k| k.left, time);
    let top = keys.expression(|k| k.top, time);
    let right = keys.expression(|k| k.right, time);
    let bottom = keys.expression(|k| k.bottom, time);
    format!(
        "scale=w='ceil({w}/(1-({left})-({right}))/2)*2':h='ceil({h}/(1-({top})-({bottom}))/2)*2':eval=frame\
         ,crop={w}:{h}:x='min(iw-ow,max(0,floor(({left})*iw)))':y='min(ih-oh,max(0,floor(({top})*ih)))'"
    )
}

pub fn gain(effects: &ClipEffects, time: &str) -> String {
    if effects.volume_keys.is_empty() {
        return format!("volume=volume={}dB", number(effects.volume_db));
    }
    format!(
        "volume=volume='pow(10,({})/20)':eval=frame",
        effects.volume_keys.expression(|k| k.db, time)
    )
}

pub fn video_fades(effects: &ClipEffects, length: i64) -> String {
    fades("fade", effects, length).join(",")
}

fn fades(name: &str, effects: &ClipEffects, length: i64) -> Vec<String> {
    let (fade_in, fade_out) = effects.fades(length);
    let time = |ticks| number(seconds(ticks));
    let mut parts = Vec::new();
    if fade_in > 0 {
        parts.push(format!("{name}=t=in:st=0:d={}", time(fade_in)));
    }
    if fade_out > 0 {
        parts.push(format!(
            "{name}=t=out:st={}:d={}",
            time(length - fade_out),
            time(fade_out)
        ));
    }
    parts
}

pub fn color_parts(
    effects: &ClipEffects,
    lut_for_mix: &dyn Fn(&str, i32) -> Option<String>,
) -> Vec<String> {
    let mut parts: Vec<String> = color_match::filter(effects).into_iter().collect();
    if effects.auto_color {
        parts.push(grade::AUTO_COLOR_FILTER.to_owned());
    }
    let eq: Vec<String> = [
        ("brightness", effects.brightness, 0.0),
        ("contrast", effects.contrast, 1.0),
        ("saturation", effects.saturation, 1.0),
    ]
    .into_iter()
    .filter(|(_, value, neutral)| value != neutral)
    .map(|(name, value, _)| format!("{name}={}", number(value)))
    .collect();
    if !eq.is_empty() {
        parts.push(format!("eq={}", eq.join(":")));
    }
    if effects.temperature != ClipEffects::NEUTRAL_TEMPERATURE {
        parts.push(format!(
            "colortemperature=temperature={}",
            effects.temperature
        ));
    }
    parts.extend(grade::filters(effects));
    if effects.has_lut()
        && let Some(file) = effects
            .lut
            .as_deref()
            .and_then(|path| lut_for_mix(path, effects.lut_mix))
    {
        parts.push(format!("lut3d=file={}", lut::filter_path(&file)));
    }
    parts
}

pub fn blur(effects: &ClipEffects, (width, height): Size, label: &str) -> String {
    if !effects.has_blur() {
        return String::new();
    }
    let gblur = format!("gblur=sigma={}", number(effects.blur_sigma));
    if !effects.has_blur_region() {
        return gblur;
    }
    let Rect {
        x,
        y,
        width: w,
        height: h,
    } = effects.blur_rect(width.max(2), height.max(2));
    format!(
        "split[{label}m][{label}c];[{label}c]crop={w}:{h}:{x}:{y},{gblur}[{label}s];\
         [{label}m][{label}s]overlay={x}:{y}"
    )
}

pub fn frame_size(width: i32, height: i32, canvas: Option<Size>) -> Size {
    canvas.unwrap_or((width.max(2), height.max(2)))
}

pub fn audio(effects: &ClipEffects, length: i64) -> String {
    let mut parts = Vec::new();
    if effects.muted {
        parts.push("volume=0".to_owned());
    } else {
        if effects.denoise {
            parts.push(NOISE_SUPPRESSION_FILTER.to_owned());
        }
        parts.extend(equalizer(effects));
        if !effects.volume_keys.is_empty() {
            parts.push(gain(effects, "t"));
        } else if effects.volume_db != 0.0 {
            parts.push(format!("volume={}dB", number(effects.volume_db)));
        }
        if effects.compressor {
            parts.push(COMPRESSOR_FILTER.to_owned());
        }
        if effects.loudnorm {
            parts.push(format!("{LOUDNORM_FILTER},aresample={DEFAULT_SAMPLE_RATE}"));
        }
        if effects.limiter {
            parts.push(LIMITER_FILTER.to_owned());
        }
    }
    parts.extend(fades("afade", effects, length));
    parts.join(",")
}

pub(crate) fn equalizer(effects: &ClipEffects) -> impl Iterator<Item = String> {
    [
        (100, effects.bass_db),
        (1000, effects.mid_db),
        (8000, effects.treble_db),
    ]
    .into_iter()
    .filter(|(_, gain)| *gain != 0.0)
    .map(|(hz, gain)| format!("equalizer=f={hz}:t=o:w=2:g={}", number(gain)))
}
