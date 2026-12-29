use std::ptr::null_mut;

use vidshrink_core::sayi::us;
use windows_sys::Win32::Foundation::{RECT, SIZE};
use windows_sys::Win32::Graphics::Gdi::{
    CreateSolidBrush, DRAW_TEXT_FORMAT, DT_END_ELLIPSIS, DT_NOPREFIX, DT_PATH_ELLIPSIS,
    DT_SINGLELINE, DT_VCENTER, DeleteObject, DrawTextW, FillRect, GetTextExtentPoint32W, HDC,
    HFONT, SelectObject, SetTextColor,
};
use windows_sys::Win32::Graphics::GdiPlus::{
    CombineModeReplace, DashCapRound, GdipCreateFromHDC, GdipCreateLineBrushFromRect,
    GdipCreatePen1, GdipCreateSolidFill, GdipDeleteBrush, GdipDeleteGraphics, GdipDeletePen,
    GdipDrawEllipse, GdipDrawLine, GdipDrawRectangle, GdipFillEllipse, GdipFillRectangle,
    GdipResetClip, GdipSetClipRect, GdipSetLinePresetBlend, GdipSetPenLineCap197819,
    GdipSetSmoothingMode, GpBrush, GpGraphics, GpPen, LineCapRound, LinearGradientModeHorizontal,
    RectF, SmoothingModeAntiAlias, SmoothingModeDefault, UnitWorld, WrapModeTileFlipX,
};

pub const BACKGROUND: u32 = 0xFF00_0000;

pub fn rect(left: i32, top: i32, right: i32, bottom: i32) -> RECT {
    RECT {
        left,
        top,
        right,
        bottom,
    }
}

pub fn dim(color: u32, keep: f64) -> u32 {
    let mix = |shift: u32| {
        let part = |value: u32| f64::from((value >> shift) & 0xFF);
        let mixed = part(color) * keep + part(BACKGROUND) * (1.0 - keep);
        (mixed.round_ties_even() as u32) << shift
    };
    0xFF00_0000 | mix(16) | mix(8) | mix(0)
}

pub fn faded(color: u32, slot: usize, count: usize) -> u32 {
    if slot >= count {
        return color;
    }
    dim(color, us((slot + 1) as f64 / (count + 1) as f64, 1.5))
}

fn color_ref(argb: u32) -> u32 {
    ((argb & 0xFF) << 16) | (argb & 0xFF00) | ((argb >> 16) & 0xFF)
}

#[derive(Clone, Copy)]
pub struct Canvas(pub HDC);

impl Canvas {
    pub fn fill(self, area: &RECT, color: u32) {
        // SAFETY: fırça bu çağrıda yaratılır, kullanılır ve bir kez silinir.
        unsafe {
            let brush = CreateSolidBrush(color_ref(color));
            FillRect(self.0, area, brush);
            DeleteObject(brush);
        }
    }

    pub fn outline(self, r: &RECT, line: i32, color: u32) {
        self.fill(&rect(r.left, r.top, r.right, r.top + line), color);
        self.fill(&rect(r.left, r.bottom - line, r.right, r.bottom), color);
        self.fill(&rect(r.left, r.top, r.left + line, r.bottom), color);
        self.fill(&rect(r.right - line, r.top, r.right, r.bottom), color);
    }

    pub fn width(self, font: HFONT, text: &str) -> i32 {
        if text.is_empty() {
            return 0;
        }
        let text: Vec<u16> = text.encode_utf16().collect();
        let mut size = SIZE { cx: 0, cy: 0 };
        // SAFETY: metin bildirilen uzunluktadır; önceki yazı tipi geri seçilir.
        unsafe {
            let previous = SelectObject(self.0, font);
            GetTextExtentPoint32W(self.0, text.as_ptr(), text.len() as i32, &mut size);
            SelectObject(self.0, previous);
        }
        size.cx
    }

    pub fn text(self, font: HFONT, text: &str, color: u32, mut area: RECT, align: u32) {
        if text.is_empty() || area.right <= area.left {
            return;
        }
        let text: Vec<u16> = text.encode_utf16().collect();
        let ellipsis: DRAW_TEXT_FORMAT = if align & DT_PATH_ELLIPSIS == 0 {
            DT_END_ELLIPSIS
        } else {
            0
        };
        // SAFETY: metin bildirilen uzunluktadır, biçim onu değiştirmez; önceki yazı tipi geri seçilir.
        unsafe {
            let previous = SelectObject(self.0, font);
            SetTextColor(self.0, color_ref(color));
            DrawTextW(
                self.0,
                text.as_ptr(),
                text.len() as i32,
                &mut area,
                align | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX | ellipsis,
            );
            SelectObject(self.0, previous);
        }
    }
}

struct Brush(*mut GpBrush);

impl Drop for Brush {
    fn drop(&mut self) {
        // SAFETY: işaretçi GDI+'tan gelir ve yalnız burada bırakılır; boşsa çağrı hata döner.
        unsafe { GdipDeleteBrush(self.0) };
    }
}

impl Brush {
    fn solid(argb: u32) -> Self {
        let mut brush = null_mut();
        // SAFETY: çıkış işaretçisi çağrı boyunca canlıdır.
        unsafe { GdipCreateSolidFill(argb, &mut brush) };
        Self(brush.cast())
    }

    fn gradient(area: RectF, colors: [u32; 3]) -> Self {
        let mut brush = null_mut();
        // SAFETY: alan ve iki dizi çağrı boyunca canlıdır, uzunluk dizilerinkidir.
        unsafe {
            GdipCreateLineBrushFromRect(
                &area,
                colors[0],
                colors[2],
                LinearGradientModeHorizontal,
                WrapModeTileFlipX,
                &mut brush,
            );
            GdipSetLinePresetBlend(brush, colors.as_ptr(), [0.0f32, 0.5, 1.0].as_ptr(), 3);
        }
        Self(brush.cast())
    }
}

pub struct Pen(*mut GpPen);

impl Drop for Pen {
    fn drop(&mut self) {
        // SAFETY: işaretçi GDI+'tan gelir ve yalnız burada bırakılır; boşsa çağrı hata döner.
        unsafe { GdipDeletePen(self.0) };
    }
}

impl Pen {
    pub fn new(argb: u32, width: f32) -> Self {
        let mut pen = null_mut();
        // SAFETY: çıkış işaretçisi çağrı boyunca canlıdır.
        unsafe { GdipCreatePen1(argb, width, UnitWorld, &mut pen) };
        Self(pen)
    }

    pub fn round(argb: u32, width: f32) -> Self {
        let pen = Self::new(argb, width);
        // SAFETY: kalem canlıdır.
        unsafe { GdipSetPenLineCap197819(pen.0, LineCapRound, LineCapRound, DashCapRound) };
        pen
    }
}

pub struct Graphics(*mut GpGraphics);

impl Drop for Graphics {
    fn drop(&mut self) {
        // SAFETY: işaretçi GDI+'tan gelir ve yalnız burada bırakılır; boşsa çağrı hata döner.
        unsafe { GdipDeleteGraphics(self.0) };
    }
}

impl Graphics {
    pub fn new(canvas: Canvas) -> Self {
        let mut graphics = null_mut();
        // SAFETY: yüzey çizim boyunca canlıdır; GDI+ başlamadıysa işaretçi boş kalır ve çağrılar hata döner.
        unsafe { GdipCreateFromHDC(canvas.0, &mut graphics) };
        Self(graphics)
    }

    pub fn smooth(&self, on: bool) {
        let mode = if on {
            SmoothingModeAntiAlias
        } else {
            SmoothingModeDefault
        };
        // SAFETY: yüzey canlıdır.
        unsafe { GdipSetSmoothingMode(self.0, mode) };
    }

    pub fn rectangle(&self, argb: u32, x: f32, y: f32, width: f32, height: f32) {
        let brush = Brush::solid(argb);
        // SAFETY: yüzey ve fırça canlıdır.
        unsafe { GdipFillRectangle(self.0, brush.0, x, y, width, height) };
    }

    pub fn frame(&self, pen: &Pen, x: f32, y: f32, width: f32, height: f32) {
        // SAFETY: yüzey ve kalem canlıdır.
        unsafe { GdipDrawRectangle(self.0, pen.0, x, y, width, height) };
    }

    pub fn disc(&self, argb: u32, x: f32, y: f32, size: f32) {
        let brush = Brush::solid(argb);
        // SAFETY: yüzey ve fırça canlıdır.
        unsafe { GdipFillEllipse(self.0, brush.0, x, y, size, size) };
    }

    pub fn ring(&self, pen: &Pen, x: f32, y: f32, size: f32) {
        // SAFETY: yüzey ve kalem canlıdır.
        unsafe { GdipDrawEllipse(self.0, pen.0, x, y, size, size) };
    }

    pub fn line(&self, pen: &Pen, from: (f32, f32), to: (f32, f32)) {
        // SAFETY: yüzey ve kalem canlıdır.
        unsafe { GdipDrawLine(self.0, pen.0, from.0, from.1, to.0, to.1) };
    }

    pub fn gradient(&self, track: RectF, colors: [u32; 3], filled: f32) {
        let brush = Brush::gradient(track, colors);
        let (x, y, height) = (track.X + 1.0, track.Y, track.Height);
        // SAFETY: yüzey ve fırça canlıdır.
        unsafe { GdipFillRectangle(self.0, brush.0, x, y, filled, height) };
    }

    pub fn shine(&self, light: RectF, colors: [u32; 3], left: f32, filled: f32) {
        let brush = Brush::gradient(light, colors);
        // SAFETY: yüzey ve fırça canlıdır; kırpma çizimden sonra kaldırılır.
        unsafe {
            GdipSetClipRect(
                self.0,
                left,
                light.Y,
                filled,
                light.Height,
                CombineModeReplace,
            );
            GdipFillRectangle(self.0, brush.0, light.X, light.Y, light.Width, light.Height);
            GdipResetClip(self.0);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::ptr::null_mut;

    use windows_sys::Win32::Graphics::Gdi::{CreateCompatibleDC, DT_CENTER, DT_LEFT, DeleteDC};

    use super::{BACKGROUND, Canvas, dim, faded, rect};

    #[test]
    fn bos_metin_cizilir_ve_cokmez() {
        // SAFETY: bellek yüzeyi testte yaratılır ve bir kez silinir.
        let surface = unsafe { CreateCompatibleDC(null_mut()) };
        let canvas = Canvas(surface);
        for align in [DT_LEFT, DT_CENTER] {
            canvas.text(null_mut(), "", 0xFFFF_FFFF, rect(0, 0, 40, 20), align);
        }
        assert_eq!(canvas.width(null_mut(), ""), 0);
        assert!(canvas.width(null_mut(), "VidShrink") > 0);
        // SAFETY: yüzey yukarıda yaratıldı.
        unsafe { DeleteDC(surface) };
    }

    #[test]
    fn soldurma_ustten_alta_acilir() {
        const WHITE: u32 = 0xFFFF_FFFF;
        assert_eq!(dim(WHITE, 1.0), WHITE);
        assert_eq!(dim(WHITE, 0.0), BACKGROUND);
        assert_eq!(dim(0xFF10_2030, 0.5), 0xFF08_1018);
        let slots = [0, 1, 2, 3].map(|slot| faded(WHITE, slot, 3) & 0xFF);
        assert_eq!(slots, [32, 90, 166, 255]);
    }
}
