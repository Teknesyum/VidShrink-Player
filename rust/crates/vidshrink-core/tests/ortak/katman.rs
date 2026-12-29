#![allow(dead_code)]

use serde_json::{Value, json};
use vidshrink_core::edit::{EditAudioClip, EditAudioKind, EditMusic, EditState, VideoLayer};

use super::parca::*;
use super::yazi::*;

pub const TURLER: [EditAudioKind; 2] = [EditAudioKind::Detached, EditAudioKind::Narration];

pub fn kat_oku(v: &Value) -> VideoLayer {
    let mut l = VideoLayer::new(s(&v[0]), i(&v[1]), 0).unwrap();
    l.start = i(&v[2]);
    l.source_start = i(&v[3]);
    l.source_end = i(&v[4]);
    l.scale = f(&v[5]);
    l.x = f(&v[6]);
    l.y = f(&v[7]);
    l.chroma_key = d(&v[8]);
    l
}

pub fn kat_yaz(l: &VideoLayer) -> Value {
    json!([
        l.path(),
        l.duration(),
        l.start,
        l.source_start,
        l.source_end,
        sayi_yaz(l.scale),
        sayi_yaz(l.x),
        sayi_yaz(l.y),
        l.chroma_key
    ])
}

pub fn muzik_oku(v: &Value) -> Option<EditMusic> {
    (!v.is_null()).then(|| {
        EditMusic::new(s(&v[0]), i(&v[1]), i(&v[2]), f(&v[3]))
            .unwrap()
            .with_duck(d(&v[4]), f(&v[5]), n(&v[6]))
            .unwrap()
    })
}

pub fn muzik_yaz(m: &EditMusic) -> Value {
    json!([
        m.path(),
        m.duration(),
        m.start(),
        m.level_db(),
        m.duck(),
        m.duck_db(),
        m.duck_release_ms()
    ])
}

pub fn ses_oku(v: &Value) -> EditAudioClip {
    EditAudioClip::new(
        s(&v[0]),
        i(&v[1]),
        (i(&v[2]), i(&v[3])),
        i(&v[4]),
        f(&v[5]),
        TURLER[i(&v[6]) as usize],
    )
    .unwrap()
}

pub fn ses_yaz(a: &EditAudioClip) -> Value {
    json!([
        a.path(),
        a.duration(),
        a.source_start(),
        a.source_end(),
        a.start(),
        a.level_db(),
        TURLER.iter().position(|t| *t == a.kind()).unwrap()
    ])
}

pub fn durum_oku(v: &Value) -> EditState {
    EditState {
        clips: liste(&v["c"], parca_oku),
        texts: liste(&v["t"], yazi_oku),
        frame: kare(&v["f"]),
        music: muzik_oku(&v["m"]),
        layers: liste(&v["l"], kat_oku),
        audio: liste(&v["a"], ses_oku),
    }
}

pub fn durum_yaz(e: &EditState) -> Value {
    json!({
        "c": parcalar(&e.clips),
        "t": e.texts.iter().map(yazi_yaz).collect::<Value>(),
        "f": [e.frame.num, e.frame.den],
        "m": e.music.as_ref().map(muzik_yaz),
        "l": e.layers.iter().map(kat_yaz).collect::<Value>(),
        "a": e.audio.iter().map(ses_yaz).collect::<Value>(),
    })
}
