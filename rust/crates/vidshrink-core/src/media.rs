use crate::sayi::{bicim, yuvarla};
use crate::titles::SourceTitle;
use serde::{Deserialize, Serialize};

pub const MEGABAYT: f64 = 1_000_000.0;
pub const MEGABAYT_KBIT: f64 = 8000.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum StreamKind {
    Video,
    Audio,
    Subtitle,
    Attachment,
    Data,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SourceStream {
    pub index: i32,
    pub kind: StreamKind,
    pub codec: String,
    #[serde(default)]
    pub language: Option<String>,
    #[serde(default)]
    pub is_default: bool,
    #[serde(default)]
    pub is_forced: bool,
    #[serde(default)]
    pub channels: i32,
    #[serde(default)]
    pub bitrate_bps: i64,
    #[serde(default)]
    pub bytes: i64,
    #[serde(default)]
    pub is_attached_picture: bool,
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub sample_rate: i32,
}

impl SourceStream {
    pub fn new(index: i32, kind: StreamKind, codec: impl Into<String>) -> Self {
        Self {
            index,
            kind,
            codec: codec.into(),
            language: None,
            is_default: false,
            is_forced: false,
            channels: 0,
            bitrate_bps: 0,
            bytes: 0,
            is_attached_picture: false,
            title: None,
            sample_rate: 0,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChapterMark {
    pub number: i32,
    pub start_seconds: f64,
    pub end_seconds: f64,
    pub title: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImageSequence {
    pub folder: String,
    pub prefix: String,
    pub suffix: String,
    pub digits: i32,
    pub padded: bool,
    pub start_number: i64,
    pub count: i32,
    pub files: Vec<String>,
    #[serde(default)]
    pub skipped: i32,
}

impl ImageSequence {
    pub const EXTENSIONS: [&str; 7] = [".png", ".jpg", ".jpeg", ".bmp", ".tif", ".tiff", ".webp"];

    pub fn is_image(path: &str) -> bool {
        let found = crate::edit::export::paths::extension(path);
        Self::EXTENSIONS
            .iter()
            .any(|e| e.eq_ignore_ascii_case(found))
    }

    pub fn escape(text: &str) -> String {
        text.replace('%', "%%")
    }

    pub fn pattern(&self) -> String {
        let sayi = if self.padded {
            format!("%0{}d", self.digits)
        } else {
            "%d".to_owned()
        };
        std::path::Path::new(&self.folder)
            .join(format!(
                "{}{sayi}{}",
                Self::escape(&self.prefix),
                Self::escape(&self.suffix)
            ))
            .to_string_lossy()
            .into_owned()
    }

    pub fn input_args(&self, fps: f64) -> Vec<String> {
        vec![
            "-f".into(),
            "image2".into(),
            "-framerate".into(),
            bicim(fps, "0.###"),
            "-start_number".into(),
            self.start_number.to_string(),
            "-i".into(),
            self.pattern(),
        ]
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct MediaInfo {
    pub file_path: String,
    pub file_size_bytes: i64,
    pub duration_seconds: f64,
    pub width: i32,
    pub height: i32,
    pub fps: f64,
    pub video_codec: String,
    pub total_bitrate_bps: i64,
    pub audio_codec: Option<String>,
    pub audio_bitrate_bps: i64,
    pub audio_channels: i32,
    pub is_audio_only: bool,
    pub is_hdr: bool,
    pub pixel_format: Option<String>,
    pub color_primaries: Option<String>,
    pub color_transfer: Option<String>,
    pub color_space: Option<String>,
    pub color_range: Option<String>,
    pub bit_depth: i32,
    pub mastering_display_metadata: Option<String>,
    pub content_light_level: Option<String>,
    pub dolby_vision_profile: Option<i32>,
    pub dolby_vision_compatibility_id: Option<i32>,
    pub has_hdr10_plus: bool,
    pub is_interlaced: bool,
    pub field_order: Option<String>,
    pub video_profile: Option<String>,
    pub video_codec_tag: Option<String>,
    pub video_time_base: Option<String>,
    pub video_extradata_hash: Option<String>,
    pub video_delay_frames: i32,
    pub format_name: Option<String>,
    pub streams: Vec<SourceStream>,
    pub chapters: Vec<ChapterMark>,
    pub start_seconds: f64,
    pub par_num: i32,
    pub par_den: i32,
    pub sequence: Option<ImageSequence>,
    pub titles: Vec<SourceTitle>,
}

impl Default for MediaInfo {
    fn default() -> Self {
        Self {
            file_path: String::new(),
            file_size_bytes: 0,
            duration_seconds: 0.0,
            width: 0,
            height: 0,
            fps: 0.0,
            video_codec: String::new(),
            total_bitrate_bps: 0,
            audio_codec: None,
            audio_bitrate_bps: 0,
            audio_channels: 0,
            is_audio_only: false,
            is_hdr: false,
            pixel_format: None,
            color_primaries: None,
            color_transfer: None,
            color_space: None,
            color_range: None,
            bit_depth: 8,
            mastering_display_metadata: None,
            content_light_level: None,
            dolby_vision_profile: None,
            dolby_vision_compatibility_id: None,
            has_hdr10_plus: false,
            is_interlaced: false,
            field_order: None,
            video_profile: None,
            video_codec_tag: None,
            video_time_base: None,
            video_extradata_hash: None,
            video_delay_frames: 0,
            format_name: None,
            streams: Vec::new(),
            chapters: Vec::new(),
            start_seconds: 0.0,
            par_num: 1,
            par_den: 1,
            sequence: None,
            titles: Vec::new(),
        }
    }
}

impl MediaInfo {
    pub fn has_audio(&self) -> bool {
        self.audio_codec.is_some()
    }

    pub fn is_gif_source(&self) -> bool {
        self.video_codec.eq_ignore_ascii_case("gif")
    }

    pub fn has_dolby_vision(&self) -> bool {
        self.dolby_vision_profile.is_some()
    }

    pub fn is_anamorphic(&self) -> bool {
        self.par_num != self.par_den && self.par_num > 0 && self.par_den > 0
    }

    pub fn display_width(&self) -> i32 {
        if self.is_anamorphic() {
            let genis = f64::from(self.width) * f64::from(self.par_num) / f64::from(self.par_den);
            (yuvarla(genis, 0) as i32).max(1)
        } else {
            self.width
        }
    }

    pub fn file_size_mb(&self) -> f64 {
        self.file_size_bytes as f64 / MEGABAYT
    }

    pub fn pixels(&self) -> i64 {
        i64::from(self.width) * i64::from(self.height)
    }
}
