use unicode_segmentation::UnicodeSegmentation;

use super::EditError;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TextKeyframe {
    pub offset: i64,
    pub x: f64,
    pub y: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TextMotion {
    #[default]
    None,
    Left,
    Right,
    Bottom,
    Top,
    Typewriter,
}

#[derive(Debug, Clone, PartialEq)]
pub struct TextLayer {
    pub text: String,
    pub start: i64,
    pub end: i64,
    pub font_name: String,
    pub size: f64,
    pub color: u32,
    pub bold: bool,
    pub italic: bool,
    pub fade_in: i64,
    pub fade_out: i64,
    pub outline: Option<f64>,
    pub shadow: f64,
    pub boxed: bool,
    pub keyframes: Vec<TextKeyframe>,
    pub motion_in: TextMotion,
    pub motion_out: TextMotion,
    pub motion_in_length: i64,
    pub motion_out_length: i64,
}

impl TextMotion {
    pub fn key(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Left => "left",
            Self::Right => "right",
            Self::Bottom => "bottom",
            Self::Top => "top",
            Self::Typewriter => "typewriter",
        }
    }

    pub fn from_key(key: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|m| m.key().eq_ignore_ascii_case(key))
    }

    pub const ALL: [Self; 6] = [
        Self::None,
        Self::Left,
        Self::Right,
        Self::Bottom,
        Self::Top,
        Self::Typewriter,
    ];

    fn off_screen(self, x: f64, y: f64) -> Option<(f64, f64)> {
        match self {
            Self::Left => Some((-TextLayer::OFF_SCREEN, y)),
            Self::Right => Some((1.0 + TextLayer::OFF_SCREEN, y)),
            Self::Top => Some((x, -TextLayer::OFF_SCREEN)),
            Self::Bottom => Some((x, 1.0 + TextLayer::OFF_SCREEN)),
            Self::None | Self::Typewriter => None,
        }
    }
}

impl TextLayer {
    pub const DEFAULT_FONT: &'static str = "Arial";
    pub const DEFAULT_SIZE: f64 = 8.0;
    pub const MIN_SIZE: f64 = 1.0;
    pub const MAX_SIZE: f64 = 50.0;
    pub const DEFAULT_COLOR: u32 = 0xFF_FFFF;
    pub const MAX_OUTLINE: f64 = 50.0;
    pub const MAX_SHADOW: f64 = 50.0;
    pub const OFF_SCREEN: f64 = 0.5;

    pub fn new(text: &str, start: i64, end: i64) -> Result<Self, EditError> {
        if start < 0 || end <= start {
            return Err(EditError::TextRange);
        }
        Ok(Self {
            text: text.to_owned(),
            start,
            end,
            font_name: Self::DEFAULT_FONT.to_owned(),
            size: Self::DEFAULT_SIZE,
            color: Self::DEFAULT_COLOR,
            bold: false,
            italic: false,
            fade_in: 0,
            fade_out: 0,
            outline: None,
            shadow: 0.0,
            boxed: false,
            keyframes: vec![TextKeyframe {
                offset: 0,
                x: 0.5,
                y: 0.5,
            }],
            motion_in: TextMotion::None,
            motion_out: TextMotion::None,
            motion_in_length: 0,
            motion_out_length: 0,
        })
    }

    pub fn length(&self) -> i64 {
        self.end - self.start
    }

    pub fn covers(&self, time: i64) -> bool {
        (self.start..self.end).contains(&time)
    }

    pub fn validate(&self) -> Result<(), EditError> {
        if self.start < 0 || self.end <= self.start {
            return Err(EditError::TextRange);
        }
        if self.font_name.trim().is_empty() {
            return Err(EditError::TextFont);
        }
        if !(Self::MIN_SIZE..=Self::MAX_SIZE).contains(&self.size) {
            return Err(EditError::TextSize);
        }
        if self.color > 0xFF_FFFF {
            return Err(EditError::TextColor);
        }
        if !self.fits(self.fade_in, self.fade_out) {
            return Err(EditError::TextFade);
        }
        if self
            .outline
            .is_some_and(|o| !(0.0..=Self::MAX_OUTLINE).contains(&o))
        {
            return Err(EditError::TextOutline);
        }
        if !(0.0..=Self::MAX_SHADOW).contains(&self.shadow) {
            return Err(EditError::TextShadow);
        }
        if !self.fits(self.motion_in_length, self.motion_out_length) {
            return Err(EditError::TextMotion);
        }
        let inside = |k: &TextKeyframe| {
            (0..=self.length()).contains(&k.offset) && k.x.is_finite() && k.y.is_finite()
        };
        if self.keyframes.is_empty()
            || !self.keyframes.iter().all(inside)
            || !self.keyframes.is_sorted_by(|a, b| a.offset < b.offset)
        {
            return Err(EditError::TextKeyframes);
        }
        Ok(())
    }

    pub fn position_at(&self, offset: i64) -> (f64, f64) {
        let (x, y) = self.keyframe_position_at(offset);
        let toward = |a: f64, b: f64, t: f64| a + (b - a) * t;
        if self.motion_in_length > 0
            && offset < self.motion_in_length
            && let Some((ox, oy)) = self.motion_in.off_screen(x, y)
        {
            let t = (offset as f64 / self.motion_in_length as f64).max(0.0);
            return (toward(ox, x, t), toward(oy, y, t));
        }
        let out_start = self.length() - self.motion_out_length;
        if self.motion_out_length > 0
            && offset > out_start
            && let Some((ox, oy)) = self.motion_out.off_screen(x, y)
        {
            let t = ((offset - out_start) as f64 / self.motion_out_length as f64).min(1.0);
            return (toward(x, ox, t), toward(y, oy, t));
        }
        (x, y)
    }

    pub fn revealed_at(&self, offset: i64) -> usize {
        let count = self.element_count() as i64;
        let mut shown = count;
        if self.motion_in == TextMotion::Typewriter
            && self.motion_in_length > 0
            && offset < self.motion_in_length
        {
            shown = shown.min(offset.max(0) * count / self.motion_in_length + 1);
        }
        let out_start = self.length() - self.motion_out_length;
        if self.motion_out == TextMotion::Typewriter
            && self.motion_out_length > 0
            && offset > out_start
        {
            let gone =
                self.motion_out_length.min(offset - out_start) * count / self.motion_out_length;
            shown = shown.min((count - gone).max(1));
        }
        shown as usize
    }

    pub fn element_count(&self) -> usize {
        self.text.graphemes(true).count()
    }

    pub fn motion_cuts(&self) -> Vec<i64> {
        let count = self.element_count() as i64;
        let steps = |motion, start: i64, length: i64| {
            (1..count)
                .filter(move |_| motion == TextMotion::Typewriter)
                .map(move |i| start + length * i / count)
        };
        let mut cuts = Vec::new();
        if self.motion_in != TextMotion::None && self.motion_in_length > 0 {
            cuts.extend(steps(self.motion_in, 0, self.motion_in_length));
            cuts.push(self.motion_in_length);
        }
        if self.motion_out != TextMotion::None && self.motion_out_length > 0 {
            let out_start = self.length() - self.motion_out_length;
            cuts.push(out_start);
            cuts.extend(steps(self.motion_out, out_start, self.motion_out_length));
        }
        cuts
    }

    pub fn keyframe_position_at(&self, offset: i64) -> (f64, f64) {
        let Some(next) = self.keyframes.iter().position(|k| offset <= k.offset) else {
            return self.keyframes.last().map_or((0.5, 0.5), |k| (k.x, k.y));
        };
        let b = self.keyframes[next];
        if next == 0 {
            return (b.x, b.y);
        }
        let a = self.keyframes[next - 1];
        let t = (offset - a.offset) as f64 / (b.offset - a.offset) as f64;
        (a.x + (b.x - a.x) * t, a.y + (b.y - a.y) * t)
    }

    pub fn with_position_at(&self, offset: i64, x: f64, y: f64) -> Self {
        let keyframes = if self.keyframes.len() <= 1 {
            vec![TextKeyframe { offset: 0, x, y }]
        } else {
            self.replaced(TextKeyframe {
                offset: offset.clamp(0, self.length()),
                x,
                y,
            })
        };
        Self {
            keyframes,
            ..self.clone()
        }
    }

    pub fn has_keyframe_near(&self, offset: i64, tolerance: i64) -> bool {
        self.keyframes.len() > 1 && self.nearest(offset, tolerance).is_some()
    }

    pub fn with_keyframe_at(&self, offset: i64) -> Self {
        let at = offset.clamp(0, self.length());
        if self.keyframes.len() > 1 && self.keyframes.iter().any(|k| k.offset == at) {
            return self.clone();
        }
        let (x, y) = self.keyframe_position_at(at);
        let mut keyframes = self.replaced(TextKeyframe { offset: at, x, y });
        if keyframes.len() == 1 {
            let (x, y) = self.keyframe_position_at(self.length());
            keyframes.push(TextKeyframe {
                offset: self.length(),
                x,
                y,
            });
        }
        Self {
            keyframes,
            ..self.clone()
        }
    }

    pub fn without_keyframe_near(&self, offset: i64, tolerance: i64) -> Self {
        let mut layer = self.clone();
        if layer.keyframes.len() > 1
            && let Some(near) = self.nearest(offset, tolerance)
        {
            layer.keyframes.remove(near);
        }
        layer
    }

    pub fn moved_to(&self, start: i64) -> Self {
        Self {
            start,
            end: start + self.length(),
            ..self.clone()
        }
    }

    pub fn trimmed_to(&self, start: i64, end: i64) -> Result<Self, EditError> {
        if start < 0 || end <= start {
            return Err(EditError::TextRange);
        }
        let shift = start - self.start;
        let length = end - start;
        let point = |offset| {
            let (x, y) = self.keyframe_position_at(shift + offset);
            TextKeyframe { offset, x, y }
        };
        let mut points = vec![point(0)];
        points.extend(
            self.keyframes
                .iter()
                .map(|k| TextKeyframe {
                    offset: k.offset - shift,
                    ..*k
                })
                .filter(|k| k.offset > 0 && k.offset < length),
        );
        if self.keyframes.len() > 1
            && self
                .keyframes
                .last()
                .is_some_and(|k| k.offset - shift >= length)
        {
            points.push(point(length));
        }
        if points.len() == 2 && points[0].x == points[1].x && points[0].y == points[1].y {
            points.pop();
        }
        let fade_in = self.fade_in.min(length);
        let motion_in_length = self.motion_in_length.min(length);
        Ok(Self {
            start,
            end,
            keyframes: points,
            fade_in,
            fade_out: self.fade_out.min(length - fade_in),
            motion_in_length,
            motion_out_length: self.motion_out_length.min(length - motion_in_length),
            ..self.clone()
        })
    }

    fn fits(&self, head: i64, tail: i64) -> bool {
        head >= 0 && tail >= 0 && head.saturating_add(tail) <= self.length()
    }

    fn replaced(&self, key: TextKeyframe) -> Vec<TextKeyframe> {
        let mut keys: Vec<TextKeyframe> = self
            .keyframes
            .iter()
            .copied()
            .filter(|k| k.offset != key.offset)
            .chain([key])
            .collect();
        keys.sort_by_key(|k| k.offset);
        keys
    }

    fn nearest(&self, offset: i64, tolerance: i64) -> Option<usize> {
        self.keyframes
            .iter()
            .enumerate()
            .map(|(i, k)| ((k.offset - offset).abs(), i))
            .filter(|(distance, _)| *distance <= tolerance)
            .min()
            .map(|(_, i)| i)
    }
}
