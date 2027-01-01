use std::path::{Path, PathBuf, absolute};
use std::time::Duration;

use serde_json::{Value, json};

use crate::text::pick;
use vidshrink_core::engine::gif;
use vidshrink_core::naming::{self, NameDate};
use vidshrink_core::sayi::yuvarla;
use vidshrink_recorder::arguments::{
    self, DEFAULT_WEBCAM_WIDTH, OPUS_AUDIO_CODEC, audio_codecs_for, container_of, extension,
};
use vidshrink_recorder::audio::{
    self, AudioCaptureDevice, AudioCaptureSelection, AudioFilterOptions, AudioSourceRole,
    AudioTrackLayout, ordinal_ignore_case,
};
use vidshrink_recorder::auto_plan::{
    self, GDIGRAB_MAX_FPS, RecorderBudget, RecorderBudgetVerdict, RecorderMachine,
};
use vidshrink_recorder::geometry::{MAX_WEBCAM_SIZE, MIN_WEBCAM_SIZE};
use vidshrink_recorder::{
    CameraMode, DEFAULT_AUDIO_CODEC, DEFAULT_FPS, DEFAULT_KEYFRAME_SECONDS, DEFAULT_PIXEL_FORMAT,
    DEFAULT_PRESET, DEFAULT_QUALITY, DEFAULT_VIDEO_CODEC, HostPlatform, RecorderContainer,
    RecorderFrameRateMode, RecorderRateControl, RecorderRegion, RecorderRequest, RecorderScale,
    RecorderSplit, RecorderTargetKind, RecorderWebcam, TICKS_PER_SECOND, WebcamBackground,
    WebcamCorner, WebcamPlacement, WebcamShape, app_audio,
};

use crate::{convert, exit};

pub const SETTINGS_FILE: &str = "recorder-settings.json";
const MAX_SECONDS: f64 = 24.0 * 3600.0;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct CliRecordRequest {
    pub seconds: Option<f64>,
    pub output: Option<PathBuf>,
    pub settings: Option<PathBuf>,
    pub json: bool,
}

pub fn parse(args: &[String]) -> Result<CliRecordRequest, String> {
    let mut args = args.iter();
    let mut request = CliRecordRequest::default();
    while let Some(arg) = args.next() {
        let mut value = || {
            args.next()
                .ok_or_else(|| say!("{arg} bir değer bekliyor", "{arg} needs a value"))
        };
        match arg.as_str() {
            "--sure" | "--duration" => {
                let v = value()?;
                let seconds = convert::clock(v)
                    .filter(|s| *s > 0.0 && *s <= MAX_SECONDS)
                    .ok_or_else(|| {
                        say!("geçersiz kayıt süresi: {v}; saniye ya da saat yazımı verin (90, 1:30), en çok 24 saat", "invalid recording duration: {v}; use seconds or clock time (90, 1:30), at most 24 hours"
                        )
                    })?;
                request.seconds = Some(seconds);
            }
            "--cikti" | "--output" | "-o" => {
                let v = value()?;
                if container_of(v).is_none() {
                    return Err(say!(
                        "kayıt dosyasının uzantısı .mp4, .mkv, .mov ya da .gif olmalı: {v}",
                        "the recording file extension must be .mp4, .mkv, .mov or .gif: {v}"
                    ));
                }
                request.output = Some(v.into());
            }
            "--ayarlar" | "--settings" => request.settings = Some(value()?.into()),
            "--json" => request.json = true,
            other if other.starts_with('-') && other.len() > 1 => {
                return Err(say!(
                    "bilinmeyen seçenek: {other}",
                    "unknown option: {other}"
                ));
            }
            other => {
                return Err(say!(
                    "kaydet girdi dosyası almaz: {other}",
                    "record takes no input file: {other}"
                ));
            }
        }
    }
    Ok(request)
}

#[derive(Debug, Clone)]
pub struct RecordSettings {
    pub output_folder: Option<String>,
    pub manual: bool,
    pub target_seconds: Option<i32>,
    pub target_megabytes: Option<f64>,
    pub fps: i32,
    pub codec: String,
    pub preset: String,
    pub quality: f64,
    pub show_cursor: bool,
    pub show_clicks: bool,
    pub target: RecorderTargetKind,
    pub window_title: Option<String>,
    pub name_pattern: Option<String>,
    pub region: RecorderRegion,
    pub microphone: Option<String>,
    pub system_audio: Option<String>,
    pub webcam: Option<String>,
    pub webcam_shape: WebcamShape,
    pub webcam_mirror: bool,
    pub webcam_placement: WebcamPlacement,
    pub webcam_background: WebcamBackground,
    pub device: Option<String>,
    pub device_mode: Option<CameraMode>,
    pub container: RecorderContainer,
    pub screen_index: i32,
    pub scale: Option<RecorderScale>,
    pub keyframe_seconds: i32,
    pub profile: Option<String>,
    pub tune: Option<String>,
    pub rate_control: RecorderRateControl,
    pub frame_rate_mode: RecorderFrameRateMode,
    pub bitrate_kbps: i32,
    pub max_bitrate_kbps: i32,
    pub buffer_kbits: i32,
    pub pixel_format: String,
    pub color_space: Option<String>,
    pub color_range: Option<String>,
    pub hdr_to_sdr: bool,
    pub max_duration_seconds: f64,
    pub split_seconds: f64,
    pub split_megabytes: f64,
    pub audio_layout: AudioTrackLayout,
    pub audio_filters: AudioFilterOptions,
    pub audio_codec: &'static str,
    pub privacy_masks: Vec<RecorderRegion>,
}

impl Default for RecordSettings {
    fn default() -> Self {
        Self {
            output_folder: None,
            manual: false,
            target_seconds: None,
            target_megabytes: None,
            fps: DEFAULT_FPS,
            codec: DEFAULT_VIDEO_CODEC.into(),
            preset: DEFAULT_PRESET.into(),
            quality: DEFAULT_QUALITY,
            show_cursor: true,
            show_clicks: false,
            target: RecorderTargetKind::Screen,
            window_title: None,
            name_pattern: None,
            region: RecorderRegion {
                x: 0,
                y: 0,
                width: 1280,
                height: 720,
            },
            microphone: None,
            system_audio: None,
            webcam: None,
            webcam_shape: WebcamShape::Rectangle,
            webcam_mirror: false,
            webcam_placement: WebcamPlacement {
                x: 1.0,
                y: 1.0,
                size: 0.2,
            },
            webcam_background: WebcamBackground::Keep,
            device: None,
            device_mode: None,
            container: RecorderContainer::Mp4,
            screen_index: 0,
            scale: None,
            keyframe_seconds: DEFAULT_KEYFRAME_SECONDS,
            profile: None,
            tune: None,
            rate_control: RecorderRateControl::Quality,
            frame_rate_mode: RecorderFrameRateMode::Auto,
            bitrate_kbps: 0,
            max_bitrate_kbps: 0,
            buffer_kbits: 0,
            pixel_format: DEFAULT_PIXEL_FORMAT.into(),
            color_space: None,
            color_range: None,
            hdr_to_sdr: true,
            max_duration_seconds: 0.0,
            split_seconds: 0.0,
            split_megabytes: 0.0,
            audio_layout: AudioTrackLayout::MixedSingleTrack,
            audio_filters: AudioFilterOptions::default(),
            audio_codec: DEFAULT_AUDIO_CODEC,
            privacy_masks: Vec::new(),
        }
    }
}

struct WrongType;

struct Fields<'a>(&'a Value);

impl Fields<'_> {
    fn read<T>(
        &self,
        key: &str,
        convert: impl FnOnce(&Value) -> Option<T>,
    ) -> Result<Option<T>, WrongType> {
        match self.0.get(key) {
            None | Some(Value::Null) => Ok(None),
            Some(value) => convert(value).map(Some).ok_or(WrongType),
        }
    }

    fn text(&self, key: &str) -> Result<Option<String>, WrongType> {
        self.read(key, |v| v.as_str().map(str::to_owned))
    }

    fn filled(&self, key: &str) -> Result<Option<String>, WrongType> {
        Ok(self.text(key)?.filter(|t| !t.trim().is_empty()))
    }

    fn flag(&self, key: &str, default: bool) -> Result<bool, WrongType> {
        Ok(self.read(key, Value::as_bool)?.unwrap_or(default))
    }

    fn whole(&self, key: &str) -> Result<Option<i32>, WrongType> {
        self.read(key, |v| v.as_i64().and_then(|n| n.try_into().ok()))
    }

    fn real(&self, key: &str) -> Result<Option<f64>, WrongType> {
        self.read(key, Value::as_f64)
    }

    fn pick<T: Copy>(&self, key: &str, choices: &[(&str, T)]) -> Result<Option<T>, WrongType> {
        let name = self.text(key)?.unwrap_or_default();
        Ok(choices
            .iter()
            .find(|(known, _)| known.eq_ignore_ascii_case(name.trim()))
            .map(|(_, value)| *value))
    }
}

const CONTAINERS: [(&str, RecorderContainer); 4] = [
    ("Mp4", RecorderContainer::Mp4),
    ("Mkv", RecorderContainer::Mkv),
    ("Mov", RecorderContainer::Mov),
    ("Gif", RecorderContainer::Gif),
];

fn camera_mode(text: &str) -> Option<CameraMode> {
    let whole = |t: &str| -> Option<i32> {
        (!t.is_empty() && t.bytes().all(|b| b.is_ascii_digit()))
            .then(|| t.parse().ok())
            .flatten()
    };
    let (size, fps) = text.split_once('@')?;
    let (width, height) = size.split_once('x')?;
    let mode = CameraMode {
        width: whole(width)?,
        height: whole(height)?,
        fps: fps.parse().ok()?,
    };
    mode.is_valid().then_some(mode)
}

fn container(fields: &Fields<'_>) -> Result<RecorderContainer, WrongType> {
    if let Some(format) = fields.pick("containerFormat", &CONTAINERS)? {
        return Ok(format);
    }
    if let Some(choice) = fields.pick("containerChoice", &CONTAINERS)? {
        return Ok(match choice {
            RecorderContainer::Mkv => RecorderContainer::Mp4,
            other => other,
        });
    }
    Ok(fields.pick("container", &CONTAINERS)?.unwrap_or_default())
}

fn placement(fields: &Fields<'_>) -> Result<WebcamPlacement, WrongType> {
    let corner = fields.pick(
        "webcamCorner",
        &[
            ("BottomRight", (1.0, 1.0)),
            ("BottomLeft", (0.0, 1.0)),
            ("TopRight", (1.0, 0.0)),
            ("TopLeft", (0.0, 0.0)),
        ],
    )?;
    let (x, y) = corner.unwrap_or((1.0, 1.0));
    let share = |v: &f64| (0.0..=1.0).contains(v);
    Ok(WebcamPlacement {
        x: fields.real("webcamX")?.filter(share).unwrap_or(x),
        y: fields.real("webcamY")?.filter(share).unwrap_or(y),
        size: fields
            .real("webcamSize")?
            .filter(|v| (MIN_WEBCAM_SIZE..=MAX_WEBCAM_SIZE).contains(v))
            .unwrap_or(0.2),
    })
}

fn masks(root: &Value) -> Result<Vec<RecorderRegion>, WrongType> {
    let mut masks = Vec::new();
    for item in root["privacyMasks"].as_array().into_iter().flatten() {
        if !item.is_object() {
            continue;
        }
        let mask = Fields(item);
        if let (Some(x), Some(y), Some(width), Some(height)) = (
            mask.whole("x")?,
            mask.whole("y")?,
            mask.whole("width")?.filter(|v| *v > 0),
            mask.whole("height")?.filter(|v| *v > 0),
        ) {
            masks.push(RecorderRegion {
                x,
                y,
                width,
                height,
            });
        }
    }
    Ok(masks)
}

fn read_settings(root: &Value) -> Result<RecordSettings, WrongType> {
    let base = RecordSettings::default();
    let f = Fields(root);
    let positive = |v: &i32| *v > 0;
    let width = f.whole("scaleWidth")?.unwrap_or(0);
    let height = f.whole("scaleHeight")?.unwrap_or(0);
    Ok(RecordSettings {
        output_folder: f.filled("outputFolder")?,
        manual: match f.read("manualMode", Value::as_bool)? {
            Some(manual) => manual,
            None => !f.flag("autoMode", true)?,
        },
        target_seconds: f.whole("targetSeconds")?.filter(positive),
        target_megabytes: f.real("targetMegabytes")?.filter(|v| *v > 0.0),
        fps: f.whole("fps")?.filter(positive).unwrap_or(base.fps),
        codec: f
            .text("codec")?
            .filter(|t| !t.is_empty())
            .unwrap_or(base.codec),
        preset: f
            .text("preset")?
            .filter(|t| !t.is_empty())
            .unwrap_or(base.preset),
        quality: f.real("quality")?.unwrap_or(base.quality),
        show_cursor: f.flag("showCursor", true)?,
        show_clicks: f.flag("showClicks", false)?,
        target: f
            .pick(
                "target",
                &[
                    ("Screen", RecorderTargetKind::Screen),
                    ("Window", RecorderTargetKind::Window),
                    ("Region", RecorderTargetKind::Region),
                    ("AudioOnly", RecorderTargetKind::AudioOnly),
                    ("Device", RecorderTargetKind::Device),
                ],
            )?
            .unwrap_or_default(),
        window_title: f.filled("windowTitle")?,
        name_pattern: f
            .text("namePattern")?
            .filter(|p| naming::RECORDING.check(p).is_ok()),
        region: RecorderRegion {
            x: f.whole("regionX")?.unwrap_or(0),
            y: f.whole("regionY")?.unwrap_or(0),
            width: f
                .whole("regionWidth")?
                .filter(positive)
                .unwrap_or(base.region.width),
            height: f
                .whole("regionHeight")?
                .filter(positive)
                .unwrap_or(base.region.height),
        },
        microphone: f.text("microphoneName")?.filter(|t| !t.is_empty()),
        system_audio: f.text("systemAudioName")?.filter(|t| !t.is_empty()),
        webcam: f.text("webcamName")?.filter(|t| !t.is_empty()),
        webcam_shape: f
            .pick(
                "webcamShape",
                &[
                    ("Rectangle", WebcamShape::Rectangle),
                    ("Rounded", WebcamShape::Rounded),
                    ("Circle", WebcamShape::Circle),
                ],
            )?
            .unwrap_or_default(),
        webcam_mirror: f.flag("webcamMirror", false)?,
        webcam_placement: placement(&f)?,
        webcam_background: f
            .pick(
                "webcamBackground",
                &[
                    ("Keep", WebcamBackground::Keep),
                    ("Static", WebcamBackground::Static),
                    ("Green", WebcamBackground::Green),
                ],
            )?
            .unwrap_or_default(),
        device: f.text("deviceName")?,
        device_mode: f.text("deviceMode")?.as_deref().and_then(camera_mode),
        container: container(&f)?,
        screen_index: f.whole("screenIndex")?.unwrap_or(0),
        scale: (width > 0 && height > 0).then_some(RecorderScale { width, height }),
        keyframe_seconds: f
            .whole("keyframeSeconds")?
            .unwrap_or(DEFAULT_KEYFRAME_SECONDS),
        profile: f.filled("profile")?,
        tune: f.filled("tune")?,
        rate_control: f
            .pick(
                "rateControl",
                &[
                    ("Quality", RecorderRateControl::Quality),
                    ("Bitrate", RecorderRateControl::Bitrate),
                ],
            )?
            .unwrap_or_default(),
        frame_rate_mode: f
            .pick(
                "frameRateMode",
                &[
                    ("Auto", RecorderFrameRateMode::Auto),
                    ("Constant", RecorderFrameRateMode::Constant),
                    ("Variable", RecorderFrameRateMode::Variable),
                ],
            )?
            .unwrap_or_default(),
        bitrate_kbps: f.whole("bitrateKbps")?.unwrap_or(0),
        max_bitrate_kbps: f.whole("maxBitrateKbps")?.unwrap_or(0),
        buffer_kbits: f.whole("bufferKbits")?.unwrap_or(0),
        pixel_format: f
            .text("pixelFormat")?
            .filter(|t| !t.is_empty())
            .map_or(base.pixel_format, |t| {
                arguments::stored_pixel_format(Some(&t)).into()
            }),
        color_space: f.filled("colorSpace")?,
        color_range: f.filled("colorRange")?,
        hdr_to_sdr: root.get("hdrToSdrDefaultOn").is_none_or(Value::is_null)
            || f.flag("hdrToSdr", true)?,
        max_duration_seconds: f.real("maxDurationSeconds")?.unwrap_or(0.0),
        split_seconds: f.real("splitSeconds")?.unwrap_or(0.0),
        split_megabytes: f.real("splitMegabytes")?.unwrap_or(0.0),
        audio_layout: f
            .pick(
                "audioLayout",
                &[
                    ("MixedSingleTrack", AudioTrackLayout::MixedSingleTrack),
                    ("SeparateTracks", AudioTrackLayout::SeparateTracks),
                ],
            )?
            .unwrap_or_default(),
        audio_filters: AudioFilterOptions {
            gain_db: f.real("audioGainDb")?.unwrap_or(0.0),
            noise_gate: f.flag("audioNoiseGate", false)?,
            noise_suppression: f.flag("audioNoiseSuppression", false)?,
            compressor: f.flag("audioCompressor", false)?,
            limiter: f.flag("audioLimiter", false)?,
            push_to_talk: false,
        },
        audio_codec: match f.text("audioCodec")?.as_deref() {
            Some(OPUS_AUDIO_CODEC) => OPUS_AUDIO_CODEC,
            _ => DEFAULT_AUDIO_CODEC,
        },
        privacy_masks: masks(root)?,
    })
}

impl RecordSettings {
    pub fn from_json(text: &str) -> Self {
        serde_json::from_str::<Value>(text.trim_start_matches('\u{feff}'))
            .ok()
            .filter(Value::is_object)
            .and_then(|root| read_settings(&root).ok())
            .unwrap_or_default()
    }

    pub fn load(file: Option<&Path>) -> Self {
        file.and_then(|f| std::fs::read_to_string(f).ok())
            .map_or_else(Self::default, |text| Self::from_json(&text))
    }

    pub fn needs_devices(&self) -> bool {
        self.microphone.is_some() || self.system_audio.is_some() || self.webcam.is_some()
    }

    fn output_path(
        &self,
        container: RecorderContainer,
        machine: &RecordMachine,
        date: NameDate,
    ) -> PathBuf {
        let folder = match (&self.output_folder, &machine.videos) {
            (Some(folder), _) => PathBuf::from(folder),
            (None, Some(videos)) => videos.join("VidShrink"),
            (None, None) => PathBuf::new(),
        };
        let window = (self.target == RecorderTargetKind::Window)
            .then_some(self.window_title.as_deref())
            .flatten();
        let name = naming::recording(
            self.name_pattern.as_deref().unwrap_or_default(),
            &format!(".{}", extension(container)),
            date,
            window,
            |name| folder.join(name).exists(),
        );
        folder.join(name)
    }
}

#[derive(Debug, Clone)]
pub struct RecordMachine {
    pub platform: HostPlatform,
    pub audio: Vec<AudioCaptureDevice>,
    pub cameras: Vec<String>,
    pub encoders: Vec<String>,
    pub cores: i32,
    pub videos: Option<PathBuf>,
}

#[derive(Debug, Clone)]
pub struct RecordPlan {
    pub request: RecorderRequest,
    pub output: PathBuf,
    pub notes: Vec<String>,
}

fn ticks(seconds: f64) -> i64 {
    yuvarla(seconds * TICKS_PER_SECOND as f64, 0) as i64
}

fn missing(name: &str) -> String {
    say!(
        "kayıtlı cihaz bulunamadı, onsuz kaydediliyor: {name}",
        "a saved device was not found, recording without it: {name}"
    )
}

fn device(
    role: AudioSourceRole,
    name: Option<&str>,
    machine: &RecordMachine,
    notes: &mut Vec<String>,
) -> Option<AudioCaptureDevice> {
    let name = name?;
    let found = machine
        .audio
        .iter()
        .find(|d| {
            d.role == role
                && d.name != app_audio::PLACEHOLDER_NAME
                && ordinal_ignore_case(&d.name, name)
        })
        .cloned();
    if found.is_none() {
        notes.push(missing(name));
    }
    found
}

fn automatic(
    request: RecorderRequest,
    saved: &RecordSettings,
    machine: &RecordMachine,
    audio_tracks: i32,
) -> RecorderRequest {
    let (width, height) = request.region.map_or((0, 0), |r| (r.width, r.height));
    let candidates = auto_plan::candidates(&RecorderMachine {
        capture_width: width,
        capture_height: height,
        refresh_hz: 0.0,
        cpu_cores: machine.cores,
        working_encoders: machine.encoders.clone(),
        max_capture_fps: if machine.platform == HostPlatform::Windows {
            GDIGRAB_MAX_FPS
        } else {
            0
        },
    });
    let mut request = match candidates.first() {
        Some(best) => auto_plan::apply(request, best),
        None => request,
    };
    let gif = saved.container == RecorderContainer::Gif;
    request.container = saved.container;
    if gif {
        request.fps = request.fps.min(gif::MAX_FPS);
    }
    let cap = saved.target_megabytes.filter(|_| !gif);
    let limit = saved.target_seconds.map(|s| ticks(f64::from(s)));
    let budget = RecorderBudget::from(saved.target_megabytes, saved.target_seconds, audio_tracks);
    match budget.verdict {
        RecorderBudgetVerdict::Usable => {
            request = auto_plan::apply_budget(request, budget);
            request.max_duration_ticks = limit;
            request.max_megabytes = cap;
        }
        RecorderBudgetVerdict::NotRequested => {
            request.max_duration_ticks = limit.or(request.max_duration_ticks);
            request.max_megabytes = cap.or(request.max_megabytes);
        }
        _ => {}
    }
    request
}

fn fit_to_codec(request: &mut RecorderRequest) {
    let has = |values: &[&str], value: &str| values.iter().any(|v| v.eq_ignore_ascii_case(value));
    let codec = request.video_codec.clone();
    request
        .profile
        .take_if(|p| !has(arguments::profiles_for(&codec), p));
    request
        .tune
        .take_if(|t| !has(arguments::tunes_for(&codec), t));
    let formats = arguments::pixel_formats_for(&codec);
    if let Some(first) = formats.first()
        && !has(formats, &request.pixel_format)
    {
        request.pixel_format = if has(formats, DEFAULT_PIXEL_FORMAT) {
            DEFAULT_PIXEL_FORMAT.into()
        } else {
            (*first).into()
        };
    }
}

pub fn plan(
    cli: &CliRecordRequest,
    saved: &RecordSettings,
    machine: &RecordMachine,
    date: NameDate,
) -> Result<RecordPlan, String> {
    let windows = machine.platform == HostPlatform::Windows;
    if saved.target == RecorderTargetKind::Window && !windows {
        return Err(
            pick("pencere hedefi yalnız Windows'ta kaydedilir; kaydedicide ekran ya da bölge seçin", "a window target is recorded only on Windows; choose a screen or a region in the recorder")
                .into(),
        );
    }
    let mut notes = Vec::new();
    let selection = AudioCaptureSelection {
        microphone: device(
            AudioSourceRole::Microphone,
            saved.microphone.as_deref(),
            machine,
            &mut notes,
        ),
        system_audio: device(
            AudioSourceRole::SystemAudio,
            saved.system_audio.as_deref(),
            machine,
            &mut notes,
        ),
    };
    let tracks = selection.count() as i32;
    let sound = if tracks > 0 {
        let plan = audio::build(
            &selection,
            &machine.audio,
            arguments::audio_first_input_index_for(saved.target),
            saved.audio_layout,
            saved.audio_filters,
        )
        .map_err(|e| {
            say!(
                "kayıtlı ses kaynakları birlikte kaydedilemiyor: {e}",
                "the saved audio sources cannot be recorded together: {e}"
            )
        })?;
        Some(plan)
    } else {
        None
    };
    let webcam = saved.webcam.as_deref().and_then(|name| {
        let Some(camera) = machine
            .cameras
            .iter()
            .find(|c| ordinal_ignore_case(c, name))
        else {
            notes.push(missing(name));
            return None;
        };
        Some(RecorderWebcam {
            device: camera.clone(),
            width: DEFAULT_WEBCAM_WIDTH,
            corner: WebcamCorner::BottomRight,
            background: saved.webcam_background,
            shape: saved.webcam_shape,
            mirror: saved.webcam_mirror,
            placement: Some(saved.webcam_placement),
        })
    });
    let from_device = saved.target == RecorderTargetKind::Device;
    let bitrate = |kbps: i32| {
        (saved.rate_control == RecorderRateControl::Bitrate && kbps > 0).then_some(kbps)
    };
    let mut request = RecorderRequest {
        platform: machine.platform,
        target: saved.target,
        fps: saved.fps,
        quality: saved.quality,
        show_cursor: saved.show_cursor,
        show_clicks: machine.platform == HostPlatform::MacOs && saved.show_clicks,
        video_codec: saved.codec.clone(),
        preset: saved.preset.clone(),
        window_title: saved.window_title.clone(),
        region: (saved.target == RecorderTargetKind::Region).then_some(saved.region),
        audio: sound,
        webcam,
        device: saved.device.clone().filter(|_| from_device),
        device_mode: saved.device_mode.filter(|_| from_device && windows),
        container: saved.container,
        screen_index: if saved.target == RecorderTargetKind::Screen {
            saved.screen_index
        } else {
            0
        },
        privacy_masks: if from_device {
            Vec::new()
        } else {
            saved.privacy_masks.clone()
        },
        scale: saved.scale,
        keyframe_seconds: saved.keyframe_seconds,
        profile: saved.profile.clone(),
        tune: saved.tune.clone(),
        rate_control: saved.rate_control,
        frame_rate_mode: saved.frame_rate_mode,
        bitrate_kbps: bitrate(saved.bitrate_kbps),
        max_bitrate_kbps: bitrate(saved.max_bitrate_kbps),
        buffer_kbits: bitrate(saved.buffer_kbits),
        pixel_format: saved.pixel_format.clone(),
        color_space: saved.color_space.clone(),
        color_range: saved.color_range.clone(),
        hdr_to_sdr: saved.hdr_to_sdr,
        max_duration_ticks: (saved.max_duration_seconds > 0.0)
            .then(|| ticks(saved.max_duration_seconds)),
        split: (saved.split_seconds > 0.0 || saved.split_megabytes > 0.0).then(|| RecorderSplit {
            duration_ticks: (saved.split_seconds > 0.0).then(|| ticks(saved.split_seconds)),
            megabytes: (saved.split_megabytes > 0.0).then_some(saved.split_megabytes),
        }),
        ..RecorderRequest::default()
    };
    if !saved.manual {
        request = automatic(request, saved, machine, tracks);
    }
    fit_to_codec(&mut request);
    if let Some(container) = cli
        .output
        .as_deref()
        .and_then(|o| container_of(&o.to_string_lossy()))
    {
        request.container = container;
    }
    request.audio_codec = if audio_codecs_for(request.container).contains(&saved.audio_codec) {
        saved.audio_codec
    } else {
        DEFAULT_AUDIO_CODEC
    }
    .into();
    if let Some(seconds) = cli.seconds {
        request.max_duration_ticks = Some(ticks(seconds));
    }
    let output = match &cli.output {
        Some(path) => path.clone(),
        None => saved.output_path(request.container, machine, date),
    };
    let output = absolute(output).map_err(|e| e.to_string())?;
    let errors = arguments::validate_messages(&request, &output.to_string_lossy());
    if !errors.is_empty() {
        return Err(say!(
            "kayıtlı ayarlar bu kaydı kuramıyor: {}",
            "the saved settings cannot set up this recording: {}",
            errors.join("; ")
        ));
    }
    Ok(RecordPlan {
        request,
        output,
        notes,
    })
}

#[derive(Debug, Clone, Default)]
pub struct Recorded {
    pub files: Vec<PathBuf>,
    pub partial: bool,
    pub output_mb: f64,
}

pub fn result_json(plan: &RecordPlan, recorded: Option<&Recorded>, elapsed: Duration) -> String {
    let files: Vec<_> = recorded
        .iter()
        .flat_map(|r| &r.files)
        .map(|f| f.to_string_lossy().into_owned())
        .collect();
    let output = files
        .first()
        .cloned()
        .unwrap_or_else(|| plan.output.to_string_lossy().into_owned());
    let limit = plan
        .request
        .max_duration_ticks
        .map(|t| t as f64 / TICKS_PER_SECOND as f64);
    let result = json!({
        "command": "kaydet",
        "output": output,
        "container": extension(plan.request.container),
        "target": plan.request.target,
        "videoCodec": plan.request.video_codec,
        "durationLimitSeconds": limit,
        "files": files,
        "result": {
            "exitCode": if recorded.is_some() { exit::IN_BAND } else { exit::ERROR },
            "success": recorded.is_some(),
            "partial": recorded.is_some_and(|r| r.partial),
            "outputMb": recorded.map(|r| yuvarla(r.output_mb, 3)),
            "elapsedSeconds": yuvarla(elapsed.as_secs_f64(), 1),
        },
    });
    format!("{result:#}")
}
