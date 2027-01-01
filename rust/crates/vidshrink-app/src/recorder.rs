use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::Duration;
#[cfg(not(windows))]
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use vidshrink_core::engine::plan::EncoderAvailability;
use vidshrink_core::naming::{self, NameDate};
use vidshrink_ffmpeg::capabilities::Capabilities;
use vidshrink_ffmpeg::tools::{Cancel, Tools};
use vidshrink_recorder::app_audio;
use vidshrink_recorder::arguments::{self, DimensionTarget, ValidationError, ValidationKind};
use vidshrink_recorder::audio::{
    self, AudioCaptureDevice, AudioCaptureSelection, AudioFilterOptions, AudioSourceRole,
    AudioTrackLayout,
};
use vidshrink_recorder::desktop::DesktopIconGuard;
use vidshrink_recorder::devices::{CaptureDeviceList, CaptureDevices, unloaded};
use vidshrink_recorder::ffmpeg::FfmpegBackend;
use vidshrink_recorder::hdr::{self, HdrCodecOutcome};
use vidshrink_recorder::hotkeys;
use vidshrink_recorder::replay::{self, ReplayRecorder};
use vidshrink_recorder::schedule::{self, Repeat as ScheduleRepeat, Weekday};
use vidshrink_recorder::session::{
    Progress, RecordOutcome, RecorderSession, RecordingBackend, State, find_orphan_captures,
    recover_with_cancel,
};
use vidshrink_recorder::snapshot;
use vidshrink_recorder::system_audio::SystemAudioState;
use vidshrink_recorder::{
    CameraMode, DEFAULT_AUDIO_CODEC, DEFAULT_FPS, DEFAULT_KEYFRAME_SECONDS, DEFAULT_PIXEL_FORMAT,
    DEFAULT_PRESET, DEFAULT_QUALITY, DEFAULT_VIDEO_CODEC, DdaOutput, HostPlatform, RecorderCapture,
    RecorderContainer, RecorderFrameRateMode, RecorderRateControl, RecorderRegion, RecorderRequest,
    RecorderScale, RecorderTargetKind, ScreenBounds,
};

use crate::recorder_helpers::{AudioLevelMonitor, RealLevelReader};
use crate::storage::write_atomic;

pub const RECORDER_SETTINGS_FILE: &str = "recorder-settings.json";
pub const DEFAULT_REGION_WIDTH: i32 = 1280;
pub const DEFAULT_REGION_HEIGHT: i32 = 720;
pub const COUNTDOWN_CHOICES: [u32; 4] = [0, 3, 5, 10];
pub const FPS_CHOICES: [i32; 4] = [15, 24, 30, 60];
pub const SCALE_CHOICES: [(i32, i32); 4] = [(0, 0), (1920, 1080), (1280, 720), (854, 480)];
const HDR_TO_SDR_DEFAULT_MARKER: &str = "hdrToSdrDefaultOn";
const WORKER_POLL_INTERVAL: Duration = Duration::from_millis(80);
const SHUTDOWN_DELIVER_TIMEOUT: Duration = Duration::from_secs(5);

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct RecorderSettings {
    pub output_folder: Option<String>,
    pub target: RecorderTargetKind,
    pub screen_index: i32,
    pub window_title: Option<String>,
    pub region_x: i32,
    pub region_y: i32,
    pub region_width: i32,
    pub region_height: i32,
    pub device_name: Option<String>,
    pub device_mode: Option<CameraMode>,
    pub container: RecorderContainer,
    pub fps: i32,
    pub codec: String,
    pub preset: String,
    pub rate_control: RecorderRateControl,
    pub quality: f64,
    pub bitrate_kbps: i32,
    pub scale_width: i32,
    pub scale_height: i32,
    pub keyframe_seconds: i32,
    pub pixel_format: String,
    pub frame_rate_mode: RecorderFrameRateMode,
    pub show_cursor: bool,
    pub hdr_to_sdr: bool,
    #[serde(rename = "hdrToSdrDefaultOn")]
    pub hdr_to_sdr_default_on: bool,
    pub microphone_name: Option<String>,
    pub system_audio_name: Option<String>,
    pub push_to_talk: bool,
    pub audio_codec: String,
    pub audio_layout: AudioTrackLayout,
    pub countdown_seconds: u32,
    pub replay_seconds: u32,
    pub name_pattern: Option<String>,
    pub hide_desktop_icons: bool,
    pub hotkeys: String,
    pub show_clicks: bool,
    pub cursor_highlight: bool,
    pub show_keys: bool,
    pub keys_shortcuts_only: bool,
    pub prompter_text: String,
    pub prompter_step: i32,
    pub prompter_size: usize,
    pub prompter_mirror: bool,
    pub prompter_line: bool,
    pub schedule_repeat: ScheduleRepeat,
    pub schedule_time: String,
    pub schedule_day: Weekday,
    pub schedule_at_ticks: Option<i64>,
    pub show_magnifier: bool,
}

impl Default for RecorderSettings {
    fn default() -> Self {
        Self {
            output_folder: None,
            target: RecorderTargetKind::Screen,
            screen_index: 0,
            window_title: None,
            region_x: 0,
            region_y: 0,
            region_width: DEFAULT_REGION_WIDTH,
            region_height: DEFAULT_REGION_HEIGHT,
            device_name: None,
            device_mode: None,
            container: RecorderContainer::Mp4,
            fps: DEFAULT_FPS,
            codec: DEFAULT_VIDEO_CODEC.to_string(),
            preset: DEFAULT_PRESET.to_string(),
            rate_control: RecorderRateControl::Quality,
            quality: DEFAULT_QUALITY,
            bitrate_kbps: 0,
            scale_width: 0,
            scale_height: 0,
            keyframe_seconds: DEFAULT_KEYFRAME_SECONDS,
            pixel_format: DEFAULT_PIXEL_FORMAT.to_string(),
            frame_rate_mode: RecorderFrameRateMode::Auto,
            show_cursor: true,
            hdr_to_sdr: true,
            hdr_to_sdr_default_on: true,
            microphone_name: None,
            system_audio_name: None,
            push_to_talk: false,
            audio_codec: DEFAULT_AUDIO_CODEC.to_string(),
            audio_layout: AudioTrackLayout::MixedSingleTrack,
            countdown_seconds: 0,
            replay_seconds: replay::DEFAULT_SECONDS,
            name_pattern: None,
            hide_desktop_icons: false,
            hotkeys: hotkeys::write(&hotkeys::defaults()).unwrap_or_default(),
            show_clicks: false,
            cursor_highlight: false,
            show_keys: false,
            keys_shortcuts_only: true,
            prompter_text: String::new(),
            prompter_step: 3,
            prompter_size: 1,
            prompter_mirror: false,
            prompter_line: true,
            schedule_repeat: ScheduleRepeat::Off,
            schedule_time: "09:00".to_string(),
            schedule_day: Weekday::Monday,
            schedule_at_ticks: None,
            show_magnifier: false,
        }
    }
}

impl RecorderSettings {
    pub fn load_from(dir: &Path) -> Self {
        let path = dir.join(RECORDER_SETTINGS_FILE);
        let Ok(text) = fs::read_to_string(&path) else {
            return Self::default();
        };
        Self::parse_json(&text)
    }

    pub fn parse_json(text: &str) -> Self {
        let Ok(val) = serde_json::from_str::<serde_json::Value>(text) else {
            return Self::default();
        };
        let Some(obj) = val.as_object() else {
            return Self::default();
        };
        let mut s = Self::default();
        if let Some(v) = obj.get("outputFolder").and_then(|v| v.as_str())
            && !v.trim().is_empty()
        {
            s.output_folder = Some(v.to_string());
        }
        if let Some(v) = obj.get("target").and_then(|v| v.as_str()) {
            s.target = parse_target_kind(v).unwrap_or(s.target);
        }
        if let Some(v) = obj.get("screenIndex").and_then(|v| v.as_i64()) {
            s.screen_index = (v as i32).max(0);
        }
        if let Some(v) = obj.get("windowTitle").and_then(|v| v.as_str())
            && !v.trim().is_empty()
        {
            s.window_title = Some(v.to_string());
        }
        if let Some(v) = obj.get("regionX").and_then(|v| v.as_i64()) {
            s.region_x = v as i32;
        }
        if let Some(v) = obj.get("regionY").and_then(|v| v.as_i64()) {
            s.region_y = v as i32;
        }
        if let Some(v) = obj.get("regionWidth").and_then(|v| v.as_i64())
            && v > 0
        {
            s.region_width = v as i32;
        }
        if let Some(v) = obj.get("regionHeight").and_then(|v| v.as_i64())
            && v > 0
        {
            s.region_height = v as i32;
        }
        if let Some(v) = obj.get("deviceName").and_then(|v| v.as_str())
            && !v.trim().is_empty()
        {
            s.device_name = Some(v.to_string());
        }
        if let Some(mode_val) = obj.get("deviceMode") {
            if let Ok(mode) = serde_json::from_value::<CameraMode>(mode_val.clone())
                && mode.is_valid()
            {
                s.device_mode = Some(mode);
            } else if let Some(mode_str) = mode_val.as_str() {
                s.device_mode = parse_camera_mode_str(mode_str);
            }
        }
        if let Some(v) = obj
            .get("containerFormat")
            .and_then(|v| v.as_str())
            .and_then(parse_container)
        {
            s.container = v;
        } else if let Some(v) = obj
            .get("containerChoice")
            .and_then(|v| v.as_str())
            .and_then(parse_container)
        {
            s.container = if v == RecorderContainer::Mkv {
                RecorderContainer::Mp4
            } else {
                v
            };
        } else if let Some(v) = obj
            .get("container")
            .and_then(|v| v.as_str())
            .and_then(parse_container)
        {
            s.container = v;
        }
        if let Some(v) = obj.get("fps").and_then(|v| v.as_i64())
            && v > 0
            && v <= i64::from(arguments::MAX_FPS)
        {
            s.fps = v as i32;
        }
        if let Some(v) = obj.get("codec").and_then(|v| v.as_str())
            && !v.trim().is_empty()
        {
            s.codec = v.to_string();
        }
        if let Some(v) = obj.get("preset").and_then(|v| v.as_str())
            && !v.trim().is_empty()
        {
            s.preset = v.to_string();
        }
        if let Some(v) = obj.get("rateControl").and_then(|v| v.as_str()) {
            s.rate_control = match v.to_ascii_lowercase().as_str() {
                "bitrate" => RecorderRateControl::Bitrate,
                _ => RecorderRateControl::Quality,
            };
        }
        if let Some(v) = obj.get("quality").and_then(|v| v.as_f64())
            && v.is_finite()
        {
            s.quality = v.clamp(0.0, 51.0);
        }
        if let Some(v) = obj.get("bitrateKbps").and_then(|v| v.as_i64()) {
            s.bitrate_kbps = (v as i32).max(0);
        }
        if let Some(v) = obj.get("scaleWidth").and_then(|v| v.as_i64()) {
            s.scale_width = (v as i32).max(0);
        }
        if let Some(v) = obj.get("scaleHeight").and_then(|v| v.as_i64()) {
            s.scale_height = (v as i32).max(0);
        }
        if let Some(v) = obj.get("keyframeSeconds").and_then(|v| v.as_i64())
            && v > 0
        {
            s.keyframe_seconds = (v as i32).min(arguments::MAX_KEYFRAME_SECONDS);
        }
        if let Some(v) = obj.get("pixelFormat").and_then(|v| v.as_str())
            && !v.trim().is_empty()
        {
            s.pixel_format = v.to_string();
        }
        if let Some(v) = obj.get("frameRateMode").and_then(|v| v.as_str()) {
            s.frame_rate_mode = match v.to_ascii_lowercase().as_str() {
                "constant" => RecorderFrameRateMode::Constant,
                "variable" => RecorderFrameRateMode::Variable,
                _ => RecorderFrameRateMode::Auto,
            };
        }
        if let Some(v) = obj.get("showCursor").and_then(|v| v.as_bool()) {
            s.show_cursor = v;
        }
        s.hdr_to_sdr = !obj.contains_key(HDR_TO_SDR_DEFAULT_MARKER)
            || obj
                .get("hdrToSdr")
                .and_then(|v| v.as_bool())
                .unwrap_or(true);
        s.hdr_to_sdr_default_on = true;
        if let Some(v) = obj.get("microphoneName").and_then(|v| v.as_str())
            && !v.trim().is_empty()
        {
            s.microphone_name = Some(v.to_string());
        }
        if let Some(v) = obj.get("systemAudioName").and_then(|v| v.as_str())
            && !v.trim().is_empty()
        {
            s.system_audio_name = Some(v.to_string());
        }
        if let Some(v) = obj.get("pushToTalk").and_then(|v| v.as_bool()) {
            s.push_to_talk = v;
        }
        if let Some(v) = obj.get("audioCodec").and_then(|v| v.as_str())
            && !v.trim().is_empty()
        {
            s.audio_codec = v.to_string();
        }
        if let Some(v) = obj.get("audioLayout").and_then(|v| v.as_str()) {
            s.audio_layout = match v.to_ascii_lowercase().as_str() {
                "separatetracks" | "separate_tracks" => AudioTrackLayout::SeparateTracks,
                _ => AudioTrackLayout::MixedSingleTrack,
            };
        }
        if let Some(v) = obj.get("countdownSeconds").and_then(|v| v.as_u64()) {
            let secs = v as u32;
            if COUNTDOWN_CHOICES.contains(&secs) {
                s.countdown_seconds = secs;
            }
        }
        if let Some(v) = obj.get("replaySeconds").and_then(|v| v.as_u64()) {
            let secs = v as u32;
            if replay::SECONDS_CHOICES.contains(&secs) {
                s.replay_seconds = secs;
            }
        }
        if let Some(v) = obj.get("namePattern").and_then(|v| v.as_str())
            && !v.trim().is_empty()
        {
            s.name_pattern = Some(v.to_string());
        }
        if let Some(v) = obj.get("hideDesktopIcons").and_then(|v| v.as_bool()) {
            s.hide_desktop_icons = v;
        }
        if let Some(v) = obj.get("hotkeys").and_then(|v| v.as_str())
            && let Some(parsed) = hotkeys::read(v)
            && let Some(written) = hotkeys::write(&parsed)
        {
            s.hotkeys = written;
        }
        if let Some(v) = obj.get("showClicks").and_then(|v| v.as_bool()) {
            s.show_clicks = v;
        }
        if let Some(v) = obj.get("cursorHighlight").and_then(|v| v.as_bool()) {
            s.cursor_highlight = v;
        }
        if let Some(v) = obj.get("showKeys").and_then(|v| v.as_bool()) {
            s.show_keys = v;
        }
        if let Some(v) = obj.get("keysShortcutsOnly").and_then(|v| v.as_bool()) {
            s.keys_shortcuts_only = v;
        }
        if let Some(v) = obj.get("prompterText").and_then(|v| v.as_str()) {
            s.prompter_text = v.to_string();
        }
        if let Some(v) = obj.get("prompterStep").and_then(|v| v.as_i64()) {
            s.prompter_step = (v as i32).clamp(1, 10);
        }
        if let Some(v) = obj.get("prompterSize").and_then(|v| v.as_u64()) {
            s.prompter_size = (v as usize).min(2);
        }
        if let Some(v) = obj.get("prompterMirror").and_then(|v| v.as_bool()) {
            s.prompter_mirror = v;
        }
        if let Some(v) = obj.get("prompterLine").and_then(|v| v.as_bool()) {
            s.prompter_line = v;
        }
        if let Some(v) = obj.get("scheduleRepeat").and_then(|v| v.as_str()) {
            s.schedule_repeat = parse_schedule_repeat(v).unwrap_or(s.schedule_repeat);
        }
        if let Some(v) = obj.get("scheduleTime").and_then(|v| v.as_str())
            && schedule::parse_time(v).is_some()
        {
            s.schedule_time = v.trim().to_string();
        }
        if let Some(v) = obj.get("scheduleDay").and_then(|v| v.as_str()) {
            s.schedule_day = parse_weekday(v).unwrap_or(s.schedule_day);
        }
        if let Some(v) = obj.get("scheduleAtTicks").and_then(|v| v.as_i64())
            && v > 0
        {
            s.schedule_at_ticks = Some(v);
        }
        if let Some(v) = obj.get("showMagnifier").and_then(|v| v.as_bool()) {
            s.show_magnifier = v;
        }
        s
    }

    pub fn save_to(&self, dir: &Path) -> io::Result<()> {
        let mut copy = self.clone();
        copy.hdr_to_sdr_default_on = true;
        let bytes = serde_json::to_vec_pretty(&copy).map_err(io::Error::other)?;
        write_atomic(&dir.join(RECORDER_SETTINGS_FILE), &bytes)
    }

    pub fn resolved_output_dir(&self, fallback_dir: &Path) -> PathBuf {
        if let Some(ref custom) = self.output_folder
            && !custom.trim().is_empty()
        {
            return PathBuf::from(custom);
        }
        default_output_folder(fallback_dir)
    }
}

fn parse_schedule_repeat(raw: &str) -> Option<ScheduleRepeat> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "off" => Some(ScheduleRepeat::Off),
        "once" => Some(ScheduleRepeat::Once),
        "daily" => Some(ScheduleRepeat::Daily),
        "weekly" => Some(ScheduleRepeat::Weekly),
        _ => None,
    }
}

fn parse_weekday(raw: &str) -> Option<Weekday> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "sunday" => Some(Weekday::Sunday),
        "monday" => Some(Weekday::Monday),
        "tuesday" => Some(Weekday::Tuesday),
        "wednesday" => Some(Weekday::Wednesday),
        "thursday" => Some(Weekday::Thursday),
        "friday" => Some(Weekday::Friday),
        "saturday" => Some(Weekday::Saturday),
        _ => None,
    }
}

fn days_from_civil(year: i32, month: u8, day: u8) -> i64 {
    let y = i64::from(year) - i64::from(month <= 2);
    let era = y.div_euclid(400);
    let yoe = (y - era * 400) as u64;
    let m = u64::from(month);
    let d = u64::from(day);
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe as i64 - 719_468
}

fn civil_from_unix_days(z: i64) -> (i32, u8, u8) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = y + i64::from(m <= 2);
    (year as i32, m as u8, d as u8)
}

pub fn name_date_to_ticks(date: NameDate) -> i64 {
    let days_since_epoch = days_from_civil(date.year, date.month, date.day) + 719_162;
    let time_secs =
        i64::from(date.hour) * 3600 + i64::from(date.minute) * 60 + i64::from(date.second);
    days_since_epoch * schedule::TICKS_PER_DAY + time_secs * vidshrink_recorder::TICKS_PER_SECOND
}

pub fn local_wall_clock_ticks() -> i64 {
    name_date_to_ticks(current_name_date())
}

pub fn format_schedule_ticks(ticks: i64) -> String {
    let days = ticks.div_euclid(schedule::TICKS_PER_DAY);
    let rem_ticks = ticks.rem_euclid(schedule::TICKS_PER_DAY);
    let mins = rem_ticks / schedule::TICKS_PER_MINUTE;
    let hour = mins / 60;
    let minute = mins % 60;
    let (year, month, day) = civil_from_unix_days(days - 719_162);
    format!("{year:04}-{month:02}-{day:02} {hour:02}:{minute:02}")
}

fn parse_target_kind(raw: &str) -> Option<RecorderTargetKind> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "screen" => Some(RecorderTargetKind::Screen),
        "window" => Some(RecorderTargetKind::Window),
        "region" => Some(RecorderTargetKind::Region),
        "audioonly" | "audio_only" => Some(RecorderTargetKind::AudioOnly),
        "device" => Some(RecorderTargetKind::Device),
        _ => None,
    }
}

fn parse_container(raw: &str) -> Option<RecorderContainer> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "mp4" => Some(RecorderContainer::Mp4),
        "mkv" => Some(RecorderContainer::Mkv),
        "mov" => Some(RecorderContainer::Mov),
        "gif" => Some(RecorderContainer::Gif),
        _ => None,
    }
}

fn parse_camera_mode_str(raw: &str) -> Option<CameraMode> {
    let (dims, fps_str) = raw.split_once('@')?;
    let (w_str, h_str) = dims.split_once('x').or_else(|| dims.split_once('X'))?;
    let mode = CameraMode {
        width: w_str.trim().parse().ok()?,
        height: h_str.trim().parse().ok()?,
        fps: fps_str.trim().parse().ok()?,
    };
    mode.is_valid().then_some(mode)
}

pub fn default_output_folder(fallback_dir: &Path) -> PathBuf {
    #[cfg(windows)]
    {
        if let Some(profile) = std::env::var_os("USERPROFILE") {
            let videos = PathBuf::from(profile).join("Videos");
            if videos.is_dir() {
                return videos;
            }
        }
    }
    #[cfg(not(windows))]
    {
        if let Some(home) = std::env::var_os("HOME") {
            let videos = PathBuf::from(home).join("Videos");
            if videos.is_dir() {
                return videos;
            }
        }
    }
    fallback_dir.join("Recordings")
}

#[cfg(windows)]
pub(crate) fn current_name_date() -> NameDate {
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetLocalTime(out: *mut [u16; 8]);
    }
    let mut now = [0_u16; 8];
    // SAFETY: SYSTEMTIME sekiz ardışık u16 alandır; tampon çağrı boyunca yaşar.
    unsafe { GetLocalTime(&mut now) };
    NameDate {
        year: i32::from(now[0]),
        month: now[1] as u8,
        day: now[3] as u8,
        hour: now[4] as u8,
        minute: now[5] as u8,
        second: now[6] as u8,
    }
}

#[cfg(not(windows))]
pub(crate) fn current_name_date() -> NameDate {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    let days = secs.div_euclid(86_400);
    let rem = secs.rem_euclid(86_400);
    let hour = (rem / 3600) as u8;
    let minute = ((rem % 3600) / 60) as u8;
    let second = (rem % 60) as u8;
    let (year, month, day) = civil_from_days(days);
    NameDate {
        year,
        month,
        day,
        hour,
        minute,
        second,
    }
}

#[cfg(not(windows))]
fn civil_from_days(z: i64) -> (i32, u8, u8) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = y + i64::from(m <= 2);
    (year as i32, m as u8, d as u8)
}

pub fn next_recording_path(
    folder: &Path,
    container: RecorderContainer,
    name_pattern: Option<&str>,
    window_title: Option<&str>,
) -> PathBuf {
    let ext = format!(
        ".{}",
        arguments::extension(container).trim_start_matches('.')
    );
    let pattern = name_pattern
        .map(str::trim)
        .filter(|p| !p.is_empty())
        .unwrap_or("kayit_{damga}");
    let name = naming::recording(pattern, &ext, current_name_date(), window_title, |cand| {
        folder.join(cand).exists()
    });
    folder.join(name)
}

pub fn next_snapshot_path(folder: &Path) -> PathBuf {
    let name = naming::recording("kare_{damga}", ".png", current_name_date(), None, |cand| {
        folder.join(cand).exists()
    });
    folder.join(name)
}

pub fn build_recorder_request(
    settings: &RecorderSettings,
    devices: &CaptureDeviceList,
    screens: &[ScreenBounds],
    dda_outputs: &[DdaOutput],
    output_dir: &Path,
) -> Result<(RecorderRequest, PathBuf), Vec<String>> {
    let platform = HostPlatform::current();
    let mic = settings.microphone_name.as_deref().and_then(|name| {
        devices
            .audio
            .iter()
            .find(|d| d.role == AudioSourceRole::Microphone && d.name == name)
            .cloned()
    });
    let sys = settings.system_audio_name.as_deref().and_then(|name| {
        if name == app_audio::PLACEHOLDER_NAME {
            return None;
        }
        devices
            .audio
            .iter()
            .find(|d| {
                d.role == AudioSourceRole::SystemAudio
                    && d.name == name
                    && d.name != app_audio::PLACEHOLDER_NAME
            })
            .cloned()
    });
    let selection = AudioCaptureSelection {
        microphone: mic,
        system_audio: sys,
    };
    let filters = AudioFilterOptions {
        push_to_talk: settings.push_to_talk,
        ..AudioFilterOptions::default()
    };
    let first_audio = arguments::audio_first_input_index_for(settings.target);
    let audio_plan = if selection.count() > 0 {
        match audio::build(
            &selection,
            &devices.audio,
            first_audio,
            settings.audio_layout,
            filters,
        ) {
            Ok(plan) => Some(plan),
            Err(err) => {
                return Err(vec![crate::i18n::tr_fmt(
                    "recorder.error.audio",
                    &[&err.to_string()],
                )]);
            }
        }
    } else {
        None
    };

    let scale = (settings.scale_width > 0 && settings.scale_height > 0).then_some(RecorderScale {
        width: settings.scale_width,
        height: settings.scale_height,
    });
    let region = (settings.target == RecorderTargetKind::Region).then_some(RecorderRegion {
        x: settings.region_x,
        y: settings.region_y,
        width: settings.region_width,
        height: settings.region_height,
    });
    let bitrate_kbps = (settings.rate_control == RecorderRateControl::Bitrate)
        .then_some(settings.bitrate_kbps.max(500));

    let valid_audio_codecs = arguments::audio_codecs_for(settings.container);
    let audio_codec = if valid_audio_codecs
        .iter()
        .any(|c| c.eq_ignore_ascii_case(&settings.audio_codec))
    {
        settings.audio_codec.clone()
    } else {
        valid_audio_codecs
            .first()
            .copied()
            .unwrap_or(DEFAULT_AUDIO_CODEC)
            .to_string()
    };

    let mut request = RecorderRequest {
        platform,
        target: settings.target,
        fps: settings.fps,
        show_cursor: settings.show_cursor,
        screen_index: settings.screen_index,
        screens: screens.to_vec(),
        window_title: (settings.target == RecorderTargetKind::Window)
            .then(|| settings.window_title.clone())
            .flatten(),
        dda_outputs: dda_outputs.to_vec(),
        hdr_to_sdr: settings.hdr_to_sdr,
        region,
        container: settings.container,
        video_codec: settings.codec.clone(),
        audio_codec,
        preset: settings.preset.clone(),
        rate_control: settings.rate_control,
        quality: settings.quality,
        bitrate_kbps,
        keyframe_seconds: settings.keyframe_seconds,
        frame_rate_mode: settings.frame_rate_mode,
        scale,
        pixel_format: settings.pixel_format.clone(),
        audio: audio_plan,
        device: (settings.target == RecorderTargetKind::Device)
            .then(|| settings.device_name.clone())
            .flatten(),
        device_mode: (settings.target == RecorderTargetKind::Device)
            .then_some(settings.device_mode)
            .flatten(),
        ..RecorderRequest::default()
    };
    if platform == HostPlatform::Windows && hdr::ddagrab_target(&request).is_some() {
        let (chosen, _) = hdr::choose_capture(request, true);
        request = chosen;
    }

    let output = next_recording_path(
        output_dir,
        settings.container,
        settings.name_pattern.as_deref(),
        request.window_title.as_deref(),
    );
    let output_str = output.to_string_lossy();
    let raw_errors = arguments::validate(&request, &output_str);
    if !raw_errors.is_empty() {
        let localized = raw_errors
            .into_iter()
            .map(|e| localize_validation_error(&e))
            .collect();
        return Err(localized);
    }
    Ok((request, output))
}

pub fn localize_validation_error(err: &ValidationError) -> String {
    match err.kind {
        ValidationKind::AudioInputRequired => crate::i18n::tr("rust.ui.recorder.val_audio_needed"),
        ValidationKind::AudioOnlyGif => crate::i18n::tr("rust.ui.recorder.val_audio_no_gif"),
        ValidationKind::WindowTitleRequired | ValidationKind::WindowIdRequired => {
            crate::i18n::tr("rust.ui.recorder.val_window_required")
        }
        ValidationKind::DeviceRequired | ValidationKind::WebcamDeviceRequired => {
            crate::i18n::tr("rust.ui.recorder.val_device_required")
        }
        ValidationKind::OddDimensions(
            DimensionTarget::Region | DimensionTarget::OutputScale | DimensionTarget::WindowCrop,
        ) => crate::i18n::tr("recorder.target.region-hint"),
        ValidationKind::FrameRateNonPositive
        | ValidationKind::FrameRateTooHigh
        | ValidationKind::GifFrameRateTooHigh => {
            crate::i18n::tr("rust.ui.recorder.val_fps_invalid")
        }
        _ => crate::i18n::tr_fmt("recorder.error.invalid", &[err.message()]),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum RecorderPhase {
    #[default]
    Idle,
    Running,
    Paused,
    Finishing,
    Undelivered,
}

#[derive(Debug, Clone)]
pub struct FinishedRecording {
    pub files: Vec<PathBuf>,
    pub total_bytes: u64,
    pub partial_error: Option<String>,
}

#[derive(Debug, Clone)]
pub struct RecorderSnapshot {
    pub phase: RecorderPhase,
    pub starting: bool,
    pub progress: Progress,
    pub system_audio_state: Option<SystemAudioState>,
    pub devices: CaptureDeviceList,
    pub devices_loading: bool,
    pub dda_outputs: Vec<DdaOutput>,
    pub camera_modes: Vec<CameraMode>,
    pub last_result: Option<FinishedRecording>,
    pub last_snapshot_path: Option<PathBuf>,
    pub last_replay_path: Option<PathBuf>,
    pub replay_running: bool,
    pub replay_seconds: u32,
    pub orphans: Vec<PathBuf>,
    pub marks_count: usize,
    pub mic_open: bool,
    pub mic_level: f64,
    pub sys_level: f64,
    pub last_error: Option<String>,
    pub status_note: Option<String>,
    pub delivery_busy: bool,
    pub snapshot_busy: bool,
}

impl Default for RecorderSnapshot {
    fn default() -> Self {
        Self {
            phase: RecorderPhase::Idle,
            starting: false,
            progress: Progress::default(),
            system_audio_state: None,
            devices: unloaded(HostPlatform::current()),
            devices_loading: false,
            dda_outputs: Vec::new(),
            camera_modes: Vec::new(),
            last_result: None,
            last_snapshot_path: None,
            last_replay_path: None,
            replay_running: false,
            replay_seconds: replay::DEFAULT_SECONDS,
            orphans: Vec::new(),
            marks_count: 0,
            mic_open: false,
            mic_level: 0.0,
            sys_level: 0.0,
            last_error: None,
            status_note: None,
            delivery_busy: false,
            snapshot_busy: false,
        }
    }
}

pub trait IconGuard: Send {
    fn restore(&mut self);
}

struct RealIconGuard(DesktopIconGuard);

impl IconGuard for RealIconGuard {
    fn restore(&mut self) {
        let _ = self.0.restore();
    }
}

fn hide_real_icons(state: &Path) -> Option<Box<dyn IconGuard>> {
    DesktopIconGuard::hide(state)
        .ok()
        .flatten()
        .map(|g| Box::new(RealIconGuard(g)) as Box<dyn IconGuard>)
}

enum WorkerCommand {
    RefreshDevices {
        invalidate: bool,
        remembered_system_audio: Option<String>,
    },
    LoadCameraModes {
        device: String,
    },
    Start {
        request: Box<RecorderRequest>,
        output: PathBuf,
        chapter_title_fmt: String,
        hide_desktop_icons: bool,
        icon_state_path: Option<PathBuf>,
    },
    Pause,
    Resume,
    Finish {
        cancel: Cancel,
    },
    CancelSession,
    MarkChapter,
    SetMicrophone {
        open: bool,
    },
    Snapshot {
        request: Option<Box<RecorderRequest>>,
        output: PathBuf,
        cancel: Cancel,
    },
    StartReplay {
        request: Box<RecorderRequest>,
        folder: PathBuf,
        seconds: u32,
    },
    SaveReplay {
        output: PathBuf,
        cancel: Cancel,
    },
    StopReplay,
    ScanOrphans {
        folder: PathBuf,
    },
    RecoverOrphan {
        source: PathBuf,
        target: PathBuf,
        cancel: Cancel,
    },
    SetLevelMonitoring {
        active: bool,
        mic: Option<AudioCaptureDevice>,
        sys: Option<AudioCaptureDevice>,
    },
    Shutdown,
}

pub type SettleCapture = fn(RecorderRequest) -> (RecorderRequest, Option<&'static str>);

const DDAGRAB_PROBE_TIMEOUT: Duration = Duration::from_secs(5);

fn settle_capture(request: RecorderRequest) -> (RecorderRequest, Option<&'static str>) {
    let tools = Tools::locate(None).ok();
    settle_capture_with(
        request,
        |args| {
            tools.as_ref().is_some_and(|tools| {
                vidshrink_ffmpeg::tools::run(
                    &tools.ffmpeg,
                    args,
                    Some(DDAGRAB_PROBE_TIMEOUT),
                    &Cancel::default(),
                )
                .is_ok_and(|done| done.code == 0)
            })
        },
        |request| {
            let caps = tools
                .as_ref()
                .and_then(|tools| Capabilities::load(tools, &Cancel::default()).ok());
            hdr::with_hdr_codec(request, |codec| {
                caps.as_ref()
                    .is_some_and(|caps| caps.works_as_encoder(codec))
            })
        },
    )
}

fn settle_capture_with(
    request: RecorderRequest,
    ddagrab_works: impl FnOnce(&[String]) -> bool,
    pick_codec: impl FnOnce(RecorderRequest) -> (RecorderRequest, HdrCodecOutcome),
) -> (RecorderRequest, Option<&'static str>) {
    if request.capture != RecorderCapture::Ddagrab {
        return (request, None);
    }
    let works = arguments::build_ddagrab_probe(&request).is_ok_and(|args| ddagrab_works(&args));
    if !works {
        let (request, _) = hdr::choose_capture(request, false);
        let note = if hdr::hdr_on_gdigrab(&request) {
            "recorder.capture.fallback-hdr"
        } else {
            "recorder.capture.fallback-unavailable"
        };
        return (request, Some(note));
    }
    if !hdr::hdr_capture(&request) {
        return (request, None);
    }
    let (request, outcome) = pick_codec(request);
    let note = (outcome == HdrCodecOutcome::NoHevc).then_some("recorder.capture.hdr-no-hevc");
    (request, note)
}

pub struct RecorderWorker {
    tx: mpsc::Sender<WorkerCommand>,
    snapshot: Arc<Mutex<RecorderSnapshot>>,
    active_cancel: Arc<Mutex<Option<Cancel>>>,
    snapshot_cancel: Arc<Mutex<Option<Cancel>>>,
    thread: Option<JoinHandle<()>>,
}

impl RecorderWorker {
    pub fn spawn_ffmpeg() -> Self {
        Self::spawn_with_hooks(
            || {
                let tools = Tools::locate(None).map_err(|e| io::Error::other(e.to_string()))?;
                Ok(FfmpegBackend::new(tools))
            },
            |backend, probe, cancel| backend.probe(probe, cancel),
            hide_real_icons,
            settle_capture,
            SHUTDOWN_DELIVER_TIMEOUT,
        )
    }

    #[cfg(test)]
    pub fn spawn_with_factory<B, F, P>(make_backend: F, probe_fn: P) -> Self
    where
        B: RecordingBackend + Send + 'static,
        F: Fn() -> io::Result<B> + Send + Sync + 'static,
        P: Fn(&B, vidshrink_recorder::devices::DeviceProbe<'_>, &Cancel) -> Option<String>
            + Send
            + Sync
            + 'static,
    {
        Self::spawn_with_hooks(
            make_backend,
            probe_fn,
            |_| None,
            |request| (request, None),
            SHUTDOWN_DELIVER_TIMEOUT,
        )
    }

    pub fn spawn_with_hooks<B, F, P, G>(
        make_backend: F,
        probe_fn: P,
        hide_icons: G,
        settle: SettleCapture,
        shutdown_timeout: Duration,
    ) -> Self
    where
        B: RecordingBackend + Send + 'static,
        F: Fn() -> io::Result<B> + Send + Sync + 'static,
        P: Fn(&B, vidshrink_recorder::devices::DeviceProbe<'_>, &Cancel) -> Option<String>
            + Send
            + Sync
            + 'static,
        G: Fn(&Path) -> Option<Box<dyn IconGuard>> + Send + 'static,
    {
        let (tx, rx) = mpsc::channel();
        let snapshot = Arc::new(Mutex::new(RecorderSnapshot::default()));
        let active_cancel: Arc<Mutex<Option<Cancel>>> = Arc::new(Mutex::new(None));
        let snapshot_cancel: Arc<Mutex<Option<Cancel>>> = Arc::new(Mutex::new(None));
        let bg_snap = Arc::clone(&snapshot);
        let bg_cancel = Arc::clone(&active_cancel);
        let bg_snap_cancel = Arc::clone(&snapshot_cancel);
        let thread = thread::Builder::new()
            .name("vidshrink-recorder-worker".to_string())
            .spawn(move || {
                worker_loop(
                    rx,
                    bg_snap,
                    bg_cancel,
                    bg_snap_cancel,
                    Arc::new(make_backend),
                    Arc::new(probe_fn),
                    hide_icons,
                    settle,
                    shutdown_timeout,
                );
            })
            .ok();
        Self {
            tx,
            snapshot,
            active_cancel,
            snapshot_cancel,
            thread,
        }
    }

    pub fn snapshot(&self) -> RecorderSnapshot {
        self.snapshot
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }

    pub fn fingerprint(&self) -> String {
        format!(
            "{:?}",
            self.snapshot.lock().unwrap_or_else(|e| e.into_inner())
        )
    }

    pub fn refresh_devices(&self, invalidate: bool, remembered_system_audio: Option<String>) {
        let _ = self.tx.send(WorkerCommand::RefreshDevices {
            invalidate,
            remembered_system_audio,
        });
    }

    pub fn load_camera_modes(&self, device: String) {
        let _ = self.tx.send(WorkerCommand::LoadCameraModes { device });
    }

    pub fn start(
        &self,
        request: RecorderRequest,
        output: PathBuf,
        chapter_title_fmt: String,
        hide_desktop_icons: bool,
        icon_state_path: Option<PathBuf>,
    ) {
        self.snapshot
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .starting = true;
        let _ = self.tx.send(WorkerCommand::Start {
            request: Box::new(request),
            output,
            chapter_title_fmt,
            hide_desktop_icons,
            icon_state_path,
        });
    }

    pub fn pause(&self) {
        let _ = self.tx.send(WorkerCommand::Pause);
    }

    pub fn resume(&self) {
        let _ = self.tx.send(WorkerCommand::Resume);
    }

    pub fn finish(&self) {
        let cancel = Cancel::default();
        *self.active_cancel.lock().unwrap_or_else(|e| e.into_inner()) = Some(cancel.clone());
        let _ = self.tx.send(WorkerCommand::Finish { cancel });
    }

    pub fn cancel_delivery(&self) {
        if let Some(cancel) = self
            .active_cancel
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .as_ref()
        {
            cancel.cancel();
        }
    }

    pub fn cancel_session(&self) {
        self.cancel_delivery();
        let _ = self.tx.send(WorkerCommand::CancelSession);
    }

    pub fn mark_chapter(&self) {
        let _ = self.tx.send(WorkerCommand::MarkChapter);
    }

    pub fn set_microphone(&self, open: bool) {
        let _ = self.tx.send(WorkerCommand::SetMicrophone { open });
    }

    pub fn take_snapshot(&self, request: Option<RecorderRequest>, output: PathBuf) {
        let cancel = Cancel::default();
        *self
            .snapshot_cancel
            .lock()
            .unwrap_or_else(|e| e.into_inner()) = Some(cancel.clone());
        let _ = self.tx.send(WorkerCommand::Snapshot {
            request: request.map(Box::new),
            output,
            cancel,
        });
    }

    pub fn cancel_snapshot(&self) {
        if let Some(cancel) = self
            .snapshot_cancel
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .as_ref()
        {
            cancel.cancel();
        }
    }

    pub fn set_level_monitoring(
        &self,
        active: bool,
        mic: Option<AudioCaptureDevice>,
        sys: Option<AudioCaptureDevice>,
    ) {
        let _ = self
            .tx
            .send(WorkerCommand::SetLevelMonitoring { active, mic, sys });
    }

    pub fn start_replay(&self, request: RecorderRequest, folder: PathBuf, seconds: u32) {
        let _ = self.tx.send(WorkerCommand::StartReplay {
            request: Box::new(request),
            folder,
            seconds,
        });
    }

    pub fn save_replay(&self, output: PathBuf) {
        let cancel = Cancel::default();
        *self.active_cancel.lock().unwrap_or_else(|e| e.into_inner()) = Some(cancel.clone());
        let _ = self.tx.send(WorkerCommand::SaveReplay { output, cancel });
    }

    pub fn stop_replay(&self) {
        let _ = self.tx.send(WorkerCommand::StopReplay);
    }

    pub fn scan_orphans(&self, folder: PathBuf) {
        let _ = self.tx.send(WorkerCommand::ScanOrphans { folder });
    }

    pub fn recover_orphan(&self, source: PathBuf, target: PathBuf) {
        let cancel = Cancel::default();
        *self.active_cancel.lock().unwrap_or_else(|e| e.into_inner()) = Some(cancel.clone());
        let _ = self.tx.send(WorkerCommand::RecoverOrphan {
            source,
            target,
            cancel,
        });
    }

    pub fn dismiss_orphan(&self, source: &Path) {
        let mut s = self.snapshot.lock().unwrap_or_else(|e| e.into_inner());
        s.orphans.retain(|p| p != source);
    }

    pub fn shutdown(&mut self) {
        let _ = self.tx.send(WorkerCommand::Shutdown);
        if let Some(handle) = self.thread.take() {
            let _ = handle.join();
        }
    }
}

impl Drop for RecorderWorker {
    fn drop(&mut self) {
        self.shutdown();
    }
}

#[allow(clippy::too_many_arguments)]
fn worker_loop<B, F, P, G>(
    rx: mpsc::Receiver<WorkerCommand>,
    snapshot: Arc<Mutex<RecorderSnapshot>>,
    active_cancel: Arc<Mutex<Option<Cancel>>>,
    snapshot_cancel: Arc<Mutex<Option<Cancel>>>,
    make_backend: Arc<F>,
    probe_fn: Arc<P>,
    hide_icons: G,
    settle: SettleCapture,
    shutdown_timeout: Duration,
) where
    B: RecordingBackend + Send + 'static,
    F: Fn() -> io::Result<B> + Send + Sync + 'static,
    P: Fn(&B, vidshrink_recorder::devices::DeviceProbe<'_>, &Cancel) -> Option<String>
        + Send
        + Sync
        + 'static,
    G: Fn(&Path) -> Option<Box<dyn IconGuard>>,
{
    let mut session: Option<RecorderSession<B>> = None;
    let mut replay_rec: Option<ReplayRecorder<B>> = None;
    let device_cache = Arc::new(Mutex::new(CaptureDevices::default()));
    let platform = HostPlatform::current();
    let mut held = false;
    let mut icon_guard: Option<Box<dyn IconGuard>> = None;
    let mut last_poll_error: Option<String> = None;
    let mut level_monitor = AudioLevelMonitor::<RealLevelReader>::default();
    let mut level_want_active = false;
    let mut level_want_mic: Option<AudioCaptureDevice> = None;
    let mut level_want_sys: Option<AudioCaptureDevice> = None;

    let release_icons = |guard: &mut Option<Box<dyn IconGuard>>| {
        if let Some(mut g) = guard.take() {
            g.restore();
        }
    };

    loop {
        let cmd = match rx.recv_timeout(WORKER_POLL_INTERVAL) {
            Ok(c) => Some(c),
            Err(RecvTimeoutError::Timeout) => None,
            Err(RecvTimeoutError::Disconnected) => Some(WorkerCommand::Shutdown),
        };

        if let Some(cmd) = cmd {
            match cmd {
                WorkerCommand::RefreshDevices {
                    invalidate,
                    remembered_system_audio,
                } => {
                    {
                        let mut s = snapshot.lock().unwrap_or_else(|e| e.into_inner());
                        s.devices_loading = true;
                    }
                    let snap_bg = Arc::clone(&snapshot);
                    let cache_bg = Arc::clone(&device_cache);
                    let make_bg = Arc::clone(&make_backend);
                    let probe_bg = Arc::clone(&probe_fn);
                    let _ = thread::Builder::new()
                        .name("vidshrink-recorder-probe".to_string())
                        .spawn(move || {
                            let cancel = Cancel::default();
                            let mut list = {
                                let mut cache = cache_bg.lock().unwrap_or_else(|e| e.into_inner());
                                if invalidate {
                                    cache.invalidate();
                                }
                                match make_bg() {
                                    Ok(backend) => cache
                                        .list(platform, |p| probe_bg(&backend, p, &cancel))
                                        .clone(),
                                    Err(_) => unloaded(platform),
                                }
                            };
                            let supported = app_audio::supported();
                            let sessions = if supported {
                                app_audio::list()
                            } else {
                                Vec::new()
                            };
                            list.audio = app_audio::compose(
                                &list.audio,
                                supported,
                                &sessions,
                                std::process::id() as i32,
                                remembered_system_audio.as_deref(),
                            );
                            let dda_outputs = crate::recorder_targets::enumerate_dda_outputs();
                            let mut s = snap_bg.lock().unwrap_or_else(|e| e.into_inner());
                            s.devices = list;
                            s.dda_outputs = dda_outputs;
                            s.devices_loading = false;
                        });
                }
                WorkerCommand::LoadCameraModes { device } => {
                    let snap_bg = Arc::clone(&snapshot);
                    let cache_bg = Arc::clone(&device_cache);
                    let make_bg = Arc::clone(&make_backend);
                    let probe_bg = Arc::clone(&probe_fn);
                    let _ = thread::Builder::new()
                        .name("vidshrink-recorder-cam-modes".to_string())
                        .spawn(move || {
                            let cancel = Cancel::default();
                            let modes = {
                                let mut cache = cache_bg.lock().unwrap_or_else(|e| e.into_inner());
                                match make_bg() {
                                    Ok(backend) => cache
                                        .modes_of(platform, &device, |p| {
                                            probe_bg(&backend, p, &cancel)
                                        })
                                        .to_vec(),
                                    Err(_) => Vec::new(),
                                }
                            };
                            let mut s = snap_bg.lock().unwrap_or_else(|e| e.into_inner());
                            s.camera_modes = modes;
                        });
                }
                WorkerCommand::Start {
                    request,
                    output,
                    chapter_title_fmt,
                    hide_desktop_icons,
                    icon_state_path,
                } => {
                    if session.is_some() {
                        snapshot.lock().unwrap_or_else(|e| e.into_inner()).starting = false;
                        continue;
                    }
                    level_monitor.deactivate();
                    if let Some(parent) = output.parent() {
                        let _ = fs::create_dir_all(parent);
                    }
                    if hide_desktop_icons && let Some(ref state_path) = icon_state_path {
                        icon_guard = hide_icons(state_path);
                    }
                    let (request, capture_note) = settle(*request);
                    match make_backend()
                        .and_then(|backend| RecorderSession::start(backend, request, &output))
                    {
                        Ok(mut started) => {
                            started.title_chapters(chapter_title_fmt);
                            let prog = started.progress();
                            let sys_state = started.system_audio_state();
                            session = Some(started);
                            last_poll_error = None;
                            let mut s = snapshot.lock().unwrap_or_else(|e| e.into_inner());
                            s.starting = false;
                            s.phase = RecorderPhase::Running;
                            s.progress = prog;
                            s.system_audio_state = sys_state;
                            s.last_error = None;
                            s.status_note = capture_note.map(crate::i18n::tr);
                            s.marks_count = 0;
                            s.mic_open = false;
                        }
                        Err(err) => {
                            release_icons(&mut icon_guard);
                            let mut s = snapshot.lock().unwrap_or_else(|e| e.into_inner());
                            s.starting = false;
                            s.phase = RecorderPhase::Idle;
                            s.last_error = Some(err.to_string());
                        }
                    }
                    if level_want_active {
                        level_monitor.sync_ffmpeg(
                            true,
                            level_want_mic.as_ref(),
                            level_want_sys.as_ref(),
                        );
                    }
                }
                WorkerCommand::Pause => {
                    if let Some(sess) = session.as_mut() {
                        match sess.pause() {
                            Ok(()) => {
                                let mut s = snapshot.lock().unwrap_or_else(|e| e.into_inner());
                                s.phase = RecorderPhase::Paused;
                                s.last_error = None;
                            }
                            Err(err) => {
                                let mut s = snapshot.lock().unwrap_or_else(|e| e.into_inner());
                                s.last_error = Some(err.to_string());
                            }
                        }
                    }
                }
                WorkerCommand::Resume => {
                    if let Some(sess) = session.as_mut() {
                        match sess.resume() {
                            Ok(()) => {
                                let mut s = snapshot.lock().unwrap_or_else(|e| e.into_inner());
                                s.phase = RecorderPhase::Running;
                                s.last_error = None;
                            }
                            Err(err) => {
                                let mut s = snapshot.lock().unwrap_or_else(|e| e.into_inner());
                                s.last_error = Some(err.to_string());
                            }
                        }
                    }
                }
                WorkerCommand::Finish { cancel } => {
                    release_icons(&mut icon_guard);
                    held = finish_active_session(&mut session, &snapshot, &active_cancel, &cancel);
                }
                WorkerCommand::CancelSession => {
                    held = false;
                    last_poll_error = None;
                    release_icons(&mut icon_guard);
                    if let Some(mut sess) = session.take() {
                        let res = sess.cancel();
                        let mut s = snapshot.lock().unwrap_or_else(|e| e.into_inner());
                        s.phase = RecorderPhase::Idle;
                        s.progress = Progress::default();
                        s.system_audio_state = None;
                        s.delivery_busy = false;
                        s.marks_count = 0;
                        if let Err(err) = res {
                            s.last_error = Some(err.to_string());
                        } else {
                            s.last_error = None;
                            s.status_note = Some(crate::i18n::tr("recorder.discarded"));
                        }
                    }
                }
                WorkerCommand::MarkChapter => {
                    if let Some(sess) = session.as_mut() {
                        match sess.mark() {
                            Ok(Some(num)) => {
                                let mut s = snapshot.lock().unwrap_or_else(|e| e.into_inner());
                                s.marks_count = num;
                                s.status_note = Some(crate::i18n::tr_fmt(
                                    "recorder.chapter.marked",
                                    &[&num.to_string()],
                                ));
                            }
                            Ok(None) => {}
                            Err(err) => {
                                let mut s = snapshot.lock().unwrap_or_else(|e| e.into_inner());
                                s.last_error = Some(err.to_string());
                            }
                        }
                    }
                }
                WorkerCommand::SetMicrophone { open } => {
                    if let Some(sess) = session.as_mut()
                        && let Ok(applied) = sess.set_microphone(open)
                        && applied
                    {
                        let mut s = snapshot.lock().unwrap_or_else(|e| e.into_inner());
                        s.mic_open = open;
                    }
                }
                WorkerCommand::Snapshot {
                    request,
                    output,
                    cancel,
                } => {
                    {
                        let mut s = snapshot.lock().unwrap_or_else(|e| e.into_inner());
                        s.snapshot_busy = true;
                    }
                    if let Some(parent) = output.parent() {
                        let _ = fs::create_dir_all(parent);
                    }
                    let res = if let Some(sess) = session.as_mut() {
                        sess.snapshot(&output, &cancel)
                    } else if let Some(req) = request {
                        make_backend()
                            .and_then(|mut b| snapshot::capture(&mut b, &req, &output, &cancel))
                    } else {
                        Err(io::Error::new(
                            io::ErrorKind::InvalidInput,
                            "snapshot requires request",
                        ))
                    };
                    *snapshot_cancel.lock().unwrap_or_else(|e| e.into_inner()) = None;
                    let mut s = snapshot.lock().unwrap_or_else(|e| e.into_inner());
                    s.snapshot_busy = false;
                    match res {
                        Ok(saved) => {
                            let fname = saved
                                .file_name()
                                .and_then(|n| n.to_str())
                                .unwrap_or_default()
                                .to_string();
                            s.last_snapshot_path = Some(saved);
                            s.status_note =
                                Some(crate::i18n::tr_fmt("recorder.snapshot.saved", &[&fname]));
                            s.last_error = None;
                        }
                        Err(err) if err.kind() == io::ErrorKind::Interrupted => {
                            s.last_error = None;
                        }
                        Err(err) => {
                            s.last_error = Some(err.to_string());
                        }
                    }
                }
                WorkerCommand::StartReplay {
                    request,
                    folder,
                    seconds,
                } => {
                    if let Some(mut prev) = replay_rec.take() {
                        let _ = prev.stop();
                    }
                    let _ = fs::create_dir_all(&folder);
                    let (request, _) = settle(*request);
                    match make_backend()
                        .and_then(|b| ReplayRecorder::start(b, &request, &folder, seconds))
                    {
                        Ok(started) => {
                            let secs = started.seconds();
                            replay_rec = Some(started);
                            let mut s = snapshot.lock().unwrap_or_else(|e| e.into_inner());
                            s.replay_running = true;
                            s.replay_seconds = secs;
                            s.last_error = None;
                        }
                        Err(err) => {
                            let mut s = snapshot.lock().unwrap_or_else(|e| e.into_inner());
                            s.replay_running = false;
                            s.last_error = Some(err.to_string());
                        }
                    }
                }
                WorkerCommand::SaveReplay { output, cancel } => {
                    if let Some(parent) = output.parent() {
                        let _ = fs::create_dir_all(parent);
                    }
                    {
                        let mut s = snapshot.lock().unwrap_or_else(|e| e.into_inner());
                        s.delivery_busy = true;
                    }
                    let res = if let Some(rep) = replay_rec.as_mut() {
                        rep.save_with_cancel(&output, &cancel)
                    } else {
                        Err(io::Error::other("replay buffer is not running"))
                    };
                    *active_cancel.lock().unwrap_or_else(|e| e.into_inner()) = None;
                    let mut s = snapshot.lock().unwrap_or_else(|e| e.into_inner());
                    s.delivery_busy = false;
                    match res {
                        Ok(saved) => {
                            let total_bytes =
                                fs::metadata(&saved.path).map(|m| m.len()).unwrap_or(0);
                            let fname = saved
                                .path
                                .file_name()
                                .and_then(|n| n.to_str())
                                .unwrap_or_default()
                                .to_string();
                            s.last_replay_path = Some(saved.path.clone());
                            s.last_result = Some(FinishedRecording {
                                files: vec![saved.path],
                                total_bytes,
                                partial_error: None,
                            });
                            s.status_note =
                                Some(crate::i18n::tr_fmt("recorder.replay.saved", &[&fname]));
                            s.last_error = None;
                        }
                        Err(err) => {
                            s.last_error = Some(err.to_string());
                        }
                    }
                }
                WorkerCommand::StopReplay => {
                    if let Some(mut rep) = replay_rec.take() {
                        let _ = rep.stop();
                    }
                    let mut s = snapshot.lock().unwrap_or_else(|e| e.into_inner());
                    s.replay_running = false;
                }
                WorkerCommand::ScanOrphans { folder } => {
                    let found = find_orphan_captures(&folder).unwrap_or_default();
                    let mut s = snapshot.lock().unwrap_or_else(|e| e.into_inner());
                    s.orphans = found;
                }
                WorkerCommand::RecoverOrphan {
                    source,
                    target,
                    cancel,
                } => {
                    if let Some(parent) = target.parent() {
                        let _ = fs::create_dir_all(parent);
                    }
                    {
                        let mut s = snapshot.lock().unwrap_or_else(|e| e.into_inner());
                        s.delivery_busy = true;
                    }
                    let res = make_backend()
                        .and_then(|mut b| recover_with_cancel(&mut b, &source, &target, &cancel));
                    *active_cancel.lock().unwrap_or_else(|e| e.into_inner()) = None;
                    let mut s = snapshot.lock().unwrap_or_else(|e| e.into_inner());
                    s.delivery_busy = false;
                    match res {
                        Ok(recovered) => {
                            let total_bytes =
                                fs::metadata(&recovered).map(|m| m.len()).unwrap_or(0);
                            let fname = recovered
                                .file_name()
                                .and_then(|n| n.to_str())
                                .unwrap_or_default()
                                .to_string();
                            s.orphans.retain(|p| p != &source);
                            s.last_result = Some(FinishedRecording {
                                files: vec![recovered],
                                total_bytes,
                                partial_error: None,
                            });
                            s.status_note =
                                Some(crate::i18n::tr_fmt("recorder.recover.done", &[&fname]));
                            s.last_error = None;
                        }
                        Err(err) => {
                            s.last_error = Some(crate::i18n::tr_fmt(
                                "recorder.recover.failed",
                                &[&err.to_string()],
                            ));
                        }
                    }
                }
                WorkerCommand::SetLevelMonitoring { active, mic, sys } => {
                    level_want_active = active;
                    level_want_mic = mic;
                    level_want_sys = sys;
                    level_monitor.sync_ffmpeg(
                        active,
                        level_want_mic.as_ref(),
                        level_want_sys.as_ref(),
                    );
                    if !active {
                        let mut s = snapshot.lock().unwrap_or_else(|e| e.into_inner());
                        s.mic_level = 0.0;
                        s.sys_level = 0.0;
                    }
                }
                WorkerCommand::Shutdown => {
                    level_monitor.deactivate();
                    release_icons(&mut icon_guard);
                    if !held && session.is_some() {
                        let cancel = register_cancel(&active_cancel);
                        let done = Arc::new(std::sync::atomic::AtomicBool::new(false));
                        let done_bg = Arc::clone(&done);
                        let cancel_bg = cancel.clone();
                        let _ = thread::spawn(move || {
                            let deadline = std::time::Instant::now() + shutdown_timeout;
                            while !done_bg.load(std::sync::atomic::Ordering::Acquire) {
                                if std::time::Instant::now() >= deadline {
                                    cancel_bg.cancel();
                                    break;
                                }
                                thread::sleep(Duration::from_millis(20));
                            }
                        });
                        finish_active_session(&mut session, &snapshot, &active_cancel, &cancel);
                        done.store(true, std::sync::atomic::Ordering::Release);
                    }
                    drop(session.take());
                    if let Some(mut rep) = replay_rec.take() {
                        let _ = rep.stop();
                    }
                    break;
                }
            }
        }

        if !held && let Some(sess) = session.as_mut() {
            let poll_res = sess.poll();
            let state = sess.state();
            let sys_state = sess.system_audio_state();
            match poll_res {
                Ok(prog) => {
                    last_poll_error = None;
                    let mut s = snapshot.lock().unwrap_or_else(|e| e.into_inner());
                    s.progress = prog;
                    s.system_audio_state = sys_state;
                    s.phase = match state {
                        State::Running => RecorderPhase::Running,
                        State::Paused => RecorderPhase::Paused,
                        State::Stopped => RecorderPhase::Finishing,
                        State::Finished | State::Canceled => RecorderPhase::Idle,
                    };
                }
                Err(err) => {
                    let msg = err.to_string();
                    if last_poll_error.as_deref() != Some(msg.as_str()) {
                        last_poll_error = Some(msg.clone());
                        let mut s = snapshot.lock().unwrap_or_else(|e| e.into_inner());
                        s.last_error = Some(msg);
                    }
                }
            }
            if state == State::Stopped {
                release_icons(&mut icon_guard);
                let cancel = register_cancel(&active_cancel);
                held = finish_active_session(&mut session, &snapshot, &active_cancel, &cancel);
            }
        }

        if level_want_active {
            let (mic_l, sys_l) = level_monitor.poll();
            let mut s = snapshot.lock().unwrap_or_else(|e| e.into_inner());
            if (s.mic_level - mic_l).abs() > 0.005 || (s.sys_level - sys_l).abs() > 0.005 {
                s.mic_level = mic_l;
                s.sys_level = sys_l;
            }
        }

        if let Some(rep) = replay_rec.as_mut()
            && let Ok(false) = rep.running()
        {
            if let Some(mut dead) = replay_rec.take() {
                let _ = dead.stop();
            }
            let mut s = snapshot.lock().unwrap_or_else(|e| e.into_inner());
            s.replay_running = false;
        }
    }
}

fn register_cancel(active_cancel: &Arc<Mutex<Option<Cancel>>>) -> Cancel {
    let cancel = Cancel::default();
    *active_cancel.lock().unwrap_or_else(|e| e.into_inner()) = Some(cancel.clone());
    cancel
}

fn finish_active_session<B: RecordingBackend>(
    session: &mut Option<RecorderSession<B>>,
    snapshot: &Arc<Mutex<RecorderSnapshot>>,
    active_cancel: &Arc<Mutex<Option<Cancel>>>,
    cancel: &Cancel,
) -> bool {
    let Some(sess) = session.as_mut() else {
        return false;
    };
    {
        let mut s = snapshot.lock().unwrap_or_else(|e| e.into_inner());
        s.phase = RecorderPhase::Finishing;
        s.delivery_busy = true;
    }
    let res = sess.finish_with_cancel(cancel);
    *active_cancel.lock().unwrap_or_else(|e| e.into_inner()) = None;
    match res {
        Ok(result) => {
            *session = None;
            let partial_error = match result.outcome {
                RecordOutcome::Complete => None,
                RecordOutcome::Partial(exit) => Some(format!("ffmpeg ({})", exit.code)),
            };
            let total_bytes: u64 = result
                .files
                .iter()
                .filter_map(|p| fs::metadata(p).ok().map(|m| m.len()))
                .sum();
            let mut s = snapshot.lock().unwrap_or_else(|e| e.into_inner());
            s.phase = RecorderPhase::Idle;
            s.delivery_busy = false;
            s.progress = result.progress;
            s.system_audio_state = None;
            s.last_error = None;
            s.status_note = if partial_error.is_some() {
                Some(crate::i18n::tr("recorder.output.partial"))
            } else if result.marks_lost > 0 {
                Some(crate::i18n::tr("recorder.chapter.failed"))
            } else {
                None
            };
            s.last_result = Some(FinishedRecording {
                files: result.files,
                total_bytes,
                partial_error,
            });
        }
        Err(err) => {
            let mut s = snapshot.lock().unwrap_or_else(|e| e.into_inner());
            s.phase = RecorderPhase::Undelivered;
            s.delivery_busy = false;
            s.system_audio_state = None;
            s.last_error = (err.kind() != io::ErrorKind::Interrupted).then(|| err.to_string());
            s.status_note = Some(crate::i18n::tr("rust.ui.recorder.undelivered_note"));
        }
    }
    session.is_some()
}

pub fn format_ticks_mmss(ticks: i64) -> String {
    let total_secs = (ticks.max(0) / vidshrink_recorder::TICKS_PER_SECOND) as u64;
    let mins = total_secs / 60;
    let secs = total_secs % 60;
    format!("{mins:02}:{secs:02}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicBool, Ordering};
    use vidshrink_recorder::session::{Exit, RecordingProcess, Status};

    struct FakeProcess {
        output_path: PathBuf,
        fail_on_poll: bool,
        stopped: bool,
        polls: u64,
    }

    impl RecordingProcess for FakeProcess {
        fn status(&mut self) -> io::Result<Status> {
            self.polls += 1;
            let _ = fs::write(&self.output_path, b"fake-mkv-packet-data");
            let prog = Progress {
                captured_ticks: (self.polls as i64) * vidshrink_recorder::TICKS_PER_SECOND,
                frames: self.polls * 30,
                dropped: 0,
                bytes: 2048 * self.polls,
            };
            if self.fail_on_poll && self.polls >= 2 {
                self.stopped = true;
                return Ok(Status {
                    progress: prog,
                    exit: Some(Exit {
                        code: 1,
                        stderr_tail: "simulated crash".into(),
                    }),
                });
            }
            Ok(Status {
                progress: prog,
                exit: None,
            })
        }

        fn stop(&mut self, _timeout: Duration) -> io::Result<Status> {
            self.stopped = true;
            let _ = fs::write(&self.output_path, b"fake-mkv-packet-data");
            Ok(Status {
                progress: Progress {
                    captured_ticks: 2 * vidshrink_recorder::TICKS_PER_SECOND,
                    frames: 60,
                    dropped: 0,
                    bytes: 4096,
                },
                exit: Some(Exit {
                    code: 0,
                    stderr_tail: String::new(),
                }),
            })
        }

        fn abort(&mut self, _timeout: Duration) -> io::Result<()> {
            self.stopped = true;
            Ok(())
        }
    }

    #[derive(Clone, Default)]
    struct FakeBackend {
        fail_on_poll: Arc<AtomicBool>,
        fail_delivery: Arc<AtomicBool>,
        block_delivery: Arc<AtomicBool>,
    }

    impl RecordingBackend for FakeBackend {
        type Process = FakeProcess;

        fn start(&mut self, args: &[String], _timeout: Duration) -> io::Result<Self::Process> {
            let out = args.last().map(PathBuf::from).unwrap_or_default();
            if let Some(parent) = out.parent() {
                let _ = fs::create_dir_all(parent);
            }
            fs::write(&out, b"fake-mkv-header")?;
            Ok(FakeProcess {
                output_path: out,
                fail_on_poll: self.fail_on_poll.load(Ordering::Relaxed),
                stopped: false,
                polls: 0,
            })
        }

        fn run(&mut self, args: &[String], cancel: &Cancel) -> io::Result<Exit> {
            if self.fail_delivery.load(Ordering::Relaxed) {
                return Err(io::Error::other("disk full"));
            }
            while self.block_delivery.load(Ordering::Relaxed) {
                if cancel.is_canceled() {
                    return Err(io::Error::new(io::ErrorKind::Interrupted, "canceled"));
                }
                thread::sleep(Duration::from_millis(5));
            }
            if let Some(out) = args.last() {
                let p = Path::new(out);
                if let Some(parent) = p.parent() {
                    let _ = fs::create_dir_all(parent);
                }
                fs::write(p, b"fake-delivered-output")?;
            }
            Ok(Exit {
                code: 0,
                stderr_tail: String::new(),
            })
        }

        fn has_packet(&mut self, path: &Path, _cancel: &Cancel) -> io::Result<bool> {
            Ok(path.is_file())
        }
    }

    fn temp_rec_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "vidshrink-rec-test-{tag}-{}-{}",
            std::process::id(),
            crate::storage::now_unix_ms()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("mkdir");
        dir
    }

    fn sample_request() -> RecorderRequest {
        RecorderRequest {
            platform: HostPlatform::Windows,
            target: RecorderTargetKind::Screen,
            container: RecorderContainer::Mp4,
            fps: 30,
            video_codec: DEFAULT_VIDEO_CODEC.into(),
            preset: DEFAULT_PRESET.into(),
            ..RecorderRequest::default()
        }
    }

    fn wait_until(timeout: Duration, mut pred: impl FnMut() -> bool) -> bool {
        let deadline = std::time::Instant::now() + timeout;
        while std::time::Instant::now() < deadline {
            if pred() {
                return true;
            }
            thread::sleep(Duration::from_millis(20));
        }
        pred()
    }

    #[test]
    fn unusable_desktop_duplication_falls_back_before_recording() {
        let request = RecorderRequest {
            platform: HostPlatform::Windows,
            target: RecorderTargetKind::Region,
            region: Some(RecorderRegion {
                x: 0,
                y: 0,
                width: 640,
                height: 480,
            }),
            dda_outputs: vec![DdaOutput {
                index: 0,
                x: 0,
                y: 0,
                width: 1920,
                height: 1080,
                hdr: false,
                display: None,
                sdr_white_nits: None,
            }],
            ..RecorderRequest::default()
        };
        let (chosen, _) = hdr::choose_capture(request, true);
        assert_eq!(chosen.capture, RecorderCapture::Ddagrab);
        let keep = |r| (r, HdrCodecOutcome::Unchanged);
        let (kept, note) = settle_capture_with(chosen.clone(), |_| true, keep);
        assert_eq!((kept.capture, note), (RecorderCapture::Ddagrab, None));
        let (fallen, note) = settle_capture_with(chosen, |_| false, keep);
        assert_eq!(fallen.capture, RecorderCapture::Gdigrab);
        assert_eq!(note, Some("recorder.capture.fallback-unavailable"));
    }

    #[test]
    fn worker_fake_backend_start_pause_resume_finish() {
        let dir = temp_rec_dir("flow");
        let output = dir.join("out.mp4");
        let fail_flag = Arc::new(AtomicBool::new(false));
        let backend = FakeBackend {
            fail_on_poll: fail_flag,
            ..FakeBackend::default()
        };
        let mut worker =
            RecorderWorker::spawn_with_factory(move || Ok(backend.clone()), |_, _, _| None);
        worker.start(
            sample_request(),
            output.clone(),
            "Chapter {0}".into(),
            false,
            None,
        );
        assert!(wait_until(Duration::from_secs(3), || {
            worker.snapshot().phase == RecorderPhase::Running
        }));
        worker.pause();
        assert!(wait_until(Duration::from_secs(3), || {
            worker.snapshot().phase == RecorderPhase::Paused
        }));
        worker.resume();
        assert!(wait_until(Duration::from_secs(3), || {
            worker.snapshot().phase == RecorderPhase::Running
        }));
        worker.finish();
        assert!(wait_until(Duration::from_secs(3), || {
            worker.snapshot().phase == RecorderPhase::Idle
                && worker.snapshot().last_result.is_some()
        }));
        let snap = worker.snapshot();
        let res = snap.last_result.expect("result");
        assert!(res.partial_error.is_none());
        assert_eq!(res.files, vec![output.clone()]);
        assert!(output.is_file());
        worker.shutdown();
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn worker_fake_backend_cancel_leaves_no_output() {
        let dir = temp_rec_dir("cancel");
        let output = dir.join("canceled.mp4");
        let backend = FakeBackend {
            fail_on_poll: Arc::new(AtomicBool::new(false)),
            ..FakeBackend::default()
        };
        let mut worker =
            RecorderWorker::spawn_with_factory(move || Ok(backend.clone()), |_, _, _| None);
        worker.start(
            sample_request(),
            output.clone(),
            "Chapter {0}".into(),
            false,
            None,
        );
        assert!(wait_until(Duration::from_secs(3), || {
            worker.snapshot().phase == RecorderPhase::Running
        }));
        worker.cancel_session();
        assert!(wait_until(Duration::from_secs(3), || {
            worker.snapshot().phase == RecorderPhase::Idle
        }));
        assert!(!output.exists());
        worker.shutdown();
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn worker_fake_backend_crashed_capture_delivers_partial() {
        let dir = temp_rec_dir("partial");
        let output = dir.join("partial.mp4");
        let backend = FakeBackend {
            fail_on_poll: Arc::new(AtomicBool::new(true)),
            ..FakeBackend::default()
        };
        let mut worker =
            RecorderWorker::spawn_with_factory(move || Ok(backend.clone()), |_, _, _| None);
        worker.start(
            sample_request(),
            output.clone(),
            "Chapter {0}".into(),
            false,
            None,
        );
        assert!(wait_until(Duration::from_secs(4), || {
            worker.snapshot().phase == RecorderPhase::Idle
                && worker.snapshot().last_result.is_some()
        }));
        let res = worker.snapshot().last_result.expect("partial result");
        assert!(res.partial_error.is_some());
        assert!(output.is_file());
        worker.shutdown();
        let _ = fs::remove_dir_all(&dir);
    }

    fn running_worker(backend: &FakeBackend, output: &Path) -> RecorderWorker {
        let backend = backend.clone();
        let worker =
            RecorderWorker::spawn_with_factory(move || Ok(backend.clone()), |_, _, _| None);
        worker.start(
            sample_request(),
            output.to_path_buf(),
            "Chapter {0}".into(),
            false,
            None,
        );
        assert!(wait_until(Duration::from_secs(3), || {
            worker.snapshot().phase == RecorderPhase::Running
        }));
        worker
    }

    #[test]
    fn failed_delivery_keeps_the_capture_and_can_be_retried() {
        let dir = temp_rec_dir("retry");
        let output = dir.join("retry.mp4");
        let backend = FakeBackend::default();
        backend.fail_delivery.store(true, Ordering::Relaxed);
        let mut worker = running_worker(&backend, &output);
        worker.finish();
        assert!(wait_until(Duration::from_secs(3), || {
            worker.snapshot().phase == RecorderPhase::Undelivered
        }));
        assert!(worker.snapshot().last_error.is_some());
        backend.fail_delivery.store(false, Ordering::Relaxed);
        worker.finish();
        assert!(wait_until(Duration::from_secs(3), || {
            worker.snapshot().last_result.is_some()
        }));
        assert_eq!(worker.snapshot().phase, RecorderPhase::Idle);
        assert!(output.is_file());
        worker.shutdown();
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn failed_delivery_at_shutdown_leaves_a_recoverable_capture() {
        let dir = temp_rec_dir("exit-keep");
        let output = dir.join("exit.mp4");
        let backend = FakeBackend::default();
        backend.fail_delivery.store(true, Ordering::Relaxed);
        let mut worker = running_worker(&backend, &output);
        worker.shutdown();
        assert!(!output.exists());
        assert_eq!(find_orphan_captures(&dir).expect("scan").len(), 1);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn canceled_delivery_waits_for_the_user() {
        for crash in [false, true] {
            let dir = temp_rec_dir(if crash { "hold-crash" } else { "hold" });
            let output = dir.join("hold.mp4");
            let backend = FakeBackend::default();
            backend.block_delivery.store(true, Ordering::Relaxed);
            backend.fail_on_poll.store(crash, Ordering::Relaxed);
            let mut worker = running_worker(&backend, &output);
            if !crash {
                worker.finish();
            }
            assert!(wait_until(Duration::from_secs(4), || {
                worker.snapshot().delivery_busy
            }));
            worker.cancel_delivery();
            assert!(wait_until(Duration::from_secs(3), || {
                worker.snapshot().phase == RecorderPhase::Undelivered
            }));
            thread::sleep(WORKER_POLL_INTERVAL * 3);
            assert_eq!(worker.snapshot().phase, RecorderPhase::Undelivered);
            assert!(!worker.snapshot().delivery_busy);
            worker.cancel_session();
            assert!(wait_until(Duration::from_secs(3), || {
                worker.snapshot().phase == RecorderPhase::Idle
            }));
            assert!(!output.exists());
            assert!(find_orphan_captures(&dir).expect("scan").is_empty());
            worker.shutdown();
            let _ = fs::remove_dir_all(&dir);
        }
    }

    #[test]
    fn worker_shutdown_finishes_active_recording_cleanly() {
        let dir = temp_rec_dir("shutdown");
        let output = dir.join("graceful.mp4");
        let backend = FakeBackend {
            fail_on_poll: Arc::new(AtomicBool::new(false)),
            ..FakeBackend::default()
        };
        let mut worker =
            RecorderWorker::spawn_with_factory(move || Ok(backend.clone()), |_, _, _| None);
        worker.start(
            sample_request(),
            output.clone(),
            "Chapter {0}".into(),
            false,
            None,
        );
        assert!(wait_until(Duration::from_secs(3), || {
            worker.snapshot().phase == RecorderPhase::Running
        }));
        worker.shutdown();
        assert!(output.is_file());
        assert!(find_orphan_captures(&dir).unwrap_or_default().is_empty());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn recorder_settings_migrates_legacy_csharp_fields() {
        let legacy = r#"{
            "containerChoice": "Mkv",
            "hdrToSdr": false,
            "fps": 60,
            "quality": 18.0,
            "showCursor": false,
            "pushToTalk": true,
            "replaySeconds": 60
        }"#;
        let migrated = RecorderSettings::parse_json(legacy);
        assert_eq!(migrated.container, RecorderContainer::Mp4);
        assert!(migrated.hdr_to_sdr);
        assert_eq!(migrated.fps, 60);
        assert_eq!(migrated.quality, 18.0);
        assert!(!migrated.show_cursor);
        assert!(migrated.push_to_talk);
        assert_eq!(migrated.replay_seconds, 60);

        let explicit_off = r#"{
            "containerFormat": "Mkv",
            "hdrToSdr": false,
            "hdrToSdrDefaultOn": true
        }"#;
        let parsed = RecorderSettings::parse_json(explicit_off);
        assert_eq!(parsed.container, RecorderContainer::Mkv);
        assert!(!parsed.hdr_to_sdr);

        let dir = temp_rec_dir("settings-rt");
        parsed.save_to(&dir).expect("save");
        let reloaded = RecorderSettings::load_from(&dir);
        assert_eq!(reloaded.container, parsed.container);
        assert_eq!(reloaded.hdr_to_sdr, parsed.hdr_to_sdr);
        assert_eq!(reloaded.fps, parsed.fps);
        assert_eq!(reloaded.replay_seconds, parsed.replay_seconds);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    #[ignore = "gercek ekran kaydi (5 sn)"]
    fn real_screen_5s_capture_probe_and_cleanup() {
        let dir = temp_rec_dir("real-5s");
        let output = dir.join("screen_5s.mp4");
        let screens = crate::recorder_targets::enumerate_screens();
        let req = RecorderRequest {
            platform: HostPlatform::current(),
            target: RecorderTargetKind::Screen,
            fps: 30,
            screens,
            container: RecorderContainer::Mp4,
            video_codec: DEFAULT_VIDEO_CODEC.into(),
            preset: DEFAULT_PRESET.into(),
            ..RecorderRequest::default()
        };
        let mut worker = RecorderWorker::spawn_ffmpeg();
        worker.start(req, output.clone(), "Chapter {0}".into(), false, None);
        assert!(
            wait_until(Duration::from_secs(15), || {
                worker.snapshot().phase == RecorderPhase::Running
            }),
            "real screen recording failed to start: {:?}",
            worker.snapshot().last_error
        );
        thread::sleep(Duration::from_secs(5));
        worker.finish();
        assert!(
            wait_until(Duration::from_secs(20), || {
                worker.snapshot().phase == RecorderPhase::Idle
                    && worker.snapshot().last_result.is_some()
            }),
            "real screen recording failed to finish: {:?}",
            worker.snapshot().last_error
        );
        assert!(output.is_file(), "output file missing");
        let tools = Tools::locate(None).expect("locate tools");
        let probe = std::process::Command::new(&tools.ffprobe)
            .args([
                "-v",
                "error",
                "-select_streams",
                "v:0",
                "-count_frames",
                "-show_entries",
                "stream=nb_read_frames,duration,width,height,r_frame_rate:format=duration,size",
                "-of",
                "default=noprint_wrappers=1",
            ])
            .arg(&output)
            .output()
            .expect("run ffprobe");
        assert!(probe.status.success(), "ffprobe failed");
        let probe_text = String::from_utf8_lossy(&probe.stdout);
        println!("FFPROBE_REAL_5S_START\n{probe_text}FFPROBE_REAL_5S_END");
        worker.shutdown();
        let _ = fs::remove_dir_all(&dir);
        assert!(!output.exists(), "output file must be deleted after probe");
    }

    #[test]
    fn icon_guard_restored_on_finish_cancel_crash_and_shutdown() {
        use std::sync::atomic::AtomicUsize;

        struct FakeGuard(Arc<AtomicUsize>);
        impl IconGuard for FakeGuard {
            fn restore(&mut self) {
                self.0.fetch_add(1, Ordering::SeqCst);
            }
        }
        impl Drop for FakeGuard {
            fn drop(&mut self) {}
        }

        for mode in ["finish", "cancel", "crash", "shutdown"] {
            let dir = temp_rec_dir(&format!("icons-{mode}"));
            let output = dir.join("rec.mp4");
            let state_marker = dir.join("masaustu-simgeleri.gizlendi");
            let restores = Arc::new(AtomicUsize::new(0));
            let restores_cb = Arc::clone(&restores);
            let backend = FakeBackend {
                fail_on_poll: Arc::new(AtomicBool::new(mode == "crash")),
                fail_delivery: Arc::new(AtomicBool::new(false)),
                block_delivery: Arc::new(AtomicBool::new(false)),
            };
            let mut worker = RecorderWorker::spawn_with_hooks(
                move || Ok(backend.clone()),
                |_, _, _| None,
                move |_| Some(Box::new(FakeGuard(Arc::clone(&restores_cb))) as Box<dyn IconGuard>),
                |request| (request, None),
                Duration::from_secs(2),
            );
            worker.start(
                sample_request(),
                output.clone(),
                "Chapter {0}".into(),
                true,
                Some(state_marker),
            );
            let launched = worker.snapshot();
            assert!(launched.starting || launched.phase != RecorderPhase::Idle);
            assert!(wait_until(Duration::from_secs(3), || {
                worker.snapshot().phase == RecorderPhase::Running
            }));
            match mode {
                "finish" => {
                    worker.finish();
                    assert!(wait_until(Duration::from_secs(3), || {
                        worker.snapshot().phase == RecorderPhase::Idle
                    }));
                }
                "cancel" => {
                    worker.cancel_session();
                    assert!(wait_until(Duration::from_secs(3), || {
                        worker.snapshot().phase == RecorderPhase::Idle
                    }));
                }
                "crash" => {
                    assert!(wait_until(Duration::from_secs(4), || {
                        worker.snapshot().phase == RecorderPhase::Idle
                    }));
                }
                "shutdown" => {
                    worker.shutdown();
                }
                _ => unreachable!(),
            }
            worker.shutdown();
            assert_eq!(
                restores.load(Ordering::SeqCst),
                1,
                "icon guard must be restored on {mode}"
            );
            let _ = fs::remove_dir_all(&dir);
        }
    }

    #[test]
    fn shutdown_delivery_timeout_leaves_orphan_recoverable() {
        #[derive(Clone)]
        struct SlowDeliverBackend;
        impl RecordingBackend for SlowDeliverBackend {
            type Process = FakeProcess;
            fn start(&mut self, args: &[String], _timeout: Duration) -> io::Result<Self::Process> {
                let out = args.last().map(PathBuf::from).unwrap_or_default();
                if let Some(parent) = out.parent() {
                    let _ = fs::create_dir_all(parent);
                }
                fs::write(&out, b"fake-mkv-header")?;
                Ok(FakeProcess {
                    output_path: out,
                    fail_on_poll: false,
                    stopped: false,
                    polls: 0,
                })
            }
            fn run(&mut self, _args: &[String], cancel: &Cancel) -> io::Result<Exit> {
                let deadline = std::time::Instant::now() + Duration::from_secs(5);
                while std::time::Instant::now() < deadline {
                    if cancel.is_canceled() {
                        return Err(io::Error::new(io::ErrorKind::Interrupted, "canceled"));
                    }
                    thread::sleep(Duration::from_millis(15));
                }
                Ok(Exit {
                    code: 0,
                    stderr_tail: String::new(),
                })
            }
            fn has_packet(&mut self, path: &Path, _cancel: &Cancel) -> io::Result<bool> {
                Ok(path.is_file())
            }
        }

        let dir = temp_rec_dir("shutdown-timeout");
        let output = dir.join("slow.mp4");
        let mut worker = RecorderWorker::spawn_with_hooks(
            || Ok(SlowDeliverBackend),
            |_, _, _| None,
            |_| None,
            |request| (request, None),
            Duration::from_millis(150),
        );
        worker.start(
            sample_request(),
            output.clone(),
            "Chapter {0}".into(),
            false,
            None,
        );
        assert!(wait_until(Duration::from_secs(3), || {
            worker.snapshot().phase == RecorderPhase::Running
        }));
        let started = std::time::Instant::now();
        worker.shutdown();
        assert!(
            started.elapsed() < Duration::from_secs(2),
            "shutdown must not wait indefinitely"
        );
        assert!(!output.exists());
        assert!(
            !find_orphan_captures(&dir).unwrap_or_default().is_empty(),
            "timed-out shutdown must leave orphan capture recoverable"
        );
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn validation_errors_translate_by_kind_not_message() {
        let cases = [
            (
                RecorderRequest {
                    target: RecorderTargetKind::AudioOnly,
                    container: RecorderContainer::Gif,
                    ..sample_request()
                },
                "out.gif",
                vec![
                    ValidationKind::AudioOnlyGif,
                    ValidationKind::AudioInputRequired,
                ],
            ),
            (
                RecorderRequest {
                    target: RecorderTargetKind::Window,
                    window_title: None,
                    ..sample_request()
                },
                "out.mp4",
                vec![ValidationKind::WindowTitleRequired],
            ),
            (
                RecorderRequest {
                    target: RecorderTargetKind::Device,
                    device: None,
                    ..sample_request()
                },
                "out.mp4",
                vec![ValidationKind::DeviceRequired],
            ),
            (
                RecorderRequest {
                    target: RecorderTargetKind::Region,
                    region: Some(RecorderRegion {
                        x: 0,
                        y: 0,
                        width: 101,
                        height: 100,
                    }),
                    ..sample_request()
                },
                "out.mp4",
                vec![ValidationKind::OddDimensions(DimensionTarget::Region)],
            ),
            (
                RecorderRequest {
                    fps: 0,
                    ..sample_request()
                },
                "out.mp4",
                vec![ValidationKind::FrameRateNonPositive],
            ),
        ];

        for (req, path, expected_kinds) in cases {
            let errs = arguments::validate(&req, path);
            for expected in expected_kinds {
                let err = errs
                    .iter()
                    .find(|e| e.kind == expected)
                    .expect("expected validation kind");
                let text = localize_validation_error(err);
                assert!(!text.is_empty());
                assert_ne!(text, err.message());
            }
        }
    }

    #[test]
    fn hdr_dda_output_selects_ddagrab_and_carries_sdr_white_nits() {
        let settings = RecorderSettings {
            target: RecorderTargetKind::Screen,
            screen_index: 0,
            hdr_to_sdr: true,
            ..RecorderSettings::default()
        };
        let screens = vec![ScreenBounds {
            index: 0,
            x: 0,
            y: 0,
            width: 3840,
            height: 2160,
        }];
        let dda = vec![DdaOutput {
            index: 0,
            x: 0,
            y: 0,
            width: 3840,
            height: 2160,
            hdr: true,
            sdr_white_nits: Some(240.0),
            display: None,
        }];
        let devices = unloaded(HostPlatform::current());
        let dir = temp_rec_dir("hdr-sdr-white");
        let (req, _) =
            build_recorder_request(&settings, &devices, &screens, &dda, &dir).expect("valid");
        assert_eq!(hdr::sdr_white(&req), 240.0);
        if HostPlatform::current() == HostPlatform::Windows {
            assert_eq!(req.capture, vidshrink_recorder::RecorderCapture::Ddagrab);
            let args =
                arguments::build(&req, &dir.join("out.mp4").to_string_lossy()).expect("args");
            assert!(
                args.iter().any(|a| a.contains("ddagrab=")),
                "expected ddagrab input with HDR screen: {args:?}"
            );
        }
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn schedule_wall_clock_and_repeat_roundtrip() {
        let now = name_date_to_ticks(NameDate {
            year: 2026,
            month: 12,
            day: 31,
            hour: 10,
            minute: 15,
            second: 0,
        });
        assert_eq!(format_schedule_ticks(now), "2026-12-31 10:15");
        let t = schedule::parse_time("14:30").expect("valid time");
        let anchor = schedule::first(now, t, ScheduleRepeat::Daily, Weekday::Thursday)
            .expect("first anchor");
        assert_eq!(format_schedule_ticks(anchor), "2026-12-31 14:30");
        let at_fire = anchor + 15 * vidshrink_recorder::TICKS_PER_SECOND;
        let due = schedule::latest(anchor, ScheduleRepeat::Daily, at_fire).expect("due");
        assert!(at_fire - due <= schedule::LATE_LIMIT_TICKS);
        let next = schedule::upcoming(anchor, ScheduleRepeat::Daily, at_fire).expect("next");
        assert_eq!(format_schedule_ticks(next), "2027-01-01 14:30");

        let json = r#"{
            "scheduleRepeat": "Weekly",
            "scheduleTime": "21:45",
            "scheduleDay": "Friday",
            "scheduleAtTicks": 639398895000000000,
            "showMagnifier": true
        }"#;
        let parsed = RecorderSettings::parse_json(json);
        assert_eq!(parsed.schedule_repeat, ScheduleRepeat::Weekly);
        assert_eq!(parsed.schedule_time, "21:45");
        assert_eq!(parsed.schedule_day, Weekday::Friday);
        assert_eq!(parsed.schedule_at_ticks, Some(639_398_895_000_000_000));
        assert!(parsed.show_magnifier);
    }
}
