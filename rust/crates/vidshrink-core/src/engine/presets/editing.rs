use std::sync::LazyLock;

use super::fields::Field;
use super::{PresetError, items_of_kind, kind_text, object, replaced};
use crate::edit::export::EditExportSettings;
use crate::json::Json;
use crate::sayi::genel;

pub const EDITING_KIND: &str = "vidshrink-editor-export-presets";
pub const EDITING_USER_FILE: &str = "editor-export-presets.json";

#[derive(Debug, Clone, PartialEq, Default)]
pub struct EditExportPreset {
    pub id: String,
    pub name: Option<String>,
    pub settings: EditExportSettings,
}

static BUILT_IN: LazyLock<[EditExportPreset; 3]> = LazyLock::new(|| {
    [
        ("1080p", 1920, 1080),
        ("720p", 1280, 720),
        ("vertical", 1080, 1920),
    ]
    .map(|(id, width, height)| EditExportPreset {
        id: id.to_owned(),
        name: None,
        settings: EditExportSettings {
            width,
            height,
            ..EditExportSettings::default()
        },
    })
});

pub fn built_in_editing() -> &'static [EditExportPreset] {
    &*BUILT_IN
}

fn read_settings(field: &Field) -> Result<Option<EditExportSettings>, String> {
    if field.optional(|v| v.members().map(|_| ()))?.is_none() {
        return Ok(None);
    }
    let mut settings = EditExportSettings::default();
    for f in field.children()? {
        match f.name() {
            "width" => settings.width = f.required(Json::as_i32)?,
            "height" => settings.height = f.required(Json::as_i32)?,
            "fps" => settings.fps = f.required(Json::as_f64)?,
            "videocodec" => settings.video_codec = f.text()?.unwrap_or_default(),
            "crf" => settings.crf = f.required(Json::as_i32)?,
            "audiokbps" => settings.audio_kbps = f.required(Json::as_i32)?,
            "audioonly" => settings.audio_only = f.required(Json::as_bool)?,
            _ => {}
        }
    }
    Ok(Some(settings))
}

impl EditExportPreset {
    fn validate(&self, index: usize) -> Result<(), PresetError> {
        let id = self.id.to_lowercase();
        if id.trim().is_empty() || BUILT_IN.iter().any(|b| b.id == id) {
            return Err(PresetError::invalid(index, ".id"));
        }
        match self.settings.invalid() {
            Some(field) => Err(PresetError::invalid(index, &format!(".settings.{field}"))),
            None => Ok(()),
        }
    }

    fn json(&self) -> Json {
        let text = |t: &str| Some(Json::Str(t.to_owned()));
        let int = |n: i32| Some(Json::Num(n.to_string()));
        let flag = |b: bool| Some(Json::Bool(b));
        let s = &self.settings;
        let settings = object([
            ("width", int(s.width)),
            ("height", int(s.height)),
            ("fps", Some(Json::Num(genel(s.fps)))),
            ("videoCodec", text(&s.video_codec)),
            ("crf", int(s.crf)),
            ("audioKbps", int(s.audio_kbps)),
            ("audioOnly", flag(s.audio_only)),
            ("isDefault", flag(s.is_default())),
            ("hasSize", flag(s.has_size())),
            ("preset", text(s.preset())),
            ("audioBitrate", text(&s.audio_bitrate())),
        ]);
        object([
            ("id", text(&self.id)),
            ("name", self.name.as_deref().and_then(text)),
            ("settings", Some(settings)),
        ])
    }
}

pub fn parse_editing(text: &str) -> Result<Vec<EditExportPreset>, PresetError> {
    items_of_kind(text, EDITING_KIND, |item, i| {
        let mut preset = EditExportPreset::default();
        let mut settings = Some(EditExportSettings::default());
        super::read_item(item, i, |f| {
            match f.name() {
                "id" => preset.id = f.text()?.unwrap_or_default(),
                "name" => preset.name = f.text()?,
                "settings" => settings = read_settings(f)?,
                _ => {}
            }
            Ok(())
        })?;
        let missing = settings.is_none();
        preset.settings = settings.unwrap_or_default();
        preset.validate(i)?;
        if missing {
            return Err(PresetError::invalid(i, ".settings"));
        }
        Ok(preset)
    })
}

pub fn serialize_editing(presets: &[EditExportPreset]) -> String {
    kind_text(EDITING_KIND, presets, EditExportPreset::json)
}

pub fn save_editing(
    existing: Vec<EditExportPreset>,
    preset: EditExportPreset,
) -> Result<Vec<EditExportPreset>, PresetError> {
    preset.validate(0)?;
    Ok(replaced(existing, preset, |p| &p.id))
}
