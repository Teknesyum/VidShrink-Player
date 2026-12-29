use serde_json::{Value, json};
use vidshrink_core::edit::{
    ClipTransition, EditAudioClip, EditAudioKind, EditClip, EditError, EditFrame, EditMarker,
    EditMusic, EditState, EditTimeline, EditTrack, EditTrackState, TextKeyframe, TextLayer,
    TextMotion, VideoLayer, scene_split,
};

#[path = "ortak/parca.rs"]
mod parca;
use parca::*;

const TURLER: [EditAudioKind; 2] = [EditAudioKind::Detached, EditAudioKind::Narration];

fn d(v: &Value) -> bool {
    v.as_bool().unwrap()
}

fn sayi(v: f64) -> Value {
    yazim::sayi(&v)
}

fn liste<T>(v: &Value, oku: impl Fn(&Value) -> T) -> Vec<T> {
    v.as_array().unwrap().iter().map(oku).collect()
}

fn siralar(v: &Value) -> Vec<usize> {
    liste(v, |x| i(x) as usize)
}

fn uzunlar(v: &Value) -> Vec<i64> {
    liste(v, i)
}

fn ya<T, E>(r: Result<T, E>, yaz: impl Fn(T) -> Value) -> Value {
    r.map_or_else(|_| json!("hata"), yaz)
}

fn hareket(v: &Value) -> TextMotion {
    TextMotion::ALL[i(v) as usize]
}

fn hareket_no(m: TextMotion) -> usize {
    TextMotion::ALL.iter().position(|x| *x == m).unwrap()
}

fn yazi_oku(v: &Value) -> TextLayer {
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

fn nokta_yaz(t: &TextLayer) -> Value {
    t.keyframes
        .iter()
        .map(|k| json!([k.offset, sayi(k.x), sayi(k.y)]))
        .collect()
}

fn yazi_yaz(t: &TextLayer) -> Value {
    json!([
        t.text,
        t.start,
        t.end,
        t.font_name,
        sayi(t.size),
        t.color,
        t.bold,
        t.italic,
        t.fade_in,
        t.fade_out,
        t.outline.map(sayi),
        sayi(t.shadow),
        t.boxed,
        nokta_yaz(t),
        hareket_no(t.motion_in),
        hareket_no(t.motion_out),
        t.motion_in_length,
        t.motion_out_length
    ])
}

fn kat_oku(v: &Value) -> VideoLayer {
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

fn kat_yaz(l: &VideoLayer) -> Value {
    json!([
        l.path(),
        l.duration(),
        l.start,
        l.source_start,
        l.source_end,
        sayi(l.scale),
        sayi(l.x),
        sayi(l.y),
        l.chroma_key
    ])
}

fn muzik_oku(v: &Value) -> Option<EditMusic> {
    (!v.is_null()).then(|| {
        EditMusic::new(s(&v[0]), i(&v[1]), i(&v[2]), f(&v[3]))
            .unwrap()
            .with_duck(d(&v[4]), f(&v[5]), n(&v[6]))
            .unwrap()
    })
}

fn muzik_yaz(m: &EditMusic) -> Value {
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

fn ses_oku(v: &Value) -> EditAudioClip {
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

fn ses_yaz(a: &EditAudioClip) -> Value {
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

fn kare(v: &Value) -> EditFrame {
    EditFrame {
        num: n(&v[0]),
        den: n(&v[1]),
    }
}

fn durum_oku(v: &Value) -> EditState {
    EditState {
        clips: liste(&v["c"], parca_oku),
        texts: liste(&v["t"], yazi_oku),
        frame: kare(&v["f"]),
        music: muzik_oku(&v["m"]),
        layers: liste(&v["l"], kat_oku),
        audio: liste(&v["a"], ses_oku),
    }
}

fn durum_yaz(e: &EditState) -> Value {
    json!({
        "c": parcalar(&e.clips),
        "t": e.texts.iter().map(yazi_yaz).collect::<Value>(),
        "f": [e.frame.num, e.frame.den],
        "m": e.music.as_ref().map(muzik_yaz),
        "l": e.layers.iter().map(kat_yaz).collect::<Value>(),
        "a": e.audio.iter().map(ses_yaz).collect::<Value>(),
    })
}

fn gecis_oku(v: &Value) -> Option<ClipTransition> {
    v.as_array()
        .map(|t| ClipTransition::new(KINDS[i(&t[0]) as usize], i(&t[1])).unwrap())
}

fn iz_durumu(v: &Value) -> EditTrackState {
    EditTrackState {
        muted: d(&v[0]),
        hidden: d(&v[1]),
        locked: d(&v[2]),
        solo: d(&v[3]),
    }
}

fn hiz_yon(v: &Value) -> Result<(vidshrink_core::edit::ClipSpeed, bool), EditError> {
    let h = i(v);
    vidshrink_core::edit::ClipSpeed::from_hundredths(h.abs())
        .map(|x| (x, h < 0))
        .ok_or(EditError::Factor)
}

fn kos(t: &mut EditTimeline, ad: &str, g: &Value) -> Result<Value, EditError> {
    let yer = |x: Option<usize>| x.map_or(json!(-1), |x| json!(x));
    let u = |k: usize| i(&g[k]) as usize;
    let x = |k: usize| i(&g[k]);
    Ok(match ad {
        "Undo" => json!(t.undo()),
        "Redo" => json!(t.redo()),
        "AddSource" => json!(t.add_source(x(0))?),
        "InsertSource" => json!(t.insert_source(x(0), x(1))?),
        "Split" => json!(t.split(x(0))?),
        "Delete" => {
            t.delete(u(0))?;
            json!(true)
        }
        "DeleteMany" => json!(t.delete_many(&siralar(&g[0]))?),
        "Move" => json!(t.move_clip(u(0), u(1))?),
        "Group" => json!(t.group(&siralar(&g[0]))?),
        "Ungroup" => json!(t.ungroup(&siralar(&g[0]))?),
        "Copy" => parcalar(&t.copy(&siralar(&g[0]))?),
        "Cut" => parcalar(&t.cut(&siralar(&g[0]))?),
        "Paste" => yer(t.paste(&liste(&g[0], parca_oku), x(1))?),
        "DeleteRange" => json!(t.delete_range(x(0), x(1))?),
        "PlaceSource" => yer(t.place_source(u(0), x(1), d(&g[2]))?),
        "RemoveSource" => json!(t.remove_source(&araliklar(&g[0]), u(1))?),
        "ReshapeSource" => {
            json!(t.reshape_source(&araliklar(&g[0]), &araliklar(&g[1]), hiz(&g[2]), u(3))?)
        }
        "SplitSource" => json!(t.split_source(&uzunlar(&g[0]), x(1), u(2))?),
        "RippleTrimHead" => json!(t.ripple_trim_head(x(0))?),
        "RippleTrimTail" => json!(t.ripple_trim_tail(x(0))?),
        "TrimEdge" => json!(t.trim_edge(u(0), d(&g[1]), x(2))?),
        "SetSpeed" => {
            let (h, ters) = hiz_yon(&g[1])?;
            json!(t.set_speed(u(0), h, ters)?)
        }
        "SetSpeedAll" => {
            let (h, ters) = hiz_yon(&g[0])?;
            json!(t.set_speed_all(h, ters))
        }
        "RampSpeed" => json!(t.ramp_speed(u(0), hiz(&g[1]), hiz(&g[2]), u(3))?),
        "SetSmooth" => json!(t.set_smooth(&siralar(&g[0]), d(&g[1]))?),
        "SetEffects" => {
            let e = etki_oku(&g[1]);
            json!(t.set_effects(&siralar(&g[0]), |_| e.clone())?)
        }
        "SetLabel" => json!(t.set_label(&siralar(&g[0]), g[1].as_str())?),
        "SetTransition" => json!(t.set_transition(&siralar(&g[0]), gecis_oku(&g[1]))?),
        "SetFrame" => json!(t.set_frame(kare(g))),
        "SetMusic" => json!(t.set_music(muzik_oku(&g[0]))),
        "SetLayers" => json!(t.set_layers(liste(&g[0], kat_oku))?),
        "AddLayer" => json!(t.add_layer(kat_oku(&g[0]))?),
        "UpdateLayer" => json!(t.update_layer(u(0), kat_oku(&g[1]))?),
        "MoveLayer" => json!(t.move_layer(u(0), x(1))?),
        "DeleteLayer" => {
            t.delete_layer(u(0))?;
            json!(true)
        }
        "AddText" => json!(t.add_text(yazi_oku(&g[0]))?),
        "UpdateText" => json!(t.update_text(u(0), yazi_oku(&g[1]))?),
        "MoveText" => json!(t.move_text(u(0), x(1))?),
        "TrimText" => json!(t.trim_text(u(0), d(&g[1]), x(2))?),
        "DeleteText" => {
            t.delete_text(u(0))?;
            json!(true)
        }
        "AddAudio" => json!(t.add_audio(ses_oku(&g[0]))),
        "MoveAudio" => json!(t.move_audio(u(0), x(1))?),
        "TrimAudio" => json!(t.trim_audio(u(0), d(&g[1]), x(2))?),
        "SetAudioLevel" => json!(t.set_audio_level(u(0), f(&g[1]))?),
        "DeleteAudio" => {
            t.delete_audio(u(0))?;
            json!(true)
        }
        "DetachAudio" => json!(t.detach_audio(u(0), s(&g[1]))?),
        "AppendSources" => json!(t.append_sources(
            &uzunlar(&g[0]),
            gecis_oku(&g[1]),
            d(&g[2]),
            muzik_oku(&g[3])
        )?),
        "SetTrack" => json!(t.set_track(EditTrack::ALL[u(0)], iz_durumu(&g[1]))),
        "Restore" => json!(t.restore(durum_oku(&g[0]))?),
        _ => panic!("bilinmeyen islem {ad}"),
    })
}

#[test]
fn islem_dizileri_csharp_ile_ayni() {
    let mut fark = Fark::default();
    for v in satirlar("kurgu", "kurgu", 420) {
        let mut t =
            EditTimeline::new(durum_oku(&v["bas"]), v["sure"].as_i64(), uzunlar(&v["ek"])).unwrap();
        let mut beklenen = &v["bas"];
        for (no, a) in v["adimlar"].as_array().unwrap().iter().enumerate() {
            let ad = s(&a["ad"]);
            let onceki = durum_yaz(t.state());
            let sonuc = kos(&mut t, ad, &a["g"]).unwrap_or_else(|_| json!("hata"));
            if !a["d"].is_null() {
                beklenen = &a["d"];
            }
            let durum = durum_yaz(t.state());
            let girdi = json!({"no": no, "ad": ad, "g": a["g"], "once": onceki, "ek": a["ek"]});
            let mut bak = |alan: &str, b: &Value, r: Value| {
                fark.bak(&format!("{ad}.{alan}"), &girdi, &json!([b]), json!([r]));
            };
            let koptu = !esit(beklenen, &durum);
            bak("durum", beklenen, durum);
            bak("sonuc", &a["s"], sonuc);
            if koptu {
                break;
            }
            let bk = i(&a["bk"]) as usize;
            let sira = i(&a["sira"]) as usize;
            let z = uzunlar(&a["z"]);
            bak("geri", &a["geri"], json!([t.can_undo(), t.can_redo()]));
            bak("ek", &a["ek"], json!(t.extra_sources()));
            bak("sure", &a["sure"], json!(t.duration()));
            bak("nokta", &a["nokta"], json!(t.edit_points()));
            let binme: Vec<i64> = (0..t.clips().len())
                .map(|k| t.transition_length(k).unwrap())
                .collect();
            bak("binme", &a["binme"], json!(binme));
            bak("toplam", &a["toplam"], json!(t.transition_overlap()));
            let cikti: Vec<i64> = z.iter().map(|z| t.to_output(*z)).collect();
            bak("cikti", &a["cikti"], json!(cikti));
            let kaynak = z.iter().map(|z| ya(t.to_source(*z), |x| json!(x)));
            bak("kaynak", &a["kaynak"], kaynak.collect());
            bak("basi", &a["basi"], ya(t.clip_start(sira), |x| json!(x)));
            bak(
                "kenar",
                &a["kenar"],
                ya(t.trim_edge_range(sira, d(&a["uc"])), |x| json!(x)),
            );
            bak("yer", &a["yer"], json!(t.to_timeline(i(&a["kz"]), bk)));
            bak(
                "dilim",
                &a["dilim"],
                json!(t.source_to_timeline(&araliklar(&a["ds"]), bk)),
            );
            bak(
                "var",
                &a["var_"],
                json!([t.has_effects(), t.has_transitions()]),
            );
            let izler = EditTrack::ALL
                .iter()
                .map(|x| json!([t.is_audible(*x), t.is_visible(*x), t.track(*x).locked]));
            bak("iz", &a["iz"], izler.collect());
        }
        fark.bak(
            "disari",
            &json!(null),
            &v["disari"],
            durum_yaz(t.for_export().state()),
        );
    }
}

#[test]
fn yazi_katmani_csharp_ile_ayni() {
    let mut fark = Fark::default();
    for v in satirlar("kurgu", "yazi", 500) {
        let t = yazi_oku(&v["t"]);
        fark.bak("gecerli", &v, &v["s"], ya(t.validate(), |()| json!(true)));
        if v["s"] == "hata" {
            continue;
        }
        let o = uzunlar(&v["o"]);
        let tol = i(&v["tol"]);
        let her = |yap: &dyn Fn(i64) -> Value| o.iter().map(|x| yap(*x)).collect::<Value>();
        fark.bak("say", &v, &v["say"], json!(t.element_count()));
        fark.bak("kesik", &v, &v["kesik"], json!(t.motion_cuts()));
        fark.bak("yer", &v, &v["yer"], her(&|x| json!(t.position_at(x))));
        fark.bak("harf", &v, &v["harf"], her(&|x| json!(t.revealed_at(x))));
        fark.bak(
            "kapsar",
            &v,
            &v["kapsar"],
            her(&|x| json!(t.covers(t.start + x))),
        );
        fark.bak(
            "koy",
            &v,
            &v["koy"],
            her(&|x| nokta_yaz(&t.with_position_at(x, 0.125, 0.875))),
        );
        fark.bak(
            "yakin",
            &v,
            &v["yakin"],
            her(&|x| json!(t.has_keyframe_near(x, tol))),
        );
        fark.bak(
            "ekle",
            &v,
            &v["ekle"],
            her(&|x| nokta_yaz(&t.with_keyframe_at(x))),
        );
        fark.bak(
            "sil",
            &v,
            &v["sil"],
            her(&|x| nokta_yaz(&t.without_keyframe_near(x, tol))),
        );
        fark.bak(
            "kirp",
            &v,
            &v["kirp"],
            ya(t.trimmed_to(i(&v["bas"]), i(&v["son"])), |t| yazi_yaz(&t)),
        );
    }
}

#[test]
fn ses_muzik_ve_kat_csharp_ile_ayni() {
    let mut fark = Fark::default();
    for v in satirlar("kurgu", "ses", 300) {
        let g = &v["g"];
        let (yer, sure, bas, db) = (s(&g[0]), i(&g[1]), i(&g[4]), f(&g[5]));
        let (kenar, ham, birak) = (i(&v["kenar"]), f(&v["ham"]), n(&v["birak"]));
        let ses = EditAudioClip::new(yer, sure, (i(&g[2]), i(&g[3])), bas, db, TURLER[0]);
        let acik = v["s"][1][0][4] == true;
        let muzik = EditMusic::new(yer, sure, bas, db)
            .and_then(|m| m.with_duck(acik, f(&v["iner"]), birak));
        fark.hepsi(
            &["ses", "muzik", "kat", "kistir"],
            &v,
            vec![
                ya(ses, |c| {
                    json!([
                        c.length(),
                        c.end(),
                        ses_yaz(&c.with_level(ham)),
                        ses_yaz(&c.trimmed_to(true, kenar)),
                        ses_yaz(&c.trimmed_to(false, kenar)),
                        ya(c.moved_to(kenar), |c| ses_yaz(&c))
                    ])
                }),
                ya(muzik, |m| {
                    json!([
                        muzik_yaz(&m),
                        m.has_duck_settings(),
                        muzik_yaz(&m.placed(7, -3.0).unwrap())
                    ])
                }),
                ya(VideoLayer::new(yer, sure, bas), |l| kat_yaz(&l)),
                json!([
                    EditAudioClip::clamp_level(ham),
                    EditMusic::clamp_level(ham),
                    EditMusic::clamp_duck(ham),
                    EditMusic::clamp_release(birak * 7 - 340)
                ]),
            ],
        );
    }
}

#[test]
fn sahne_bolme_csharp_ile_ayni() {
    let mut fark = Fark::default();
    for v in satirlar("kurgu", "bolum", 300) {
        let c: Vec<EditClip> = liste(&v["c"], parca_oku);
        let (sinir, en) = (uzunlar(&v["sinir"]), i(&v["en"]));
        fark.hepsi(
            &["kabul", "parca", "plan", "tik"],
            &v,
            vec![
                ya(scene_split::accepted(&c[0], &sinir, en), |x| json!(x)),
                ya(scene_split::pieces(&c[0], &sinir, en), |x| parcalar(&x)),
                ya(scene_split::plan(&c, &sinir, en), |x| parcalar(&x)),
                json!(scene_split::to_ticks(&liste(&v["sn"], f))),
            ],
        );
    }
}

#[test]
fn isaret_ve_iz_csharp_ile_ayni() {
    let mut fark = Fark::default();
    for v in satirlar("kurgu", "isaret", 4) {
        let m = EditMarker::new(i(&v["z"]), v["ad"].as_str());
        fark.bak(
            "isaret",
            &v,
            &v["s"],
            ya(m, |m| json!([m.time(), m.name()])),
        );
    }
    for v in satirlar("kurgu", "iz", 64) {
        let iz = EditTrack::ALL[i(&v["iz"]) as usize];
        let g = iz_durumu(&v["g"]);
        let r = g.normalized(iz);
        fark.bak("ad", &v, &v["ad"], json!(iz.name()));
        fark.bak(
            "duzgun",
            &v,
            &v["s"],
            json!([r.muted, r.hidden, r.locked, r.solo]),
        );
        fark.bak("bos", &v, &v["bos"], json!(g.is_default()));
        fark.bak(
            "kucuk",
            &v,
            &v["kucuk"],
            json!(EditTrack::from_name(&iz.name().to_lowercase()).is_none()),
        );
    }
}
