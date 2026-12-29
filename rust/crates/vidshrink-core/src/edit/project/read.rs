use super::{CURRENT_VERSION, EditProject, ExtraSource, SourceStamp};
use crate::edit::export::tracks::AudioSelection;
use crate::edit::{
    ClipEffects, ClipSpeed, ClipTransition, CropKey, Ease, EditAudioClip, EditAudioKind, EditClip,
    EditFrame, EditMarker, EditMusic, EditState, EditTimeline, EditTrack, EditTrackState, Keyframe,
    KeyframeTrack, TextKeyframe, TextLayer, TextMotion, TransformKey, TransitionKind, VideoLayer,
    VolumeKey,
};
use crate::json::Json;

impl EditProject {
    pub fn parse(document: &str, find_lut: impl Fn(&str) -> Option<String>) -> Option<Self> {
        let document = Json::parse(document).ok()?;
        let root = Item::new(&document)?;
        let version: i32 = root.need("version")?;
        if !(1..=CURRENT_VERSION).contains(&version) {
            return None;
        }
        let source_duration = root.need("sourceDuration")?;
        let extra_sources = if version >= 2 {
            root.list("sources", extra)?
        } else {
            Vec::new()
        };
        let state = EditState {
            clips: list(root.0.get("clips")?, clip)?,
            texts: root.list("texts", text)?,
            frame: match root.child("frame") {
                Some(frame) => EditFrame {
                    num: frame.need("num")?,
                    den: frame.need("den")?,
                }
                .normalized(),
                None => EditFrame::SOURCE,
            },
            music: match root.child("music") {
                Some(tune) => Some(music(tune)?),
                None => None,
            },
            layers: match root.0.get("layers") {
                Some(layers @ Json::Arr(_)) => list(layers, layer)?,
                _ => Vec::new(),
            },
            audio: root.list("audioClips", audio)?,
        };
        let timeline = EditTimeline::new(
            state,
            Some(source_duration),
            extra_sources.iter().map(|e| e.duration).collect(),
        )
        .ok()?;
        let mut project = Self {
            source: stamp(root.need("source")?)?,
            source_duration,
            state: timeline.state().clone(),
            export_mode: root.text("exportMode").map(str::to_owned),
            extra_sources,
            markers: Vec::new(),
            audio_track: root
                .0
                .get("audioTrack")
                .and_then(Json::as_i32)
                .map_or_else(AudioSelection::default, AudioSelection::from_number),
            tracks: root.child("tracks").map(tracks).unwrap_or_default(),
            missing_luts: Vec::new(),
        }
        .with_markers(root.list("markers", marker)?);
        project.resolve_luts(find_lut);
        project.fits_in(source_duration).then_some(project)
    }

    fn resolve_luts(&mut self, find: impl Fn(&str) -> Option<String>) {
        for clip in &mut self.state.clips {
            let Some(stored) = clip.effects.lut.take() else {
                continue;
            };
            clip.effects.lut = find(&stored);
            if clip.effects.lut.is_none() {
                clip.effects.lut_mix = ClipEffects::MAX_LUT_MIX;
                if !self.missing_luts.contains(&stored) {
                    self.missing_luts.push(stored);
                }
            }
        }
    }
}

pub(super) trait Read<'a>: Sized {
    fn read(value: &'a Json) -> Option<Self>;
}

macro_rules! read_number {
    ($($kind:ty),+) => {
        $(impl Read<'_> for $kind {
            fn read(value: &Json) -> Option<Self> {
                match value {
                    Json::Num(raw) => raw.parse().ok(),
                    _ => None,
                }
            }
        })+
    };
}

read_number!(i32, i64, u32, f64);

impl Read<'_> for bool {
    fn read(value: &Json) -> Option<Self> {
        value.as_bool()
    }
}

impl<'a> Read<'a> for Option<&'a str> {
    fn read(value: &'a Json) -> Option<Self> {
        match value {
            Json::Null => Some(None),
            Json::Str(text) => Some(Some(text)),
            _ => None,
        }
    }
}

impl<'a> Read<'a> for Item<'a> {
    fn read(value: &'a Json) -> Option<Self> {
        Item::new(value)
    }
}

impl Read<'_> for ClipSpeed {
    fn read(value: &Json) -> Option<Self> {
        let Json::Num(raw) = value else {
            return None;
        };
        let (mantissa, exponent) = match raw.split_once(['e', 'E']) {
            Some((mantissa, exponent)) => (mantissa, exponent.parse::<i32>().ok()?),
            None => (raw.as_str(), 0),
        };
        let (whole, fraction) = mantissa.split_once('.').unwrap_or((mantissa, ""));
        let digits = format!("{whole}{fraction}");
        let significant = digits.trim_end_matches('0');
        let dropped = i32::try_from(digits.len() - significant.len()).ok()?;
        let places = i32::try_from(fraction.len()).ok()?;
        let shift = exponent
            .checked_add(2)?
            .checked_add(dropped)?
            .checked_sub(places)?;
        let scale = 10_i64.checked_pow(u32::try_from(shift).ok()?)?;
        Self::from_hundredths(significant.parse::<i64>().ok()?.checked_mul(scale)?)
    }
}

#[derive(Clone, Copy)]
pub(super) struct Item<'a>(pub(super) &'a Json);

impl<'a> Item<'a> {
    pub(super) fn new(value: &'a Json) -> Option<Self> {
        value.members().map(|_| Self(value))
    }

    pub(super) fn need<T: Read<'a>>(self, key: &str) -> Option<T> {
        T::read(self.0.get(key)?)
    }

    pub(super) fn or<T: Read<'a>>(self, key: &str, absent: T) -> Option<T> {
        self.0.get(key).map_or(Some(absent), T::read)
    }

    pub(super) fn list<T>(self, key: &str, read: impl Fn(Item) -> Option<T>) -> Option<Vec<T>> {
        self.0
            .get(key)
            .map_or_else(|| Some(Vec::new()), |v| list(v, read))
    }

    pub(super) fn child(self, key: &str) -> Option<Self> {
        self.0.get(key).and_then(Self::new)
    }

    pub(super) fn text(self, key: &str) -> Option<&'a str> {
        self.0.get(key).and_then(Json::as_str)
    }

    fn loose(self, key: &str, fallback: f64) -> f64 {
        self.0.get(key).and_then(Json::as_f64).unwrap_or(fallback)
    }
}

pub(super) fn list<T>(value: &Json, read: impl Fn(Item) -> Option<T>) -> Option<Vec<T>> {
    value.items()?.iter().map(|v| read(Item::new(v)?)).collect()
}

fn keys<T: Keyframe>(
    item: Item,
    key: &str,
    read: impl Fn(Item) -> Option<T>,
) -> Option<KeyframeTrack<T>> {
    Some(item.list(key, read)?.into_iter().collect())
}

fn stamp(item: Item) -> Option<SourceStamp> {
    let path: Option<&str> = item.need("path")?;
    Some(SourceStamp {
        path: path.filter(|p| !p.trim().is_empty())?.to_owned(),
        size: item.need("size")?,
        modified_utc_ticks: item.need("modifiedUtcTicks")?,
    })
}

fn extra(item: Item) -> Option<ExtraSource> {
    Some(ExtraSource {
        stamp: stamp(item)?,
        duration: item.need("duration")?,
    })
}

pub(super) fn marker(item: Item) -> Option<EditMarker> {
    EditMarker::new(item.need("time")?, item.or("name", None)?).ok()
}

fn music(item: Item) -> Option<EditMusic> {
    EditMusic::new(
        item.need::<Option<&str>>("path")??,
        item.need("duration")?,
        item.or("start", 0)?,
        item.or("level", 0.0)?,
    )
    .ok()?
    .with_duck(
        item.or("duck", false)?,
        item.or("duckDb", EditMusic::DEFAULT_DUCK_DB)?,
        item.or("duckRelease", EditMusic::DEFAULT_DUCK_RELEASE_MS)?,
    )
    .ok()
}

fn audio(item: Item) -> Option<EditAudioClip> {
    let kind = match item.or::<Option<&str>>("kind", None)? {
        Some("Narration") => EditAudioKind::Narration,
        _ => EditAudioKind::Detached,
    };
    EditAudioClip::new(
        item.need::<Option<&str>>("path")??,
        item.need("duration")?,
        (item.need("in")?, item.need("out")?),
        item.need("start")?,
        item.or("level", 0.0)?,
        kind,
    )
    .ok()
}

fn tracks(lanes: Item) -> [EditTrackState; EditTrack::ALL.len()] {
    let mut states = <[EditTrackState; EditTrack::ALL.len()]>::default();
    for (name, lane) in lanes.0.members().unwrap_or_default() {
        let (Some(track), Some(lane)) = (EditTrack::from_name(name), Item::new(lane)) else {
            continue;
        };
        let flag = |key| lane.0.get(key) == Some(&Json::Bool(true));
        let state = EditTrackState {
            muted: flag("muted"),
            hidden: flag("hidden"),
            locked: flag("locked"),
            solo: flag("solo"),
        }
        .normalized(track);
        if !state.is_default() {
            states[track as usize] = state;
        }
    }
    states
}

fn layer(item: Item) -> Option<VideoLayer> {
    let duration = item.need("duration")?;
    let path = item.need::<Option<&str>>("path")??;
    let mut layer = VideoLayer::new(path, duration, item.need("start")?).ok()?;
    layer.source_start = item.or("sourceStart", 0)?;
    layer.source_end = item.or("sourceEnd", duration)?;
    layer.scale = item.or("scale", VideoLayer::DEFAULT_SCALE)?;
    layer.x = item.or("x", VideoLayer::DEFAULT_X)?;
    layer.y = item.or("y", VideoLayer::DEFAULT_Y)?;
    layer.chroma_key = item.or("chromaKey", false)?;
    Some(layer)
}

fn clip(item: Item) -> Option<EditClip> {
    let mut clip = EditClip::new(
        item.need("start")?,
        item.need("end")?,
        item.need("speed")?,
        item.need("reversed")?,
    )
    .ok()?;
    clip.source = usize::try_from(item.or("source", 0_i32)?).ok()?;
    clip.set_label(item.or("label", None)?);
    clip.group = optional(item, "group")?;
    clip.smooth = item.or("smooth", false)?;
    clip.transition = match optional::<Item>(item, "transition")? {
        Some(t) => Some(transition(t)?),
        None => None,
    };
    if let Some(e) = optional(item, "effects")? {
        clip.effects = effects(e)?;
    }
    Some(clip)
}

fn optional<'a, T: Read<'a>>(item: Item<'a>, key: &str) -> Option<Option<T>> {
    match item.0.get(key) {
        Some(value) => T::read(value).map(Some),
        None => Some(None),
    }
}

pub(super) fn transition(item: Item) -> Option<ClipTransition> {
    let kind = TransitionKind::from_key(item.text("kind")?)?;
    ClipTransition::new(kind, item.need("duration")?).ok()
}

pub(super) fn effects(e: Item) -> Option<ClipEffects> {
    let plain = ClipEffects::default();
    let mut read = ClipEffects {
        crop_left: e.need("cropLeft")?,
        crop_top: e.need("cropTop")?,
        crop_right: e.need("cropRight")?,
        crop_bottom: e.need("cropBottom")?,
        rotation: e.need("rotation")?,
        flip_h: e.need("flipH")?,
        flip_v: e.need("flipV")?,
        volume_db: e.need("volumeDb")?,
        muted: e.need("muted")?,
        fade_in: e.need("fadeIn")?,
        fade_out: e.need("fadeOut")?,
        brightness: e.or("brightness", plain.brightness)?,
        contrast: e.or("contrast", plain.contrast)?,
        saturation: e.or("saturation", plain.saturation)?,
        temperature: e.or("temperature", plain.temperature)?,
        denoise: e.or("denoise", false)?,
        loudnorm: e.or("loudnorm", false)?,
        compressor: e.or("compressor", false)?,
        limiter: e.or("limiter", false)?,
        bass_db: e.or("bassDb", plain.bass_db)?,
        mid_db: e.or("midDb", plain.mid_db)?,
        treble_db: e.or("trebleDb", plain.treble_db)?,
        fit_num: e.or("fitNum", plain.fit_num)?,
        fit_den: e.or("fitDen", plain.fit_den)?,
        pad_color: e
            .or("padColor", None)?
            .unwrap_or(ClipEffects::DEFAULT_PAD_COLOR)
            .to_owned(),
        scale: e.or("scale", plain.scale)?,
        offset_x: e.or("offsetX", plain.offset_x)?,
        offset_y: e.or("offsetY", plain.offset_y)?,
        angle: e.or("angle", plain.angle)?,
        volume_keys: keys(e, "volumeKeys", |k| {
            Some(VolumeKey {
                offset: k.need("offset")?,
                db: k.need("db")?,
                ease: ease(k.or("ease", None)?),
            })
        })?,
        crop_keys: keys(e, "cropKeys", |k| {
            Some(CropKey {
                offset: k.need("offset")?,
                left: k.need("left")?,
                top: k.need("top")?,
                right: k.need("right")?,
                bottom: k.need("bottom")?,
                ease: ease(k.or("ease", None)?),
            })
        })?,
        transform_keys: transform_keys(e)?,
        lut: e.text("lut").map(str::to_owned),
        lut_mix: number_or(e, "lutMix", plain.lut_mix)?,
        auto_color: e.or("autoColor", false)?,
        curve_shadows: e.or("curveShadows", plain.curve_shadows)?,
        curve_mids: e.or("curveMids", plain.curve_mids)?,
        curve_highlights: e.or("curveHighlights", plain.curve_highlights)?,
        shadow_hue: e.or("shadowHue", plain.shadow_hue)?,
        shadow_amount: e.or("shadowAmount", plain.shadow_amount)?,
        mid_hue: e.or("midHue", plain.mid_hue)?,
        mid_amount: e.or("midAmount", plain.mid_amount)?,
        highlight_hue: e.or("highlightHue", plain.highlight_hue)?,
        highlight_amount: e.or("highlightAmount", plain.highlight_amount)?,
        ..plain
    };
    if let Some(blur) = e.child("blur") {
        read.blur_sigma = blur.loose("sigma", 0.0);
        read.blur_x = blur.loose("x", 0.0);
        read.blur_y = blur.loose("y", 0.0);
        read.blur_width = blur.loose("width", 0.0);
        read.blur_height = blur.loose("height", 0.0);
    }
    if let Some(m) = e.child("match") {
        read.match_gain = ["gainR", "gainG", "gainB"].map(|k| m.loose(k, 1.0));
        read.match_lift = ["liftR", "liftG", "liftB"].map(|k| m.loose(k, 0.0));
    }
    Some(read.normalized())
}

fn transform_keys(e: Item) -> Option<KeyframeTrack<TransformKey>> {
    let items = e.0.get("transformKeys").and_then(Json::items);
    items
        .unwrap_or_default()
        .iter()
        .filter_map(Item::new)
        .map(|k| {
            Some(TransformKey {
                offset: number_or(k, "offset", 0)?,
                scale: k.loose("scale", 1.0),
                offset_x: k.loose("offsetX", 0.0),
                offset_y: k.loose("offsetY", 0.0),
                angle: k.loose("angle", 0.0),
                ease: ease(k.text("ease")),
            })
        })
        .collect()
}

fn number_or<'a, T: Read<'a>>(item: Item<'a>, key: &str, fallback: T) -> Option<T> {
    match item.0.get(key) {
        Some(value @ Json::Num(_)) => T::read(value),
        _ => Some(fallback),
    }
}

fn ease(key: Option<&str>) -> Ease {
    key.map(Ease::from_key).unwrap_or_default()
}

pub(super) fn text(item: Item) -> Option<TextLayer> {
    let words = item.need::<Option<&str>>("text")?.unwrap_or_default();
    let layer = TextLayer::new(words, item.need("start")?, item.need("end")?).ok()?;
    let keyframes = list(item.0.get("keyframes")?, |k| {
        Some(TextKeyframe {
            offset: k.need("offset")?,
            x: k.need("x")?,
            y: k.need("y")?,
        })
    })?;
    let layer = TextLayer {
        font_name: item
            .need::<Option<&str>>("font")?
            .unwrap_or(TextLayer::DEFAULT_FONT)
            .to_owned(),
        size: item.need("size")?,
        color: item.need("color")?,
        bold: item.need("bold")?,
        italic: item.need("italic")?,
        fade_in: item.need("fadeIn")?,
        fade_out: item.need("fadeOut")?,
        outline: match item.0.get("outline") {
            None | Some(Json::Null) => None,
            Some(value) => Some(f64::read(value)?),
        },
        shadow: item.or("shadow", 0.0)?,
        boxed: item.or("box", false)?,
        motion_in: motion(item, "motionIn")?,
        motion_in_length: item.or("motionInLength", 0)?,
        motion_out: motion(item, "motionOut")?,
        motion_out_length: item.or("motionOutLength", 0)?,
        keyframes,
        ..layer
    };
    layer.validate().ok()?;
    Some(layer)
}

fn motion(item: Item, key: &str) -> Option<TextMotion> {
    match item.or::<Option<&str>>(key, Some("none"))? {
        Some(name) => TextMotion::from_key(name),
        None => None,
    }
}
