#![allow(dead_code)]

use serde_json::{Value, json};
use vidshrink_core::edit::{EditFrame, TextKeyframe, TextLayer, TextMotion};

use super::parca::*;

pub fn d(v: &Value) -> bool {
    v.as_bool().unwrap()
}

pub fn sayi_yaz(v: f64) -> Value {
    yazim::sayi(&v)
}

pub fn liste<T>(v: &Value, oku: impl Fn(&Value) -> T) -> Vec<T> {
    v.as_array().unwrap().iter().map(oku).collect()
}

pub fn ya<T, E>(r: Result<T, E>, yaz: impl Fn(T) -> Value) -> Value {
    r.map_or_else(|_| json!("hata"), yaz)
}

pub fn hareket(v: &Value) -> TextMotion {
    TextMotion::ALL[i(v) as usize]
}

pub fn hareket_no(m: TextMotion) -> usize {
    TextMotion::ALL.iter().position(|x| *x == m).unwrap()
}

pub fn yazi_oku(v: &Value) -> TextLayer {
    let mut t = TextLayer::new(s(&v[0]), 0, 1).unwrap();
    t.start = i(&v[1]);
    t.end = i(&v[2]);
    t.font_name = s(&v[3]).to_owned();
    t.size = f(&v[4]);
    t.color = i(&v[5]) as u32;
    t.bold = d(&v[6]);
    t.italic = d(&v[7]);
    t.fade_in = i(&v[8]);
    t.fade_out = i(&v[9]);
    t.outline = (!v[10].is_null()).then(|| f(&v[10]));
    t.shadow = f(&v[11]);
    t.boxed = d(&v[12]);
    t.keyframes = liste(&v[13], |k| TextKeyframe {
        offset: i(&k[0]),
        x: f(&k[1]),
        y: f(&k[2]),
    });
    t.motion_in = hareket(&v[14]);
    t.motion_out = hareket(&v[15]);
    t.motion_in_length = i(&v[16]);
    t.motion_out_length = i(&v[17]);
    t
}

pub fn nokta_yaz(t: &TextLayer) -> Value {
    t.keyframes
        .iter()
        .map(|k| json!([k.offset, sayi_yaz(k.x), sayi_yaz(k.y)]))
        .collect()
}

pub fn yazi_yaz(t: &TextLayer) -> Value {
    json!([
        t.text,
        t.start,
        t.end,
        t.font_name,
        sayi_yaz(t.size),
        t.color,
        t.bold,
        t.italic,
        t.fade_in,
        t.fade_out,
        t.outline.map(sayi_yaz),
        sayi_yaz(t.shadow),
        t.boxed,
        nokta_yaz(t),
        hareket_no(t.motion_in),
        hareket_no(t.motion_out),
        t.motion_in_length,
        t.motion_out_length
    ])
}

pub fn kare(v: &Value) -> EditFrame {
    EditFrame {
        num: n(&v[0]),
        den: n(&v[1]),
    }
}
