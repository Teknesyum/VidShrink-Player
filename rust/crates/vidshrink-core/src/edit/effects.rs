use super::even;
use super::keyframes::{CropKey, Ease, KeyframeTrack, TransformKey, VolumeKey};
use crate::sayi::yuvarla;

#[derive(Debug, Clone, PartialEq)]
pub struct ClipEffects {
    pub crop_left: f64,
    pub crop_top: f64,
    pub crop_right: f64,
    pub crop_bottom: f64,
    pub rotation: i32,
    pub flip_h: bool,
    pub flip_v: bool,
    pub volume_db: f64,
    pub muted: bool,
    pub fade_in: i64,
    pub fade_out: i64,
    pub brightness: f64,
    pub contrast: f64,
    pub saturation: f64,
    pub temperature: i32,
    pub denoise: bool,
    pub loudnorm: bool,
    pub compressor: bool,
    pub limiter: bool,
    pub bass_db: f64,
    pub mid_db: f64,
    pub treble_db: f64,
    pub fit_num: i32,
    pub fit_den: i32,
    pub pad_color: String,
    pub blur_sigma: f64,
    pub blur_x: f64,
    pub blur_y: f64,
    pub blur_width: f64,
    pub blur_height: f64,
    pub scale: f64,
    pub offset_x: f64,
    pub offset_y: f64,
    pub angle: f64,
    pub volume_keys: KeyframeTrack<VolumeKey>,
    pub crop_keys: KeyframeTrack<CropKey>,
    pub transform_keys: KeyframeTrack<TransformKey>,
    pub lut: Option<String>,
    pub lut_mix: i32,
    pub auto_color: bool,
    pub curve_shadows: f64,
    pub curve_mids: f64,
    pub curve_highlights: f64,
    pub shadow_hue: i32,
    pub shadow_amount: f64,
    pub mid_hue: i32,
    pub mid_amount: f64,
    pub highlight_hue: i32,
    pub highlight_amount: f64,
    pub match_gain: [f64; 3],
    pub match_lift: [f64; 3],
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

impl Default for ClipEffects {
    fn default() -> Self {
        Self {
            crop_left: 0.0,
            crop_top: 0.0,
            crop_right: 0.0,
            crop_bottom: 0.0,
            rotation: 0,
            flip_h: false,
            flip_v: false,
            volume_db: 0.0,
            muted: false,
            fade_in: 0,
            fade_out: 0,
            brightness: 0.0,
            contrast: 1.0,
            saturation: 1.0,
            temperature: Self::NEUTRAL_TEMPERATURE,
            denoise: false,
            loudnorm: false,
            compressor: false,
            limiter: false,
            bass_db: 0.0,
            mid_db: 0.0,
            treble_db: 0.0,
            fit_num: 0,
            fit_den: 0,
            pad_color: Self::DEFAULT_PAD_COLOR.to_owned(),
            blur_sigma: 0.0,
            blur_x: 0.0,
            blur_y: 0.0,
            blur_width: 0.0,
            blur_height: 0.0,
            scale: 1.0,
            offset_x: 0.0,
            offset_y: 0.0,
            angle: 0.0,
            volume_keys: KeyframeTrack::default(),
            crop_keys: KeyframeTrack::default(),
            transform_keys: KeyframeTrack::default(),
            lut: None,
            lut_mix: Self::MAX_LUT_MIX,
            auto_color: false,
            curve_shadows: Self::SHADOW_POINT,
            curve_mids: Self::MID_POINT,
            curve_highlights: Self::HIGHLIGHT_POINT,
            shadow_hue: 0,
            shadow_amount: 0.0,
            mid_hue: 0,
            mid_amount: 0.0,
            highlight_hue: 0,
            highlight_amount: 0.0,
            match_gain: [1.0; 3],
            match_lift: [0.0; 3],
        }
    }
}

impl ClipEffects {
    pub const MIN_VOLUME_DB: f64 = -60.0;
    pub const MAX_VOLUME_DB: f64 = 20.0;
    pub const NEUTRAL_TEMPERATURE: i32 = 6500;
    pub const MIN_TEMPERATURE: i32 = 1000;
    pub const MAX_TEMPERATURE: i32 = 40000;
    pub const MIN_EQ_DB: f64 = -12.0;
    pub const MAX_EQ_DB: f64 = 12.0;
    pub const DEFAULT_PAD_COLOR: &str = "000000";
    pub const MAX_FIT_RATIO: f64 = 4.0;
    pub const MAX_BLUR_SIGMA: f64 = 50.0;
    pub const DEFAULT_BLUR_SIGMA: f64 = 12.0;
    pub const MIN_BLUR_SIDE: f64 = 0.02;
    pub const MIN_SCALE: f64 = 0.1;
    pub const MAX_SCALE: f64 = 4.0;
    pub const MAX_OFFSET: f64 = 0.5;
    pub const MAX_ANGLE: f64 = 180.0;
    pub const MAX_KEY_ANGLE: f64 = 360.0;
    pub const MIN_LUT_MIX: i32 = 0;
    pub const MAX_LUT_MIX: i32 = 100;
    pub const SHADOW_POINT: f64 = 0.25;
    pub const MID_POINT: f64 = 0.5;
    pub const HIGHLIGHT_POINT: f64 = 0.75;
    pub const MIN_MATCH_GAIN: f64 = 0.25;
    pub const MAX_MATCH_GAIN: f64 = 4.0;

    pub fn black_white() -> Self {
        Self {
            saturation: 0.0,
            ..Self::default()
        }
    }

    pub fn old_film() -> Self {
        Self {
            brightness: -0.05,
            contrast: 1.1,
            saturation: 0.35,
            temperature: 4000,
            ..Self::default()
        }
    }

    pub fn has_blur(&self) -> bool {
        self.blur_sigma > 0.0
    }

    pub fn has_blur_region(&self) -> bool {
        self.has_blur() && self.blur_width > 0.0 && self.blur_height > 0.0
    }

    pub fn has_transform(&self) -> bool {
        self.scale != 1.0
            || self.offset_x != 0.0
            || self.offset_y != 0.0
            || self.angle != 0.0
            || !self.transform_keys.is_empty()
    }

    pub fn has_keyframes(&self) -> bool {
        !self.volume_keys.is_empty()
            || !self.crop_keys.is_empty()
            || !self.transform_keys.is_empty()
    }

    pub fn has_moving_crop(&self) -> bool {
        self.crop_keys.len() > 1
    }

    pub fn has_moving_transform(&self) -> bool {
        self.transform_keys.len() > 1
    }

    pub fn has_lut(&self) -> bool {
        self.lut.as_deref().is_some_and(|l| !l.is_empty()) && self.lut_mix > Self::MIN_LUT_MIX
    }

    pub fn has_fit(&self) -> bool {
        self.fit_num > 0 && self.fit_den > 0
    }

    pub fn has_equalizer(&self) -> bool {
        self.bass_db != 0.0 || self.mid_db != 0.0 || self.treble_db != 0.0
    }

    pub fn has_cleanup(&self) -> bool {
        self.denoise || self.loudnorm || self.compressor || self.limiter || self.has_equalizer()
    }

    pub fn has_crop(&self) -> bool {
        self.crop_left > 0.0
            || self.crop_top > 0.0
            || self.crop_right > 0.0
            || self.crop_bottom > 0.0
            || !self.crop_keys.is_empty()
    }

    pub fn has_geometry(&self) -> bool {
        self.has_crop()
            || self.has_fit()
            || self.rotation != 0
            || self.flip_h
            || self.flip_v
            || self.has_transform()
    }

    pub fn has_audio(&self) -> bool {
        self.muted || self.volume_db != 0.0 || !self.volume_keys.is_empty() || self.has_cleanup()
    }

    pub fn has_curves(&self) -> bool {
        self.curve_shadows != Self::SHADOW_POINT
            || self.curve_mids != Self::MID_POINT
            || self.curve_highlights != Self::HIGHLIGHT_POINT
    }

    pub fn has_wheels(&self) -> bool {
        self.shadow_amount != 0.0 || self.mid_amount != 0.0 || self.highlight_amount != 0.0
    }

    pub fn has_grade(&self) -> bool {
        self.auto_color || self.has_curves() || self.has_wheels()
    }

    pub fn has_match(&self) -> bool {
        self.match_gain != [1.0; 3] || self.match_lift != [0.0; 3]
    }

    pub fn has_color(&self) -> bool {
        self.brightness != 0.0
            || self.contrast != 1.0
            || self.saturation != 1.0
            || self.temperature != Self::NEUTRAL_TEMPERATURE
            || self.has_grade()
            || self.has_lut()
            || self.has_match()
    }

    pub fn is_neutral(&self) -> bool {
        !self.has_geometry()
            && !self.has_audio()
            && !self.has_color()
            && !self.has_blur()
            && self.lut.is_none()
            && self.fade_in == 0
            && self.fade_out == 0
    }

    pub fn still_transform(&self) -> TransformKey {
        self.transform_keys
            .first()
            .copied()
            .unwrap_or(TransformKey {
                offset: 0,
                scale: self.scale,
                offset_x: self.offset_x,
                offset_y: self.offset_y,
                angle: self.angle,
                ease: Ease::Linear,
            })
    }

    pub fn normalized(&self) -> Self {
        let mut e = self.clone();
        e.fit_only();
        e.blur_only();
        [e.crop_left, e.crop_top, e.crop_right, e.crop_bottom] = edges([
            self.crop_left,
            self.crop_top,
            self.crop_right,
            self.crop_bottom,
        ]);
        e.rotation = (self.rotation / 90 * 90).rem_euclid(360);
        e.volume_db = volume(self.volume_db);
        e.fade_in = self.fade_in.max(0);
        e.fade_out = self.fade_out.max(0);
        e.brightness = rounded(self.brightness, 0.0, -1.0, 1.0, 2);
        e.contrast = rounded(self.contrast, 1.0, 0.0, 2.0, 2);
        e.saturation = rounded(self.saturation, 1.0, 0.0, 3.0, 2);
        e.temperature = self
            .temperature
            .clamp(Self::MIN_TEMPERATURE, Self::MAX_TEMPERATURE);
        for band in [&mut e.bass_db, &mut e.mid_db, &mut e.treble_db] {
            *band = rounded(*band, 0.0, Self::MIN_EQ_DB, Self::MAX_EQ_DB, 1);
        }
        e.scale = zoom(self.scale);
        e.offset_x = shift(self.offset_x);
        e.offset_y = shift(self.offset_y);
        e.angle = turn(self.angle);
        e.volume_keys = self.volume_keys.map(|k| VolumeKey {
            db: volume(k.db),
            ..k
        });
        e.crop_keys = if e.has_fit() {
            KeyframeTrack::default()
        } else {
            self.crop_keys.map(|k| {
                let [left, top, right, bottom] = edges([k.left, k.top, k.right, k.bottom]);
                CropKey {
                    left,
                    top,
                    right,
                    bottom,
                    ..k
                }
            })
        };
        e.transform_keys = self.transform_keys.map(|k| TransformKey {
            scale: zoom(k.scale),
            offset_x: shift(k.offset_x),
            offset_y: shift(k.offset_y),
            angle: rounded(k.angle, 0.0, -Self::MAX_KEY_ANGLE, Self::MAX_KEY_ANGLE, 1),
            ..k
        });
        e.lut = self
            .lut
            .as_deref()
            .map(str::trim)
            .filter(|l| !l.is_empty())
            .map(str::to_owned);
        e.lut_mix = self.lut_mix.clamp(Self::MIN_LUT_MIX, Self::MAX_LUT_MIX);
        e.curve_shadows = rounded(self.curve_shadows, Self::SHADOW_POINT, 0.0, 1.0, 2);
        e.curve_mids = rounded(self.curve_mids, Self::MID_POINT, 0.0, 1.0, 2);
        e.curve_highlights = rounded(self.curve_highlights, Self::HIGHLIGHT_POINT, 0.0, 1.0, 2);
        for amount in [
            &mut e.shadow_amount,
            &mut e.mid_amount,
            &mut e.highlight_amount,
        ] {
            *amount = rounded(*amount, 0.0, 0.0, 1.0, 2);
        }
        for hue in [&mut e.shadow_hue, &mut e.mid_hue, &mut e.highlight_hue] {
            *hue = hue.rem_euclid(360);
        }
        e.match_gain = self
            .match_gain
            .map(|g| rounded(g, 1.0, Self::MIN_MATCH_GAIN, Self::MAX_MATCH_GAIN, 4));
        e.match_lift = self.match_lift.map(|l| rounded(l, 0.0, -1.0, 1.0, 4));
        e
    }

    pub fn sliced_keys(&self, from: i64, to: i64) -> Self {
        Self {
            volume_keys: self.volume_keys.slice(from, to),
            crop_keys: self.crop_keys.slice(from, to),
            transform_keys: self.transform_keys.slice(from, to),
            ..self.clone()
        }
    }

    pub fn scaled_keys(&self, factor: f64) -> Self {
        Self {
            volume_keys: self.volume_keys.scaled(factor),
            crop_keys: self.crop_keys.scaled(factor),
            transform_keys: self.transform_keys.scaled(factor),
            ..self.clone()
        }
    }

    pub fn mirrored_keys(&self, length: i64) -> Self {
        Self {
            volume_keys: self.volume_keys.mirrored(length),
            crop_keys: self.crop_keys.mirrored(length),
            transform_keys: self.transform_keys.mirrored(length),
            ..self.clone()
        }
    }

    pub fn crop_rect(&self, width: i32, height: i32) -> Rect {
        let [left, top, right, bottom] = self.crop_keys.first().map_or(
            [
                self.crop_left,
                self.crop_top,
                self.crop_right,
                self.crop_bottom,
            ],
            |k| [k.left, k.top, k.right, k.bottom],
        );
        let (w, h) = (f64::from(width), f64::from(height));
        let x = even_size(w * left);
        let y = even_size(h * top);
        Rect {
            x,
            y,
            width: even_size(w * (1.0 - left - right))
                .max(2)
                .min(even_floor(width - x))
                .max(2),
            height: even_size(h * (1.0 - top - bottom))
                .max(2)
                .min(even_floor(height - y))
                .max(2),
        }
    }

    pub fn output_size(&self, width: i32, height: i32) -> (i32, i32) {
        let rect = self.crop_rect(width, height);
        let (w, h) = if self.is_sideways() {
            (rect.height, rect.width)
        } else {
            (rect.width, rect.height)
        };
        if !self.has_fit() {
            return (w, h);
        }
        let side = w.max(h);
        let ratio = f64::from(self.fit_num) / f64::from(self.fit_den);
        if ratio >= 1.0 {
            (side, even_size(f64::from(side) / ratio).max(2))
        } else {
            (even_size(f64::from(side) * ratio).max(2), side)
        }
    }

    pub fn fades(&self, length: i64) -> (i64, i64) {
        let fade_in = self.fade_in.clamp(0, length.max(0));
        (fade_in, self.fade_out.clamp(0, (length - fade_in).max(0)))
    }

    pub fn with_aspect(&self, num: i32, den: i32, width: i32, height: i32) -> Self {
        let mut e = Self {
            fit_num: 0,
            fit_den: 0,
            pad_color: Self::DEFAULT_PAD_COLOR.to_owned(),
            ..self.without_static_crop()
        };
        if num <= 0 || den <= 0 || width <= 0 || height <= 0 {
            return e;
        }
        let (num, den) = (f64::from(num), f64::from(den));
        let target = if self.is_sideways() {
            den / num
        } else {
            num / den
        };
        let source = f64::from(width) / f64::from(height);
        if (target - source).abs() < 1e-6 {
            return e;
        }
        if target < source {
            let cut = (1.0 - target / source) / 2.0;
            (e.crop_left, e.crop_right) = (cut, cut);
        } else {
            let cut = (1.0 - source / target) / 2.0;
            (e.crop_top, e.crop_bottom) = (cut, cut);
        }
        e
    }

    pub fn with_fit(&self, num: i32, den: i32, color: &str) -> Self {
        let mut e = Self {
            crop_keys: KeyframeTrack::default(),
            fit_num: num,
            fit_den: den,
            pad_color: color.to_owned(),
            ..self.without_static_crop()
        };
        e.fit_only();
        e
    }

    pub fn blur_rect(&self, width: i32, height: i32) -> Rect {
        if !self.has_blur_region() {
            return Rect {
                x: 0,
                y: 0,
                width,
                height,
            };
        }
        let (w, h) = (f64::from(width), f64::from(height));
        let x = even_floor((w * self.blur_x) as i32).min(even_floor(width - 2));
        let y = even_floor((h * self.blur_y) as i32).min(even_floor(height - 2));
        Rect {
            x,
            y,
            width: even_size(w * self.blur_width).clamp(2, even_floor(width - x).max(2)),
            height: even_size(h * self.blur_height).clamp(2, even_floor(height - y).max(2)),
        }
    }

    pub fn with_blur_region(&self, x1: f64, y1: f64, x2: f64, y2: f64) -> Self {
        Self {
            blur_sigma: if self.has_blur() {
                self.blur_sigma
            } else {
                Self::DEFAULT_BLUR_SIGMA
            },
            blur_x: x1.min(x2),
            blur_y: y1.min(y2),
            blur_width: (x2 - x1).abs(),
            blur_height: (y2 - y1).abs(),
            ..self.clone()
        }
        .normalized()
    }

    pub fn with_color(&self, look: &Self) -> Self {
        Self {
            brightness: look.brightness,
            contrast: look.contrast,
            saturation: look.saturation,
            temperature: look.temperature,
            ..self.clone()
        }
    }

    pub fn with_grade(&self, grade: &Self) -> Self {
        Self {
            auto_color: grade.auto_color,
            curve_shadows: grade.curve_shadows,
            curve_mids: grade.curve_mids,
            curve_highlights: grade.curve_highlights,
            shadow_hue: grade.shadow_hue,
            shadow_amount: grade.shadow_amount,
            mid_hue: grade.mid_hue,
            mid_amount: grade.mid_amount,
            highlight_hue: grade.highlight_hue,
            highlight_amount: grade.highlight_amount,
            ..self.clone()
        }
    }

    pub fn without_match(&self) -> Self {
        Self {
            match_gain: [1.0; 3],
            match_lift: [0.0; 3],
            ..self.clone()
        }
    }

    fn is_sideways(&self) -> bool {
        matches!(self.rotation, 90 | 270)
    }

    fn without_static_crop(&self) -> Self {
        Self {
            crop_left: 0.0,
            crop_top: 0.0,
            crop_right: 0.0,
            crop_bottom: 0.0,
            ..self.clone()
        }
    }

    fn fit_only(&mut self) {
        let fits = self.has_fit()
            && (1.0 / Self::MAX_FIT_RATIO..=Self::MAX_FIT_RATIO)
                .contains(&(f64::from(self.fit_num) / f64::from(self.fit_den)));
        if fits {
            self.pad_color = hex(&self.pad_color);
        } else {
            (self.fit_num, self.fit_den) = (0, 0);
            self.pad_color = Self::DEFAULT_PAD_COLOR.to_owned();
        }
    }

    fn blur_only(&mut self) {
        let unit = |v: f64| {
            if v.is_finite() {
                v.clamp(0.0, 1.0)
            } else {
                0.0
            }
        };
        self.blur_sigma = rounded(self.blur_sigma, 0.0, 0.0, Self::MAX_BLUR_SIGMA, 1);
        let (x, y) = (unit(self.blur_x), unit(self.blur_y));
        let w = unit(self.blur_width).min(1.0 - x);
        let h = unit(self.blur_height).min(1.0 - y);
        let region = self.blur_sigma > 0.0 && w >= Self::MIN_BLUR_SIDE && h >= Self::MIN_BLUR_SIDE;
        [self.blur_x, self.blur_y, self.blur_width, self.blur_height] =
            [x, y, w, h].map(|v| if region { yuvarla(v, 4) } else { 0.0 });
    }
}

fn edges([left, top, right, bottom]: [f64; 4]) -> [f64; 4] {
    let edge = |v: f64| {
        if v.is_finite() {
            v.clamp(0.0, 0.95)
        } else {
            0.0
        }
    };
    let (left, top) = (edge(left), edge(top));
    [
        left,
        top,
        edge(right).min(0.95 - left),
        edge(bottom).min(0.95 - top),
    ]
}

fn rounded(value: f64, neutral: f64, min: f64, max: f64, digits: u32) -> f64 {
    if value.is_finite() {
        yuvarla(value.clamp(min, max), digits)
    } else {
        neutral
    }
}

fn volume(db: f64) -> f64 {
    rounded(
        db,
        0.0,
        ClipEffects::MIN_VOLUME_DB,
        ClipEffects::MAX_VOLUME_DB,
        1,
    )
}

fn zoom(scale: f64) -> f64 {
    rounded(
        scale,
        1.0,
        ClipEffects::MIN_SCALE,
        ClipEffects::MAX_SCALE,
        3,
    )
}

fn shift(offset: f64) -> f64 {
    rounded(
        offset,
        0.0,
        -ClipEffects::MAX_OFFSET,
        ClipEffects::MAX_OFFSET,
        3,
    )
}

fn turn(angle: f64) -> f64 {
    if !angle.is_finite() {
        return 0.0;
    }
    let mut turned = yuvarla(angle, 1) % 360.0;
    if turned > ClipEffects::MAX_ANGLE {
        turned -= 360.0;
    }
    if turned <= -ClipEffects::MAX_ANGLE {
        turned += 360.0;
    }
    if turned == 0.0 { 0.0 } else { turned }
}

fn hex(value: &str) -> String {
    let text = value.trim().trim_start_matches('#');
    if text.len() == 6 && text.bytes().all(|b| b.is_ascii_hexdigit()) {
        text.to_ascii_uppercase()
    } else {
        ClipEffects::DEFAULT_PAD_COLOR.to_owned()
    }
}

fn even_size(value: f64) -> i32 {
    even(value).max(0)
}

fn even_floor(value: i32) -> i32 {
    (value / 2 * 2).max(0)
}
