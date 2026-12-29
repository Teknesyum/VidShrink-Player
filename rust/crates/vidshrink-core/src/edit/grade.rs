use std::f64::consts::PI;

use super::ClipEffects;
use crate::sayi::{bicim, yuvarla};

pub const AUTO_COLOR_FILTER: &str = "normalize=smoothing=24:independence=1:strength=1";

pub fn filters(effects: &ClipEffects) -> Vec<String> {
    let mut parts = Vec::new();
    if effects.has_curves() {
        let point = |input: f64, output: f64| format!("{}/{}", number(input), number(output));
        parts.push(format!(
            "curves=master='0/0 {} {} {} 1/1'",
            point(ClipEffects::SHADOW_POINT, effects.curve_shadows),
            point(ClipEffects::MID_POINT, effects.curve_mids),
            point(ClipEffects::HIGHLIGHT_POINT, effects.curve_highlights),
        ));
    }
    if effects.has_wheels() {
        let zones = [
            ("s", effects.shadow_hue, effects.shadow_amount),
            ("m", effects.mid_hue, effects.mid_amount),
            ("h", effects.highlight_hue, effects.highlight_amount),
        ];
        let mut values = String::new();
        for (zone, hue, amount) in zones {
            if amount != 0.0 {
                let [red, green, blue] = shift(hue, amount).map(number);
                values += &format!("r{zone}={red}:g{zone}={green}:b{zone}={blue}:");
            }
        }
        parts.push(format!("colorbalance={values}pl=1"));
    }
    parts
}

pub fn shift(hue: i32, amount: f64) -> [f64; 3] {
    let angle = f64::from(hue) * PI / 180.0;
    [angle, angle - 2.0 * PI / 3.0, angle - 4.0 * PI / 3.0].map(|a| {
        let value = yuvarla(amount * a.cos(), 3);
        if value == 0.0 { 0.0 } else { value }
    })
}

fn number(value: f64) -> String {
    bicim(value, "0.###")
}
