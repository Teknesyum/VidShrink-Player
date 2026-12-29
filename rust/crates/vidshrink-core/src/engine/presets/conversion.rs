use serde::{Deserialize, Serialize};

use super::fields::{self, Field, Named, named, read_item, root_items};
use super::{PresetError, PresetFileError, file_text, object};
use crate::engine::conversion::{ConversionPlan, ConversionQualityMode};
use crate::engine::conversion_support::audio_codec_for_audio_container;
use crate::engine::intermediate;
use crate::engine::plan::HdrPolicy;
use crate::json::Json;

pub const CONVERSION_KIND: &str = "vidshrink-convert-presets";
pub const CONVERSION_USER_FILE: &str = "convert-presets.json";
pub const NO_AUDIO: &str = "none";
pub const SOURCE: &str = "source";
pub const CUSTOM: &str = "custom";

named!(ConversionQualityMode { Crf, Bitrate });

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct ConversionPreset {
    pub id: String,
    pub name: Option<String>,
    pub container: String,
    pub video_codec: String,
    pub quality_mode: ConversionQualityMode,
    pub quality: i32,
    pub resolution: String,
    pub custom_resolution: Option<String>,
    pub fps: String,
    pub custom_fps: Option<String>,
    pub audio_codec: String,
    pub audio_bitrate_k: i32,
    pub drop_metadata: bool,
}

impl Default for ConversionPreset {
    fn default() -> Self {
        Self {
            id: String::new(),
            name: None,
            container: "mp4".to_owned(),
            video_codec: "libx264".to_owned(),
            quality_mode: ConversionQualityMode::Crf,
            quality: 23,
            resolution: SOURCE.to_owned(),
            custom_resolution: None,
            fps: SOURCE.to_owned(),
            custom_fps: None,
            audio_codec: "aac".to_owned(),
            audio_bitrate_k: 128,
            drop_metadata: false,
        }
    }
}

const DOTNET_SPACE: [char; 6] = [' ', '\t', '\n', '\u{b}', '\u{c}', '\r'];

fn whole(text: &str) -> Option<i32> {
    text.trim_matches(DOTNET_SPACE).parse().ok()
}

fn decimal(text: &str) -> Option<f64> {
    let text = text.trim_matches(DOTNET_SPACE);
    let plain = text
        .bytes()
        .all(|b| b.is_ascii_digit() || b"+-.eE".contains(&b));
    text.parse().ok().filter(|v: &f64| plain && v.is_finite())
}

impl ConversionPreset {
    pub fn plan(&self, hdr_policy: HdrPolicy) -> ConversionPlan {
        let defaults = ConversionPlan::default();
        let intermediate = intermediate::from_id(&self.video_codec);
        let (width, height) = if self.resolution == CUSTOM {
            let text = self.custom_resolution.as_deref().unwrap_or_default();
            text.to_lowercase()
                .split_once('x')
                .and_then(|(w, h)| Some((whole(w)?, whole(h)?)))
                .unzip()
        } else {
            (None, whole(&self.resolution))
        };
        let fps = if self.fps == CUSTOM {
            self.custom_fps.as_deref()
        } else {
            Some(self.fps.as_str())
        };
        let quality = Some(self.quality).filter(|q| *q > 0);
        let mut plan = ConversionPlan {
            container: self.container.clone(),
            video_codec: intermediate
                .map_or_else(|| self.video_codec.clone(), |p| p.encoder.to_owned()),
            video_profile: intermediate.map(|p| p.profile.to_owned()),
            quality_mode: self.quality_mode,
            crf: quality.unwrap_or(defaults.crf),
            video_bitrate_k: quality.unwrap_or(defaults.video_bitrate_k),
            height,
            width,
            fps: fps.and_then(decimal),
            audio_codec: Some(self.audio_codec.clone()).filter(|c| c != NO_AUDIO),
            audio_bitrate_k: Some(self.audio_bitrate_k)
                .filter(|k| *k > 0)
                .unwrap_or(defaults.audio_bitrate_k),
            hdr_policy,
            drop_metadata: self.drop_metadata,
            ..defaults
        };
        if plan.audio_only() {
            plan.audio_codec = Some(audio_codec_for_audio_container(&self.container).to_owned());
        }
        plan
    }

    fn set(&mut self, field: &Field) -> Result<(), String> {
        let text_or = |fallback: &str| {
            field
                .text()
                .map(|t| t.unwrap_or_else(|| fallback.to_owned()))
        };
        match field.name() {
            "id" => self.id = text_or("")?,
            "name" => self.name = field.text()?,
            "container" => self.container = text_or("")?,
            "videocodec" => self.video_codec = text_or("")?,
            "qualitymode" => self.quality_mode = field.named()?,
            "quality" => self.quality = field.required(Json::as_i32)?,
            "resolution" => self.resolution = text_or(SOURCE)?,
            "customresolution" => self.custom_resolution = field.text()?,
            "fps" => self.fps = text_or(SOURCE)?,
            "customfps" => self.custom_fps = field.text()?,
            "audiocodec" => self.audio_codec = text_or(NO_AUDIO)?,
            "audiobitratek" => self.audio_bitrate_k = field.required(Json::as_i32)?,
            "dropmetadata" => self.drop_metadata = field.required(Json::as_bool)?,
            _ => {}
        }
        Ok(())
    }

    fn validate(&self, index: usize) -> Result<(), PresetError> {
        let path = if self.id.trim().is_empty() {
            ".id"
        } else if self.container.trim().is_empty() {
            ".container"
        } else if self.video_codec.trim().is_empty() {
            ".videoCodec"
        } else if self.quality <= 0 {
            ".quality"
        } else if self.audio_bitrate_k <= 0 {
            ".audioBitrateK"
        } else {
            return Ok(());
        };
        Err(PresetError::invalid(index, path))
    }

    fn json(&self) -> Json {
        let text = |t: &str| Some(Json::Str(t.to_owned()));
        let int = |n: i32| Some(Json::Num(n.to_string()));
        object([
            ("id", text(&self.id)),
            ("name", self.name.as_deref().and_then(text)),
            ("container", text(&self.container)),
            ("videoCodec", text(&self.video_codec)),
            ("qualityMode", Some(self.quality_mode.json())),
            ("quality", int(self.quality)),
            ("resolution", text(&self.resolution)),
            (
                "customResolution",
                self.custom_resolution.as_deref().and_then(text),
            ),
            ("fps", text(&self.fps)),
            ("customFps", self.custom_fps.as_deref().and_then(text)),
            ("audioCodec", text(&self.audio_codec)),
            ("audioBitrateK", int(self.audio_bitrate_k)),
            ("dropMetadata", Some(Json::Bool(self.drop_metadata))),
        ])
    }
}

pub fn parse_conversion(text: &str) -> Result<Vec<ConversionPreset>, PresetError> {
    let root = fields::document(text)?;
    let items = root_items(&root)?;
    if root.get("kind").and_then(Json::as_str) != Some(CONVERSION_KIND) {
        return Err(PresetError::new(PresetFileError::NotPresetFile, "kind"));
    }
    fields::check_schema(&root)?;
    items
        .iter()
        .enumerate()
        .map(|(i, item)| {
            let mut preset = ConversionPreset::default();
            read_item(item, i, |f| preset.set(f))?;
            preset.validate(i)?;
            Ok(preset)
        })
        .collect()
}

pub fn serialize_conversion(presets: &[ConversionPreset]) -> String {
    file_text(
        CONVERSION_KIND,
        presets.iter().map(ConversionPreset::json).collect(),
    )
}

pub fn save_conversion(
    existing: Vec<ConversionPreset>,
    preset: ConversionPreset,
) -> Result<Vec<ConversionPreset>, PresetError> {
    preset.validate(0)?;
    let mut list = existing;
    list.retain(|p| p.id.to_lowercase() != preset.id.to_lowercase());
    list.push(preset);
    Ok(list)
}
