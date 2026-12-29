use std::collections::BTreeSet;

use super::CutListContext;
use crate::edit::export::paths;
use crate::edit::timecode::is_ntsc;
use crate::edit::{ClipSpeed, EditClip, EditError, EditTimeline, TICKS_PER_SECOND};
use crate::sayi::{bicim, yuvarla, yuvarla_uzak};

pub(super) fn write(
    timeline: &EditTimeline,
    context: &CutListContext,
) -> Result<String, EditError> {
    if !(1.0..=240.0).contains(&context.fps) {
        return Err(EditError::FrameRate);
    }
    let timebase = yuvarla(context.fps, 0);
    let ntsc = is_ntsc(context.fps, timebase);
    let mut document = Document {
        xml: Xml::default(),
        timeline,
        context,
        timebase,
        ntsc,
        written: BTreeSet::new(),
    };
    document.write();
    Ok(document.xml.out)
}

#[derive(Default)]
struct Xml {
    out: String,
    depth: usize,
}

impl Xml {
    fn line(&mut self, body: &str) {
        self.out.push('\n');
        self.out.push_str(&"  ".repeat(self.depth));
        self.out.push_str(body);
    }

    fn text(&mut self, name: &str, value: &str) {
        if value.is_empty() {
            self.line(&format!("<{name} />"));
        } else {
            self.line(&format!("<{name}>{}</{name}>", escape(value)));
        }
    }

    fn number(&mut self, name: &str, value: i64) {
        self.text(name, &value.to_string());
    }
}

struct Document<'a> {
    xml: Xml,
    timeline: &'a EditTimeline,
    context: &'a CutListContext<'a>,
    timebase: f64,
    ntsc: bool,
    written: BTreeSet<usize>,
}

impl Document<'_> {
    fn element(&mut self, name: &str, attribute: &str, body: impl FnOnce(&mut Self)) {
        self.xml.line(&format!("<{name}{attribute}>"));
        let filled = self.xml.out.len();
        self.xml.depth += 1;
        body(self);
        self.xml.depth -= 1;
        if self.xml.out.len() == filled {
            self.xml.out.pop();
            self.xml.out.push_str(" />");
        } else {
            self.xml.line(&format!("</{name}>"));
        }
    }

    fn write(&mut self) {
        self.xml
            .out
            .push_str("<?xml version=\"1.0\" encoding=\"utf-8\"?>");
        let has_audio = self.context.has_audio;
        let length = self
            .timeline
            .clips()
            .iter()
            .map(EditClip::timeline_length)
            .sum();
        self.element("xmeml", " version=\"4\"", |d| {
            d.element("sequence", " id=\"sequence-1\"", |d| {
                d.xml.text("name", d.context.document_title());
                d.xml.number("duration", d.frames(length));
                d.rate();
                d.element("media", "", |d| {
                    d.element("video", "", |d| {
                        d.element("format", "", Self::characteristics);
                        d.track("video");
                    });
                    if has_audio {
                        d.element("audio", "", |d| d.track("audio"));
                    }
                });
            });
        });
    }

    fn frames(&self, ticks: i64) -> i64 {
        let rate = if self.ntsc {
            self.timebase * 1000.0 / 1001.0
        } else {
            self.timebase
        };
        yuvarla_uzak(ticks as f64 * rate / TICKS_PER_SECOND as f64, 0) as i64
    }

    fn path(&self, source: usize) -> &str {
        self.context
            .source_paths
            .get(source)
            .map_or("", String::as_str)
    }

    fn rate(&mut self) {
        self.element("rate", "", |d| {
            d.xml.text("timebase", &bicim(d.timebase, "0"));
            d.xml.text("ntsc", if d.ntsc { "TRUE" } else { "FALSE" });
        });
    }

    fn characteristics(&mut self) {
        self.element("samplecharacteristics", "", |d| {
            d.rate();
            for (name, value) in [("width", d.context.width), ("height", d.context.height)] {
                if value > 0 {
                    d.xml.number(name, value.into());
                }
            }
            d.xml.text("pixelaspectratio", "square");
        });
    }

    fn track(&mut self, kind: &str) {
        let timeline = self.timeline;
        self.element("track", "", |d| {
            let mut at = 0;
            for (number, clip) in (1..).zip(timeline.clips()) {
                let end = at + clip.timeline_length();
                let id = format!(" id=\"clipitem-{kind}-{number}\"");
                d.element("clipitem", &id, |d| d.clip(clip, at, end, kind));
                at = end;
            }
        });
    }

    fn clip(&mut self, clip: &EditClip, start: i64, end: i64, kind: &str) {
        let name = clip
            .label()
            .unwrap_or_else(|| paths::file_name(self.path(clip.source)))
            .to_owned();
        self.xml.text("name", &name);
        self.xml.text("enabled", "TRUE");
        self.duration(clip.source);
        self.rate();
        for (name, at) in [
            ("start", start),
            ("end", end),
            ("in", clip.source_start()),
            ("out", clip.source_end()),
        ] {
            self.xml.number(name, self.frames(at));
        }
        self.file(clip.source);
        self.element("sourcetrack", "", |d| {
            d.xml.text("mediatype", kind);
            d.xml.number("trackindex", 1);
        });
        if clip.speed() != ClipSpeed::NORMAL || clip.reversed() {
            self.element("filter", "", |d| d.element("effect", "", |d| d.speed(clip)));
        }
    }

    fn duration(&mut self, source: usize) {
        if let Some(duration) = self.timeline.duration_of(source) {
            self.xml.number("duration", self.frames(duration));
        }
    }

    fn file(&mut self, source: usize) {
        let id = format!(" id=\"file-{}\"", source + 1);
        self.element("file", &id, |d| {
            if !d.written.insert(source) {
                return;
            }
            let path = d.path(source).to_owned();
            d.xml.text("name", paths::file_name(&path));
            d.xml.text("pathurl", &path_url(&path));
            d.rate();
            d.duration(source);
            d.element("media", "", |d| {
                d.element("video", "", Self::characteristics);
                if d.context.has_audio {
                    d.element("audio", "", |d| d.xml.number("channelcount", 2));
                }
            });
        });
    }

    fn speed(&mut self, clip: &EditClip) {
        for (name, value) in [
            ("name", "Time Remap"),
            ("effectid", "timeremap"),
            ("effectcategory", "motion"),
            ("effecttype", "motion"),
            ("mediatype", "video"),
        ] {
            self.xml.text(name, value);
        }
        let speed = clip.speed().hundredths().to_string();
        for (id, value) in [
            ("variablespeed", "0"),
            ("speed", speed.as_str()),
            ("reverse", if clip.reversed() { "TRUE" } else { "FALSE" }),
            ("frameblending", "FALSE"),
        ] {
            self.element("parameter", "", |d| {
                d.xml.text("parameterid", id);
                d.xml.text("name", id);
                d.xml.text("value", value);
            });
        }
    }
}

fn escape(value: &str) -> String {
    let value = value.replace("\r\n", "\n");
    let mut out = String::with_capacity(value.len());
    for c in value.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '\r' => out.push('\n'),
            '\t' | '\n' => out.push(c),
            '\0'..='\x1f' | '\u{fffe}' | '\u{ffff}' => {}
            _ => out.push(c),
        }
    }
    out
}

fn path_url(path: &str) -> String {
    let escaped = escape_path(path);
    let slash = if escaped.starts_with('/') { "" } else { "/" };
    format!("file://localhost{slash}{escaped}")
}

pub(crate) fn escape_path(path: &str) -> String {
    let path = path.replace('\\', "/");
    let mut out = String::with_capacity(path.len());
    for (at, part) in path.split('/').enumerate() {
        if at > 0 {
            out.push('/');
        }
        if matches!(part.as_bytes(), [drive, b':'] if drive.is_ascii_alphabetic()) {
            out.push_str(part);
            continue;
        }
        for b in part.bytes() {
            if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) {
                out.push(char::from(b));
            } else {
                out.push_str(&format!("%{b:02X}"));
            }
        }
    }
    out
}
