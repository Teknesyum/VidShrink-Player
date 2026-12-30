use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::path::Path;

use serde_json::{Map, Value};
use thiserror::Error;
use vidshrink_core::MediaInfo;
use vidshrink_core::media::{ChapterMark, SourceStream, StreamKind};
use vidshrink_core::sayi::yuvarla;
use vidshrink_core::subtitles::foreign_audio::{
    ForeignAudioOutcome, ForeignAudioPick, decide, flagged,
};
use vidshrink_core::titles::SourceTitle;

use crate::tools::{Cancel, Captured, ToolError, Tools, run};

pub type Runner<'a> = &'a dyn Fn(&[String]) -> Result<Captured, ToolError>;

#[derive(Debug, Error)]
pub enum ProbeError {
    #[error("Input file not found.")]
    InputMissing,
    #[error("{0}")]
    Tool(#[from] ToolError),
    #[error("ffprobe failed ({code}): {stderr}")]
    Failed { code: i32, stderr: String },
    #[error("invalid ffprobe output: {0}")]
    Json(#[from] serde_json::Error),
    #[error("ffprobe output has no {0}")]
    Incomplete(&'static str),
    #[error("The file contains no video stream.")]
    NoVideo,
    #[error("Duration could not be determined; the file may be corrupt.")]
    NoDuration,
}

pub fn probe_media(
    tools: &Tools,
    path: &Path,
    allow_audio_only: bool,
    cancel: &Cancel,
) -> Result<MediaInfo, ProbeError> {
    let size = fs::metadata(path)
        .ok()
        .filter(fs::Metadata::is_file)
        .ok_or(ProbeError::InputMissing)?
        .len();
    probe_with(
        &path.to_string_lossy(),
        i64::try_from(size).unwrap_or(i64::MAX),
        allow_audio_only,
        &|args| run(&tools.ffprobe, args, None, cancel),
    )
}

fn command(parts: &[&str]) -> Vec<String> {
    ["-hide_banner", "-v", "error"]
        .iter()
        .chain(parts)
        .map(|s| (*s).to_owned())
        .collect()
}

pub fn probe_with(
    path: &str,
    file_size: i64,
    allow_audio_only: bool,
    runner: Runner<'_>,
) -> Result<MediaInfo, ProbeError> {
    let main = runner(&command(&[
        "-print_format",
        "json",
        "-show_format",
        "-show_streams",
        "-show_chapters",
        "-show_programs",
        "-show_data_hash",
        "CRC32",
        path,
    ]))?;
    if main.code != 0 {
        return Err(ProbeError::Failed {
            code: main.code,
            stderr: main.err().trim().to_owned(),
        });
    }
    let root: Value = serde_json::from_str(&main.out())?;
    let format = root.get("format").ok_or(ProbeError::Incomplete("format"))?;
    let streams = root
        .get("streams")
        .and_then(Value::as_array)
        .ok_or(ProbeError::Incomplete("streams"))?;

    let mut video = None;
    let mut audio: Option<&Value> = None;
    for s in streams {
        match text(s, "codec_type") {
            Some("video") if video.is_none() && !disposition(s, "attached_pic") => video = Some(s),
            Some("audio")
                if audio
                    .is_none_or(|a| !disposition(a, "default") && disposition(s, "default")) =>
            {
                audio = Some(s);
            }
            _ => {}
        }
    }
    let lead = match (video, audio) {
        (Some(v), _) => v,
        (None, Some(a)) if allow_audio_only => a,
        _ => return Err(ProbeError::NoVideo),
    };
    let duration = float(format, "duration")
        .or_else(|| float(lead, "duration"))
        .filter(|d| *d > 0.0)
        .ok_or(ProbeError::NoDuration)?;

    let common = MediaInfo {
        file_path: path.to_owned(),
        file_size_bytes: file_size,
        duration_seconds: duration,
        total_bitrate_bps: long(format, "bit_rate")
            .unwrap_or_else(|| (file_size.saturating_mul(8) as f64 / duration) as i64),
        format_name: owned(format, "format_name"),
        audio_codec: audio.and_then(|a| owned(a, "codec_name")),
        audio_bitrate_bps: audio.map_or(0, |a| long(a, "bit_rate").unwrap_or(128_000)),
        audio_channels: audio.map_or(0, |a| int(a, "channels").unwrap_or(2)),
        streams: inventory(streams, duration),
        chapters: chapter_marks(root.get("chapters")),
        start_seconds: float(format, "start_time").unwrap_or(0.0),
        ..MediaInfo::default()
    };
    let counts = (common.streams.len(), common.chapters.len());
    let Some(v) = video else {
        return Ok(MediaInfo {
            video_codec: "none".to_owned(),
            is_audio_only: true,
            titles: titles(&root, duration, (0, 0), counts),
            ..common
        });
    };
    let streams = measure_side_streams(path, common.streams, runner)?;

    let pixel_format = owned(v, "pix_fmt");
    let transfer = text(v, "color_transfer");
    let is_hdr = matches!(transfer, Some("smpte2084" | "arib-std-b67"))
        || (text(v, "color_primaries") == Some("bt2020")
            && pixel_format.as_deref().is_some_and(|p| p.contains("10le")));
    let (dolby_vision_profile, dolby_vision_compatibility_id) =
        side_data(v, "DOVI configuration record").map_or((None, None), |d| {
            (
                int(d, "dv_profile"),
                int(d, "dv_bl_signal_compatibility_id"),
            )
        });
    let has_hdr10_plus = is_hdr && first_frame_has_hdr10_plus(path, int(v, "index"), runner)?;
    let quarter = quarter_turn(v);
    let turned = |(a, b): (i32, i32)| if quarter { (b, a) } else { (a, b) };
    let (width, height) = display_size(v);
    let (par_num, par_den) = turned(pixel_aspect(v));
    let field_order = owned(v, "field_order");
    let titles = titles(&root, duration, (width, height), counts);
    Ok(MediaInfo {
        width,
        height,
        par_num,
        par_den,
        fps: frame_rate(v, "avg_frame_rate")
            .or_else(|| frame_rate(v, "r_frame_rate"))
            .unwrap_or(30.0),
        video_codec: owned(v, "codec_name").unwrap_or_else(|| "unknown".to_owned()),
        is_hdr,
        dolby_vision_profile,
        dolby_vision_compatibility_id,
        has_hdr10_plus,
        color_primaries: owned(v, "color_primaries"),
        color_transfer: transfer.map(str::to_owned),
        color_space: owned(v, "color_space"),
        color_range: owned(v, "color_range"),
        bit_depth: int(v, "bits_per_raw_sample")
            .unwrap_or_else(|| depth_of(pixel_format.as_deref())),
        pixel_format,
        mastering_display_metadata: mastering_display(v),
        content_light_level: content_light(v),
        is_interlaced: field_order
            .as_deref()
            .is_some_and(|f| f != "progressive" && f != "unknown"),
        field_order,
        video_profile: owned(v, "profile"),
        video_codec_tag: owned(v, "codec_tag_string"),
        video_time_base: owned(v, "time_base"),
        video_extradata_hash: owned(v, "extradata_hash"),
        video_delay_frames: int(v, "has_b_frames").unwrap_or(0),
        streams,
        titles,
        ..common
    })
}

fn measure_side_streams(
    path: &str,
    mut streams: Vec<SourceStream>,
    runner: Runner<'_>,
) -> Result<Vec<SourceStream>, ProbeError> {
    let unknown = |s: &SourceStream| s.kind == StreamKind::Subtitle && s.bytes <= 0;
    if streams.iter().any(unknown) {
        let totals = packet_totals(path, "s", None, runner)?;
        for s in streams.iter_mut().filter(|s| unknown(s)) {
            s.bytes = totals.get(&s.index).copied().unwrap_or(s.bytes);
        }
    }
    if let Some(cover) = streams
        .iter()
        .find(|s| s.is_attached_picture)
        .map(|s| s.index)
    {
        let totals = packet_totals(path, &cover.to_string(), Some("%+#1"), runner)?;
        if let Some(size) = totals.get(&cover) {
            for s in streams.iter_mut().filter(|s| s.index == cover) {
                s.bytes = *size;
            }
        }
    }
    Ok(streams)
}

fn optional(result: Result<Captured, ToolError>) -> Result<Option<String>, ProbeError> {
    match result {
        Ok(c) if c.code == 0 => Ok(Some(c.out())),
        Err(ToolError::Canceled) => Err(ToolError::Canceled.into()),
        _ => Ok(None),
    }
}

fn packet_totals(
    path: &str,
    select: &str,
    intervals: Option<&str>,
    runner: Runner<'_>,
) -> Result<BTreeMap<i32, i64>, ProbeError> {
    let mut parts = vec!["-select_streams", select];
    if let Some(range) = intervals {
        parts.extend(["-read_intervals", range]);
    }
    parts.extend([
        "-show_entries",
        "packet=stream_index,size",
        "-of",
        "csv=p=0",
        path,
    ]);
    let output = optional(runner(&command(&parts)))?.unwrap_or_default();
    let mut totals = BTreeMap::new();
    for (index, size) in packet_rows(&output) {
        *totals.entry(index).or_insert(0) += size;
    }
    Ok(totals)
}

fn packet_rows(output: &str) -> impl Iterator<Item = (i32, i64)> {
    output.lines().filter_map(|line| {
        let mut cells = line.trim().split(',').map(str::trim);
        Some((cells.next()?.parse().ok()?, cells.next()?.parse().ok()?))
    })
}

pub fn count_subtitle_packets(
    path: &str,
    runner: Runner<'_>,
) -> Result<Option<HashMap<i32, i32>>, ProbeError> {
    let output = optional(runner(&command(&[
        "-select_streams",
        "s",
        "-show_entries",
        "packet=stream_index,size",
        "-of",
        "csv=p=0",
        path,
    ])))?;
    Ok(output.map(|output| {
        let mut counts = HashMap::new();
        for (index, _) in packet_rows(&output) {
            *counts.entry(index).or_insert(0) += 1;
        }
        counts
    }))
}

pub fn find_foreign_audio(
    info: &MediaInfo,
    preferred: Option<&str>,
    runner: Runner<'_>,
) -> Result<ForeignAudioPick, ProbeError> {
    if let Some(pick) = flagged(info, preferred) {
        return Ok(pick);
    }
    let unmeasured = decide(info, None, preferred);
    if unmeasured.outcome != ForeignAudioOutcome::NotMeasured {
        return Ok(unmeasured);
    }
    let packets = count_subtitle_packets(&info.file_path, runner)?;
    Ok(decide(info, packets.as_ref(), preferred))
}

fn first_frame_has_hdr10_plus(
    path: &str,
    index: Option<i32>,
    runner: Runner<'_>,
) -> Result<bool, ProbeError> {
    let output = optional(runner(&command(&[
        "-select_streams",
        &index.unwrap_or(0).to_string(),
        "-read_intervals",
        "%+#1",
        "-show_frames",
        "-show_entries",
        "frame_side_data=side_data_type",
        "-of",
        "json",
        path,
    ])))?;
    let root: Value = output
        .and_then(|o| serde_json::from_str(&o).ok())
        .unwrap_or_default();
    Ok(list(&root, "frames")
        .iter()
        .flat_map(|f| list(f, "side_data_list"))
        .any(|d| text(d, "side_data_type").is_some_and(|t| t.contains("SMPTE2094-40"))))
}

fn inventory(streams: &[Value], duration: f64) -> Vec<SourceStream> {
    let mut all = Vec::with_capacity(streams.len());
    for s in streams {
        let kind = match text(s, "codec_type") {
            Some("video") => StreamKind::Video,
            Some("audio") => StreamKind::Audio,
            Some("subtitle") => StreamKind::Subtitle,
            Some("attachment") => StreamKind::Attachment,
            _ => StreamKind::Data,
        };
        let tags = s.get("tags").and_then(Value::as_object);
        let tag = |name| {
            tags.and_then(|t| t.get(name))
                .and_then(Value::as_str)
                .map(str::to_owned)
        };
        let mut bitrate = long(s, "bit_rate")
            .or_else(|| tag_long(tags, "BPS"))
            .unwrap_or(0);
        let mut bytes = tag_long(tags, "NUMBER_OF_BYTES").unwrap_or(0);
        if kind == StreamKind::Attachment {
            bytes = int(s, "extradata_size").map_or(bytes, i64::from);
        }
        if bytes <= 0 && bitrate > 0 {
            bytes = (bitrate as f64 * duration / 8.0) as i64;
        }
        if bitrate <= 0 && bytes > 0 {
            bitrate = (bytes.saturating_mul(8) as f64 / duration) as i64;
        }
        all.push(SourceStream {
            index: int(s, "index").unwrap_or(all.len() as i32),
            kind,
            codec: owned(s, "codec_name").unwrap_or_else(|| "unknown".to_owned()),
            language: tag("language"),
            is_default: disposition(s, "default"),
            is_forced: disposition(s, "forced"),
            channels: int(s, "channels").unwrap_or(0),
            bitrate_bps: bitrate,
            bytes,
            is_attached_picture: kind == StreamKind::Video && disposition(s, "attached_pic"),
            title: tag("title"),
            sample_rate: long(s, "sample_rate").unwrap_or(0) as i32,
        });
    }
    all
}

fn titles(
    root: &Value,
    duration: f64,
    (width, height): (i32, i32),
    (stream_count, chapter_count): (usize, usize),
) -> Vec<SourceTitle> {
    let found: Vec<SourceTitle> = list(root, "programs")
        .iter()
        .filter_map(|program| {
            let number = int(program, "program_id")?;
            let streams = list(program, "streams");
            let longest = streams
                .iter()
                .filter_map(|s| float(s, "duration"))
                .fold(0.0, f64::max);
            let (width, height) = streams
                .iter()
                .filter(|s| {
                    text(s, "codec_type") == Some("video") && !disposition(s, "attached_pic")
                })
                .map(display_size)
                .fold((0, 0), |kept, size| if kept.0 > 0 { kept } else { size });
            let stream_indexes: Vec<i32> = streams.iter().filter_map(|s| int(s, "index")).collect();
            Some(SourceTitle {
                number,
                duration_seconds: if longest > 0.0 { longest } else { duration },
                width,
                height,
                stream_count: stream_indexes.len() as i32,
                chapter_count: 0,
                label: program.get("tags").and_then(|t| owned(t, "service_name")),
                stream_indexes,
            })
        })
        .collect();
    if found.len() > 1 {
        return found;
    }
    vec![SourceTitle {
        number: 1,
        duration_seconds: duration,
        width,
        height,
        stream_count: stream_count as i32,
        chapter_count: chapter_count as i32,
        label: None,
        stream_indexes: Vec::new(),
    }]
}

fn display_size(stream: &Value) -> (i32, i32) {
    let size = (
        int(stream, "width").unwrap_or(0),
        int(stream, "height").unwrap_or(0),
    );
    if quarter_turn(stream) {
        (size.1, size.0)
    } else {
        size
    }
}

fn chapter_marks(chapters: Option<&Value>) -> Vec<ChapterMark> {
    let mut marks = Vec::new();
    for c in chapters.and_then(Value::as_array).into_iter().flatten() {
        if let (Some(start_seconds), Some(end_seconds)) =
            (float(c, "start_time"), float(c, "end_time"))
        {
            marks.push(ChapterMark {
                number: marks.len() as i32 + 1,
                start_seconds,
                end_seconds,
                title: c.get("tags").and_then(|t| owned(t, "title")),
            });
        }
    }
    marks
}

fn mastering_display(stream: &Value) -> Option<String> {
    let d = side_data(stream, "Mastering display metadata")?;
    let scaled = |name: &str, scale: f64| {
        text(d, name)
            .and_then(ratio)
            .map(|v| yuvarla(v * scale, 0) as i32)
    };
    let pair =
        |a: &str, b: &str, scale| Some(format!("({},{})", scaled(a, scale)?, scaled(b, scale)?));
    Some(format!(
        "G{}B{}R{}WP{}L{}",
        pair("green_x", "green_y", 50000.0)?,
        pair("blue_x", "blue_y", 50000.0)?,
        pair("red_x", "red_y", 50000.0)?,
        pair("white_point_x", "white_point_y", 50000.0)?,
        pair("max_luminance", "min_luminance", 10000.0)?,
    ))
}

fn content_light(stream: &Value) -> Option<String> {
    let d = side_data(stream, "Content light level metadata")?;
    Some(format!(
        "{},{}",
        int(d, "max_content")?,
        int(d, "max_average")?
    ))
}

fn side_data<'a>(stream: &'a Value, kind: &str) -> Option<&'a Value> {
    list(stream, "side_data_list")
        .iter()
        .find(|d| text(d, "side_data_type") == Some(kind))
}

fn quarter_turn(stream: &Value) -> bool {
    let tagged = stream.get("tags").and_then(|t| int(t, "rotate"));
    let rotation = list(stream, "side_data_list")
        .iter()
        .filter_map(|d| int(d, "rotation"))
        .next_back()
        .or(tagged)
        .unwrap_or(0);
    (rotation % 180).abs() == 90
}

fn pixel_aspect(stream: &Value) -> (i32, i32) {
    text(stream, "sample_aspect_ratio")
        .and_then(|r| r.split_once(':'))
        .and_then(|(n, d)| Some((n.trim().parse().ok()?, d.trim().parse().ok()?)))
        .filter(|(n, d)| *n > 0 && *d > 0)
        .unwrap_or((1, 1))
}

fn depth_of(pixel_format: Option<&str>) -> i32 {
    let has = |names: [&str; 2]| pixel_format.is_some_and(|p| names.iter().any(|n| p.contains(n)));
    if has(["12le", "12be"]) {
        12
    } else if has(["10le", "10be"]) {
        10
    } else {
        8
    }
}

fn frame_rate(stream: &Value, name: &str) -> Option<f64> {
    text(stream, name)
        .and_then(ratio)
        .filter(|f| *f > 0.1 && *f < 1000.0)
}

fn ratio(value: &str) -> Option<f64> {
    let mut parts = value.split('/');
    match (parts.next(), parts.next(), parts.next()) {
        (Some(n), Some(d), None) => {
            let den = decimal(d).filter(|d| *d != 0.0)?;
            Some(decimal(n)? / den)
        }
        _ => decimal(value),
    }
}

fn decimal(value: &str) -> Option<f64> {
    value.trim().parse::<f64>().ok().filter(|v| v.is_finite())
}

fn tag_long(tags: Option<&Map<String, Value>>, name: &str) -> Option<i64> {
    tags?
        .iter()
        .filter(|(key, _)| {
            key.get(..name.len())
                .is_some_and(|k| k.eq_ignore_ascii_case(name))
                && matches!(key.as_bytes().get(name.len()), None | Some(b'-'))
        })
        .find_map(|(_, v)| v.as_str()?.trim().parse().ok())
}

fn list<'a>(value: &'a Value, name: &str) -> &'a [Value] {
    value
        .get(name)
        .and_then(Value::as_array)
        .map_or(&[], Vec::as_slice)
}

fn text<'a>(value: &'a Value, name: &str) -> Option<&'a str> {
    value.get(name)?.as_str()
}

fn owned(value: &Value, name: &str) -> Option<String> {
    text(value, name).map(str::to_owned)
}

fn long(value: &Value, name: &str) -> Option<i64> {
    let v = value.get(name)?;
    v.as_i64()
        .or_else(|| v.as_str()?.trim().parse::<i64>().ok())
}

fn int(value: &Value, name: &str) -> Option<i32> {
    long(value, name).and_then(|v| i32::try_from(v).ok())
}

fn float(value: &Value, name: &str) -> Option<f64> {
    let v = value.get(name)?;
    v.as_f64().or_else(|| decimal(v.as_str()?))
}

fn disposition(stream: &Value, name: &str) -> bool {
    stream
        .get("disposition")
        .and_then(|d| d.get(name))
        .and_then(Value::as_i64)
        == Some(1)
}
