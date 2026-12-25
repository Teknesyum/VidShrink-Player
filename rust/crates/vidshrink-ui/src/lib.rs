pub mod drawer;
pub mod shell;
pub mod tema;
pub mod yay;

use gpui::{Hsla, rgba};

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
pub struct Palette {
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

pub fn palette() -> Palette {
    Palette {
        renk_1: Rgb(tema::RENK_1),
        renk_2: Rgb(tema::RENK_2),
        renk_3: Rgb(tema::RENK_3),
        renk_2_text: Rgb(tema::RENK_2_TEXT),
        renk_3_text: Rgb(tema::RENK_3_TEXT),
        on_renk_1: Rgb(tema::ON_RENK_1),
        success: Rgb(tema::SUCCESS),
        danger: Rgb(tema::DANGER),
        danger_text: Rgb(tema::DANGER_TEXT),
        warning: Rgb(tema::WARNING),
        warning_border: Rgba(tema::WARNING_BORDER),
        surface: Rgb(tema::SURFACE),
        panel: Rgba(tema::PANEL),
        glass: Rgba(tema::GLASS),
        app_bg: Rgb(tema::APP_BG),
        border_default: Rgba(tema::BORDER_DEFAULT),
        border_strong: Rgba(tema::BORDER_STRONG),
        border_decorative: Rgba(tema::BORDER_DECORATIVE),
        text_body: Rgb(tema::TEXT_BODY),
        text_label: Rgb(tema::TEXT_LABEL),
        text_muted: Rgb(tema::TEXT_MUTED),
        disabled: Rgb(tema::DISABLED),
        transparent: Rgba(0x0000_0000),
        hover_overlay: Rgb(tema::TEXT_BODY).with_alpha(0x18),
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
