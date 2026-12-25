pub mod drawer;
pub mod shell;
pub mod tema;
pub mod yay;

use gpui::{Hsla, rgba};

/// Converts a 0xRRGGBB token constant into a GPUI Hsla color.
pub fn rgb_hex(hex: u32) -> Hsla {
    rgba((hex << 8) | 0xFF).into()
}

/// Converts a 0xRRGGBBAA token constant into a GPUI Hsla color.
pub fn rgba_hex(hex: u32) -> Hsla {
    rgba(hex).into()
}
