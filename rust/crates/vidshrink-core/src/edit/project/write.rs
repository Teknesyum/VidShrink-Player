use super::{CURRENT_VERSION, EditProject, SourceStamp};
use crate::edit::export::tracks::AudioSelection;
use crate::edit::{
    ClipEffects, ClipTransition, EditAudioClip, EditAudioKind, EditClip, EditMarker, EditMusic,
    EditTrack, Keyframe, TextLayer, TextMotion, VideoLayer,
};
use crate::json::Json;

#[derive(Default)]
pub(super) struct Object(Vec<(String, Json)>);

impl Object {
    pub(super) fn put(mut self, key: &str, value: impl Into<Json>) -> Self {
        self.0.push((key.to_owned(), value.into()));
        self
    }

    pub(super) fn put_some(self, key: &str, value: Option<impl Into<Json>>) -> Self {
        match value {
            Some(value) => self.put(key, value),
            None => self,
        }
    }

    pub(super) fn put_true(self, key: &str, value: bool) -> Self {
        self.put_some(key, value.then_some(true))
    }

    pub(super) fn put_list<T>(self, key: &str, items: &[T], write: impl Fn(&T) -> Object) -> Self {
        self.put(
            key,
            Json::Arr(items.iter().map(|i| write(i).into()).collect()),
        )
    }

    pub(super) fn put_filled<T>(
        self,
        key: &str,
        items: &[T],
        write: impl Fn(&T) -> Object,
    ) -> Self {
        if items.is_empty() {
            self
        } else {
            self.put_list(key, items, write)
        }
    }

    pub(super) fn when(self, wanted: bool, add: impl FnOnce(Self) -> Self) -> Self {
        if wanted { add(self) } else { self }
    }
}

impl From<Object> for Json {
    fn from(value: Object) -> Self {
        Json::Obj(value.0)
    }
}

impl EditProject {
    pub fn to_json(&self) -> String {
        let state = &self.state;
        let version = if self.extra_sources.is_empty() {
            1
        } else {
            CURRENT_VERSION
        };
        let frame = state.frame.normalized();
        let object = Object::default()
            .put("version", version)
            .put("source", stamp(&self.source))
            .put("sourceDuration", self.source_duration)
            .put_filled("sources", &self.extra_sources, |e| {
                stamp(&e.stamp).put("duration", e.duration)
            })
            .put_some(
                "exportMode",
                self.export_mode.as_deref().filter(|m| !m.is_empty()),
            )
            .when(self.audio_track != AudioSelection::default(), |o| {
                o.put("audioTrack", self.audio_track.number())
            })
            .put_list("clips", &state.clips, clip)
            .put_list("texts", &state.texts, text)
            .put_filled("markers", &self.markers, marker)
            .put_some("music", state.music.as_ref().map(music))
            .put_filled("audioClips", &state.audio, audio)
            .put_some("tracks", self.lanes())
            .when(!frame.is_source(), |o| {
                o.put(
                    "frame",
                    Object::default()
                        .put("num", frame.num)
                        .put("den", frame.den),
                )
            })
            .put_filled("layers", &state.layers, layer);
        Json::from(object).to_indented()
    }

    fn lanes(&self) -> Option<Object> {
        let lanes = EditTrack::ALL
            .into_iter()
            .fold(Object::default(), |all, track| {
                let state = self.tracks[track as usize];
                all.when(!state.is_default(), |o| {
                    o.put(
                        track.name(),
                        Object::default()
                            .put_true("muted", state.muted)
                            .put_true("hidden", state.hidden)
                            .put_true("locked", state.locked)
                            .put_true("solo", state.solo),
                    )
                })
            });
        (!lanes.0.is_empty()).then_some(lanes)
    }
}

fn stamp(stamp: &SourceStamp) -> Object {
    Object::default()
        .put("path", stamp.path.as_str())
        .put("size", stamp.size)
        .put("modifiedUtcTicks", stamp.modified_utc_ticks)
}

pub(super) fn marker(marker: &EditMarker) -> Object {
    Object::default()
        .put("time", marker.time())
        .put_some("name", marker.name())
}

fn music(music: &EditMusic) -> Object {
    Object::default()
        .put("path", music.path())
        .put("duration", music.duration())
        .put("start", music.start())
        .put("level", music.level_db())
        .when(music.has_duck_settings(), |o| {
            o.put("duck", music.duck())
                .put("duckDb", music.duck_db())
                .put("duckRelease", music.duck_release_ms())
        })
}

fn audio(clip: &EditAudioClip) -> Object {
    Object::default()
        .put("path", clip.path())
        .put("duration", clip.duration())
        .put("in", clip.source_start())
        .put("out", clip.source_end())
        .put("start", clip.start())
        .put("level", clip.level_db())
        .put_some(
            "kind",
            (clip.kind() == EditAudioKind::Narration).then_some("Narration"),
        )
}

fn layer(layer: &VideoLayer) -> Object {
    Object::default()
        .put("path", layer.path())
        .put("duration", layer.duration())
        .put("start", layer.start)
        .put("sourceStart", layer.source_start)
        .put("sourceEnd", layer.source_end)
        .put("scale", layer.scale)
        .put("x", layer.x)
        .put("y", layer.y)
        .put_true("chromaKey", layer.chroma_key)
}

fn clip(clip: &EditClip) -> Object {
    Object::default()
        .put("start", clip.source_start())
        .put("end", clip.source_end())
        .put("speed", clip.speed().to_f64())
        .put("reversed", clip.reversed())
        .put_some("source", (clip.source != 0).then_some(clip.source))
        .put_some("label", clip.label())
        .put_some("group", clip.group)
        .put_true("smooth", clip.smooth)
        .put_some("transition", clip.transition.as_ref().map(transition))
        .when(!clip.effects.is_neutral(), |o| {
            o.put("effects", effects(&clip.effects))
        })
}

pub(super) fn transition(transition: &ClipTransition) -> Object {
    Object::default()
        .put("kind", transition.kind().key())
        .put("duration", transition.duration())
}

pub(super) fn effects(e: &ClipEffects) -> Object {
    Object::default()
        .put("cropLeft", e.crop_left)
        .put("cropTop", e.crop_top)
        .put("cropRight", e.crop_right)
        .put("cropBottom", e.crop_bottom)
        .put("rotation", e.rotation)
        .put("flipH", e.flip_h)
        .put("flipV", e.flip_v)
        .put("volumeDb", e.volume_db)
        .put("muted", e.muted)
        .put("brightness", e.brightness)
        .put("contrast", e.contrast)
        .put("saturation", e.saturation)
        .put("temperature", e.temperature)
        .put("denoise", e.denoise)
        .put("loudnorm", e.loudnorm)
        .put("compressor", e.compressor)
        .put("limiter", e.limiter)
        .put("bassDb", e.bass_db)
        .put("midDb", e.mid_db)
        .put("trebleDb", e.treble_db)
        .put("fadeIn", e.fade_in)
        .put("fadeOut", e.fade_out)
        .when(e.has_transform(), |o| {
            o.put("scale", e.scale)
                .put("offsetX", e.offset_x)
                .put("offsetY", e.offset_y)
                .put("angle", e.angle)
        })
        .when(e.has_grade(), |o| {
            o.put("autoColor", e.auto_color)
                .put("curveShadows", e.curve_shadows)
                .put("curveMids", e.curve_mids)
                .put("curveHighlights", e.curve_highlights)
                .put("shadowHue", e.shadow_hue)
                .put("shadowAmount", e.shadow_amount)
                .put("midHue", e.mid_hue)
                .put("midAmount", e.mid_amount)
                .put("highlightHue", e.highlight_hue)
                .put("highlightAmount", e.highlight_amount)
        })
        .put_filled("transformKeys", &e.transform_keys, |k| {
            keyed(k, |o| {
                o.put("scale", k.scale)
                    .put("offsetX", k.offset_x)
                    .put("offsetY", k.offset_y)
                    .put("angle", k.angle)
            })
        })
        .when(e.has_match(), |o| {
            let ([gr, gg, gb], [lr, lg, lb]) = (e.match_gain, e.match_lift);
            o.put(
                "match",
                Object::default()
                    .put("gainR", gr)
                    .put("gainG", gg)
                    .put("gainB", gb)
                    .put("liftR", lr)
                    .put("liftG", lg)
                    .put("liftB", lb),
            )
        })
        .when(e.has_fit(), |o| {
            o.put("fitNum", e.fit_num)
                .put("fitDen", e.fit_den)
                .put("padColor", e.pad_color.as_str())
        })
        .when(e.has_blur(), |o| {
            let blur = Object::default().put("sigma", e.blur_sigma);
            o.put(
                "blur",
                blur.when(e.has_blur_region(), |o| {
                    o.put("x", e.blur_x)
                        .put("y", e.blur_y)
                        .put("width", e.blur_width)
                        .put("height", e.blur_height)
                }),
            )
        })
        .put_filled("volumeKeys", &e.volume_keys, |k| {
            keyed(k, |o| o.put("db", k.db))
        })
        .put_filled("cropKeys", &e.crop_keys, |k| {
            keyed(k, |o| {
                o.put("left", k.left)
                    .put("top", k.top)
                    .put("right", k.right)
                    .put("bottom", k.bottom)
            })
        })
        .when(e.lut.is_some(), |o| {
            o.put_some("lut", e.lut.as_deref()).put("lutMix", e.lut_mix)
        })
}

fn keyed(key: &impl Keyframe, values: impl FnOnce(Object) -> Object) -> Object {
    values(Object::default().put("offset", key.offset())).put("ease", key.ease().key())
}

pub(super) fn text(t: &TextLayer) -> Object {
    Object::default()
        .put("text", t.text.as_str())
        .put("start", t.start)
        .put("end", t.end)
        .put("font", t.font_name.as_str())
        .put("size", t.size)
        .put("color", t.color)
        .put("bold", t.bold)
        .put("italic", t.italic)
        .put("fadeIn", t.fade_in)
        .put("fadeOut", t.fade_out)
        .put_some("outline", t.outline)
        .put("shadow", t.shadow)
        .put("box", t.boxed)
        .when(moves(t.motion_in, t.motion_in_length), |o| {
            o.put("motionIn", t.motion_in.key())
                .put("motionInLength", t.motion_in_length)
        })
        .when(moves(t.motion_out, t.motion_out_length), |o| {
            o.put("motionOut", t.motion_out.key())
                .put("motionOutLength", t.motion_out_length)
        })
        .put_list("keyframes", &t.keyframes, |k| {
            Object::default()
                .put("offset", k.offset)
                .put("x", k.x)
                .put("y", k.y)
        })
}

fn moves(motion: TextMotion, length: i64) -> bool {
    motion != TextMotion::None || length != 0
}
