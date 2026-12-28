use std::collections::HashSet;
use std::path::Path;

use vidshrink_ui::{Rgb, palette, palettes, use_palette};

fn luminance(color: Rgb) -> f64 {
    let channel = |shift: u32| {
        let part = f64::from((color.0 >> shift) & 0xFF) / 255.0;
        if part <= 0.03928 {
            part / 12.92
        } else {
            ((part + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * channel(16) + 0.7152 * channel(8) + 0.0722 * channel(0)
}

fn contrast(a: Rgb, b: Rgb) -> f64 {
    let (a, b) = (luminance(a), luminance(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

#[test]
fn her_kaynak_klasoru_bir_palettir() {
    let root =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../src/VidShrink.App/Themes/Palette");
    let folders: HashSet<String> = std::fs::read_dir(root)
        .unwrap()
        .map(|entry| entry.unwrap())
        .filter(|entry| entry.path().is_dir())
        .map(|entry| entry.file_name().into_string().unwrap())
        .collect();
    let names: HashSet<String> = palettes().iter().map(|p| p.name.to_owned()).collect();
    assert_eq!(names.len(), palettes().len());
    assert_eq!(names, folders);
}

#[test]
fn yazi_renkleri_her_palette_okunur() {
    let mut weak = Vec::new();
    for p in palettes() {
        for (role, color) in [
            ("text_body", p.text_body),
            ("text_label", p.text_label),
            ("text_muted", p.text_muted),
            ("danger_text", p.danger_text),
            ("renk_2_text", p.renk_2_text),
            ("renk_3_text", p.renk_3_text),
        ] {
            for (ground, back) in [("app_bg", p.app_bg), ("surface", p.surface)] {
                let ratio = contrast(color, back);
                if ratio < 4.5 {
                    weak.push(format!("{} {role}/{ground} {ratio:.2}", p.name));
                }
            }
        }
        let ratio = contrast(p.on_renk_1, p.renk_1);
        if ratio < 4.5 {
            weak.push(format!("{} on_renk_1/renk_1 {ratio:.2}", p.name));
        }
    }
    assert!(weak.is_empty(), "{weak:#?}");
}

#[test]
fn secim_degisir_ve_taninmayan_ad_varsayilana_duser() {
    assert_eq!(palette().name, "Teknesyum");
    assert_eq!(use_palette("dracula").name, "Dracula");
    assert_eq!(palette().app_bg, Rgb(0x282A36));
    assert_eq!(use_palette("yok-boyle").name, "Teknesyum");
    assert_eq!(palette().name, "Teknesyum");
}
