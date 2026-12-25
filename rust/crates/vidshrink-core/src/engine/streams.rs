use super::codec::{args, is_vp9};
use super::plan::EncodePlan;
use crate::media::{MEGABAYT_KBIT, MediaInfo, SourceStream, StreamKind};
use crate::sayi::{bicim, yuvarla};
use serde::{Deserialize, Serialize};

pub const AUDIO_ALIGNMENT: &str = "aresample=async=1:first_pts=0";
pub const LOUDNORM_FILTER: &str = "loudnorm=I=-24:LRA=7:TP=-2";
pub const NOISE_SUPPRESSION_FILTER: &str = "afftdn";
pub const MIN_GAIN_DB: f64 = -20.0;
pub const MAX_GAIN_DB: f64 = 20.0;
pub const DEFAULT_SAMPLE_RATE: i32 = 48000;
pub const MIN_DRC_SCALE: f64 = 0.0;
pub const MAX_DRC_SCALE: f64 = 4.0;
pub const SAMPLE_RATES: [i32; 9] = [8000, 11025, 12000, 16000, 22050, 24000, 32000, 44100, 48000];
pub const FLAC_BITS_PER_SAMPLE: i32 = 16;
pub const PASSTHROUGH_TARGET_SHARE: f64 = 0.15;
pub const MINIMUM_TRACK_K: i32 = 24;
pub const AC3_LADDER_K: [i32; 19] = [
    32, 40, 48, 56, 64, 80, 96, 112, 128, 160, 192, 224, 256, 320, 384, 448, 512, 576, 640,
];

const DOLBY_SAMPLE_RATES: [i32; 3] = [32000, 44100, 48000];
const OPUS_SAMPLE_RATES: [i32; 1] = [48000];
const AAC_CEILINGS: [(i32, i32, i32); 6] = [
    (8000, 37, 42),
    (11025, 52, 58),
    (12000, 56, 63),
    (16000, 75, 84),
    (22050, 102, 114),
    (24000, 111, 125),
];
const COVER_CODECS: [&str; 3] = ["mjpeg", "png", "bmp"];
const TEXT_SUBTITLES: [&str; 7] = ["subrip", "srt", "ass", "ssa", "mov_text", "webvtt", "text"];
const IMAGE_SUBTITLES: [&str; 4] = ["hdmv_pgs_subtitle", "dvd_subtitle", "dvb_subtitle", "xsub"];
const NEVER_PASSED_THROUGH: [&str; 3] = ["truehd", "mlp", "dts"];
const EXTERNAL_AUDIO_INDEX: i32 = -2;
const EXTERNAL_AUDIO_MAP: &str = "1:a:0";

const LANGUAGE_CODES: [(&str, &[&str]); 42] = [
    ("ar", &["ara"]),
    ("bg", &["bul"]),
    ("bn", &["ben"]),
    ("cs", &["ces", "cze"]),
    ("da", &["dan"]),
    ("de", &["deu", "ger"]),
    ("el", &["ell", "gre"]),
    ("en", &["eng"]),
    ("es", &["spa"]),
    ("et", &["est"]),
    ("fa", &["fas", "per"]),
    ("fi", &["fin"]),
    ("fr", &["fra", "fre"]),
    ("he", &["heb"]),
    ("hi", &["hin"]),
    ("hr", &["hrv"]),
    ("hu", &["hun"]),
    ("id", &["ind"]),
    ("it", &["ita"]),
    ("ja", &["jpn"]),
    ("ko", &["kor"]),
    ("lt", &["lit"]),
    ("lv", &["lav"]),
    ("ms", &["msa", "may"]),
    ("nb", &["nob", "nor"]),
    ("nl", &["nld", "dut"]),
    ("pl", &["pol"]),
    ("pt", &["por"]),
    ("ro", &["ron", "rum"]),
    ("ru", &["rus"]),
    ("sk", &["slk", "slo"]),
    ("sl", &["slv"]),
    ("sr", &["srp"]),
    ("sv", &["swe"]),
    ("sw", &["swa"]),
    ("ta", &["tam"]),
    ("th", &["tha"]),
    ("tr", &["tur"]),
    ("uk", &["ukr"]),
    ("ur", &["urd"]),
    ("vi", &["vie"]),
    ("zh", &["zho", "chi"]),
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum OutputContainer {
    Mp4,
    Mkv,
    WebM,
    Mov,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrackAction {
    Encode,
    Copy,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StreamNote {
    AudioPassthrough,
    AudioDownmixedToStereo,
    ExtraAudioDropped,
    TextSubtitleConverted,
    ImageSubtitleDropped,
    SubtitleDroppedForPlatform,
    KeepAllTracksOverriddenByPlatform,
    LosslessAudioNotPassedThrough,
    AudioCodecNotInContainer,
    DolbyCodecNotInContainer,
    DolbyCodecBelowChannelFloor,
    FlacFellBack,
    AudioFilterSkippedOnCopy,
    WebmAudioOpus,
    WebmStreamDropped,
    ExtraAudioDroppedByContainer,
    Vp9FellBackToMp4,
    ImageSubtitleDroppedByContainer,
    Vp9FellBack,
    CoverDropped,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExternalSubtitle {
    pub path: String,
    pub codec: String,
    pub language: Option<String>,
    pub bytes: i64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExternalAudio {
    pub path: String,
    pub language: Option<String>,
    #[serde(default)]
    pub replace: bool,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct StreamRequest {
    pub keep_all_tracks: bool,
    pub platform_delivery: bool,
    pub preferred_language: Option<String>,
    pub audio_loudnorm: bool,
    pub audio_gain_db: Option<f64>,
    pub external_subtitles: Vec<ExternalSubtitle>,
    pub burned_subtitle: Option<i32>,
    pub explicit_audio_codec: bool,
    pub drop_metadata: bool,
    pub subtitle_languages: Vec<String>,
    pub first_subtitle_only: bool,
    pub audio_sample_rate: Option<i32>,
    pub audio_drc_scale: Option<f64>,
    pub audio_denoise: bool,
    pub external_audio: Option<ExternalAudio>,
}

impl StreamRequest {
    pub fn reencodes_for(&self, source: &SourceStream) -> bool {
        self.audio_sample_rate
            .is_some_and(|rate| source.sample_rate != rate)
            || self.audio_drc_scale.is_some() && is_dolby(&source.codec)
    }

    pub fn filters_audio(&self) -> bool {
        self.audio_loudnorm || self.audio_denoise || self.gain().is_some()
    }

    fn gain(&self) -> Option<f64> {
        self.audio_gain_db.filter(|g| *g != 0.0)
    }

    fn keeps_all(&self) -> bool {
        self.keep_all_tracks && !self.platform_delivery
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct AudioTrack {
    pub map: String,
    pub action: TrackAction,
    pub codec: String,
    pub bitrate_k: i32,
    pub channels: Option<i32>,
    pub language: Option<String>,
    pub title: Option<String>,
    pub filter: Option<String>,
    pub sample_rate: Option<i32>,
    pub drc_scale: Option<f64>,
    pub input_path: Option<String>,
}

impl AudioTrack {
    pub fn copies(&self) -> bool {
        self.action == TrackAction::Copy
    }

    pub fn input_specifier(&self) -> &str {
        self.map
            .split_once(':')
            .map_or(self.map.as_str(), |(_, kalan)| kalan)
            .trim_end_matches('?')
    }

    fn codec_arguments(&self, suffix: &str) -> Vec<String> {
        if self.copies() {
            return vec![format!("-c:a{suffix}"), "copy".into()];
        }
        let kisa = |ad: &str| {
            if suffix.is_empty() {
                ad.to_owned()
            } else {
                format!("{ad}:a{suffix}")
            }
        };
        let mut a = vec![format!("-c:a{suffix}"), self.codec.clone()];
        if is_flac(&self.codec) {
            a.extend([kisa("-sample_fmt"), "s16".into()]);
        } else {
            a.extend([format!("-b:a{suffix}"), format!("{}k", self.bitrate_k)]);
        }
        a.extend([
            format!("-filter:a{suffix}"),
            self.filter
                .clone()
                .unwrap_or_else(|| AUDIO_ALIGNMENT.into()),
        ]);
        if let Some(rate) = self.sample_rate {
            a.extend([kisa("-ar"), rate.to_string()]);
        }
        if let Some(channels) = self.channels.filter(|c| *c > 0) {
            a.extend([kisa("-ac"), channels.to_string()]);
        }
        a
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct SubtitleTrack {
    pub map: String,
    pub codec: String,
    pub image: bool,
    pub language: Option<String>,
    pub bytes: i64,
    pub title: Option<String>,
    pub is_default: bool,
    pub is_forced: bool,
    pub input_path: Option<String>,
}

impl SubtitleTrack {
    fn from_source(source: &SourceStream, codec: &str, image: bool) -> Self {
        Self {
            map: map_of(source),
            codec: codec.to_owned(),
            image,
            language: source.language.clone(),
            bytes: source.bytes,
            title: source.title.clone(),
            is_default: source.is_default,
            is_forced: source.is_forced,
            input_path: None,
        }
    }

    pub fn disposition(&self) -> &'static str {
        match (self.is_default, self.is_forced) {
            (true, true) => "default+forced",
            (true, false) => "default",
            (false, true) => "forced",
            _ => "0",
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct CoverAttachment {
    pub map: String,
    pub extension: &'static str,
    pub mime_type: &'static str,
    pub bytes: i64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct StreamPlan {
    pub container: OutputContainer,
    pub video_map: String,
    pub audio: Vec<AudioTrack>,
    pub subtitles: Vec<SubtitleTrack>,
    pub attachments: Vec<String>,
    pub notes: Vec<StreamNote>,
    pub side_k: f64,
    pub request: StreamRequest,
    pub cover_map: Option<String>,
    pub cover_attachment: Option<CoverAttachment>,
}

fn dolu(metin: &Option<String>) -> Option<&str> {
    metin.as_deref().filter(|m| !m.trim().is_empty())
}

impl StreamPlan {
    pub fn extra_inputs(&self) -> Vec<&str> {
        self.audio
            .iter()
            .filter_map(|t| t.input_path.as_deref())
            .chain(
                self.subtitles
                    .iter()
                    .filter_map(|t| t.input_path.as_deref()),
            )
            .collect()
    }

    pub fn input_arguments(&self) -> Vec<String> {
        self.audio
            .iter()
            .filter(|t| !t.copies())
            .filter_map(|t| t.drc_scale.map(|scale| (t, scale)))
            .flat_map(|(t, scale)| {
                [
                    format!("-drc_scale:{}", t.input_specifier()),
                    bicim(scale, "0.##"),
                ]
            })
            .collect()
    }

    pub fn rejected_sample_rate(&self) -> Option<&AudioTrack> {
        self.audio.iter().find(|t| {
            !t.copies()
                && t.sample_rate
                    .zip(sample_rates_for(&t.codec))
                    .is_some_and(|(rate, valid)| !valid.contains(&rate))
        })
    }

    pub fn cover_attach_arguments(&self, cover_path: Option<&str>) -> Vec<String> {
        let (Some(cover), Some(path)) =
            (&self.cover_attachment, cover_path.filter(|p| !p.is_empty()))
        else {
            return Vec::new();
        };
        let stream = format!("-metadata:s:t:{}", self.attachments.len());
        vec![
            "-attach".into(),
            path.into(),
            stream.clone(),
            format!("mimetype={}", cover.mime_type),
            stream,
            format!("filename=cover.{}", cover.extension),
        ]
    }

    pub fn output_arguments(&self, drop_chapters: bool) -> Vec<String> {
        let maps = std::iter::once(&self.video_map)
            .chain(&self.cover_map)
            .chain(self.audio.iter().map(|t| &t.map))
            .chain(self.subtitles.iter().map(|t| &t.map))
            .chain(&self.attachments);
        let mut a: Vec<String> = maps.flat_map(|m| ["-map".to_owned(), m.clone()]).collect();
        match self.audio.as_slice() {
            [] => a.push("-an".into()),
            [tek] => a.extend(tek.codec_arguments("")),
            cok => {
                for (i, track) in cok.iter().enumerate() {
                    a.extend(track.codec_arguments(&format!(":{i}")));
                }
            }
        }
        a.extend(subtitle_codec_arguments(&self.subtitles));
        if self.cover_map.is_some() {
            a.extend(args(&[
                "-c:v:1",
                "copy",
                "-disposition:v:1",
                "attached_pic",
            ]));
        }
        if !self.attachments.is_empty() {
            a.extend(args(&["-c:t", "copy"]));
        }
        if !self.request.keep_all_tracks && self.audio.len() == 1 {
            a.extend(args(&["-disposition:a:0", "default"]));
        }
        for (i, track) in self.audio.iter().enumerate() {
            if let Some(title) = dolu(&track.title) {
                a.extend([format!("-metadata:s:a:{i}"), format!("title={title}")]);
            }
            if track.input_path.is_some() && !self.request.drop_metadata {
                if let Some(language) = dolu(&track.language) {
                    a.extend([format!("-metadata:s:a:{i}"), format!("language={language}")]);
                }
            }
        }
        a.extend(subtitle_tag_arguments(&self.subtitles));
        let audio_languages: Vec<_> = self.audio.iter().map(|t| dolu(&t.language)).collect();
        let subtitle_languages: Vec<_> = self
            .subtitles
            .iter()
            .map(|t| {
                if t.input_path.is_none() {
                    dolu(&t.language)
                } else {
                    None
                }
            })
            .collect();
        a.extend(metadata_arguments(
            self.request.drop_metadata,
            &audio_languages,
            &subtitle_languages,
        ));
        a.extend(args(&[
            "-map_chapters",
            if drop_chapters { "-1" } else { "0" },
        ]));
        a
    }
}

pub fn subtitle_codec_arguments(subtitles: &[SubtitleTrack]) -> Vec<String> {
    let Some(ilk) = subtitles.first() else {
        return Vec::new();
    };
    if subtitles.iter().all(|t| t.codec == ilk.codec) {
        return vec!["-c:s".into(), ilk.codec.clone()];
    }
    subtitles
        .iter()
        .enumerate()
        .flat_map(|(i, t)| [format!("-c:s:{i}"), t.codec.clone()])
        .collect()
}

pub fn subtitle_tag_arguments(subtitles: &[SubtitleTrack]) -> Vec<String> {
    let mut a = Vec::new();
    for (i, track) in subtitles.iter().enumerate() {
        if let Some(title) = dolu(&track.title) {
            a.extend([format!("-metadata:s:s:{i}"), format!("title={title}")]);
        }
        if let Some(language) = dolu(&track.language).filter(|_| track.input_path.is_some()) {
            a.extend([format!("-metadata:s:s:{i}"), format!("language={language}")]);
        }
        a.extend([
            format!("-disposition:s:{i}"),
            track.disposition().to_owned(),
        ]);
    }
    a
}

pub fn metadata_arguments(
    drop: bool,
    audio_languages: &[Option<&str>],
    subtitle_languages: &[Option<&str>],
) -> Vec<String> {
    if !drop {
        return args(&["-map_metadata", "0"]);
    }
    let mut a = Vec::new();
    for (tur, diller) in [("a", audio_languages), ("s", subtitle_languages)] {
        for (i, dil) in diller.iter().enumerate() {
            if let Some(dil) = dil {
                a.extend([format!("-metadata:s:{tur}:{i}"), format!("language={dil}")]);
            }
        }
    }
    a.extend(args(&["-map_metadata", "-1"]));
    a
}

fn contains(list: &[&str], codec: &str) -> bool {
    list.iter().any(|c| c.eq_ignore_ascii_case(codec))
}

fn copyable_audio(container: OutputContainer) -> &'static [&'static str] {
    match container {
        OutputContainer::Mp4 => &["aac", "ac3", "eac3", "opus", "mp3", "flac"],
        OutputContainer::Mkv => &["aac", "ac3", "eac3", "opus", "mp3", "flac", "vorbis"],
        OutputContainer::WebM => &["opus", "vorbis"],
        OutputContainer::Mov => &["aac", "ac3", "eac3", "mp3", "alac"],
    }
}

fn copies_somewhere(codec: &str) -> bool {
    [
        OutputContainer::Mp4,
        OutputContainer::Mkv,
        OutputContainer::WebM,
        OutputContainer::Mov,
    ]
    .iter()
    .any(|c| contains(copyable_audio(*c), codec))
}

pub fn sample_rates_for(codec: &str) -> Option<&'static [i32]> {
    if is_dolby(codec) {
        Some(&DOLBY_SAMPLE_RATES)
    } else if codec.eq_ignore_ascii_case("libopus") {
        Some(&OPUS_SAMPLE_RATES)
    } else {
        None
    }
}

pub fn aac_ceiling_k(sample_rate: i32, channels: i32) -> Option<i32> {
    if channels > 2 {
        return None;
    }
    AAC_CEILINGS
        .iter()
        .find(|(rate, _, _)| *rate == sample_rate)
        .map(|(_, mono, stereo)| if channels == 1 { *mono } else { *stereo })
}

pub fn audio_request_changes(
    info: &MediaInfo,
    sample_rate: Option<i32>,
    drc_scale: Option<f64>,
) -> bool {
    let Some(codec) = &info.audio_codec else {
        return false;
    };
    if sample_rate.is_none() && drc_scale.is_none() {
        return false;
    }
    let request = StreamRequest {
        audio_sample_rate: sample_rate,
        audio_drc_scale: drc_scale,
        ..StreamRequest::default()
    };
    let mut audio = audio_streams(info).peekable();
    if audio.peek().is_none() {
        return request.reencodes_for(&SourceStream::new(-1, StreamKind::Audio, codec.clone()));
    }
    audio.any(|s| request.reencodes_for(s))
}

fn audio_streams(info: &MediaInfo) -> impl Iterator<Item = &SourceStream> {
    info.streams.iter().filter(|s| s.kind == StreamKind::Audio)
}

pub fn is_mp4_family(container: OutputContainer) -> bool {
    matches!(container, OutputContainer::Mp4 | OutputContainer::Mov)
}

pub fn container_for(request: &StreamRequest, video_codec: Option<&str>) -> OutputContainer {
    if video_codec.is_some_and(is_vp9) {
        OutputContainer::WebM
    } else if request.keeps_all() {
        OutputContainer::Mkv
    } else {
        OutputContainer::Mp4
    }
}

pub fn webm_carries_audio(codec: &str) -> bool {
    contains(&["libopus", "libvorbis"], codec)
        || contains(copyable_audio(OutputContainer::WebM), codec)
}

pub fn container_of(output_path: &str) -> OutputContainer {
    let uzanti = std::path::Path::new(output_path)
        .extension()
        .map(|e| e.to_string_lossy().to_lowercase());
    match uzanti.as_deref() {
        Some("mkv") => OutputContainer::Mkv,
        Some("webm") => OutputContainer::WebM,
        Some("mov") => OutputContainer::Mov,
        _ => OutputContainer::Mp4,
    }
}

pub fn extension_of(container: OutputContainer) -> &'static str {
    match container {
        OutputContainer::Mkv => "mkv",
        OutputContainer::WebM => "webm",
        OutputContainer::Mov => "mov",
        OutputContainer::Mp4 => "mp4",
    }
}

pub fn channel_floor_k(codec: &str, channels: i32) -> i32 {
    match channels {
        5.. => 48,
        4 if codec.eq_ignore_ascii_case("eac3") => 48,
        4 => 40,
        _ => 32,
    }
}

pub fn is_flac(codec: &str) -> bool {
    codec.eq_ignore_ascii_case("flac")
}

pub fn is_dolby(codec: &str) -> bool {
    contains(&["ac3", "eac3"], codec)
}

pub fn flac_ceiling_k(sample_rate: i32, channels: i32) -> i32 {
    (f64::from(known_rate(sample_rate))
        * f64::from(channels.max(1))
        * f64::from(FLAC_BITS_PER_SAMPLE)
        / 1000.0)
        .ceil() as i32
}

fn known_rate(sample_rate: i32) -> i32 {
    if sample_rate > 0 {
        sample_rate
    } else {
        DEFAULT_SAMPLE_RATE
    }
}

pub fn audio_filter(request: &StreamRequest, sample_rate: i32) -> String {
    let mut chain = vec![AUDIO_ALIGNMENT.to_owned()];
    if request.filters_audio() {
        if request.audio_denoise {
            chain.push(NOISE_SUPPRESSION_FILTER.into());
        }
        if let Some(gain) = request.gain() {
            chain.push(format!("volume={}dB", bicim(gain, "0.##")));
        }
        if request.audio_loudnorm {
            let rate = known_rate(request.audio_sample_rate.unwrap_or(sample_rate));
            chain.push(LOUDNORM_FILTER.into());
            chain.push(format!("aresample={rate}"));
        }
    }
    chain.join(",")
}

fn language_codes(tag: &str) -> Option<&'static [&'static str]> {
    LANGUAGE_CODES
        .iter()
        .find(|(kisa, _)| kisa.eq_ignore_ascii_case(tag))
        .map(|(_, codes)| *codes)
}

pub fn language_tag(tag: &str) -> Option<&'static str> {
    language_codes(tag).map(|codes| codes[0]).or_else(|| {
        LANGUAGE_CODES
            .iter()
            .flat_map(|(_, codes)| codes.iter().copied())
            .find(|code| code.eq_ignore_ascii_case(tag))
    })
}

pub fn language_matches(stream_language: Option<&str>, preferred: Option<&str>) -> bool {
    let bos = |m: &&str| !m.trim().is_empty();
    let (Some(language), Some(preferred)) = (stream_language.filter(bos), preferred.filter(bos))
    else {
        return false;
    };
    let primary = preferred.split(['-', '_']).next().unwrap_or(preferred);
    language.eq_ignore_ascii_case(primary)
        || language_codes(primary).is_some_and(|codes| contains(codes, language))
}

pub fn cover_attachment_for(
    container: OutputContainer,
    cover: &SourceStream,
) -> Option<CoverAttachment> {
    if container != OutputContainer::Mkv {
        return None;
    }
    let (extension, mime_type) = match cover.codec.to_lowercase().as_str() {
        "png" => ("png", "image/png"),
        "mjpeg" => ("jpg", "image/jpeg"),
        _ => return None,
    };
    Some(CoverAttachment {
        map: map_of(cover),
        extension,
        mime_type,
        bytes: cover.bytes,
    })
}

pub fn fit_dolby_bitrate_k(codec: &str, requested_k: i32) -> i32 {
    if codec.eq_ignore_ascii_case("eac3") {
        return requested_k;
    }
    AC3_LADDER_K
        .iter()
        .copied()
        .rfind(|step| *step <= requested_k)
        .unwrap_or(AC3_LADDER_K[0])
}

pub fn fallback_audio_codec(container: OutputContainer) -> &'static str {
    if is_mp4_family(container) {
        "aac"
    } else {
        "libopus"
    }
}

pub fn is_text_subtitle(codec: &str) -> bool {
    contains(&TEXT_SUBTITLES, codec)
}

pub fn is_image_subtitle(codec: &str) -> bool {
    contains(&IMAGE_SUBTITLES, codec)
}

pub fn primary_audio<'a>(
    info: &'a MediaInfo,
    preferred_language: Option<&str>,
) -> Option<&'a SourceStream> {
    let in_language = || {
        audio_streams(info).filter(|s| language_matches(s.language.as_deref(), preferred_language))
    };
    in_language()
        .find(|s| s.is_default)
        .or_else(|| in_language().next())
        .or_else(|| audio_streams(info).find(|s| s.is_default))
        .or_else(|| audio_streams(info).next())
}

fn map_of(stream: &SourceStream) -> String {
    format!("0:{}", stream.index)
}

#[derive(Debug, Clone, Copy)]
pub struct AudioChoice<'a> {
    pub bitrate_k: i32,
    pub channels: Option<i32>,
    pub codec: Option<&'a str>,
    pub allow_passthrough: bool,
    pub preserve_source_channels: bool,
}

struct AudioContext<'a> {
    request: &'a StreamRequest,
    container: OutputContainer,
    choice: AudioChoice<'a>,
    inventory: bool,
    budget_k: f64,
    passed_k: f64,
}

impl AudioContext<'_> {
    fn track(
        &mut self,
        source: &SourceStream,
        asked: &str,
        notes: &mut Vec<StreamNote>,
    ) -> AudioTrack {
        let request = self.request;
        let container = self.container;
        let external = source.index == EXTERNAL_AUDIO_INDEX;
        let asked = if external && asked == "copy" {
            fallback_audio_codec(container)
        } else {
            asked
        };
        let source_k = source.bitrate_bps as f64 / 1000.0;
        let mut track = AudioTrack {
            map: if external {
                EXTERNAL_AUDIO_MAP.into()
            } else if source.index < 0 {
                "0:a:0?".into()
            } else {
                map_of(source)
            },
            action: TrackAction::Copy,
            codec: "copy".into(),
            bitrate_k: self.choice.bitrate_k,
            channels: None,
            language: source.language.clone(),
            title: source.title.clone(),
            filter: None,
            sample_rate: None,
            drc_scale: None,
            input_path: None,
        };
        let encoded = |track: AudioTrack| AudioTrack {
            action: TrackAction::Encode,
            filter: request
                .filters_audio()
                .then(|| audio_filter(request, source.sample_rate)),
            sample_rate: request.audio_sample_rate,
            drc_scale: request.audio_drc_scale.filter(|_| is_dolby(&source.codec)),
            ..track
        };
        if asked == "copy" {
            if container == OutputContainer::WebM && !webm_carries_audio(&source.codec) {
                notes.push(StreamNote::WebmAudioOpus);
                track.codec = "libopus".into();
                track.channels = self.choice.channels;
                return encoded(track);
            }
            if source_k > 0.0 {
                track.bitrate_k = yuvarla(source_k, 0) as i32;
            }
            if request.filters_audio() {
                notes.push(StreamNote::AudioFilterSkippedOnCopy);
            }
            return track;
        }
        let allow = self.choice.allow_passthrough;
        let lossless = contains(&NEVER_PASSED_THROUGH, &source.codec);
        if lossless && allow {
            notes.push(StreamNote::LosslessAudioNotPassedThrough);
        }
        let fits = contains(copyable_audio(container), &source.codec);
        if allow
            && !request.filters_audio()
            && !request.reencodes_for(source)
            && self.inventory
            && !lossless
            && fits
            && source_k > 0.0
            && source_k <= f64::from(self.choice.bitrate_k)
            && self.passed_k + source_k <= self.budget_k
        {
            self.passed_k += source_k;
            track.bitrate_k = yuvarla(source_k, 0) as i32;
            notes.push(StreamNote::AudioPassthrough);
            return track;
        }
        if allow && self.inventory && !lossless && !fits && copies_somewhere(&source.codec) {
            notes.push(StreamNote::AudioCodecNotInContainer);
        }
        let mut channels = self.choice.channels;
        if channels.is_none() && source.channels > 2 {
            if self.choice.preserve_source_channels {
                channels = Some(source.channels);
            } else {
                channels = Some(2);
                notes.push(StreamNote::AudioDownmixedToStereo);
            }
        }
        let wide = channels.unwrap_or(if source.channels > 0 {
            source.channels
        } else {
            2
        });
        let mut codec = asked.to_owned();
        let mut track_k = self.choice.bitrate_k;
        let carried = contains(copyable_audio(container), &codec);
        if is_dolby(&codec) {
            if !carried {
                codec = fallback_audio_codec(container).into();
                notes.push(StreamNote::DolbyCodecNotInContainer);
            } else if track_k < channel_floor_k(&codec, wide) {
                codec = fallback_audio_codec(container).into();
                notes.push(StreamNote::DolbyCodecBelowChannelFloor);
            } else {
                track_k = fit_dolby_bitrate_k(&codec, track_k);
            }
        } else if is_flac(&codec) {
            let ceiling = flac_ceiling_k(
                request.audio_sample_rate.unwrap_or(source.sample_rate),
                wide,
            );
            if !carried || self.passed_k + f64::from(ceiling) > self.budget_k {
                codec = fallback_audio_codec(container).into();
                notes.push(StreamNote::FlacFellBack);
            } else {
                self.passed_k += f64::from(ceiling);
                track_k = ceiling;
            }
        } else if container == OutputContainer::WebM && !webm_carries_audio(&codec) {
            codec = "libopus".into();
            notes.push(StreamNote::WebmAudioOpus);
        } else if !is_mp4_family(container) && codec == "aac" && !request.explicit_audio_codec {
            codec = "libopus".into();
        }
        if codec == "aac" {
            if let Some(ceiling) = request
                .audio_sample_rate
                .and_then(|rate| aac_ceiling_k(rate, wide))
            {
                track_k = track_k.min(ceiling);
            }
        }
        track.codec = codec;
        track.bitrate_k = track_k;
        track.channels = channels;
        track.input_path = request
            .external_audio
            .as_ref()
            .filter(|_| external)
            .map(|e| e.path.clone());
        encoded(track)
    }
}

pub fn decide(
    info: &MediaInfo,
    request: &StreamRequest,
    container: OutputContainer,
    choice: AudioChoice<'_>,
    target_mb: f64,
) -> StreamPlan {
    let mut notes = Vec::new();
    let duration = info.duration_seconds.max(0.1);
    let inventory = !info.streams.is_empty();
    if request.keep_all_tracks && request.platform_delivery {
        notes.push(StreamNote::KeepAllTracksOverriddenByPlatform);
    }
    let keep_all = request.keeps_all() && !is_mp4_family(container);
    let video_map = info
        .streams
        .iter()
        .find(|s| s.kind == StreamKind::Video && !s.is_attached_picture)
        .map_or_else(|| "0:v:0".to_owned(), map_of);

    let mut audio = Vec::new();
    let external = request.external_audio.as_ref();
    let own_audio = info.has_audio() || !inventory;
    if let Some(codec) = choice
        .codec
        .filter(|_| choice.bitrate_k > 0 && (own_audio || external.is_some()))
    {
        let keep_source = own_audio && external.is_none_or(|e| !e.replace);
        let mut sources: Vec<SourceStream> = if !keep_source {
            Vec::new()
        } else if !inventory {
            vec![SourceStream {
                channels: info.audio_channels,
                bitrate_bps: info.audio_bitrate_bps,
                ..SourceStream::new(
                    -1,
                    StreamKind::Audio,
                    info.audio_codec.clone().unwrap_or_default(),
                )
            }]
        } else if keep_all {
            audio_streams(info).cloned().collect()
        } else {
            primary_audio(info, request.preferred_language.as_deref())
                .cloned()
                .into_iter()
                .collect()
        };
        if let Some(external) = external {
            sources.push(SourceStream {
                language: external.language.clone(),
                ..SourceStream::new(EXTERNAL_AUDIO_INDEX, StreamKind::Audio, "")
            });
        }
        if keep_source && !keep_all && inventory && audio_streams(info).count() > 1 {
            notes.push(if request.keeps_all() {
                StreamNote::ExtraAudioDroppedByContainer
            } else {
                StreamNote::ExtraAudioDropped
            });
        }
        let mut context = AudioContext {
            request,
            container,
            choice,
            inventory,
            budget_k: if target_mb > 0.0 {
                target_mb * PASSTHROUGH_TARGET_SHARE * MEGABAYT_KBIT / duration
            } else {
                0.0
            },
            passed_k: 0.0,
        };
        for source in &sources {
            audio.push(context.track(source, codec, &mut notes));
        }
    }

    let extra_inputs = audio.iter().filter(|t| t.input_path.is_some()).count();
    let audio_language = audio.first().and_then(|t| t.language.clone());
    let subtitles = subtitle_tracks(
        info,
        request,
        container,
        extra_inputs,
        &mut notes,
        audio_language.as_deref(),
        None,
    );

    let mut cover_map = None;
    let mut cover_bytes = 0;
    if container == OutputContainer::Mp4 && !request.platform_delivery {
        if let Some(cover) = info
            .streams
            .iter()
            .find(|s| s.is_attached_picture && contains(&COVER_CODECS, &s.codec))
        {
            cover_map = Some(map_of(cover));
            cover_bytes = cover.bytes;
        }
    }
    let mut cover_attachment = None;
    if cover_map.is_none() && container != OutputContainer::WebM && !request.platform_delivery {
        if let Some(picture) = info.streams.iter().find(|s| s.is_attached_picture) {
            cover_attachment = cover_attachment_for(container, picture);
            match &cover_attachment {
                None => notes.push(StreamNote::CoverDropped),
                Some(c) => cover_bytes = c.bytes,
            }
        }
    }
    if container == OutputContainer::WebM
        && !request.platform_delivery
        && info
            .streams
            .iter()
            .any(|s| s.is_attached_picture || s.kind == StreamKind::Attachment)
    {
        notes.push(StreamNote::WebmStreamDropped);
    }
    let mut attachments = Vec::new();
    let mut attachment_bytes = 0;
    if keep_all && container == OutputContainer::Mkv {
        for source in info
            .streams
            .iter()
            .filter(|s| s.kind == StreamKind::Attachment)
        {
            attachments.push(map_of(source));
            attachment_bytes += source.bytes;
        }
    }
    let subtitle_bytes: i64 = subtitles.iter().map(|t| t.bytes).sum();
    let side_k = audio.iter().map(|t| f64::from(t.bitrate_k)).sum::<f64>()
        + (subtitle_bytes + attachment_bytes + cover_bytes) as f64 * 8.0 / 1000.0 / duration;
    let mut tekil: Vec<StreamNote> = Vec::new();
    for note in notes {
        if !tekil.contains(&note) {
            tekil.push(note);
        }
    }
    StreamPlan {
        container,
        video_map,
        audio,
        subtitles,
        attachments,
        notes: tekil,
        side_k,
        request: request.clone(),
        cover_map,
        cover_attachment,
    }
}

pub fn subtitle_tracks(
    info: &MediaInfo,
    request: &StreamRequest,
    container: OutputContainer,
    extra_inputs_before: usize,
    notes: &mut Vec<StreamNote>,
    audio_language: Option<&str>,
    only: Option<&[i32]>,
) -> Vec<SubtitleTrack> {
    let mut subtitles: Vec<SubtitleTrack> = Vec::new();
    let mut chosen = false;
    let sources = info
        .streams
        .iter()
        .filter(|s| s.kind == StreamKind::Subtitle);
    for (ordinal, source) in (0i32..).zip(sources) {
        if request.burned_subtitle == Some(ordinal)
            || only.is_some_and(|o| !o.contains(&ordinal))
            || !request.subtitle_languages.is_empty()
                && !request
                    .subtitle_languages
                    .iter()
                    .any(|l| language_matches(source.language.as_deref(), Some(l)))
            || request.first_subtitle_only && chosen
        {
            continue;
        }
        chosen = true;
        if request.platform_delivery {
            notes.push(StreamNote::SubtitleDroppedForPlatform);
            continue;
        }
        let text = is_text_subtitle(&source.codec);
        let image = is_image_subtitle(&source.codec);
        let mov = source.codec.eq_ignore_ascii_case("mov_text");
        match container {
            OutputContainer::Mp4 | OutputContainer::Mov => {
                if text {
                    subtitles.push(SubtitleTrack::from_source(source, "mov_text", false));
                    if !mov {
                        notes.push(StreamNote::TextSubtitleConverted);
                    }
                } else if image {
                    notes.push(if request.keeps_all() {
                        StreamNote::ImageSubtitleDroppedByContainer
                    } else {
                        StreamNote::ImageSubtitleDropped
                    });
                }
            }
            OutputContainer::WebM if text => {
                subtitles.push(SubtitleTrack::from_source(source, "webvtt", false));
            }
            OutputContainer::WebM => notes.push(StreamNote::WebmStreamDropped),
            OutputContainer::Mkv if text => {
                let codec = if mov { "srt" } else { "copy" };
                subtitles.push(SubtitleTrack::from_source(source, codec, false));
                if mov {
                    notes.push(StreamNote::TextSubtitleConverted);
                }
            }
            OutputContainer::Mkv if image => {
                subtitles.push(SubtitleTrack::from_source(source, "copy", true));
            }
            OutputContainer::Mkv => {}
        }
    }
    for external in &request.external_subtitles {
        if request.platform_delivery {
            notes.push(StreamNote::SubtitleDroppedForPlatform);
            continue;
        }
        let codec = match container {
            OutputContainer::Mp4 | OutputContainer::Mov => "mov_text",
            OutputContainer::WebM => "webvtt",
            OutputContainer::Mkv => "copy",
        };
        let input =
            subtitles.iter().filter(|t| t.input_path.is_some()).count() + 1 + extra_inputs_before;
        subtitles.push(SubtitleTrack {
            map: format!("{input}:0"),
            codec: codec.into(),
            image: false,
            language: external.language.clone(),
            bytes: external.bytes,
            title: None,
            is_default: false,
            is_forced: false,
            input_path: Some(external.path.clone()),
        });
    }
    default_forced(
        &mut subtitles,
        request.preferred_language.as_deref(),
        audio_language,
    );
    subtitles
}

pub fn default_forced(
    subtitles: &mut [SubtitleTrack],
    preferred_language: Option<&str>,
    audio_language: Option<&str>,
) {
    if subtitles.iter().any(|t| t.is_default) {
        return;
    }
    let bul = |uygun: &dyn Fn(&SubtitleTrack) -> bool| {
        subtitles.iter().position(|t| t.is_forced && uygun(t))
    };
    let pick = bul(&|t| language_matches(t.language.as_deref(), preferred_language))
        .or_else(|| {
            let audio = audio_language?;
            bul(&|t| {
                t.language
                    .as_deref()
                    .is_some_and(|l| l.eq_ignore_ascii_case(audio))
            })
        })
        .or_else(|| bul(&|_| true));
    if let Some(i) = pick {
        subtitles[i].is_default = true;
    }
}

pub fn for_output(info: &MediaInfo, plan: &EncodePlan, output_path: &str) -> StreamPlan {
    let container = container_of(output_path);
    if let Some(streams) = plan.streams.as_ref().filter(|s| s.container == container) {
        return streams.clone();
    }
    let varsayilan = StreamRequest::default();
    let planned = plan.streams.is_some();
    let request = plan.streams.as_ref().map_or(&varsayilan, |s| &s.request);
    let mut codec = plan.audio_codec.as_deref();
    if planned && matches!(codec, Some("copy" | "libopus")) {
        codec = Some("aac");
    }
    decide(
        info,
        request,
        container,
        AudioChoice {
            bitrate_k: plan.audio_bitrate_k,
            channels: plan.audio_channels,
            codec,
            allow_passthrough: planned,
            preserve_source_channels: false,
        },
        plan.effective_target_mb.unwrap_or(0.0),
    )
}
