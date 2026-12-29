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

pub const DEFAULT_PALETTE: &str = "Teknesyum";
pub const DEFAULT_LIGHT_PALETTE: &str = "Buz";
pub const HIGH_CONTRAST_PALETTE: &str = "HighContrast";

pub fn palettes() -> &'static [ThemePalette] {
    &PALETTES
}

pub fn palette() -> ThemePalette {
    PALETTES[ACTIVE.load(Ordering::Relaxed)]
}

pub fn resolve_palette_name(name: &str) -> &'static str {
    PALETTES
        .iter()
        .find(|p| p.name.eq_ignore_ascii_case(name))
        .map_or(DEFAULT_PALETTE, |p| p.name)
}

pub fn pick_palette_name(
    chosen: &str,
    chosen_by_user: bool,
    follow_system: bool,
    system_light: Option<bool>,
    high_contrast: bool,
) -> &'static str {
    if high_contrast && (follow_system || !chosen_by_user) {
        return resolve_palette_name(HIGH_CONTRAST_PALETTE);
    }
    if follow_system && let Some(is_light) = system_light {
        return resolve_palette_name(if is_light {
            DEFAULT_LIGHT_PALETTE
        } else {
            DEFAULT_PALETTE
        });
    }
    resolve_palette_name(chosen)
}

pub fn use_palette(name: &str) -> &'static ThemePalette {
    let index = PALETTES
        .iter()
        .position(|p| p.name.eq_ignore_ascii_case(name))
        .unwrap_or(0);
    ACTIVE.store(index, Ordering::Relaxed);
    &PALETTES[index]
}

pub fn system_high_contrast() -> bool {
    #[cfg(target_os = "windows")]
    {
        const SPI_GETHIGHCONTRAST: u32 = 0x0042;
        const HCF_HIGHCONTRASTON: u32 = 0x0000_0001;
        #[repr(C)]
        struct HighContrastW {
            cb_size: u32,
            dw_flags: u32,
            lpsz_default_scheme: *mut u16,
        }
        unsafe extern "system" {
            fn SystemParametersInfoW(
                uiAction: u32,
                uiParam: u32,
                pvParam: *mut core::ffi::c_void,
                fWinIni: u32,
            ) -> i32;
        }
        let mut hc = HighContrastW {
            cb_size: core::mem::size_of::<HighContrastW>() as u32,
            dw_flags: 0,
            lpsz_default_scheme: core::ptr::null_mut(),
        };
        let ok = unsafe {
            SystemParametersInfoW(
                SPI_GETHIGHCONTRAST,
                hc.cb_size,
                (&mut hc as *mut HighContrastW).cast(),
                0,
            )
        };
        if ok != 0 {
            return (hc.dw_flags & HCF_HIGHCONTRASTON) != 0;
        }
        false
    }
    #[cfg(not(target_os = "windows"))]
    {
        false
    }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn palettes_contain_all_37_and_pick_matches_csharp_rule() {
        assert_eq!(palettes().len(), 37);
        assert_eq!(resolve_palette_name("unknown-theme"), DEFAULT_PALETTE);
        assert_eq!(
            pick_palette_name("Nord", false, false, Some(true), true),
            HIGH_CONTRAST_PALETTE
        );
        assert_eq!(
            pick_palette_name("Nord", true, false, Some(true), true),
            "Nord"
        );
        assert_eq!(
            pick_palette_name("Nord", true, true, Some(true), false),
            DEFAULT_LIGHT_PALETTE
        );
        assert_eq!(
            pick_palette_name("Nord", true, true, Some(false), false),
            DEFAULT_PALETTE
        );
        assert_eq!(pick_palette_name("Nord", true, true, None, false), "Nord");
        assert_eq!(
            pick_palette_name("Dracula", true, false, Some(false), false),
            "Dracula"
        );
    }
}
