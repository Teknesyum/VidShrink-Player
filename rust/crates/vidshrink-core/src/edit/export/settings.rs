use super::AUDIO_CODEC;
use super::paths::extension;

pub const VIDEO_CODECS: [&str; 3] = ["libx264", "libx265", "libsvtav1"];
pub const FPS_CHOICES: [f64; 5] = [24.0, 25.0, 30.0, 50.0, 60.0];
pub const CRF_CHOICES: [i32; 3] = [18, 23, 28];
pub const AUDIO_KBPS_CHOICES: [i32; 6] = [96, 128, 160, 192, 256, 320];
pub const AUDIO_ONLY_EXTENSIONS: [&str; 2] = [".m4a", ".mp3"];

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct EditExportSettings {
    pub width: i32,
    pub height: i32,
    pub fps: f64,
    pub video_codec: String,
    pub crf: i32,
    pub audio_kbps: i32,
    pub audio_only: bool,
}

impl Default for EditExportSettings {
    fn default() -> Self {
        Self {
            width: 0,
            height: 0,
            fps: 0.0,
            video_codec: "libx264".to_owned(),
            crf: 18,
            audio_kbps: 192,
            audio_only: false,
        }
    }
}

impl EditExportSettings {
    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }

    pub fn has_size(&self) -> bool {
        self.width > 0 && self.height > 0
    }

    pub fn preset(&self) -> &'static str {
        if self.video_codec == "libsvtav1" {
            "8"
        } else {
            "medium"
        }
    }

    pub fn audio_bitrate(&self) -> String {
        format!("{}k", self.audio_kbps)
    }

    pub fn invalid(&self) -> Option<&'static str> {
        let (w, h) = (self.width, self.height);
        if w < 0
            || h < 0
            || (w == 0) != (h == 0)
            || w % 2 != 0
            || h % 2 != 0
            || w > 8192
            || h > 8192
        {
            Some("width")
        } else if !(0.0..=240.0).contains(&self.fps) {
            Some("fps")
        } else if !VIDEO_CODECS.contains(&self.video_codec.as_str()) {
            Some("videoCodec")
        } else if !(0..=51).contains(&self.crf) {
            Some("crf")
        } else if !(32..=512).contains(&self.audio_kbps) {
            Some("audioKbps")
        } else {
            None
        }
    }
}

pub fn audio_only_codec(output: &str) -> &'static str {
    if extension(output).eq_ignore_ascii_case(".mp3") {
        "libmp3lame"
    } else {
        AUDIO_CODEC
    }
}
