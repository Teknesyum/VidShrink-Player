use super::read::{self, Item, Read};
use super::write::{self, Object};
use super::{EditProject, ProjectJobError, SourceStamp};
use crate::edit::clip::normalize_label;
use crate::edit::cut_list::{CutListContext, fcpxml::escape_path};
use crate::edit::export::paths::file_name;
use crate::edit::{
    ClipSpeed, EditClip, EditError, EditMarker, EditMusic, EditState, EditTimeline,
    TICKS_PER_SECOND, TextLayer,
};
use crate::json::Json;
use crate::sayi::yuvarla_uzak;

pub const EXTENSION: &str = ".otio";
const NAMESPACE: &str = "vidshrink";
const MEDIA_KEY: &str = "DEFAULT_MEDIA";
const ROLE_SOURCE_AUDIO: &str = "source-audio";
const ROLE_MUSIC: &str = "music";
const DECIMAL_MAX: f64 = 79_228_162_514_264_337_593_543_950_335.0;

#[derive(Debug, Clone, PartialEq)]
pub struct OtioImport {
    pub name: Option<String>,
    pub fps: f64,
    pub sources: Vec<String>,
    pub durations: Vec<i64>,
    pub clips: Vec<EditClip>,
    pub texts: Vec<TextLayer>,
    pub markers: Vec<EditMarker>,
    pub music: Option<EditMusic>,
    pub skipped: usize,
}

impl OtioImport {
    pub fn to_timeline(&self) -> Result<EditTimeline, EditError> {
        let state = EditState {
            clips: self.clips.clone(),
            texts: self.texts.clone(),
            music: self.music.clone(),
            ..EditState::default()
        };
        let mut durations = self.durations.iter().copied();
        EditTimeline::new(state, durations.next(), durations.collect())
    }

    pub fn to_project(
        &self,
        stamp_of: impl Fn(&str) -> Option<SourceStamp>,
    ) -> Result<EditProject, ProjectJobError> {
        let mut stamps = self
            .sources
            .iter()
            .map(|path| stamp_of(path).ok_or_else(|| ProjectJobError::Stale(path.clone())))
            .collect::<Result<Vec<_>, _>>()?;
        if stamps.is_empty() {
            return Err(EditError::SourceStamps.into());
        }
        let main = stamps.remove(0);
        let project = EditProject::from_timeline(main, &self.to_timeline()?, stamps)?;
        Ok(project.with_markers(self.markers.clone()))
    }
}

pub fn write(
    timeline: &EditTimeline,
    context: &CutListContext,
    markers: &[EditMarker],
) -> Result<String, EditError> {
    if !(1.0..=240.0).contains(&context.fps) {
        return Err(EditError::FrameRate);
    }
    let writer = Writer { timeline, context };
    let mut markers = markers.to_vec();
    markers.sort_by_key(EditMarker::time);
    let extras = Object::default()
        .put("version", 1)
        .put_filled("texts", &timeline.state().texts, write::text)
        .put_filled("markers", &markers, write::marker);
    let clips = || timeline.clips().iter().map(|c| writer.clip(c)).collect();
    let mut tracks = vec![track("V1", "Video", None, clips())];
    if context.has_audio {
        tracks.push(track("A1", "Audio", Some(ROLE_SOURCE_AUDIO), clips()));
    }
    if let Some(music) = &timeline.state().music {
        tracks.push(track("A2", "Audio", Some(ROLE_MUSIC), writer.music(music)));
    }
    let stack = item(
        named("Stack.1", "tracks")
            .put("metadata", Object::default())
            .put("source_range", Json::Null),
    )
    .put("children", Json::Arr(tracks));
    let root = named("Timeline.1", context.document_title())
        .put("metadata", Object::default().put(NAMESPACE, extras))
        .put("global_start_time", Json::Null)
        .put("tracks", stack);
    Ok(Json::from(root).to_indented())
}

fn named(schema: &str, name: &str) -> Object {
    Object::default()
        .put("OTIO_SCHEMA", schema)
        .put("name", name)
}

fn item(object: Object) -> Object {
    object
        .put("effects", Json::Arr(Vec::new()))
        .put("markers", Json::Arr(Vec::new()))
        .put("enabled", true)
}

fn track(name: &str, kind: &str, role: Option<&str>, children: Vec<Json>) -> Json {
    let role = role.map(|role| Object::default().put("role", role));
    item(
        named("Track.1", name)
            .put("metadata", Object::default().put_some(NAMESPACE, role))
            .put("source_range", Json::Null),
    )
    .put("kind", kind)
    .put("children", Json::Arr(children))
    .into()
}

struct Writer<'a> {
    timeline: &'a EditTimeline,
    context: &'a CutListContext<'a>,
}

impl Writer<'_> {
    fn time(&self, ticks: i64) -> Object {
        let rate = self.context.fps;
        Object::default()
            .put("OTIO_SCHEMA", "RationalTime.1")
            .put("rate", rate)
            .put("value", ticks as f64 * rate / TICKS_PER_SECOND as f64)
    }

    fn range(&self, start: i64, duration: i64) -> Object {
        Object::default()
            .put("OTIO_SCHEMA", "TimeRange.1")
            .put("duration", self.time(duration))
            .put("start_time", self.time(start))
    }

    fn media(&self, object: Object, path: &str, duration: Option<i64>) -> Json {
        let available = duration.map_or(Json::Null, |length| self.range(0, length).into());
        let reference = named("ExternalReference.1", file_name(path))
            .put("metadata", Object::default())
            .put("available_range", available)
            .put("available_image_bounds", Json::Null)
            .put("target_url", file_url(path).as_str());
        object
            .put(
                "media_references",
                Object::default().put(MEDIA_KEY, reference),
            )
            .put("active_media_reference_key", MEDIA_KEY)
            .into()
    }

    fn clip(&self, clip: &EditClip) -> Json {
        let path = self
            .context
            .source_paths
            .get(clip.source)
            .map_or("", String::as_str);
        let ours = Object::default()
            .put("speed", clip.speed().to_f64())
            .put("reversed", clip.reversed())
            .put_some("label", clip.label())
            .put_some("group", clip.group)
            .put_some(
                "transition",
                clip.transition.as_ref().map(write::transition),
            )
            .when(!clip.effects.is_neutral(), |o| {
                o.put("effects", write::effects(&clip.effects))
            });
        let start = clip.source_start();
        let object = item(
            named("Clip.2", clip.label().unwrap_or_else(|| file_name(path)))
                .put("metadata", Object::default().put(NAMESPACE, ours))
                .put("source_range", self.range(start, clip.source_end() - start)),
        );
        self.media(object, path, self.timeline.duration_of(clip.source))
    }

    fn music(&self, music: &EditMusic) -> Vec<Json> {
        let gap = item(
            named("Gap.1", "")
                .put("metadata", Object::default())
                .put("source_range", self.range(0, music.start())),
        );
        let ours = Object::default().put("level", music.level_db());
        let clip = item(
            named("Clip.2", file_name(music.path()))
                .put("metadata", Object::default().put(NAMESPACE, ours))
                .put("source_range", self.range(0, music.duration())),
        );
        let mut items = vec![self.media(clip, music.path(), Some(music.duration()))];
        if music.start() > 0 {
            items.insert(0, gap.into());
        }
        items
    }
}

pub fn read(json: &str) -> Option<OtioImport> {
    let document = Json::parse(json).ok()?;
    if !is(&document, "Timeline.") {
        return None;
    }
    let root = Item(&document);
    let children = root.child("tracks")?.0.get("children")?.items()?;
    let tracks: Vec<_> = children
        .iter()
        .filter(|t| is(t, "Track.") && enabled(t))
        .collect();
    let mut skipped = children.len() - tracks.len();
    let main = tracks
        .iter()
        .position(|t| kind(t) == Some("Video"))
        .or_else(|| {
            tracks
                .iter()
                .position(|t| kind(t) == Some("Audio") && role(t) != Some(ROLE_MUSIC))
        })?;

    let mut import = OtioImport {
        name: root.text("name").map(str::to_owned),
        fps: 0.0,
        sources: Vec::new(),
        durations: Vec::new(),
        clips: Vec::new(),
        texts: Vec::new(),
        markers: Vec::new(),
        music: None,
        skipped: 0,
    };
    for item in children_of(tracks[main]) {
        if !import.add(item)? {
            skipped += 1;
        }
    }
    if import.clips.is_empty() {
        return None;
    }
    for (at, track) in tracks.iter().enumerate() {
        let role = role(track);
        if at == main || role == Some(ROLE_SOURCE_AUDIO) {
            continue;
        }
        if kind(track) == Some("Audio") {
            let declared = role == Some(ROLE_MUSIC);
            if import.music.is_none()
                && let Some((music, others)) = music(track, &import.sources, declared)?
            {
                import.music = Some(music);
                skipped += others;
                continue;
            }
            if role.is_none() && mirrors(track, &import.sources)? {
                continue;
            }
        }
        skipped += solid(children_of(track));
    }
    import.skipped = skipped;
    if let Some(ours) = ours(&document) {
        import.texts = ours.list("texts", read::text).unwrap_or_default();
        import.markers = ours.list("markers", read::marker).unwrap_or_default();
        import.markers.sort_by_key(EditMarker::time);
    }
    Some(import)
}

impl OtioImport {
    fn add(&mut self, item: &Json) -> Option<bool> {
        if !is(item, "Clip.") || !enabled(item) {
            return Some(false);
        }
        let Some(media) = Media::of(item)? else {
            return Some(false);
        };
        let Some(span) = Span::of(item, "source_range")?.or(media.available) else {
            return Some(false);
        };
        if self.fps <= 0.0 {
            self.fps = span.rate;
        }
        let shift = span
            .start
            .wrapping_sub(media.available.map_or(0, |a| a.start));
        let start = shift.max(0);
        let end = shift.wrapping_add(span.duration);
        if end <= start {
            return Some(false);
        }
        let source = self
            .sources
            .iter()
            .position(|p| *p == media.path)
            .unwrap_or_else(|| {
                self.sources.push(media.path.clone());
                self.durations.push(0);
                self.sources.len() - 1
            });
        let known = media.available.map_or(0, |a| a.duration).max(end);
        self.durations[source] = self.durations[source].max(known);
        let mut clip = clip(item, start, end, &media.path)?;
        clip.source = source;
        self.clips.push(clip);
        Some(true)
    }
}

fn clip(item: &Json, start: i64, end: i64, path: &str) -> Option<EditClip> {
    let Some(ours) = ours(item) else {
        let mut plain = EditClip::new(start, end, ClipSpeed::NORMAL, false).ok()?;
        let name = normalize_label(Item(item).text("name"));
        plain.set_label(name.as_deref().filter(|n| *n != file_name(path)));
        return Some(plain);
    };
    let speed = ours
        .0
        .get("speed")
        .and_then(speed)
        .unwrap_or(ClipSpeed::NORMAL);
    let reversed = ours.need("reversed").unwrap_or(false);
    let mut clip = EditClip::new(start, end, speed, reversed).ok()?;
    clip.set_label(ours.text("label"));
    clip.group = ours.need("group");
    clip.transition = ours
        .0
        .get("transition")
        .and_then(Item::new)
        .and_then(read::transition);
    clip.effects = ours
        .child("effects")
        .and_then(read::effects)
        .unwrap_or_default();
    Some(clip)
}

fn speed(value: &Json) -> Option<ClipSpeed> {
    let value = f64::read(value).filter(|v| v.abs() <= DECIMAL_MAX)?;
    let hundredths = yuvarla_uzak(value * 100.0, 0) as i64;
    ClipSpeed::from_hundredths(
        hundredths.clamp(ClipSpeed::MIN.hundredths(), ClipSpeed::MAX.hundredths()),
    )
}

fn is(item: &Json, schema: &str) -> bool {
    item.get("OTIO_SCHEMA")
        .and_then(Json::as_str)
        .is_some_and(|s| s.starts_with(schema))
}

fn enabled(item: &Json) -> bool {
    item.get("enabled").and_then(Json::as_bool) != Some(false)
}

fn kind(track: &Json) -> Option<&str> {
    Item(track).text("kind")
}

fn role(track: &Json) -> Option<&str> {
    ours(track)?.text("role")
}

fn ours(item: &Json) -> Option<Item<'_>> {
    Item(item).child("metadata")?.child(NAMESPACE)
}

fn children_of(track: &Json) -> &[Json] {
    track
        .get("children")
        .and_then(Json::items)
        .unwrap_or_default()
}

fn solid(items: &[Json]) -> usize {
    items.iter().filter(|c| !is(c, "Gap.")).count()
}

#[derive(Clone, Copy)]
struct Span {
    start: i64,
    duration: i64,
    rate: f64,
}

impl Span {
    fn of(item: &Json, name: &str) -> Option<Option<Self>> {
        let Some(range) = Item(item).child(name) else {
            return Some(None);
        };
        let duration: Item = range.need("duration")?;
        Some(Some(Self {
            start: match range.child("start_time") {
                Some(at) => ticks(at)?,
                None => 0,
            },
            duration: ticks(duration)?,
            rate: duration.need("rate")?,
        }))
    }
}

fn ticks(time: Item) -> Option<i64> {
    let rate: f64 = time.need("rate")?;
    let value: f64 = time.need("value")?;
    if !rate.is_finite() || rate <= 0.0 || !value.is_finite() {
        return None;
    }
    let ticks = yuvarla_uzak(value / rate * TICKS_PER_SECOND as f64, 0);
    (i64::MIN as f64..i64::MAX as f64)
        .contains(&ticks)
        .then_some(ticks as i64)
}

struct Media {
    path: String,
    available: Option<Span>,
}

impl Media {
    fn of(clip: &Json) -> Option<Option<Self>> {
        let item = Item::new(clip)?;
        let reference = match item.child("media_references") {
            Some(references) => references
                .0
                .get(item.text("active_media_reference_key").unwrap_or(MEDIA_KEY)),
            None => clip.get("media_reference"),
        };
        let Some(reference) = reference.filter(|r| is(r, "ExternalReference.")) else {
            return Some(None);
        };
        let Some(url) = Item(reference)
            .text("target_url")
            .filter(|u| !u.trim().is_empty())
        else {
            return Some(None);
        };
        Some(Some(Self {
            path: local_path(url),
            available: Span::of(reference, "available_range")?,
        }))
    }
}

fn mirrors(track: &Json, sources: &[String]) -> Option<bool> {
    for item in children_of(track) {
        if Media::of(item)?.is_some_and(|m| sources.contains(&m.path)) {
            return Some(true);
        }
    }
    Some(false)
}

fn music(track: &Json, sources: &[String], declared: bool) -> Option<Option<(EditMusic, usize)>> {
    if !declared && mirrors(track, sources)? {
        return Some(None);
    }
    let items = children_of(track);
    let mut at = 0_i64;
    for (index, item) in items.iter().enumerate() {
        let span = Span::of(Item::new(item)?.0, "source_range")?;
        let media = if is(item, "Clip.") && enabled(item) {
            Media::of(item)?
        } else {
            None
        };
        let Some(media) = media else {
            at = at.wrapping_add(span.map_or(0, |s| s.duration));
            continue;
        };
        let duration = match (media.available, span) {
            (Some(available), _) => available.duration,
            (None, Some(span)) => span.start.wrapping_add(span.duration),
            (None, None) => 0,
        };
        if duration <= 0 {
            return Some(None);
        }
        let level = ours(item)
            .and_then(|o| o.need("level"))
            .map_or(0.0, EditMusic::clamp_level);
        let music = EditMusic::new(&media.path, duration, at, level).ok()?;
        return Some(Some((music, solid(&items[index + 1..]))));
    }
    Some(None)
}

fn is_drive(path: &str) -> bool {
    matches!(path.as_bytes(), [drive, b':', ..] if drive.is_ascii_alphabetic())
}

fn file_url(path: &str) -> String {
    let escaped = escape_path(path);
    if escaped.starts_with('/') {
        format!("file://{escaped}")
    } else if is_drive(&escaped) {
        format!("file:///{escaped}")
    } else {
        escaped
    }
}

fn local_path(url: &str) -> String {
    let after = |text: &str, prefix: &str| {
        text.get(..prefix.len())
            .is_some_and(|head| head.eq_ignore_ascii_case(prefix))
    };
    if !after(url, "file:") {
        return url.to_owned();
    }
    let mut rest = &url["file:".len()..];
    if let Some(authority) = rest.strip_prefix("//") {
        rest = if after(authority, "localhost/") {
            &authority["localhost".len()..]
        } else {
            authority
        };
    }
    let path = unescape(rest);
    let path = path
        .strip_prefix('/')
        .filter(|p| is_drive(p))
        .unwrap_or(&path);
    if is_drive(path) {
        path.replace('/', "\\")
    } else {
        path.to_owned()
    }
}

fn unescape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find('%') {
        out.push_str(&rest[..at]);
        rest = &rest[at..];
        let run: Vec<u8> = rest.as_bytes().chunks(3).map_while(escaped_byte).collect();
        if run.is_empty() {
            out.push('%');
            rest = &rest[1..];
            continue;
        }
        let mut done = 0;
        for chunk in run.utf8_chunks() {
            out.push_str(chunk.valid());
            done += chunk.valid().len();
            let bad = chunk.invalid().len();
            out.push_str(&rest[done * 3..(done + bad) * 3]);
            done += bad;
        }
        rest = &rest[run.len() * 3..];
    }
    out + rest
}

fn escaped_byte(part: &[u8]) -> Option<u8> {
    let [b'%', high, low] = part else {
        return None;
    };
    let digit = |b: &u8| char::from(*b).to_digit(16);
    u8::try_from(digit(high)? * 16 + digit(low)?).ok()
}
