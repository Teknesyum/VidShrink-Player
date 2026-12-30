use std::fmt::Write;

use crate::engine::ticks::Ticks;
use crate::locale::Culture;
use crate::media::{MediaInfo, SourceStream, StreamKind};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReportField {
    pub key: &'static str,
    pub value: String,
    pub value_is_key: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReportSection {
    pub key: &'static str,
    pub number: i32,
    pub fields: Vec<ReportField>,
}

#[derive(Default)]
struct Fields(Vec<ReportField>);

impl Fields {
    fn add(&mut self, key: &'static str, value: impl Into<String>) {
        self.0.push(ReportField {
            key,
            value: value.into(),
            value_is_key: false,
        });
    }

    fn some(&mut self, key: &'static str, value: Option<&str>) {
        if let Some(value) = value.filter(|v| !v.is_empty()) {
            self.add(key, value);
        }
    }

    fn answer(&mut self, key: &'static str, yes: bool) {
        self.0.push(ReportField {
            key,
            value: if yes { "yes" } else { "no" }.to_owned(),
            value_is_key: true,
        });
    }
}

pub fn build(info: &MediaInfo, culture: &Culture) -> Vec<ReportSection> {
    let main = info
        .streams
        .iter()
        .position(|s| s.kind == StreamKind::Video && !s.is_attached_picture);
    let mut sections = vec![general(info, culture)];
    sections.extend(
        info.streams
            .iter()
            .enumerate()
            .map(|(at, s)| stream(info, s, main == Some(at), culture)),
    );
    sections.extend(info.chapters.iter().map(|chapter| {
        let mut fields = Fields::default();
        fields.add("start", clock(chapter.start_seconds));
        fields.add("end", clock(chapter.end_seconds));
        fields.add("title", chapter.title.as_deref().unwrap_or("-"));
        ReportSection {
            key: "chapter",
            number: chapter.number,
            fields: fields.0,
        }
    }));
    sections
}

pub fn text(
    sections: &[ReportSection],
    heading: &dyn Fn(&ReportSection) -> String,
    label: &dyn Fn(&str) -> String,
) -> String {
    let mut out = String::new();
    for section in sections {
        if !out.is_empty() {
            out.push('\n');
        }
        let _ = writeln!(out, "{}", heading(section));
        for field in &section.fields {
            let value = if field.value_is_key {
                label(&field.value)
            } else {
                field.value.clone()
            };
            let _ = writeln!(out, "  {}: {value}", label(field.key));
        }
    }
    out
}

fn general(info: &MediaInfo, culture: &Culture) -> ReportSection {
    let mut fields = Fields::default();
    fields.add("file", info.file_path.as_str());
    fields.add("size", bytes(info.file_size_bytes, culture));
    fields.add("duration", clock(info.duration_seconds));
    fields.some("format", info.format_name.as_deref());
    if info.total_bitrate_bps > 0 {
        fields.add("bitrate", kbps(info.total_bitrate_bps, culture));
    }
    fields.add("streams", info.streams.len().to_string());
    fields.add("chapters", info.chapters.len().to_string());
    if info.titles.len() > 1 {
        fields.add("titles", info.titles.len().to_string());
    }
    ReportSection {
        key: "general",
        number: 0,
        fields: fields.0,
    }
}

fn stream(info: &MediaInfo, stream: &SourceStream, main: bool, culture: &Culture) -> ReportSection {
    let mut fields = Fields::default();
    fields.add("codec", stream.codec.as_str());
    if main {
        fields.some("profile", info.video_profile.as_deref());
        fields.some("tag", info.video_codec_tag.as_deref());
        fields.add("resolution", format!("{}x{}", info.width, info.height));
        if info.is_anamorphic() {
            fields.add("par", format!("{}:{}", info.par_num, info.par_den));
        }
        fields.add("fps", culture.number(info.fps, "0.###"));
        fields.some("pixel-format", info.pixel_format.as_deref());
        fields.add("bit-depth", info.bit_depth.to_string());
        let color: Vec<&str> = [
            &info.color_primaries,
            &info.color_transfer,
            &info.color_space,
            &info.color_range,
        ]
        .into_iter()
        .filter_map(|part| part.as_deref())
        .filter(|part| !part.is_empty())
        .collect();
        fields.some("color", Some(&color.join(" / ")));
        fields.answer("hdr", info.is_hdr);
        if let Some(profile) = info.dolby_vision_profile {
            fields.add("dolby-vision", profile.to_string());
        }
        if info.has_hdr10_plus {
            fields.answer("hdr10plus", true);
        }
        if info.is_interlaced {
            fields.add("field-order", info.field_order.as_deref().unwrap_or("-"));
        }
    }
    if stream.kind == StreamKind::Audio {
        if stream.channels > 0 {
            fields.add("channels", stream.channels.to_string());
        }
        if stream.sample_rate > 0 {
            fields.add("sample-rate", format!("{} Hz", stream.sample_rate));
        }
    }
    fields.some("language", stream.language.as_deref());
    fields.some("title", stream.title.as_deref());
    if stream.bitrate_bps > 0 {
        fields.add("bitrate", kbps(stream.bitrate_bps, culture));
    }
    if stream.bytes > 0 {
        fields.add("size", bytes(stream.bytes, culture));
    }
    fields.answer("default", stream.is_default);
    if stream.is_forced {
        fields.answer("forced", true);
    }
    if stream.is_attached_picture {
        fields.answer("cover", true);
    }
    ReportSection {
        key: match stream.kind {
            StreamKind::Video => "video",
            StreamKind::Audio => "audio",
            StreamKind::Subtitle => "subtitle",
            StreamKind::Attachment => "attachment",
            StreamKind::Data => "data",
        },
        number: stream.index,
        fields: fields.0,
    }
}

fn clock(seconds: f64) -> String {
    Ticks::from_seconds(seconds).ffmpeg()
}

fn kbps(bps: i64, culture: &Culture) -> String {
    format!("{} kb/s", culture.grouped(bps as f64 / 1000.0))
}

fn bytes(bytes: i64, culture: &Culture) -> String {
    let mebi = culture.number(bytes as f64 / 1024.0 / 1024.0, "0.##");
    format!("{} B ({mebi} MiB)", culture.grouped(bytes as f64))
}
