pub mod drawer;
pub mod paletler;
pub mod shell;
pub mod tema;
pub mod yay;

use std::sync::atomic::{AtomicUsize, Ordering};

use gpui::{Hsla, rgba};

use paletler::PALETTES;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rgb(pub u32);

impl Rgb {
    pub fn to_hsla(self) -> Hsla {
        rgba((self.0 << 8) | 0xFF).into()
    }

    pub fn with_alpha(self, alpha: u8) -> Rgba {
        Rgba((self.0 << 8) | u32::from(alpha))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rgba(pub u32);

impl Rgba {
    pub fn to_hsla(self) -> Hsla {
        rgba(self.0).into()
    }
}

#[derive(Debug, Clone, Copy)]
pub struct ThemePalette {
    pub name: &'static str,
    pub title: &'static str,
    pub light: bool,
    pub renk_1: Rgb,
    pub renk_2: Rgb,
    pub renk_3: Rgb,
    pub renk_2_text: Rgb,
    pub renk_3_text: Rgb,
    pub on_renk_1: Rgb,
    pub success: Rgb,
    pub danger: Rgb,
    pub danger_text: Rgb,
    pub warning: Rgb,
    pub warning_border: Rgba,
    pub surface: Rgb,
    pub panel: Rgba,
    pub glass: Rgba,
    pub app_bg: Rgb,
    pub border_default: Rgba,
    pub border_strong: Rgba,
    pub border_decorative: Rgba,
    pub text_body: Rgb,
    pub text_label: Rgb,
    pub text_muted: Rgb,
    pub disabled: Rgb,
    pub transparent: Rgba,
    pub hover_overlay: Rgba,
}

static ACTIVE: AtomicUsize = AtomicUsize::new(0);

pub fn palettes() -> &'static [ThemePalette] {
    &PALETTES
}

pub fn palette() -> ThemePalette {
    PALETTES[ACTIVE.load(Ordering::Relaxed)]
}

pub fn use_palette(name: &str) -> &'static ThemePalette {
    let index = PALETTES
        .iter()
        .position(|p| p.name.eq_ignore_ascii_case(name))
        .unwrap_or(0);
    ACTIVE.store(index, Ordering::Relaxed);
    &PALETTES[index]
}

pub fn system_reduced_motion() -> bool {
    #[cfg(target_os = "windows")]
    {
        const SPI_GETCLIENTAREAANIMATION: u32 = 0x1042;
        unsafe extern "system" {
            fn SystemParametersInfoW(
                uiAction: u32,
                uiParam: u32,
                pvParam: *mut core::ffi::c_void,
                fWinIni: u32,
            ) -> i32;
        }
        let mut enabled: i32 = 1;
        let ok = unsafe {
            SystemParametersInfoW(
                SPI_GETCLIENTAREAANIMATION,
                0,
                (&mut enabled as *mut i32).cast(),
                0,
            )
        };
        if ok != 0 {
            return enabled == 0;
        }
        false
    }
    #[cfg(not(target_os = "windows"))]
    {
        false
    }
}
