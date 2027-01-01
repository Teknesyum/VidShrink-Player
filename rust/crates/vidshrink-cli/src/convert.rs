use std::path::{Path, PathBuf};
use std::time::Duration;

use serde_json::json;

use crate::text::pick;
use vidshrink_core::MediaInfo;
use vidshrink_core::engine::arguments::to_command_line;
use vidshrink_core::engine::chapters::{self, ChapterEntry};
use vidshrink_core::engine::codec::crf_range;
use vidshrink_core::engine::conversion::{
    ConversionPlan, ConversionQualityMode, default_audio_codec,
};
use vidshrink_core::engine::custom_arguments::{self, CustomArgumentProblem};
use vidshrink_core::engine::intermediate;
use vidshrink_core::engine::ticks::Ticks;
use vidshrink_core::sayi::yuvarla;

use crate::exit;

pub(crate) const CONTAINERS: [&str; 20] = [
    "mp4", "mkv", "webm", "mov", "avi", "gif", "mp3", "m4a", "wav", "flac", "webp", "avif", "mxf",
    "png", "jpg", "opus", "ogg", "aiff", "ac3", "apng",
];
pub(crate) const VIDEO_CODECS: [&str; 14] = [
    "libx264",
    "libx265",
    "libvpx-vp9",
    "libsvtav1",
    "copy",
    "h264_nvenc",
    "hevc_nvenc",
    "av1_nvenc",
    "h264_qsv",
    "hevc_qsv",
    "av1_qsv",
    "h264_amf",
    "hevc_amf",
    "av1_amf",
];
pub(crate) const AUDIO_CODECS: [&str; 8] = [
    "aac",
    "libopus",
    "libmp3lame",
    "pcm_s16le",
    "flac",
    "copy",
    "ac3",
    "eac3",
];
const HEIGHTS: std::ops::RangeInclusive<i32> = 16..=8640;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Moment {
    Seconds(f64),
    Frame(u32),
}

#[derive(Debug, Clone, PartialEq)]
pub struct ConvertRequest {
    pub input: PathBuf,
    pub output: Option<PathBuf>,
    pub start: Option<Moment>,
    pub end: Option<Moment>,
    pub plan: ConversionPlan,
    pub json: bool,
}

fn number(text: &str) -> Option<f64> {
    let value: f64 = text.trim().replace(',', ".").parse().ok()?;
    value.is_finite().then_some(value)
}

fn digits<T: std::str::FromStr>(text: &str) -> Option<T> {
    (!text.is_empty() && text.bytes().all(|b| b.is_ascii_digit()))
        .then(|| text.parse().ok())
        .flatten()
}

pub(crate) fn clock(text: &str) -> Option<f64> {
    let fields: Vec<_> = text.split(':').collect();
    if fields.len() > 3 {
        return None;
    }
    let mut total = 0.0;
    for (i, field) in fields.iter().enumerate() {
        let value = number(field).filter(|v| *v >= 0.0 && (i == 0 || *v < 60.0))?;
        total = total * 60.0 + value;
    }
    Some(total)
}

fn moment(text: &str) -> Option<Moment> {
    match text.strip_suffix(['f', 'F']) {
        Some(frame) => digits(frame).map(Moment::Frame),
        None => clock(text).map(Moment::Seconds),
    }
}

pub fn parse_range(text: &str) -> Option<(Moment, Option<Moment>)> {
    let (from, to) = text.split_once('-')?;
    let start = moment(from)?;
    let end = if to.is_empty() {
        None
    } else {
        Some(moment(to)?)
    };
    let reversed = match (start, end) {
        (Moment::Seconds(a), Some(Moment::Seconds(b))) => b <= a,
        (Moment::Frame(a), Some(Moment::Frame(b))) => b <= a,
        _ => false,
    };
    (!reversed).then_some((start, end))
}

fn video_codec(text: &str) -> Option<(String, Option<String>)> {
    let lower = text.trim().to_ascii_lowercase();
    let name = match lower.as_str() {
        "h264" | "avc" | "x264" => "libx264",
        "hevc" | "h265" | "x265" => "libx265",
        "vp9" => "libvpx-vp9",
        "av1" => "libsvtav1",
        "prores" => "prores_ks:standard",
        "dnxhr" => "dnxhd:dnxhr_sq",
        other => other,
    };
    if let Some(profile) = intermediate::from_id(name) {
        return Some((profile.encoder.into(), Some(profile.profile.into())));
    }
    VIDEO_CODECS.contains(&name).then(|| (name.into(), None))
}

fn audio_codec(text: &str) -> Option<Option<String>> {
    let lower = text.trim().to_ascii_lowercase();
    let name = match lower.as_str() {
        "yok" | "none" => return Some(None),
        "opus" => "libopus",
        "mp3" => "libmp3lame",
        "pcm" => "pcm_s16le",
        other => other,
    };
    AUDIO_CODECS.contains(&name).then(|| Some(name.into()))
}

fn resolution(text: &str) -> Option<(Option<i32>, Option<i32>)> {
    if matches!(text, "kaynak" | "source") {
        return Some((None, None));
    }
    let height = |t: &str| digits(t).filter(|h| HEIGHTS.contains(h));
    let lower = text.to_ascii_lowercase();
    match lower.split_once('x') {
        None => Some((None, Some(height(&lower)?))),
        Some((w, h)) => {
            let width = digits(w).filter(|w| (16..=17280).contains(w))?;
            Some((Some(width), Some(height(h)?)))
        }
    }
}

fn chapter(text: &str) -> Option<ChapterEntry> {
    let (time, title) = text.split_once('=').unwrap_or((text, ""));
    Some(ChapterEntry {
        start: Ticks::from_seconds(clock(time.trim())?),
        title: title.trim().into(),
    })
}

fn is_sequence(container: &str) -> bool {
    matches!(container, "png" | "jpg")
}

fn container_of_path(path: &Path) -> Option<&'static str> {
    let extension = path.extension()?.to_string_lossy().to_ascii_lowercase();
    let name = if extension == "aif" {
        "aiff"
    } else {
        &extension
    };
    CONTAINERS
        .into_iter()
        .find(|c| *c == name && !is_sequence(c))
}

pub fn parse(args: &[String]) -> Result<ConvertRequest, String> {
    let mut args = args.iter();
    let mut plan = ConversionPlan::default();
    let (mut input, mut output) = (None, None::<PathBuf>);
    let (mut start, mut end) = (None, None);
    let mut container = None;
    let (mut video, mut audio) = (None, None);
    let (mut crf, mut bitrate) = (None, None);
    let (mut added, mut no_chapters) = (Vec::new(), false);
    let mut json = false;
    while let Some(arg) = args.next() {
        let mut value = || {
            args.next()
                .ok_or_else(|| say!("{arg} bir değer bekliyor", "{arg} needs a value"))
        };
        let bad = |what: &str, v: &str| format!("{what}: {v}");
        match arg.as_str() {
            "--json" => json = true,
            "--kap" | "--container" => {
                let v = value()?;
                let known = CONTAINERS.into_iter().find(|c| c.eq_ignore_ascii_case(v));
                container =
                    Some(known.ok_or_else(|| bad(pick("bilinmeyen kap", "unknown container"), v))?);
            }
            "--kodek" | "--codec" => {
                let v = value()?;
                video = Some(
                    video_codec(v)
                        .ok_or_else(|| bad(pick("bilinmeyen kodek", "unknown codec"), v))?,
                );
            }
            "--crf" => {
                let v = value()?;
                let whole = number(v).filter(|n| n.fract() == 0.0 && (0.0..=255.0).contains(n));
                crf =
                    Some(whole.ok_or_else(|| bad(pick("geçersiz crf", "invalid crf"), v))? as i32);
            }
            "--bit-hizi" | "--bitrate" => {
                let v = value()?;
                let kbps = digits(v).filter(|k| (50..=200_000).contains(k));
                bitrate =
                    Some(kbps.ok_or_else(|| bad(pick("geçersiz bit hızı", "invalid bitrate"), v))?);
            }
            "--cozunurluk" | "--resolution" => {
                let v = value()?;
                (plan.width, plan.height) = resolution(v)
                    .ok_or_else(|| bad(pick("geçersiz çözünürlük", "invalid resolution"), v))?;
            }
            "--kare-hizi" | "--fps" => {
                let v = value()?;
                plan.fps =
                    if matches!(v.as_str(), "kaynak" | "source") {
                        None
                    } else {
                        let fps = number(v).filter(|f| (1.0..=240.0).contains(f));
                        Some(fps.ok_or_else(|| {
                            bad(pick("geçersiz kare hızı", "invalid frame rate"), v)
                        })?)
                    };
            }
            "--ses-kodek" | "--audio-codec" => {
                let v = value()?;
                audio =
                    Some(audio_codec(v).ok_or_else(|| {
                        bad(pick("bilinmeyen ses kodeği", "unknown audio codec"), v)
                    })?);
            }
            "--ses-bit-hizi" | "--audio-bitrate" => {
                let v = value()?;
                plan.audio_bitrate_k =
                    digits(v)
                        .filter(|k| (8..=1536).contains(k))
                        .ok_or_else(|| {
                            bad(pick("geçersiz ses bit hızı", "invalid audio bitrate"), v)
                        })?;
            }
            "--kes" | "--cut" => {
                let v = value()?;
                let (from, to) = parse_range(v)
                    .ok_or_else(|| bad(pick("geçersiz aralık", "invalid range"), v))?;
                (start, end) = (Some(from), to);
            }
            "--meta-yok" | "--no-metadata" => plan.drop_metadata = true,
            "--etiket-baslik" | "--tag-title" => plan.title = Some(value()?.clone()),
            "--etiket-sanatci" | "--tag-artist" => plan.artist = Some(value()?.clone()),
            "--etiket-yil" | "--tag-year" => plan.year = Some(value()?.clone()),
            "--etiket-yorum" | "--tag-comment" => plan.comment = Some(value()?.clone()),
            "--kapak" | "--cover" => plan.cover_path = Some(value()?.clone()),
            "--onar" | "--repair" => plan.repair = true,
            "--bolum-ekle" | "--add-chapter" => {
                let v = value()?;
                added.push(
                    chapter(v).ok_or_else(|| bad(pick("geçersiz bölüm", "invalid chapter"), v))?,
                );
            }
            "--bolumsuz" | "--no-chapters" => no_chapters = true,
            "--ek-arguman" | "--extra-args" => {
                let v = value()?;
                let extra = custom_arguments::parse(v).map_err(|problem| match problem {
                    CustomArgumentProblem::UnclosedQuote => {
                        bad(pick("kapanmamış tırnak", "unclosed quote"), v)
                    }
                    CustomArgumentProblem::Forbidden(t) => bad(
                        pick("bu seçenek verilemez", "this option is not allowed"),
                        &t,
                    ),
                    CustomArgumentProblem::StrayValue(t) => bad(
                        pick("seçeneği olmayan değer", "value without an option"),
                        &t,
                    ),
                })?;
                plan.extra_args.extend(extra);
            }
            "--cikti" | "--output" | "-o" => output = Some(PathBuf::from(value()?)),
            other if other.starts_with('-') && other.len() > 1 => {
                return Err(bad(pick("bilinmeyen seçenek", "unknown option"), other));
            }
            other if input.is_none() => input = Some(PathBuf::from(other)),
            other => return Err(bad(pick("fazladan değer", "unexpected value"), other)),
        }
    }
    let input = input.ok_or(pick("dosya verilmedi", "no input file given"))?;
    if no_chapters && !added.is_empty() {
        return Err(pick(
            "--bolum-ekle ile --bolumsuz birlikte verilemez",
            "--add-chapter and --no-chapters cannot be combined",
        )
        .into());
    }
    let named = output.as_deref().map(|o| (o, container_of_path(o)));
    let container = match (container, named) {
        (None, None) => {
            if plan.repair {
                "mkv"
            } else {
                "mp4"
            }
        }
        (None, Some((_, Some(found)))) => found,
        (Some(asked), None) => asked,
        (Some(asked), Some((_, found))) if is_sequence(asked) || found == Some(asked) => asked,
        (_, Some((path, _))) => {
            return Err(say!(
                "çıktı uzantısı kapla uyuşmuyor: {}",
                "the output extension does not match the container: {}",
                path.display()
            ));
        }
    };
    let (codec, profile) = video.unwrap_or_else(|| {
        let codec = if plan.repair { "copy" } else { "libx264" };
        (codec.into(), None)
    });
    match (crf, bitrate) {
        (Some(_), Some(_)) => {
            return Err(pick(
                "--crf ile --bit-hizi birlikte verilemez",
                "--crf and --bitrate cannot be combined",
            )
            .into());
        }
        (Some(crf), None) => {
            let (min, max) = crf_range(&codec);
            if !(min..=max).contains(&crf) {
                return Err(say!(
                    "{codec} için crf {min}-{max} arasında olmalı: {crf}",
                    "crf for {codec} must be from {min} to {max}: {crf}"
                ));
            }
            plan.crf = crf;
        }
        (None, Some(kbps)) => {
            plan.quality_mode = ConversionQualityMode::Bitrate;
            plan.video_bitrate_k = kbps;
        }
        (None, None) => {}
    }
    plan.chapters = (no_chapters || !added.is_empty()).then_some(added);
    if plan.chapters.is_some() && !chapters::carries(container) {
        return Err(say!(
            "{container} bölüm taşımaz",
            "{container} cannot carry chapters"
        ));
    }
    plan.audio_codec = match default_audio_codec(container) {
        Some(fixed) => Some(fixed.into()),
        None => audio.unwrap_or_else(|| Some(if plan.repair { "copy" } else { "aac" }.into())),
    };
    plan.container = container.into();
    (plan.video_codec, plan.video_profile) = (codec, profile);
    Ok(ConvertRequest {
        input,
        output,
        start,
        end,
        plan,
        json,
    })
}

pub fn result_json(
    input: &Path,
    output: &Path,
    plan: &ConversionPlan,
    arguments: &[String],
    output_mb: Option<f64>,
    elapsed: Duration,
) -> String {
    let success = output_mb.is_some();
    let code = if success { exit::IN_BAND } else { exit::ERROR };
    let result = json!({
        "command": "donustur",
        "input": input.to_string_lossy(),
        "output": output.to_string_lossy(),
        "container": plan.container,
        "videoCodec": plan.video_codec,
        "audioCodec": plan.audio_codec,
        "arguments": arguments,
        "commandLine": to_command_line(arguments),
        "result": {
            "exitCode": code,
            "success": success,
            "outputMb": output_mb.map(|mb| yuvarla(mb, 3)),
            "elapsedSeconds": yuvarla(elapsed.as_secs_f64(), 1),
        },
    });
    format!("{result:#}")
}

impl ConvertRequest {
    pub fn plan_for(&self, info: &MediaInfo) -> Result<ConversionPlan, String> {
        let seconds = |moment: Option<Moment>| match moment {
            None => Ok(None),
            Some(Moment::Seconds(s)) => Ok(Some(s)),
            Some(Moment::Frame(_)) if !(info.fps.is_finite() && info.fps > 0.0) => Err(pick(
                "kaynağın kare hızı bilinmiyor, kesit saniyeyle verilmeli",
                "the source frame rate is unknown; give the range in seconds",
            )),
            Some(Moment::Frame(f)) => Ok(Some(f64::from(f) / info.fps)),
        };
        let (start, end) = (seconds(self.start)?, seconds(self.end)?);
        if start.zip(end).is_some_and(|(a, b)| b <= a) {
            return Err(pick(
                "kesitin sonu başından önce",
                "the range ends before it starts",
            )
            .into());
        }
        Ok(ConversionPlan {
            start: start.map(Ticks::from_seconds),
            end: end.map(Ticks::from_seconds),
            ..self.plan.clone()
        })
    }
}

pub fn sequence_folder(input: &Path, taken: impl Fn(&Path) -> bool) -> PathBuf {
    let stem = input.file_stem().unwrap_or_default().to_string_lossy();
    let mut candidate = input.with_file_name(format!("{stem}_frames"));
    let mut index = 2;
    while taken(&candidate) {
        candidate = input.with_file_name(format!("{stem}_frames_{index}"));
        index += 1;
    }
    candidate
}
