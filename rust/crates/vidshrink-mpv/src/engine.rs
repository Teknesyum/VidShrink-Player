use crate::ffi::{
    LibMpv, MPV_END_FILE_REASON_ERROR, MPV_ERROR_OPTION_NOT_FOUND, MPV_EVENT_END_FILE,
    MPV_EVENT_FILE_LOADED, MPV_EVENT_LOG_MESSAGE, MPV_EVENT_PROPERTY_CHANGE, MPV_EVENT_SHUTDOWN,
    MPV_EVENT_VIDEO_RECONFIG, MPV_FORMAT_DOUBLE, MPV_FORMAT_FLAG, MPV_FORMAT_INT64,
    MPV_RENDER_FRAME_INFO_PRESENT, MPV_RENDER_FRAME_INFO_REDRAW, MPV_RENDER_PARAM_API_TYPE,
    MPV_RENDER_PARAM_BLOCK_FOR_TARGET_TIME, MPV_RENDER_PARAM_INVALID,
    MPV_RENDER_PARAM_NEXT_FRAME_INFO, MPV_RENDER_PARAM_SW_FORMAT, MPV_RENDER_PARAM_SW_POINTER,
    MPV_RENDER_PARAM_SW_SIZE, MPV_RENDER_PARAM_SW_STRIDE, MPV_RENDER_UPDATE_FRAME,
    mpv_event_end_file, mpv_event_log_message, mpv_event_property, mpv_handle, mpv_render_context,
    mpv_render_frame_info, mpv_render_param,
};
use crate::locator::{MpvLocateError, locate_libmpv};
use crate::vulkan_probe::has_vulkan_device;
use parking_lot::{Condvar, Mutex};
use std::collections::VecDeque;
use std::ffi::{CStr, CString, c_char, c_int, c_void};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};
use thiserror::Error;

const PROP_EOF_ID: u64 = 1;
const PROP_TIME_ID: u64 = 2;
const PROP_PAUSE_ID: u64 = 3;
const LOG_CAPACITY: usize = 64;
const LINUX_AUDIO_OUTPUTS: &str = "pulse,pipewire,alsa,jack";
const TONE_MAP_LABEL: &str = "vstone";
const ROTATE_LABEL: &str = "vsrotate";
const MIRROR_LABEL: &str = "vsmirror";
const COLOR_LABEL: &str = "vscolor";
const HUE_LABEL: &str = "vshue";
const SHARP_LABEL: &str = "vssharp";
const CROP_LABEL: &str = "vscrop";
const NORMALIZE_LABEL: &str = "vsnorm";
const SILENCE_LABEL: &str = "vssilence";
const SPDIF_CODECS: &str = "ac3,eac3,dts,dts-hd,truehd";
const HUE_SPAN: f64 = 1.8;
const SHARP_SPAN: f64 = 0.015;
const REMOTE_SCHEMES: [&str; 6] = [
    "http://", "https://", "rtsp://", "rtmp://", "srt://", "udp://",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum AspectRatioOverride {
    #[default]
    Auto,
    Ratio16x9,
    Ratio4x3,
    Ratio21x9,
    Ratio1x1,
    Ratio9x16,
}

impl AspectRatioOverride {
    pub const ALL: [Self; 6] = [
        Self::Auto,
        Self::Ratio16x9,
        Self::Ratio4x3,
        Self::Ratio21x9,
        Self::Ratio1x1,
        Self::Ratio9x16,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Auto => "Oto",
            Self::Ratio16x9 => "16:9",
            Self::Ratio4x3 => "4:3",
            Self::Ratio21x9 => "21:9",
            Self::Ratio1x1 => "1:1",
            Self::Ratio9x16 => "9:16",
        }
    }

    pub fn mpv_value(self) -> &'static str {
        match self {
            Self::Auto => "-1",
            Self::Ratio16x9 => "16:9",
            Self::Ratio4x3 => "4:3",
            Self::Ratio21x9 => "21:9",
            Self::Ratio1x1 => "1:1",
            Self::Ratio9x16 => "9:16",
        }
    }

    pub fn next(self) -> Self {
        match self {
            Self::Auto => Self::Ratio16x9,
            Self::Ratio16x9 => Self::Ratio4x3,
            Self::Ratio4x3 => Self::Ratio21x9,
            Self::Ratio21x9 => Self::Ratio1x1,
            Self::Ratio1x1 => Self::Ratio9x16,
            Self::Ratio9x16 => Self::Auto,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MpvOptions {
    pub hwdec: HardwareDecoding,
    pub media_controls: bool,
}

impl Default for MpvOptions {
    fn default() -> Self {
        Self {
            hwdec: HardwareDecoding::No,
            media_controls: true,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Chapter {
    pub index: usize,
    pub time_seconds: f64,
    pub title: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct PictureAdjust {
    pub brightness: i32,
    pub contrast: i32,
    pub saturation: i32,
    pub gamma: i32,
    pub hue: i32,
    pub sharpness: i32,
    pub deinterlace: bool,
    pub crop_percent: i32,
}

impl PictureAdjust {
    pub fn clamped(self) -> Self {
        Self {
            brightness: self.brightness.clamp(-100, 100),
            contrast: self.contrast.clamp(-100, 100),
            saturation: self.saturation.clamp(-100, 100),
            gamma: self.gamma.clamp(-100, 100),
            hue: self.hue.clamp(-100, 100),
            sharpness: self.sharpness.clamp(-100, 100),
            deinterlace: self.deinterlace,
            crop_percent: self.crop_percent.clamp(0, 20),
        }
    }

    pub fn is_neutral(self) -> bool {
        self == Self::default()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct SoundAdjust {
    pub normalize: bool,
    pub boost_200: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AudioDevice {
    pub name: String,
    pub description: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct AudioOutputConfig {
    pub passthrough: bool,
    pub exclusive: bool,
    pub stereo_downmix: bool,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SilenceSkipConfig {
    pub enabled: bool,
    pub threshold_db: f64,
    pub min_seconds: f64,
    pub rush_speed: f64,
}

impl Default for SilenceSkipConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            threshold_db: -35.0,
            min_seconds: 0.6,
            rush_speed: 2.5,
        }
    }
}

impl SilenceSkipConfig {
    pub fn clamped(self) -> Self {
        Self {
            enabled: self.enabled,
            threshold_db: self.threshold_db.clamp(-80.0, -10.0),
            min_seconds: self.min_seconds.clamp(0.1, 10.0),
            rush_speed: self.rush_speed.clamp(1.25, 4.0),
        }
    }
}

#[derive(Default)]
struct SilenceRuntime {
    cfg: SilenceSkipConfig,
    seen_start: Option<String>,
    seen_end: Option<String>,
    rushing: bool,
    rest_speed: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlaybackTrackKind {
    Video,
    Audio,
    Subtitle,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlaybackTrack {
    pub id: i64,
    pub kind: PlaybackTrackKind,
    pub title: Option<String>,
    pub lang: Option<String>,
    pub external: bool,
    pub selected: bool,
}

#[derive(Debug, Clone, Default)]
pub struct MediaDetails {
    pub video_codec: Option<String>,
    pub width: u32,
    pub height: u32,
    pub fps: f64,
    pub video_bitrate_bps: f64,
    pub audio_codec: Option<String>,
    pub audio_channels: i64,
    pub audio_sample_rate: i64,
    pub primaries: Option<String>,
    pub transfer: Option<String>,
    pub bit_depth: u32,
    pub dolby_vision_profile: i64,
}

impl MediaDetails {
    pub fn dynamic_range(&self) -> Option<&'static str> {
        if self.dolby_vision_profile > 0 {
            return Some("Dolby Vision");
        }
        let transfer = self.transfer.as_deref()?.trim().to_ascii_lowercase();
        if transfer.is_empty() {
            return None;
        }
        match transfer.as_str() {
            "pq" => Some("HDR10"),
            "hlg" => Some("HLG"),
            _ => Some("SDR"),
        }
    }

    pub fn color_summary(&self) -> String {
        let mut parts: Vec<String> = Vec::with_capacity(3);
        if let Some(p) = self.primaries.as_deref().and_then(format_color_name) {
            parts.push(p);
        }
        if let Some(t) = self.transfer.as_deref().and_then(format_color_name) {
            parts.push(t);
        }
        if self.bit_depth > 0 {
            parts.push(format!("{} bit", self.bit_depth));
        }
        parts.join(" · ")
    }
}

pub fn is_hdr_transfer(transfer: &str) -> bool {
    matches!(transfer.trim().to_ascii_lowercase().as_str(), "pq" | "hlg")
}

pub fn normalize_target(path_or_url: &str) -> String {
    let trimmed = path_or_url.trim();
    let lower = trimmed.to_ascii_lowercase();
    if lower.starts_with("edl://")
        || lower.starts_with("av://")
        || REMOTE_SCHEMES.iter().any(|s| lower.starts_with(s))
    {
        return trimmed.to_string();
    }
    std::path::absolute(trimmed)
        .map(|p| p.to_string_lossy().into_owned())
        .unwrap_or_else(|_| trimmed.to_string())
}

pub fn bit_depth_of(pixel_format: &str) -> u32 {
    let mut name = pixel_format.trim().to_ascii_lowercase();
    if name.is_empty() {
        return 0;
    }
    if name.ends_with("le") || name.ends_with("be") {
        name.truncate(name.len() - 2);
    }
    if name.len() == 4
        && let Some(rest) = name.strip_prefix("p0")
        && let Ok(bits) = rest.parse::<u32>()
        && (9..=16).contains(&bits)
    {
        return bits;
    }
    let planar = name.starts_with("yuv") || name.starts_with("gbr");
    if planar
        && let Some(at) = name.rfind('p')
        && at > 0
    {
        let tail = &name[at + 1..];
        if tail.is_empty() {
            return 8;
        }
        if let Ok(bits) = tail.parse::<u32>()
            && (9..=16).contains(&bits)
        {
            return bits;
        }
        return 0;
    }
    match name.as_str() {
        "nv12" | "nv21" | "rgb24" | "bgr24" | "rgba" | "bgra" | "rgb0" | "bgr0" | "gray"
        | "yuyv422" | "uyvy422" => 8,
        _ => 0,
    }
}

fn format_color_name(raw: &str) -> Option<String> {
    let name = raw.trim().to_ascii_lowercase();
    if name.is_empty() || name == "unknown" || name == "auto" {
        return None;
    }
    if let Some(rest) = name.strip_prefix("bt.") {
        return Some(format!("BT.{rest}"));
    }
    Some(match name.as_str() {
        "pq" => "PQ".to_string(),
        "hlg" => "HLG".to_string(),
        "srgb" => "sRGB".to_string(),
        "dci-p3" => "DCI-P3".to_string(),
        "display-p3" => "Display P3".to_string(),
        _ => name,
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HardwareDecoding {
    No,
    AutoCopy,
}

impl HardwareDecoding {
    pub fn as_mpv_value(self) -> &'static str {
        match self {
            Self::No => "no",
            Self::AutoCopy => "auto-copy",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SeekPrecision {
    Keyframe,
    Exact,
}

#[derive(Debug, Clone)]
pub struct VideoFrame {
    pub width: u32,
    pub height: u32,
    pub bgra: Vec<u8>,
    pub serial: u64,
    pub pts_seconds: f64,
    pub alpha_all_opaque: bool,
    pub is_new_frame: bool,
}

#[derive(Debug, Clone, Default)]
pub struct PlaybackStats {
    pub frames_rendered: u64,
    pub frames_overwritten: u64,
    pub mpv_render_avg_ms: f64,
    pub mpv_render_max_ms: f64,
    pub mpv_alpha_avg_ms: f64,
    pub mpv_alpha_max_ms: f64,
    pub vo_dropped_frames: i64,
    pub decoder_dropped_frames: i64,
    pub vo_delayed_frames: i64,
    pub hwdec_current: String,
    pub video_bitrate_bps: f64,
    pub estimated_vf_fps: f64,
    pub av_offset_seconds: f64,
    pub video_width: u32,
    pub video_height: u32,
    pub render_width: u32,
    pub render_height: u32,
    pub alpha_all_opaque: bool,
    pub position_seconds: f64,
    pub duration_seconds: f64,
    pub is_open: bool,
    pub is_paused: bool,
    pub eof_reached: bool,
    pub last_error: Option<String>,
}

#[derive(Debug, Error)]
pub enum MpvError {
    #[error(transparent)]
    Locate(#[from] MpvLocateError),
    #[error("libmpv yüklenemedi ({path}): {source}")]
    Load {
        path: PathBuf,
        source: libloading::Error,
    },
    #[error("mpv_create boş işaretçi döndürdü")]
    CreateFailed,
    #[error("mpv '{op}' çağrısı başarısız ({code}): {message}")]
    Api {
        op: &'static str,
        code: c_int,
        message: String,
    },
    #[error("metin içinde boş bayt var")]
    NullByte,
    #[error("medya açılamadı: {0}")]
    OpenFailed(String),
    #[error("medya açma zaman aşımına uğradı")]
    OpenTimedOut,
    #[error("oynatma motoru kapatıldı")]
    Closed,
}

struct ReadyFrame {
    width: u32,
    height: u32,
    bgra: Vec<u8>,
    serial: u64,
    pts_seconds: f64,
    alpha_all_opaque: bool,
    is_new_frame: bool,
}

struct FrameSwap {
    front: Option<ReadyFrame>,
    back: Option<Vec<u8>>,
    serial: u64,
    alpha_all_opaque: bool,
    render_width: u32,
    render_height: u32,
}

struct UpdateSignal {
    dirty: Mutex<bool>,
    cv: Condvar,
}

impl UpdateSignal {
    fn new() -> Self {
        Self {
            dirty: Mutex::new(false),
            cv: Condvar::new(),
        }
    }

    fn notify(&self) {
        let mut dirty = self.dirty.lock();
        *dirty = true;
        self.cv.notify_one();
    }

    fn wait(&self, timeout: Duration) {
        let mut dirty = self.dirty.lock();
        if !*dirty {
            self.cv.wait_for(&mut dirty, timeout);
        }
        *dirty = false;
    }
}

#[derive(Default)]
struct OpenWaiter {
    state: Mutex<Option<Result<(), String>>>,
    cv: Condvar,
}

impl OpenWaiter {
    fn reset(&self) {
        *self.state.lock() = None;
    }

    fn resolve(&self, result: Result<(), String>) {
        let mut guard = self.state.lock();
        if guard.is_none() {
            *guard = Some(result);
            self.cv.notify_all();
        }
    }

    fn wait(&self, timeout: Duration) -> Result<(), MpvError> {
        let deadline = Instant::now() + timeout;
        let mut guard = self.state.lock();
        while guard.is_none() {
            let now = Instant::now();
            if now >= deadline {
                return Err(MpvError::OpenTimedOut);
            }
            self.cv.wait_for(&mut guard, deadline - now);
        }
        match guard.take().unwrap_or(Ok(())) {
            Ok(()) => Ok(()),
            Err(msg) => Err(MpvError::OpenFailed(msg)),
        }
    }
}

struct HandleSlot {
    ptr: *mut mpv_handle,
}

unsafe impl Send for HandleSlot {}

struct RenderPtr(*mut mpv_render_context);
unsafe impl Send for RenderPtr {}

struct MpvShared {
    api: Arc<LibMpv>,
    handle_gate: Mutex<HandleSlot>,
    frame_gate: Mutex<FrameSwap>,
    update_signal: Arc<UpdateSignal>,
    open_waiter: OpenWaiter,
    pending_seek: Mutex<Option<f64>>,
    stopping: AtomicBool,
    is_open: AtomicBool,
    paused: AtomicBool,
    eof_reached: AtomicBool,
    has_audio: AtomicBool,
    has_video: AtomicBool,
    video_width: AtomicU32,
    video_height: AtomicU32,
    viewport_width: AtomicU32,
    viewport_height: AtomicU32,
    force_native_size: AtomicBool,
    force_redraw: AtomicBool,
    frames_rendered: AtomicU64,
    frames_overwritten: AtomicU64,
    render_time_us_total: AtomicU64,
    render_time_us_max: AtomicU64,
    alpha_time_us_total: AtomicU64,
    alpha_time_us_max: AtomicU64,
    render_timing_count: AtomicU64,
    position_bits: AtomicU64,
    duration_bits: AtomicU64,
    tone_gate: Mutex<()>,
    tone_map_wanted: AtomicBool,
    tone_map_attached: AtomicBool,
    tone_map_refused: AtomicBool,
    rotation_deg: Mutex<i32>,
    mirrored: AtomicBool,
    silence_on: AtomicBool,
    silence: Mutex<SilenceRuntime>,
    recent_log: Mutex<VecDeque<String>>,
    last_error: Mutex<Option<String>>,
}

impl MpvShared {
    fn set_position(&self, secs: f64) {
        if secs.is_finite() {
            self.position_bits.store(secs.to_bits(), Ordering::Relaxed);
        }
    }

    fn position(&self) -> f64 {
        f64::from_bits(self.position_bits.load(Ordering::Relaxed))
    }

    fn set_duration(&self, secs: f64) {
        if secs.is_finite() && secs > 0.0 {
            self.duration_bits.store(secs.to_bits(), Ordering::Relaxed);
        } else {
            self.duration_bits
                .store(0.0_f64.to_bits(), Ordering::Relaxed);
        }
    }

    fn duration(&self) -> f64 {
        f64::from_bits(self.duration_bits.load(Ordering::Relaxed))
    }

    fn push_log(&self, line: String) {
        let mut log = self.recent_log.lock();
        log.push_back(line);
        while log.len() > LOG_CAPACITY {
            log.pop_front();
        }
    }

    fn problem_log_suffix(&self) -> String {
        let log = self.recent_log.lock();
        let problems: Vec<&str> = log
            .iter()
            .map(String::as_str)
            .filter(|l| l.contains("/warn:") || l.contains("/error:") || l.contains("/fatal:"))
            .collect();
        if problems.is_empty() {
            String::new()
        } else {
            let start = problems.len().saturating_sub(4);
            format!(" | {}", problems[start..].join(" | "))
        }
    }

    fn error_string(&self, code: c_int) -> String {
        unsafe {
            let ptr = (self.api.mpv_error_string)(code);
            if ptr.is_null() {
                format!("hata {code}")
            } else {
                CStr::from_ptr(ptr).to_string_lossy().into_owned()
            }
        }
    }

    fn get_property_string(&self, name: &str) -> Option<String> {
        let cname = CString::new(name).ok()?;
        let guard = self.handle_gate.lock();
        if guard.ptr.is_null() {
            return None;
        }
        unsafe {
            let raw = (self.api.mpv_get_property_string)(guard.ptr, cname.as_ptr());
            if raw.is_null() {
                return None;
            }
            let val = CStr::from_ptr(raw).to_string_lossy().into_owned();
            (self.api.mpv_free)(raw.cast());
            Some(val)
        }
    }

    fn get_property_double(&self, name: &str) -> Option<f64> {
        let cname = CString::new(name).ok()?;
        let guard = self.handle_gate.lock();
        if guard.ptr.is_null() {
            return None;
        }
        let mut val: f64 = 0.0;
        let rc = unsafe {
            (self.api.mpv_get_property)(
                guard.ptr,
                cname.as_ptr(),
                MPV_FORMAT_DOUBLE,
                (&mut val as *mut f64).cast(),
            )
        };
        if rc < 0 || !val.is_finite() {
            None
        } else {
            Some(val)
        }
    }

    fn get_property_i64(&self, name: &str) -> Option<i64> {
        let cname = CString::new(name).ok()?;
        let guard = self.handle_gate.lock();
        if guard.ptr.is_null() {
            return None;
        }
        let mut val: i64 = 0;
        let rc = unsafe {
            (self.api.mpv_get_property)(
                guard.ptr,
                cname.as_ptr(),
                MPV_FORMAT_INT64,
                (&mut val as *mut i64).cast(),
            )
        };
        if rc < 0 { None } else { Some(val) }
    }

    fn command_sync(&self, args: &[&str]) -> Result<(), MpvError> {
        let cargs: Vec<CString> = args
            .iter()
            .map(|s| CString::new(*s).map_err(|_| MpvError::NullByte))
            .collect::<Result<_, _>>()?;
        let mut ptrs: Vec<*const c_char> = cargs.iter().map(|s| s.as_ptr()).collect();
        ptrs.push(std::ptr::null());

        let guard = self.handle_gate.lock();
        if guard.ptr.is_null() {
            return Err(MpvError::Closed);
        }
        let rc = unsafe { (self.api.mpv_command)(guard.ptr, ptrs.as_mut_ptr()) };
        if rc < 0 {
            return Err(MpvError::Api {
                op: "mpv_command",
                code: rc,
                message: self.error_string(rc),
            });
        }
        Ok(())
    }

    fn command_async(&self, tag: u64, args: &[&str]) -> Result<(), MpvError> {
        let cargs: Vec<CString> = args
            .iter()
            .map(|s| CString::new(*s).map_err(|_| MpvError::NullByte))
            .collect::<Result<_, _>>()?;
        let mut ptrs: Vec<*const c_char> = cargs.iter().map(|s| s.as_ptr()).collect();
        ptrs.push(std::ptr::null());

        let guard = self.handle_gate.lock();
        if guard.ptr.is_null() {
            return Err(MpvError::Closed);
        }
        let rc = unsafe { (self.api.mpv_command_async)(guard.ptr, tag, ptrs.as_mut_ptr()) };
        if rc < 0 {
            return Err(MpvError::Api {
                op: "mpv_command_async",
                code: rc,
                message: self.error_string(rc),
            });
        }
        Ok(())
    }

    fn read_video_size(&self) {
        let w = self.get_property_i64("dwidth").unwrap_or(0);
        let h = self.get_property_i64("dheight").unwrap_or(0);
        if w > 0 && h > 0 {
            self.video_width.store(w as u32, Ordering::Release);
            self.video_height.store(h as u32, Ordering::Release);
            self.update_signal.notify();
        }
    }

    fn count_tracks(&self) -> (u32, u32) {
        let count = self.get_property_i64("track-list/count").unwrap_or(0);
        let mut audio = 0u32;
        let mut video = 0u32;
        for i in 0..count {
            let Some(kind) = self.get_property_string(&format!("track-list/{i}/type")) else {
                continue;
            };
            if kind == "audio" {
                audio += 1;
            } else if kind == "video"
                && self
                    .get_property_string(&format!("track-list/{i}/albumart"))
                    .as_deref()
                    != Some("yes")
            {
                video += 1;
            }
        }
        (audio, video)
    }

    fn set_property_string(&self, name: &str, value: &str) -> Result<(), MpvError> {
        let cname = CString::new(name).map_err(|_| MpvError::NullByte)?;
        let cval = CString::new(value).map_err(|_| MpvError::NullByte)?;
        let guard = self.handle_gate.lock();
        if guard.ptr.is_null() {
            return Err(MpvError::Closed);
        }
        let rc =
            unsafe { (self.api.mpv_set_property_string)(guard.ptr, cname.as_ptr(), cval.as_ptr()) };
        if rc < 0 {
            return Err(MpvError::Api {
                op: "mpv_set_property_string",
                code: rc,
                message: self.error_string(rc),
            });
        }
        Ok(())
    }

    fn swap_filter(&self, property: &str, label: &str, filter: Option<&str>) {
        let _ = self.command_sync(&[property, "remove", &format!("@{label}")]);
        if let Some(f) = filter {
            let _ = self.command_sync(&[property, "add", &format!("@{label}:{f}")]);
        }
    }

    fn end_silence_rush(&self) {
        let restore = {
            let mut s = self.silence.lock();
            if !s.rushing {
                return;
            }
            s.rushing = false;
            s.rest_speed
        };
        let _ = self.set_property_string("speed", &format!("{:.4}", restore.clamp(0.25, 4.0)));
    }

    fn watch_silence(&self) {
        if !self.silence_on.load(Ordering::Acquire) {
            return;
        }
        let start =
            self.get_property_string(&format!("af-metadata/{SILENCE_LABEL}/lavfi.silence_start"));
        let end =
            self.get_property_string(&format!("af-metadata/{SILENCE_LABEL}/lavfi.silence_end"));
        let mut action: Option<f64> = None;
        {
            let mut s = self.silence.lock();
            if !s.cfg.enabled {
                return;
            }
            let started = start.is_some() && start != s.seen_start;
            let ended = end.is_some() && end != s.seen_end;
            if started {
                s.seen_start = start.clone();
            }
            if ended {
                s.seen_end = end.clone();
            }
            if !started && !ended {
                return;
            }
            let start_t = start
                .as_deref()
                .and_then(|v| v.parse::<f64>().ok())
                .unwrap_or(f64::NAN);
            let end_t = end
                .as_deref()
                .and_then(|v| v.parse::<f64>().ok())
                .unwrap_or(f64::NAN);
            let silent = started && (!end_t.is_finite() || start_t > end_t);
            if silent {
                if !s.rushing {
                    s.rest_speed = self.get_property_double("speed").unwrap_or(1.0);
                    s.rushing = true;
                    let rush = s.cfg.rush_speed.max(s.rest_speed).clamp(0.25, 4.0);
                    action = Some(rush);
                }
            } else if s.rushing {
                s.rushing = false;
                action = Some(s.rest_speed.clamp(0.25, 4.0));
            }
        }
        if let Some(speed) = action {
            let _ = self.set_property_string("speed", &format!("{speed:.4}"));
        }
    }

    fn apply_tone_mapping(&self) {
        let _gate = self.tone_gate.lock();
        let wanted = self.tone_map_wanted.load(Ordering::Acquire)
            && self
                .get_property_string("video-params/gamma")
                .is_some_and(|g| is_hdr_transfer(&g));
        let prev = self.tone_map_attached.swap(wanted, Ordering::AcqRel);
        if wanted == prev {
            return;
        }
        let _ = self.command_sync(&["vf", "remove", &format!("@{TONE_MAP_LABEL}")]);
        self.tone_map_refused.store(false, Ordering::Release);
        if !wanted {
            return;
        }
        if !has_vulkan_device() {
            self.tone_map_refused.store(true, Ordering::Release);
            return;
        }
        let _ = self.set_property_string("target-prim", "bt.709");
        let _ = self.set_property_string("target-trc", "bt.1886");
        let refused = self
            .command_sync(&["vf", "pre", &format!("@{TONE_MAP_LABEL}:gpu")])
            .is_err();
        self.tone_map_refused.store(refused, Ordering::Release);
    }
}

struct EngineRuntime {
    shared: Arc<MpvShared>,
    render_ctx: RenderPtr,
    callback_ctx: *mut UpdateSignal,
    events_thread: Option<JoinHandle<()>>,
    render_thread: Option<JoinHandle<()>>,
    lib_path: PathBuf,
    created_at: Instant,
    media_controls_enabled: bool,
}

unsafe impl Send for EngineRuntime {}
unsafe impl Sync for EngineRuntime {}

impl Drop for EngineRuntime {
    fn drop(&mut self) {
        if self.media_controls_enabled {
            let _ = self.shared.command_sync(&["stop"]);
            let elapsed = self.created_at.elapsed();
            if elapsed < Duration::from_millis(110) {
                thread::sleep(Duration::from_millis(110) - elapsed);
            }
        }
        self.shared.stopping.store(true, Ordering::Release);
        {
            let guard = self.shared.handle_gate.lock();
            if !guard.ptr.is_null() {
                unsafe {
                    (self.shared.api.mpv_wakeup)(guard.ptr);
                }
            }
        }
        self.shared.update_signal.notify();

        if let Some(t) = self.events_thread.take() {
            let _ = t.join();
        }
        if let Some(t) = self.render_thread.take() {
            let _ = t.join();
        }

        if !self.render_ctx.0.is_null() {
            unsafe {
                (self.shared.api.mpv_render_context_free)(self.render_ctx.0);
            }
            self.render_ctx.0 = std::ptr::null_mut();
        }

        if !self.callback_ctx.is_null() {
            unsafe {
                drop(Arc::from_raw(self.callback_ctx));
            }
            self.callback_ctx = std::ptr::null_mut();
        }

        let mut guard = self.shared.handle_gate.lock();
        if !guard.ptr.is_null() {
            unsafe {
                (self.shared.api.mpv_terminate_destroy)(guard.ptr);
            }
            guard.ptr = std::ptr::null_mut();
        }
    }
}

#[derive(Clone)]
pub struct MpvEngine {
    runtime: Arc<EngineRuntime>,
}

impl MpvEngine {
    pub fn new() -> Result<Self, MpvError> {
        Self::new_with_config(MpvOptions::default())
    }

    pub fn new_with_options(hwdec: HardwareDecoding) -> Result<Self, MpvError> {
        Self::new_with_config(MpvOptions {
            hwdec,
            media_controls: false,
        })
    }

    pub fn new_with_config(opts: MpvOptions) -> Result<Self, MpvError> {
        let path = locate_libmpv()?;
        Self::from_path_with_config(&path, opts)
    }

    pub fn from_path(path: &Path, hwdec: HardwareDecoding) -> Result<Self, MpvError> {
        Self::from_path_with_config(
            path,
            MpvOptions {
                hwdec,
                media_controls: false,
            },
        )
    }

    pub fn from_path_with_config(path: &Path, opts: MpvOptions) -> Result<Self, MpvError> {
        let created_at = Instant::now();
        let api = Arc::new(
            unsafe { LibMpv::load(path) }.map_err(|source| MpvError::Load {
                path: path.to_path_buf(),
                source,
            })?,
        );

        let handle = unsafe { (api.mpv_create)() };
        if handle.is_null() {
            return Err(MpvError::CreateFailed);
        }

        let update_signal = Arc::new(UpdateSignal::new());
        let shared = Arc::new(MpvShared {
            api: Arc::clone(&api),
            handle_gate: Mutex::new(HandleSlot { ptr: handle }),
            frame_gate: Mutex::new(FrameSwap {
                front: None,
                back: None,
                serial: 0,
                alpha_all_opaque: true,
                render_width: 0,
                render_height: 0,
            }),
            update_signal: Arc::clone(&update_signal),
            open_waiter: OpenWaiter::default(),
            pending_seek: Mutex::new(None),
            stopping: AtomicBool::new(false),
            is_open: AtomicBool::new(false),
            paused: AtomicBool::new(true),
            eof_reached: AtomicBool::new(false),
            has_audio: AtomicBool::new(false),
            has_video: AtomicBool::new(true),
            video_width: AtomicU32::new(0),
            video_height: AtomicU32::new(0),
            viewport_width: AtomicU32::new(1920),
            viewport_height: AtomicU32::new(1080),
            force_native_size: AtomicBool::new(false),
            force_redraw: AtomicBool::new(false),
            frames_rendered: AtomicU64::new(0),
            frames_overwritten: AtomicU64::new(0),
            render_time_us_total: AtomicU64::new(0),
            render_time_us_max: AtomicU64::new(0),
            alpha_time_us_total: AtomicU64::new(0),
            alpha_time_us_max: AtomicU64::new(0),
            render_timing_count: AtomicU64::new(0),
            position_bits: AtomicU64::new(0.0_f64.to_bits()),
            duration_bits: AtomicU64::new(0.0_f64.to_bits()),
            tone_gate: Mutex::new(()),
            tone_map_wanted: AtomicBool::new(true),
            tone_map_attached: AtomicBool::new(false),
            tone_map_refused: AtomicBool::new(false),
            rotation_deg: Mutex::new(0),
            mirrored: AtomicBool::new(false),
            silence_on: AtomicBool::new(false),
            silence: Mutex::new(SilenceRuntime {
                rest_speed: 1.0,
                ..SilenceRuntime::default()
            }),
            recent_log: Mutex::new(VecDeque::with_capacity(LOG_CAPACITY)),
            last_error: Mutex::new(None),
        });

        let init_result = (|| -> Result<*mut mpv_render_context, MpvError> {
            for (k, v) in base_options_with_config(opts) {
                let ck = CString::new(k).map_err(|_| MpvError::NullByte)?;
                let cv = CString::new(v).map_err(|_| MpvError::NullByte)?;
                let rc = unsafe { (api.mpv_set_option_string)(handle, ck.as_ptr(), cv.as_ptr()) };
                if rc < 0 && !is_absent_optional_option(k, rc) {
                    return Err(MpvError::Api {
                        op: "mpv_set_option_string",
                        code: rc,
                        message: shared.error_string(rc),
                    });
                }
            }

            let rc = unsafe { (api.mpv_initialize)(handle) };
            if rc < 0 {
                return Err(MpvError::Api {
                    op: "mpv_initialize",
                    code: rc,
                    message: shared.error_string(rc),
                });
            }

            let _ = unsafe { (api.mpv_request_log_messages)(handle, c"warn".as_ptr()) };
            for (id, prop, fmt) in [
                (PROP_EOF_ID, c"eof-reached", MPV_FORMAT_FLAG),
                (PROP_TIME_ID, c"time-pos", MPV_FORMAT_DOUBLE),
                (PROP_PAUSE_ID, c"pause", MPV_FORMAT_FLAG),
            ] {
                let rc = unsafe { (api.mpv_observe_property)(handle, id, prop.as_ptr(), fmt) };
                if rc < 0 {
                    return Err(MpvError::Api {
                        op: "mpv_observe_property",
                        code: rc,
                        message: shared.error_string(rc),
                    });
                }
            }

            let mut params = [
                mpv_render_param {
                    r#type: MPV_RENDER_PARAM_API_TYPE,
                    data: c"sw".as_ptr() as *mut c_void,
                },
                mpv_render_param {
                    r#type: MPV_RENDER_PARAM_INVALID,
                    data: std::ptr::null_mut(),
                },
            ];
            let mut render: *mut mpv_render_context = std::ptr::null_mut();
            let rc = unsafe {
                (api.mpv_render_context_create)(&mut render, handle, params.as_mut_ptr())
            };
            if rc < 0 {
                return Err(MpvError::Api {
                    op: "mpv_render_context_create",
                    code: rc,
                    message: shared.error_string(rc),
                });
            }
            Ok(render)
        })();

        let render_ptr = match init_result {
            Ok(r) => r,
            Err(err) => {
                let mut guard = shared.handle_gate.lock();
                if !guard.ptr.is_null() {
                    unsafe { (api.mpv_terminate_destroy)(guard.ptr) };
                    guard.ptr = std::ptr::null_mut();
                }
                return Err(err);
            }
        };

        let callback_raw = Arc::into_raw(Arc::clone(&update_signal)) as *mut UpdateSignal;
        unsafe {
            (api.mpv_render_context_set_update_callback)(
                render_ptr,
                Some(on_render_update),
                callback_raw.cast(),
            );
        }

        let events_shared = Arc::clone(&shared);
        let events_handle = HandleSlot { ptr: handle };
        let events_thread = thread::Builder::new()
            .name("mpv-events".to_string())
            .spawn(move || event_loop(events_shared, events_handle))
            .ok();

        let render_shared = Arc::clone(&shared);
        let render_send = RenderPtr(render_ptr);
        let render_thread = thread::Builder::new()
            .name("mpv-render".to_string())
            .spawn(move || render_loop(render_shared, render_send))
            .ok();

        Ok(Self {
            runtime: Arc::new(EngineRuntime {
                shared,
                render_ctx: RenderPtr(render_ptr),
                callback_ctx: callback_raw,
                events_thread,
                render_thread,
                lib_path: path.to_path_buf(),
                created_at,
                media_controls_enabled: opts.media_controls,
            }),
        })
    }

    pub fn lib_path(&self) -> &Path {
        &self.runtime.lib_path
    }

    pub fn open_async(&self, path: &str) -> Result<(), MpvError> {
        self.open_async_at(path, None)
    }

    pub fn open_async_at(&self, path: &str, start_secs: Option<f64>) -> Result<(), MpvError> {
        let target = normalize_target(path);
        *self.runtime.shared.pending_seek.lock() =
            start_secs.filter(|s| s.is_finite() && *s > 0.001);
        self.runtime.shared.is_open.store(false, Ordering::Release);
        self.runtime
            .shared
            .eof_reached
            .store(false, Ordering::Release);
        *self.runtime.shared.last_error.lock() = None;
        self.runtime.shared.open_waiter.reset();
        self.runtime
            .shared
            .command_async(1, &["loadfile", &target, "replace"])
    }

    pub fn open_blocking(&self, path: &str, timeout: Duration) -> Result<(), MpvError> {
        self.open_async(path)?;
        self.runtime.shared.open_waiter.wait(timeout)
    }

    pub fn open_blocking_at(
        &self,
        path: &str,
        start_secs: Option<f64>,
        timeout: Duration,
    ) -> Result<(), MpvError> {
        self.open_async_at(path, start_secs)?;
        self.runtime.shared.open_waiter.wait(timeout)
    }

    pub fn play(&self) -> Result<(), MpvError> {
        self.set_flag("pause", false)
    }

    pub fn pause(&self) -> Result<(), MpvError> {
        self.set_flag("pause", true)
    }

    pub fn is_paused(&self) -> bool {
        self.runtime.shared.paused.load(Ordering::Acquire)
    }

    pub fn is_open(&self) -> bool {
        self.runtime.shared.is_open.load(Ordering::Acquire)
    }

    pub fn eof_reached(&self) -> bool {
        self.runtime.shared.eof_reached.load(Ordering::Acquire)
    }

    pub fn seek(&self, seconds: f64, precision: SeekPrecision) -> Result<(), MpvError> {
        self.runtime.shared.end_silence_rush();
        let target = format!("{:.6}", seconds.max(0.0));
        let mode = match precision {
            SeekPrecision::Keyframe => "absolute+keyframes",
            SeekPrecision::Exact => "absolute+exact",
        };
        self.runtime
            .shared
            .command_async(2, &["seek", &target, mode])
    }

    pub fn set_volume(&self, volume_0_200: f64) -> Result<(), MpvError> {
        self.set_double("volume", volume_0_200.clamp(0.0, 200.0))
    }

    pub fn set_muted(&self, muted: bool) -> Result<(), MpvError> {
        self.set_flag("mute", muted)
    }

    pub fn set_hardware_decoding(&self, mode: HardwareDecoding) -> Result<(), MpvError> {
        self.runtime
            .shared
            .set_property_string("hwdec", mode.as_mpv_value())
    }

    pub fn set_tone_mapping(&self, enabled: bool) {
        self.runtime
            .shared
            .tone_map_wanted
            .store(enabled, Ordering::Release);
        self.runtime.shared.apply_tone_mapping();
    }

    pub fn tone_mapping_enabled(&self) -> bool {
        self.runtime.shared.tone_map_wanted.load(Ordering::Acquire)
    }

    pub fn tone_mapping_active(&self) -> bool {
        let vf = self
            .runtime
            .shared
            .get_property_string("vf")
            .unwrap_or_default();
        let out_gamma = self
            .runtime
            .shared
            .get_property_string("video-out-params/gamma")
            .unwrap_or_default();
        vf.contains(&format!("@{TONE_MAP_LABEL}:")) && !is_hdr_transfer(&out_gamma)
    }

    pub fn tone_mapping_refused(&self) -> bool {
        self.runtime.shared.tone_map_refused.load(Ordering::Acquire)
    }

    pub fn set_speed(&self, speed: f64) -> Result<(), MpvError> {
        self.set_double("speed", speed.clamp(0.25, 4.0))
    }

    pub fn speed(&self) -> f64 {
        self.runtime
            .shared
            .get_property_double("speed")
            .unwrap_or(1.0)
    }

    pub fn step_frame(&self, backward: bool) -> Result<(), MpvError> {
        let cmd = if backward {
            "frame-back-step"
        } else {
            "frame-step"
        };
        self.runtime.shared.command_async(3, &[cmd])
    }

    pub fn set_repeat_file(&self, repeat: bool) -> Result<(), MpvError> {
        self.runtime
            .shared
            .set_property_string("loop-file", if repeat { "inf" } else { "no" })
    }

    pub fn repeat_file(&self) -> bool {
        self.runtime
            .shared
            .get_property_string("loop-file")
            .is_some_and(|v| v == "inf")
    }

    pub fn set_ab_loop(&self, a: Option<f64>, b: Option<f64>) -> Result<(), MpvError> {
        let a_str = a.map_or_else(|| "no".to_string(), |v| format!("{:.6}", v.max(0.0)));
        let b_str = b.map_or_else(|| "no".to_string(), |v| format!("{:.6}", v.max(0.0)));
        self.runtime
            .shared
            .set_property_string("ab-loop-a", &a_str)?;
        self.runtime.shared.set_property_string("ab-loop-b", &b_str)
    }

    pub fn set_rotation(&self, degrees: i32) -> Result<(), MpvError> {
        let normalized = match degrees.rem_euclid(360) {
            45..=134 => 90,
            135..=224 => 180,
            225..=314 => 270,
            _ => 0,
        };
        let _ = self
            .runtime
            .shared
            .command_sync(&["vf", "remove", &format!("@{ROTATE_LABEL}")]);
        let filter = match normalized {
            90 => Some("lavfi=[transpose=clock]"),
            180 => Some("lavfi=[transpose=clock,transpose=clock]"),
            270 => Some("lavfi=[transpose=cclock]"),
            _ => None,
        };
        if let Some(f) = filter {
            self.runtime
                .shared
                .command_sync(&["vf", "add", &format!("@{ROTATE_LABEL}:{f}")])?;
        }
        *self.runtime.shared.rotation_deg.lock() = normalized;
        self.runtime.shared.update_signal.notify();
        Ok(())
    }

    pub fn rotation(&self) -> i32 {
        *self.runtime.shared.rotation_deg.lock()
    }

    pub fn set_mirrored(&self, mirrored: bool) -> Result<(), MpvError> {
        let _ = self
            .runtime
            .shared
            .command_sync(&["vf", "remove", &format!("@{MIRROR_LABEL}")]);
        if mirrored {
            self.runtime
                .shared
                .command_sync(&["vf", "add", &format!("@{MIRROR_LABEL}:hflip")])?;
        }
        self.runtime
            .shared
            .mirrored
            .store(mirrored, Ordering::Release);
        self.runtime.shared.update_signal.notify();
        Ok(())
    }

    pub fn mirrored(&self) -> bool {
        self.runtime.shared.mirrored.load(Ordering::Acquire)
    }

    pub fn tracks(&self) -> Vec<PlaybackTrack> {
        let s = &self.runtime.shared;
        let count = s.get_property_i64("track-list/count").unwrap_or(0);
        let mut out = Vec::new();
        for i in 0..count {
            let Some(kind_str) = s.get_property_string(&format!("track-list/{i}/type")) else {
                continue;
            };
            let kind = match kind_str.as_str() {
                "video" => PlaybackTrackKind::Video,
                "audio" => PlaybackTrackKind::Audio,
                "sub" => PlaybackTrackKind::Subtitle,
                _ => continue,
            };
            let id = s
                .get_property_i64(&format!("track-list/{i}/id"))
                .unwrap_or(0);
            let title = s
                .get_property_string(&format!("track-list/{i}/title"))
                .filter(|v| !v.is_empty());
            let lang = s
                .get_property_string(&format!("track-list/{i}/lang"))
                .filter(|v| !v.is_empty());
            let external = s
                .get_property_string(&format!("track-list/{i}/external"))
                .as_deref()
                == Some("yes");
            let selected = s
                .get_property_string(&format!("track-list/{i}/selected"))
                .as_deref()
                == Some("yes");
            out.push(PlaybackTrack {
                id,
                kind,
                title,
                lang,
                external,
                selected,
            });
        }
        out
    }

    pub fn set_audio_track(&self, id: i64) -> Result<(), MpvError> {
        let val = if id <= 0 {
            "no".to_string()
        } else {
            id.to_string()
        };
        self.runtime.shared.set_property_string("aid", &val)
    }

    pub fn set_subtitle_track(&self, id: i64) -> Result<(), MpvError> {
        let val = if id <= 0 {
            "no".to_string()
        } else {
            id.to_string()
        };
        self.runtime.shared.set_property_string("sid", &val)
    }

    pub fn add_subtitle(&self, path: &Path) -> Result<(), MpvError> {
        let target = path.to_string_lossy();
        self.runtime
            .shared
            .command_sync(&["sub-add", &target, "select"])
    }

    pub fn set_subtitle_visible(&self, visible: bool) -> Result<(), MpvError> {
        self.set_flag("sub-visibility", visible)
    }

    pub fn subtitle_visible(&self) -> bool {
        self.runtime
            .shared
            .get_property_string("sub-visibility")
            .as_deref()
            != Some("no")
    }

    pub fn save_screenshot(&self, path: &Path) -> Result<(), MpvError> {
        let target = path.to_string_lossy();
        self.runtime
            .shared
            .command_sync(&["screenshot-to-file", &target, "video"])
    }

    pub fn chapters(&self) -> Vec<Chapter> {
        let s = &self.runtime.shared;
        let count = s.get_property_i64("chapter-list/count").unwrap_or(0).max(0) as usize;
        let mut out = Vec::with_capacity(count);
        for i in 0..count {
            let time_seconds = s
                .get_property_double(&format!("chapter-list/{i}/time"))
                .unwrap_or(0.0);
            let title = s
                .get_property_string(&format!("chapter-list/{i}/title"))
                .unwrap_or_default();
            out.push(Chapter {
                index: i,
                time_seconds,
                title,
            });
        }
        out
    }

    pub fn step_chapter(&self, backward: bool) -> Result<bool, MpvError> {
        let list = self.chapters();
        if list.is_empty() {
            return Ok(false);
        }
        let pos = self.position();
        let target = if backward {
            list.iter()
                .rev()
                .find(|c| c.time_seconds < pos - 1.0)
                .map(|c| c.time_seconds)
                .unwrap_or(0.0)
        } else {
            let Some(next) = list.iter().find(|c| c.time_seconds > pos + 0.1) else {
                return Ok(false);
            };
            next.time_seconds
        };
        self.seek(target, SeekPrecision::Exact)?;
        Ok(true)
    }

    pub fn set_subtitle_delay(&self, seconds: f64) -> Result<(), MpvError> {
        self.set_double("sub-delay", seconds.clamp(-60.0, 60.0))
    }

    pub fn subtitle_delay(&self) -> f64 {
        self.runtime
            .shared
            .get_property_double("sub-delay")
            .unwrap_or(0.0)
    }

    pub fn set_audio_delay(&self, seconds: f64) -> Result<(), MpvError> {
        self.set_double("audio-delay", seconds.clamp(-60.0, 60.0))
    }

    pub fn audio_delay(&self) -> f64 {
        self.runtime
            .shared
            .get_property_double("audio-delay")
            .unwrap_or(0.0)
    }

    pub fn set_subtitle_scale(&self, scale: f64) -> Result<(), MpvError> {
        self.set_double("sub-scale", scale.clamp(0.25, 3.0))
    }

    pub fn subtitle_scale(&self) -> f64 {
        self.runtime
            .shared
            .get_property_double("sub-scale")
            .unwrap_or(1.0)
    }

    pub fn seek_subtitle(&self, backward: bool) -> Result<(), MpvError> {
        let dir = if backward { "-1" } else { "1" };
        self.runtime.shared.command_async(4, &["sub-seek", dir])
    }

    pub fn set_picture(&self, adj: PictureAdjust) -> Result<(), MpvError> {
        let a = adj.clamped();
        let color_filter =
            if a.brightness == 0 && a.contrast == 0 && a.saturation == 0 && a.gamma == 0 {
                None
            } else {
                Some(format!(
                    "eq=brightness={:.4}:contrast={:.4}:saturation={:.4}:gamma={:.4}",
                    f64::from(a.brightness) / 100.0,
                    1.0 + f64::from(a.contrast) / 100.0,
                    1.0 + f64::from(a.saturation) / 100.0,
                    1.0 + f64::from(a.gamma) / 100.0,
                ))
            };
        let hue_filter = (a.hue != 0).then(|| format!("hue=h={:.4}", f64::from(a.hue) * HUE_SPAN));
        let sharp_filter = (a.sharpness != 0).then(|| {
            format!(
                "unsharp=luma_msize_x=5:luma_msize_y=5:luma_amount={:.4}",
                f64::from(a.sharpness) * SHARP_SPAN
            )
        });
        let crop_filter = (a.crop_percent > 0).then(|| {
            let edge = f64::from(a.crop_percent) / 100.0;
            let keep = 1.0 - 2.0 * edge;
            format!("crop=w=iw*{keep:.4}:h=ih*{keep:.4}:x=iw*{edge:.4}:y=ih*{edge:.4}")
        });
        let s = &self.runtime.shared;
        s.swap_filter("vf", COLOR_LABEL, color_filter.as_deref());
        s.swap_filter("vf", HUE_LABEL, hue_filter.as_deref());
        s.swap_filter("vf", SHARP_LABEL, sharp_filter.as_deref());
        s.swap_filter("vf", CROP_LABEL, crop_filter.as_deref());
        s.set_property_string("deinterlace", if a.deinterlace { "yes" } else { "auto" })?;
        s.update_signal.notify();
        Ok(())
    }

    pub fn set_sound(&self, adj: SoundAdjust) -> Result<(), MpvError> {
        let s = &self.runtime.shared;
        let norm_filter = adj
            .normalize
            .then_some("lavfi=[dynaudnorm=f=150:g=15:p=0.9]");
        s.swap_filter("af", NORMALIZE_LABEL, norm_filter);
        let ceiling = if adj.boost_200 { "200" } else { "100" };
        s.set_property_string("volume-max", ceiling)?;
        if !adj.boost_200 && s.get_property_double("volume").unwrap_or(0.0) > 100.0 {
            self.set_volume(100.0)?;
        }
        Ok(())
    }

    pub fn audio_devices(&self) -> Vec<AudioDevice> {
        let s = &self.runtime.shared;
        let count = s
            .get_property_i64("audio-device-list/count")
            .unwrap_or(0)
            .max(0) as usize;
        let mut out = Vec::with_capacity(count);
        for i in 0..count {
            let Some(name) = s
                .get_property_string(&format!("audio-device-list/{i}/name"))
                .filter(|v| !v.is_empty())
            else {
                continue;
            };
            let description = s
                .get_property_string(&format!("audio-device-list/{i}/description"))
                .filter(|v| !v.is_empty())
                .unwrap_or_else(|| name.clone());
            out.push(AudioDevice { name, description });
        }
        out
    }

    pub fn current_audio_device(&self) -> String {
        self.runtime
            .shared
            .get_property_string("audio-device")
            .filter(|v| !v.is_empty())
            .unwrap_or_else(|| "auto".to_string())
    }

    pub fn set_audio_device(&self, name: &str) -> Result<(), MpvError> {
        let target = if name.is_empty() { "auto" } else { name };
        self.runtime
            .shared
            .set_property_string("audio-device", target)
    }

    pub fn set_audio_output(&self, cfg: AudioOutputConfig) -> Result<(), MpvError> {
        let s = &self.runtime.shared;
        s.set_property_string(
            "audio-spdif",
            if cfg.passthrough { SPDIF_CODECS } else { "" },
        )?;
        s.set_property_string("audio-exclusive", if cfg.exclusive { "yes" } else { "no" })?;
        s.set_property_string(
            "audio-channels",
            if cfg.stereo_downmix {
                "stereo"
            } else {
                "auto-safe"
            },
        )
    }

    pub fn set_silence_skip(&self, cfg: SilenceSkipConfig) -> Result<(), MpvError> {
        let clamped = cfg.clamped();
        let s = &self.runtime.shared;
        {
            let mut st = s.silence.lock();
            st.cfg = clamped;
            st.seen_start = None;
            st.seen_end = None;
        }
        let _ = s.command_sync(&["af", "remove", &format!("@{SILENCE_LABEL}")]);
        if clamped.enabled {
            let filter = format!(
                "@{SILENCE_LABEL}:lavfi=[silencedetect=n={:.1}dB:d={:.2}]",
                clamped.threshold_db, clamped.min_seconds
            );
            s.command_sync(&["af", "pre", &filter])?;
            s.silence_on.store(true, Ordering::Release);
        } else {
            s.silence_on.store(false, Ordering::Release);
            s.end_silence_rush();
        }
        Ok(())
    }

    pub fn media_details(&self) -> MediaDetails {
        let s = &self.runtime.shared;
        let pixel_fmt = s
            .get_property_string("video-params/pixelformat")
            .unwrap_or_default();
        let dv_profile = self
            .tracks()
            .into_iter()
            .find(|t| t.kind == PlaybackTrackKind::Video && t.selected)
            .and_then(|t| {
                s.get_property_i64(&format!(
                    "track-list/{}/dolby-vision-profile",
                    t.id.saturating_sub(1)
                ))
            })
            .unwrap_or(0);
        MediaDetails {
            video_codec: s
                .get_property_string("video-codec")
                .filter(|v| !v.is_empty()),
            width: s.video_width.load(Ordering::Relaxed),
            height: s.video_height.load(Ordering::Relaxed),
            fps: s.get_property_double("estimated-vf-fps").unwrap_or(0.0),
            video_bitrate_bps: s.get_property_double("video-bitrate").unwrap_or(0.0),
            audio_codec: s
                .get_property_string("audio-codec-name")
                .filter(|v| !v.is_empty()),
            audio_channels: s
                .get_property_i64("audio-params/channel-count")
                .unwrap_or(0),
            audio_sample_rate: s.get_property_i64("audio-params/samplerate").unwrap_or(0),
            primaries: s
                .get_property_string("video-params/primaries")
                .filter(|v| !v.is_empty()),
            transfer: s
                .get_property_string("video-params/gamma")
                .filter(|v| !v.is_empty()),
            bit_depth: bit_depth_of(&pixel_fmt),
            dolby_vision_profile: dv_profile,
        }
    }

    pub fn set_viewport_size(&self, width: u32, height: u32) {
        if width >= 2 && height >= 2 {
            let prev_w = self
                .runtime
                .shared
                .viewport_width
                .swap(width, Ordering::Relaxed);
            let prev_h = self
                .runtime
                .shared
                .viewport_height
                .swap(height, Ordering::Relaxed);
            if prev_w != width || prev_h != height {
                self.runtime.shared.update_signal.notify();
            }
        }
    }

    pub fn set_video_zoom(&self, log2_zoom: f64) -> Result<(), MpvError> {
        self.set_double("video-zoom", log2_zoom.clamp(-1.0, 3.0))
    }

    pub fn video_zoom(&self) -> f64 {
        self.runtime
            .shared
            .get_property_double("video-zoom")
            .unwrap_or(0.0)
    }

    pub fn set_video_pan(&self, pan_x: f64, pan_y: f64) -> Result<(), MpvError> {
        self.set_double("video-pan-x", pan_x.clamp(-1.0, 1.0))?;
        self.set_double("video-pan-y", pan_y.clamp(-1.0, 1.0))
    }

    pub fn video_pan(&self) -> (f64, f64) {
        let x = self
            .runtime
            .shared
            .get_property_double("video-pan-x")
            .unwrap_or(0.0);
        let y = self
            .runtime
            .shared
            .get_property_double("video-pan-y")
            .unwrap_or(0.0);
        (x, y)
    }

    pub fn reset_video_view(&self) -> Result<(), MpvError> {
        self.set_video_zoom(0.0)?;
        self.set_video_pan(0.0, 0.0)
    }

    pub fn set_aspect_override(&self, aspect: AspectRatioOverride) -> Result<(), MpvError> {
        self.runtime
            .shared
            .set_property_string("video-aspect-override", aspect.mpv_value())
    }

    pub fn secondary_subtitle_track(&self) -> Option<i64> {
        self.runtime
            .shared
            .get_property_i64("secondary-sid")
            .filter(|id| *id > 0)
    }

    pub fn set_secondary_subtitle_track(&self, id: Option<i64>) -> Result<(), MpvError> {
        let value = id
            .filter(|v| *v > 0)
            .map_or_else(|| "no".to_string(), |v| v.to_string());
        match self
            .runtime
            .shared
            .set_property_string("secondary-sid", &value)
        {
            Ok(()) => Ok(()),
            Err(MpvError::Api { code, .. }) if code == MPV_ERROR_OPTION_NOT_FOUND => Ok(()),
            Err(err) => Err(err),
        }
    }

    pub fn set_force_native_size(&self, force: bool) {
        self.runtime
            .shared
            .force_native_size
            .store(force, Ordering::Relaxed);
        self.runtime.shared.update_signal.notify();
    }

    pub fn request_redraw(&self) {
        self.runtime
            .shared
            .force_redraw
            .store(true, Ordering::Release);
        self.runtime.shared.update_signal.notify();
    }

    pub fn position(&self) -> f64 {
        self.runtime.shared.position()
    }

    pub fn duration(&self) -> f64 {
        self.runtime.shared.duration()
    }

    pub fn take_frame_if_newer(&self, last_serial: &mut u64) -> Option<VideoFrame> {
        let mut guard = self.runtime.shared.frame_gate.lock();
        if guard.serial == *last_serial {
            return None;
        }
        let ready = guard.front.take()?;
        *last_serial = ready.serial;
        Some(VideoFrame {
            width: ready.width,
            height: ready.height,
            bgra: ready.bgra,
            serial: ready.serial,
            pts_seconds: ready.pts_seconds,
            alpha_all_opaque: ready.alpha_all_opaque,
            is_new_frame: ready.is_new_frame,
        })
    }

    pub fn stats(&self) -> PlaybackStats {
        let s = &self.runtime.shared;
        let (render_width, render_height, alpha_all_opaque) = {
            let f = s.frame_gate.lock();
            (f.render_width, f.render_height, f.alpha_all_opaque)
        };
        let time_pos = s.get_property_double("time-pos");
        let audio_pts = s.get_property_double("audio-pts");
        let av_offset_seconds = match (time_pos, audio_pts) {
            (Some(v), Some(a)) if s.has_audio.load(Ordering::Relaxed) => v - a,
            _ => f64::NAN,
        };
        let t_count = s.render_timing_count.load(Ordering::Relaxed).max(1) as f64;
        PlaybackStats {
            frames_rendered: s.frames_rendered.load(Ordering::Relaxed),
            frames_overwritten: s.frames_overwritten.load(Ordering::Relaxed),
            mpv_render_avg_ms: s.render_time_us_total.load(Ordering::Relaxed) as f64
                / t_count
                / 1000.0,
            mpv_render_max_ms: s.render_time_us_max.load(Ordering::Relaxed) as f64 / 1000.0,
            mpv_alpha_avg_ms: s.alpha_time_us_total.load(Ordering::Relaxed) as f64
                / t_count
                / 1000.0,
            mpv_alpha_max_ms: s.alpha_time_us_max.load(Ordering::Relaxed) as f64 / 1000.0,
            vo_dropped_frames: s.get_property_i64("frame-drop-count").unwrap_or(0),
            decoder_dropped_frames: s.get_property_i64("decoder-frame-drop-count").unwrap_or(0),
            vo_delayed_frames: s.get_property_i64("vo-delayed-frame-count").unwrap_or(0),
            hwdec_current: s
                .get_property_string("hwdec-current")
                .unwrap_or_else(|| "no".to_string()),
            video_bitrate_bps: s.get_property_double("video-bitrate").unwrap_or(0.0),
            estimated_vf_fps: s.get_property_double("estimated-vf-fps").unwrap_or(0.0),
            av_offset_seconds,
            video_width: s.video_width.load(Ordering::Relaxed),
            video_height: s.video_height.load(Ordering::Relaxed),
            render_width,
            render_height,
            alpha_all_opaque,
            position_seconds: s.position(),
            duration_seconds: s.duration(),
            is_open: s.is_open.load(Ordering::Acquire),
            is_paused: s.paused.load(Ordering::Acquire),
            eof_reached: s.eof_reached.load(Ordering::Acquire),
            last_error: s.last_error.lock().clone(),
        }
    }

    fn set_flag(&self, name: &str, value: bool) -> Result<(), MpvError> {
        let cname = CString::new(name).map_err(|_| MpvError::NullByte)?;
        let mut flag: c_int = if value { 1 } else { 0 };
        let guard = self.runtime.shared.handle_gate.lock();
        if guard.ptr.is_null() {
            return Err(MpvError::Closed);
        }
        let rc = unsafe {
            (self.runtime.shared.api.mpv_set_property)(
                guard.ptr,
                cname.as_ptr(),
                MPV_FORMAT_FLAG,
                (&mut flag as *mut c_int).cast(),
            )
        };
        if rc < 0 {
            return Err(MpvError::Api {
                op: "set_flag",
                code: rc,
                message: self.runtime.shared.error_string(rc),
            });
        }
        Ok(())
    }

    fn set_double(&self, name: &str, value: f64) -> Result<(), MpvError> {
        let cname = CString::new(name).map_err(|_| MpvError::NullByte)?;
        let mut val = value;
        let guard = self.runtime.shared.handle_gate.lock();
        if guard.ptr.is_null() {
            return Err(MpvError::Closed);
        }
        let rc = unsafe {
            (self.runtime.shared.api.mpv_set_property)(
                guard.ptr,
                cname.as_ptr(),
                MPV_FORMAT_DOUBLE,
                (&mut val as *mut f64).cast(),
            )
        };
        if rc < 0 {
            return Err(MpvError::Api {
                op: "set_double",
                code: rc,
                message: self.runtime.shared.error_string(rc),
            });
        }
        Ok(())
    }
}

fn base_options_with_config(config: MpvOptions) -> Vec<(&'static str, &'static str)> {
    let media_flag = if config.media_controls { "yes" } else { "no" };
    let mut opts = vec![
        ("vo", "libmpv"),
        ("hwdec", config.hwdec.as_mpv_value()),
        ("keep-open", "always"),
        ("idle", "yes"),
        ("pause", "yes"),
        ("terminal", "no"),
        ("input-default-bindings", "no"),
        ("input-vo-keyboard", "no"),
        ("input-media-keys", media_flag),
        ("load-scripts", "no"),
        ("ytdl", "no"),
        ("osd-level", "0"),
        ("osd-bar", "no"),
        ("sub-auto", "no"),
        ("sid", "no"),
        ("audio-display", "embedded-first"),
        ("audio-fallback-to-null", "yes"),
    ];
    if cfg!(target_os = "windows") {
        opts.push(("media-controls", media_flag));
    }
    if cfg!(target_os = "linux") {
        opts.push(("ao", LINUX_AUDIO_OUTPUTS));
    }
    opts
}

fn is_absent_optional_option(name: &str, rc: c_int) -> bool {
    rc == MPV_ERROR_OPTION_NOT_FOUND
        && matches!(name, "ytdl" | "media-controls" | "input-media-keys")
}

fn compute_render_size(
    src_w: u32,
    src_h: u32,
    vp_w: u32,
    vp_h: u32,
    force_native: bool,
) -> (u32, u32) {
    if force_native || vp_w < 2 || vp_h < 2 {
        return (src_w.max(2) & !1, src_h.max(2) & !1);
    }
    let sx = vp_w as f64 / src_w.max(1) as f64;
    let sy = vp_h as f64 / src_h.max(1) as f64;
    let scale = sx.min(sy).min(1.0);
    let rw = ((src_w as f64 * scale).round() as u32).max(2) & !1;
    let rh = ((src_h as f64 * scale).round() as u32).max(2) & !1;
    (rw, rh)
}

fn check_and_fix_alpha(pixels: &mut [u8], width: u32, height: u32, stride: usize) -> bool {
    let w = width as usize;
    let h = height as usize;
    if w == 0 || h == 0 {
        return true;
    }
    let samples = [
        3,
        (w - 1) * 4 + 3,
        (h - 1) * stride + 3,
        (h - 1) * stride + (w - 1) * 4 + 3,
        (h / 2) * stride + (w / 2) * 4 + 3,
    ];
    let all_opaque = samples
        .iter()
        .all(|&idx| idx < pixels.len() && pixels[idx] == 255);
    if !all_opaque {
        for a in pixels.iter_mut().skip(3).step_by(4) {
            *a = 255;
        }
    }
    all_opaque
}

unsafe extern "C" fn on_render_update(ctx: *mut c_void) {
    if ctx.is_null() {
        return;
    }
    let signal = unsafe { &*(ctx as *const UpdateSignal) };
    signal.notify();
}

fn event_loop(shared: Arc<MpvShared>, handle_slot: HandleSlot) {
    while !shared.stopping.load(Ordering::Acquire) {
        let ev_ptr = unsafe { (shared.api.mpv_wait_event)(handle_slot.ptr, 0.25) };
        if ev_ptr.is_null() {
            continue;
        }
        let ev = unsafe { &*ev_ptr };
        match ev.event_id {
            MPV_EVENT_SHUTDOWN => break,
            MPV_EVENT_LOG_MESSAGE => {
                if !ev.data.is_null() {
                    let msg = unsafe { &*(ev.data as *const mpv_event_log_message) };
                    let prefix = cstr_lossy(msg.prefix);
                    let level = cstr_lossy(msg.level);
                    let text = cstr_lossy(msg.text).trim_end().to_string();
                    shared.push_log(format!("{prefix}/{level}: {text}"));
                }
            }
            MPV_EVENT_FILE_LOADED => {
                if let Some(dur) = shared.get_property_double("duration") {
                    shared.set_duration(dur);
                }
                let (audio, video) = shared.count_tracks();
                shared.has_audio.store(audio > 0, Ordering::Release);
                shared.has_video.store(video > 0, Ordering::Release);
                shared.read_video_size();
                if let Some(target_secs) = shared.pending_seek.lock().take() {
                    let secs = format!("{target_secs:.6}");
                    let _ = shared.command_async(2, &["seek", &secs, "absolute+exact"]);
                }
                shared.is_open.store(true, Ordering::Release);
                shared.open_waiter.resolve(Ok(()));
            }
            MPV_EVENT_END_FILE => {
                if !ev.data.is_null() {
                    let end = unsafe { &*(ev.data as *const mpv_event_end_file) };
                    if end.reason == MPV_END_FILE_REASON_ERROR {
                        let reason = format!(
                            "{}{}",
                            shared.error_string(end.error),
                            shared.problem_log_suffix()
                        );
                        *shared.last_error.lock() = Some(reason.clone());
                        shared.is_open.store(false, Ordering::Release);
                        shared.open_waiter.resolve(Err(reason));
                    }
                }
            }
            MPV_EVENT_VIDEO_RECONFIG => {
                shared.read_video_size();
                shared.apply_tone_mapping();
            }
            MPV_EVENT_PROPERTY_CHANGE if !ev.data.is_null() => {
                let prop = unsafe { &*(ev.data as *const mpv_event_property) };
                if !prop.data.is_null() {
                    match ev.reply_userdata {
                        PROP_EOF_ID if prop.format == MPV_FORMAT_FLAG => {
                            let v = unsafe { *(prop.data as *const c_int) } != 0;
                            shared.eof_reached.store(v, Ordering::Release);
                        }
                        PROP_PAUSE_ID if prop.format == MPV_FORMAT_FLAG => {
                            let v = unsafe { *(prop.data as *const c_int) } != 0;
                            shared.paused.store(v, Ordering::Release);
                        }
                        PROP_TIME_ID if prop.format == MPV_FORMAT_DOUBLE => {
                            let v = unsafe { *(prop.data as *const f64) };
                            shared.set_position(v);
                            shared.watch_silence();
                        }
                        _ => {}
                    }
                }
            }
            _ => {}
        }
    }
}

fn render_loop(shared: Arc<MpvShared>, render_ptr: RenderPtr) {
    let mut due = false;
    while !shared.stopping.load(Ordering::Acquire) {
        shared.update_signal.wait(Duration::from_millis(100));
        if shared.stopping.load(Ordering::Acquire) {
            break;
        }
        let flags = unsafe { (shared.api.mpv_render_context_update)(render_ptr.0) };
        let forced = shared.force_redraw.swap(false, Ordering::AcqRel);
        if (flags & MPV_RENDER_UPDATE_FRAME) != 0 || forced {
            due = true;
        }
        if !due {
            continue;
        }
        let src_w = shared.video_width.load(Ordering::Acquire);
        let src_h = shared.video_height.load(Ordering::Acquire);
        if src_w == 0 || src_h == 0 {
            continue;
        }
        due = false;

        let (rw, rh) = compute_render_size(
            src_w,
            src_h,
            shared.viewport_width.load(Ordering::Relaxed),
            shared.viewport_height.load(Ordering::Relaxed),
            shared.force_native_size.load(Ordering::Relaxed),
        );

        let needed_len = (rw as usize).saturating_mul(rh as usize).saturating_mul(4);
        let mut buf = {
            let mut f = shared.frame_gate.lock();
            f.back.take()
        }
        .filter(|v| v.len() == needed_len)
        .unwrap_or_else(|| vec![0u8; needed_len]);

        let mut info = mpv_render_frame_info::default();
        let info_rc = unsafe {
            (shared.api.mpv_render_context_get_info)(
                render_ptr.0,
                mpv_render_param {
                    r#type: MPV_RENDER_PARAM_NEXT_FRAME_INFO,
                    data: (&mut info as *mut mpv_render_frame_info).cast(),
                },
            )
        };
        let is_new = if forced && (flags & MPV_RENDER_UPDATE_FRAME) == 0 {
            false
        } else {
            info_rc < 0
                || ((info.flags & MPV_RENDER_FRAME_INFO_PRESENT) != 0
                    && (info.flags & MPV_RENDER_FRAME_INFO_REDRAW) == 0)
        };

        let mut size: [c_int; 2] = [rw as c_int, rh as c_int];
        let mut stride: usize = (rw as usize).saturating_mul(4);
        let mut block: c_int = 1;
        let mut params = [
            mpv_render_param {
                r#type: MPV_RENDER_PARAM_SW_SIZE,
                data: size.as_mut_ptr().cast(),
            },
            mpv_render_param {
                r#type: MPV_RENDER_PARAM_SW_FORMAT,
                data: c"bgra".as_ptr() as *mut c_void,
            },
            mpv_render_param {
                r#type: MPV_RENDER_PARAM_SW_STRIDE,
                data: (&mut stride as *mut usize).cast(),
            },
            mpv_render_param {
                r#type: MPV_RENDER_PARAM_SW_POINTER,
                data: buf.as_mut_ptr().cast(),
            },
            mpv_render_param {
                r#type: MPV_RENDER_PARAM_BLOCK_FOR_TARGET_TIME,
                data: (&mut block as *mut c_int).cast(),
            },
            mpv_render_param {
                r#type: MPV_RENDER_PARAM_INVALID,
                data: std::ptr::null_mut(),
            },
        ];

        let t_render_start = Instant::now();
        let rc =
            unsafe { (shared.api.mpv_render_context_render)(render_ptr.0, params.as_mut_ptr()) };
        let render_us = t_render_start.elapsed().as_micros() as u64;
        if rc >= 0 {
            let t_alpha_start = Instant::now();
            let alpha_all_opaque = check_and_fix_alpha(&mut buf, rw, rh, stride);
            let alpha_us = t_alpha_start.elapsed().as_micros() as u64;
            shared
                .render_time_us_total
                .fetch_add(render_us, Ordering::Relaxed);
            shared
                .render_time_us_max
                .fetch_max(render_us, Ordering::Relaxed);
            shared
                .alpha_time_us_total
                .fetch_add(alpha_us, Ordering::Relaxed);
            shared
                .alpha_time_us_max
                .fetch_max(alpha_us, Ordering::Relaxed);
            shared.render_timing_count.fetch_add(1, Ordering::Relaxed);

            let pts = shared.position();
            let mut f = shared.frame_gate.lock();
            let prev_unconsumed_new = f.front.as_ref().is_some_and(|u| u.is_new_frame);
            let carry_new = is_new || prev_unconsumed_new;
            let serial = f.serial.wrapping_add(1);
            f.serial = serial;
            f.alpha_all_opaque = alpha_all_opaque;
            f.render_width = rw;
            f.render_height = rh;
            let prev_front = f.front.replace(ReadyFrame {
                width: rw,
                height: rh,
                bgra: buf,
                serial,
                pts_seconds: pts,
                alpha_all_opaque,
                is_new_frame: carry_new,
            });
            if let Some(unconsumed) = prev_front {
                f.back = Some(unconsumed.bgra);
                if is_new && unconsumed.is_new_frame {
                    shared.frames_overwritten.fetch_add(1, Ordering::Relaxed);
                }
            }
            drop(f);
            if is_new {
                shared.frames_rendered.fetch_add(1, Ordering::Relaxed);
            }
        } else {
            let mut f = shared.frame_gate.lock();
            f.back = Some(buf);
        }
    }
}

fn cstr_lossy(ptr: *const c_char) -> String {
    if ptr.is_null() {
        String::new()
    } else {
        unsafe { CStr::from_ptr(ptr).to_string_lossy().into_owned() }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compute_render_size_preserves_aspect_without_upscaling() {
        assert_eq!(
            compute_render_size(3840, 2160, 1920, 1080, false),
            (1920, 1080)
        );
        assert_eq!(
            compute_render_size(3840, 2160, 3840, 2160, false),
            (3840, 2160)
        );
        assert_eq!(
            compute_render_size(1280, 720, 2560, 1440, false),
            (1280, 720)
        );
        assert_eq!(
            compute_render_size(3840, 2160, 1280, 720, true),
            (3840, 2160)
        );
    }

    #[test]
    fn picture_adjust_clamps_ranges() {
        let adj = PictureAdjust {
            brightness: 250,
            contrast: -200,
            crop_percent: 45,
            ..PictureAdjust::default()
        }
        .clamped();
        assert_eq!(adj.brightness, 100);
        assert_eq!(adj.contrast, -100);
        assert_eq!(adj.crop_percent, 20);
        assert!(PictureAdjust::default().is_neutral());
        assert!(!adj.is_neutral());
    }

    #[test]
    fn hdr_transfer_and_bit_depth_match_csharp() {
        assert!(is_hdr_transfer("pq"));
        assert!(is_hdr_transfer("HLG"));
        assert!(!is_hdr_transfer("bt.1886"));
        assert!(!is_hdr_transfer("bt.2020"));
        assert_eq!(bit_depth_of("yuv420p10le"), 10);
        assert_eq!(bit_depth_of("p010le"), 10);
        assert_eq!(bit_depth_of("yuv420p"), 8);
        assert_eq!(bit_depth_of("nv12"), 8);
        assert_eq!(bit_depth_of("unknown"), 0);
        assert_eq!(
            normalize_target("  https://example.com/a.mp4  "),
            "https://example.com/a.mp4"
        );
        assert_eq!(normalize_target("edl://%3%foo"), "edl://%3%foo");
    }

    #[test]
    fn aspect_override_and_mpv_options_behave_as_expected() {
        let mut cur = AspectRatioOverride::Auto;
        let mut seen = Vec::new();
        for _ in 0..AspectRatioOverride::ALL.len() {
            seen.push(cur.mpv_value());
            cur = cur.next();
        }
        assert_eq!(seen, vec!["-1", "16:9", "4:3", "21:9", "1:1", "9:16"]);
        assert_eq!(cur, AspectRatioOverride::Auto);
        let opts = MpvOptions::default();
        assert_eq!(opts.hwdec, HardwareDecoding::No);
        assert!(opts.media_controls);
    }

    #[test]
    fn loads_local_libmpv_and_renders_opaque_bgra() {
        let require = std::env::var("VIDSHRINK_REQUIRE_LIBMPV").ok().as_deref() == Some("1");
        let path = match locate_libmpv() {
            Ok(p) => p,
            Err(err) => {
                if require {
                    panic!("VIDSHRINK_REQUIRE_LIBMPV=1 ama libmpv bulunamadı: {err}");
                }
                eprintln!("SKIPPED: libmpv bulunamadı ({err})");
                return;
            }
        };
        let engine =
            MpvEngine::from_path(&path, HardwareDecoding::No).expect("MpvEngine should initialize");
        assert!(engine.is_paused());
        engine.set_volume(75.0).expect("set_volume should succeed");
        engine.set_speed(1.25).expect("set_speed should succeed");
        assert!((engine.speed() - 1.25).abs() < 0.01);
        engine
            .set_rotation(90)
            .expect("set_rotation should succeed");
        assert_eq!(engine.rotation(), 90);
        engine
            .set_rotation(0)
            .expect("reset rotation should succeed");
        assert_eq!(engine.rotation(), 0);
        engine
            .open_blocking(
                "av://lavfi:color=c=blue:s=320x180:d=1",
                Duration::from_secs(5),
            )
            .expect("lavfi color source should open");
        let mut last_serial = 0;
        let deadline = Instant::now() + Duration::from_secs(5);
        let frame = loop {
            if let Some(f) = engine.take_frame_if_newer(&mut last_serial) {
                break Some(f);
            }
            if Instant::now() >= deadline {
                break None;
            }
            thread::sleep(Duration::from_millis(20));
        };
        let frame = frame.expect("should render at least one BGRA frame");
        assert!(frame.width >= 2 && frame.height >= 2);
        assert_eq!(frame.bgra.len(), (frame.width * frame.height * 4) as usize);
        assert_eq!(frame.bgra[3], 255);
        let details = engine.media_details();
        assert_eq!(details.width, 320);
        assert_eq!(details.height, 180);
        let shot = std::env::temp_dir().join(format!("vidshrink-shot-{}.png", std::process::id()));
        engine
            .save_screenshot(&shot)
            .expect("save_screenshot should succeed");
        assert!(shot.is_file());
        let _ = std::fs::remove_file(&shot);
        engine
            .set_picture(PictureAdjust {
                brightness: 10,
                contrast: 5,
                crop_percent: 4,
                ..PictureAdjust::default()
            })
            .expect("set_picture should succeed");
        engine
            .set_picture(PictureAdjust::default())
            .expect("reset picture should succeed");
        engine
            .set_sound(SoundAdjust {
                normalize: true,
                boost_200: true,
            })
            .expect("set_sound should succeed");
        engine
            .set_subtitle_delay(0.5)
            .expect("set_subtitle_delay should succeed");
        let _ = engine.audio_devices();
        let _ = engine.chapters();
        drop(engine);
    }

    #[test]
    fn request_redraw_reemits_paused_frame_as_non_new_redraw() {
        let require = std::env::var("VIDSHRINK_REQUIRE_LIBMPV").ok().as_deref() == Some("1");
        let path = match locate_libmpv() {
            Ok(p) => p,
            Err(err) => {
                if require {
                    panic!("VIDSHRINK_REQUIRE_LIBMPV=1 ama libmpv bulunamadı: {err}");
                }
                eprintln!("SKIPPED: libmpv bulunamadı ({err})");
                return;
            }
        };
        let engine =
            MpvEngine::from_path(&path, HardwareDecoding::No).expect("MpvEngine should initialize");
        engine
            .open_blocking(
                "av://lavfi:color=c=green:s=320x180:d=1",
                Duration::from_secs(5),
            )
            .expect("lavfi green source should open");

        let mut serial = 0;
        let deadline = Instant::now() + Duration::from_secs(5);
        let first = loop {
            if let Some(f) = engine.take_frame_if_newer(&mut serial) {
                break f;
            }
            assert!(Instant::now() < deadline, "ilk kare zaman aşımına uğradı");
            thread::sleep(Duration::from_millis(15));
        };
        assert_eq!(first.width, 320);
        let rendered_before = engine.stats().frames_rendered;
        assert!(rendered_before >= 1);

        engine.request_redraw();
        let redraw_deadline = Instant::now() + Duration::from_secs(3);
        let redraw = loop {
            if let Some(f) = engine.take_frame_if_newer(&mut serial) {
                break f;
            }
            assert!(
                Instant::now() < redraw_deadline,
                "request_redraw sonrası kare alınamadı"
            );
            thread::sleep(Duration::from_millis(15));
        };
        assert!(!redraw.is_new_frame);
        assert_eq!(redraw.width, 320);
        assert_eq!(redraw.height, 180);
        assert_eq!(engine.stats().frames_rendered, rendered_before);
    }
}
