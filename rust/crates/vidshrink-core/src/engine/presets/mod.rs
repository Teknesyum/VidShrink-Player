use std::sync::LazyLock;

use super::codec::HostPlatform;
use super::options::{FillPolicy, PlanOptions};
use super::picking::is_lockable_codec_on;
use super::plan::{CodecPreference, Intent};
use super::streams::{OutputContainer, extension_of};
use crate::json::Json;
use crate::sayi::genel;

mod conversion;
mod editing;
mod fields;
mod handbrake;

pub use conversion::{
    CONVERSION_KIND, CONVERSION_USER_FILE, CUSTOM, ConversionPreset, NO_AUDIO, SOURCE,
    parse_conversion, save_conversion, serialize_conversion,
};
pub use editing::{
    EDITING_KIND, EDITING_USER_FILE, EditExportPreset, built_in_editing, parse_editing,
    save_editing, serialize_editing,
};
pub use handbrake::{FieldNote, NoteOutcome, NoteReason, Translation, translate};

use fields::{Field, Named, named, read_item, root_items};

pub const SCHEMA_VERSION: i32 = 1;
pub const FILE_KIND: &str = "vidshrink-presets";
pub const USER_FILE: &str = "presets.json";
pub const DEFAULT_TARGET_MB: f64 = 25.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PresetFileError {
    NotJson,
    NotPresetFile,
    HandBrakeFile,
    SchemaMissing,
    SchemaTooNew,
    InvalidValue,
    ReservedId,
    NoHandBrakePreset,
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{error:?}: {detail}")]
pub struct PresetError {
    pub error: PresetFileError,
    pub detail: String,
}

impl PresetError {
    fn new(error: PresetFileError, detail: impl Into<String>) -> Self {
        Self {
            error,
            detail: detail.into(),
        }
    }

    fn invalid(index: usize, path: &str) -> Self {
        Self::new(
            PresetFileError::InvalidValue,
            format!("presets[{index}]{path}"),
        )
    }

    pub fn locale_key(&self) -> &'static str {
        match self.error {
            PresetFileError::NotJson => "main.preset.error.not-json",
            PresetFileError::NotPresetFile => "main.preset.error.not-preset-file",
            PresetFileError::HandBrakeFile => "main.preset.error.hand-brake-file",
            PresetFileError::SchemaMissing => "main.preset.error.schema-missing",
            PresetFileError::SchemaTooNew => "main.preset.error.schema-too-new",
            PresetFileError::InvalidValue => "main.preset.error.invalid-value",
            PresetFileError::ReservedId => "main.preset.error.reserved-id",
            PresetFileError::NoHandBrakePreset => "main.preset.error.no-hand-brake-preset",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PresetKind {
    General,
    Platform,
    Device,
    User,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SourceStatus {
    Official,
    Code,
    Unverified,
}

named!(PresetKind {
    General,
    Platform,
    Device,
    User
});
named!(SourceStatus {
    Official,
    Code,
    Unverified
});
named!(Intent {
    Archive,
    Sharing,
    SocialMedia
});
named!(CodecPreference {
    Compatible,
    MaxCompression,
    Fast,
    Auto
});
named!(FillPolicy {
    FillTarget,
    QualityCeiling
});
named!(OutputContainer {
    Mp4,
    Mkv,
    WebM,
    Mov
});

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PresetSource {
    pub status: SourceStatus,
    pub url: Option<String>,
    pub checked: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct PresetProfile {
    pub id: String,
    pub name: Option<String>,
    pub kind: PresetKind,
    pub chip: Option<String>,
    pub target_mb: Option<f64>,
    pub size_capped: bool,
    pub intent: Intent,
    pub codec: CodecPreference,
    pub fill: FillPolicy,
    pub max_short_edge: Option<i32>,
    pub audio_kbps: Option<i32>,
    pub container: Option<OutputContainer>,
    pub locked_codec: Option<String>,
    pub drop_metadata: bool,
    pub source: PresetSource,
}

impl Default for PresetProfile {
    fn default() -> Self {
        Self {
            id: String::new(),
            name: None,
            kind: PresetKind::User,
            chip: None,
            target_mb: None,
            size_capped: true,
            intent: Intent::Sharing,
            codec: CodecPreference::Compatible,
            fill: FillPolicy::FillTarget,
            max_short_edge: None,
            audio_kbps: None,
            container: None,
            locked_codec: None,
            drop_metadata: false,
            source: PresetSource {
                status: SourceStatus::Code,
                url: None,
                checked: None,
            },
        }
    }
}

impl PresetProfile {
    pub fn plan_options(&self, fallback_mb: f64) -> PlanOptions {
        PlanOptions {
            target_mb: self.target_mb.unwrap_or(fallback_mb),
            intent: self.intent,
            codec: self.codec,
            fill_policy: self.fill,
            fixed_resolution: self.max_short_edge,
            locked_audio_kbps: self.audio_kbps,
            locked_codec: self.locked_codec.clone(),
            drop_metadata: self.drop_metadata,
            ..PlanOptions::default()
        }
    }

    fn set(&mut self, field: &Field) -> Result<(), String> {
        match field.name() {
            "id" => self.id = field.text()?.unwrap_or_default(),
            "name" => self.name = field.text()?,
            "kind" => self.kind = field.named()?,
            "chip" => self.chip = field.text()?,
            "targetmb" => self.target_mb = field.optional(Json::as_f64)?,
            "sizecapped" => self.size_capped = field.required(Json::as_bool)?,
            "intent" => self.intent = field.named()?,
            "codec" => self.codec = field.named()?,
            "fill" => self.fill = field.named()?,
            "maxshortedge" => self.max_short_edge = field.optional(Json::as_i32)?,
            "audiokbps" => self.audio_kbps = field.optional(Json::as_i32)?,
            "container" => self.container = field.optional_named()?,
            "lockedcodec" => self.locked_codec = field.text()?,
            "dropmetadata" => self.drop_metadata = field.required(Json::as_bool)?,
            "source" => {
                self.source = Self::default().source;
                for inner in field.children()? {
                    match inner.name() {
                        "status" => self.source.status = inner.named()?,
                        "url" => self.source.url = inner.text()?,
                        "checked" => self.source.checked = inner.text()?,
                        _ => {}
                    }
                }
            }
            _ => {}
        }
        Ok(())
    }

    fn validate(&self, index: usize) -> Result<(), PresetError> {
        let path = if self.id.trim().is_empty() {
            ".id"
        } else if self.target_mb.is_some_and(|t| !t.is_finite() || t <= 0.0) {
            ".targetMb"
        } else if self.max_short_edge.is_some_and(|e| e < 2 || e % 2 != 0) {
            ".maxShortEdge"
        } else if self.audio_kbps.is_some_and(|k| k <= 0) {
            ".audioKbps"
        } else if self
            .locked_codec
            .as_deref()
            .is_some_and(|c| !is_lockable_codec_on(c, HostPlatform::current()))
        {
            ".lockedCodec"
        } else if self.source.status == SourceStatus::Official
            && !self.source.url.as_deref().is_some_and(is_absolute_url)
        {
            ".source.url"
        } else {
            return Ok(());
        };
        Err(PresetError::invalid(index, path))
    }

    fn json(&self) -> Json {
        let text = |t: &Option<String>| t.clone().map(Json::Str);
        let int = |n: Option<i32>| n.map(|n| Json::Num(n.to_string()));
        let source = object([
            ("status", Some(self.source.status.json())),
            ("url", text(&self.source.url)),
            ("checked", text(&self.source.checked)),
        ]);
        object([
            ("id", Some(Json::Str(self.id.clone()))),
            ("name", text(&self.name)),
            ("kind", Some(self.kind.json())),
            ("chip", text(&self.chip)),
            ("targetMb", self.target_mb.map(|t| Json::Num(genel(t)))),
            ("sizeCapped", Some(Json::Bool(self.size_capped))),
            ("intent", Some(self.intent.json())),
            ("codec", Some(self.codec.json())),
            ("fill", Some(self.fill.json())),
            ("maxShortEdge", int(self.max_short_edge)),
            ("audioKbps", int(self.audio_kbps)),
            ("container", self.container.map(Named::json)),
            ("lockedCodec", text(&self.locked_codec)),
            ("dropMetadata", Some(Json::Bool(self.drop_metadata))),
            ("source", Some(source)),
        ])
    }
}

fn object<const N: usize>(members: [(&str, Option<Json>); N]) -> Json {
    Json::Obj(
        members
            .into_iter()
            .filter_map(|(k, v)| Some((k.to_owned(), v?)))
            .collect(),
    )
}

fn kind_text<T>(kind: &str, presets: &[T], json: impl Fn(&T) -> Json) -> String {
    object([
        ("schema", Some(Json::Num(SCHEMA_VERSION.to_string()))),
        ("kind", Some(Json::Str(kind.to_owned()))),
        (
            "presets",
            Some(Json::Arr(presets.iter().map(json).collect())),
        ),
    ])
    .to_indented()
}

fn is_absolute_url(url: &str) -> bool {
    let Some((scheme, rest)) = url.trim().split_once(':') else {
        return false;
    };
    let named = scheme.starts_with(|c: char| c.is_ascii_alphabetic())
        && scheme
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "+-.".contains(c));
    let web = ["http", "https", "ftp"]
        .iter()
        .any(|s| s.eq_ignore_ascii_case(scheme));
    let filled = if web {
        rest.strip_prefix("//")
            .is_some_and(|h| h.starts_with(|c| !"/?#:".contains(c)))
    } else {
        !rest.is_empty()
    };
    named && filled
}

pub fn parse(text: &str) -> Result<Vec<PresetProfile>, PresetError> {
    let root = fields::document(text)?;
    if handbrake::looks_like(&root) {
        return Err(PresetError::new(
            PresetFileError::HandBrakeFile,
            "PresetList",
        ));
    }
    let items = root_items(&root)?;
    match root.get("kind") {
        Some(Json::Str(kind)) if kind != FILE_KIND => {
            return Err(PresetError::new(PresetFileError::NotPresetFile, kind));
        }
        _ => {}
    }
    fields::check_schema(&root)?;
    items
        .iter()
        .enumerate()
        .map(|(i, item)| {
            let mut profile = PresetProfile::default();
            read_item(item, i, |f| profile.set(f))?;
            profile.validate(i)?;
            Ok(profile)
        })
        .collect()
}

pub fn serialize(profiles: &[PresetProfile]) -> String {
    kind_text(FILE_KIND, profiles, PresetProfile::json)
}

fn items_of_kind<T>(
    text: &str,
    kind: &str,
    read: impl Fn(&Json, usize) -> Result<T, PresetError>,
) -> Result<Vec<T>, PresetError> {
    let root = fields::document(text)?;
    let items = root_items(&root)?;
    if root.get("kind").and_then(Json::as_str) != Some(kind) {
        return Err(PresetError::new(PresetFileError::NotPresetFile, "kind"));
    }
    fields::check_schema(&root)?;
    items
        .iter()
        .enumerate()
        .map(|(i, item)| read(item, i))
        .collect()
}

fn replaced<T>(mut list: Vec<T>, item: T, id: impl Fn(&T) -> &str) -> Vec<T> {
    let key = id(&item).to_lowercase();
    list.retain(|p| id(p).to_lowercase() != key);
    list.push(item);
    list
}

#[allow(clippy::expect_used)]
static BUILT_IN: LazyLock<Vec<PresetProfile>> = LazyLock::new(|| {
    parse(include_str!("platformlar.json")).expect("gömülü ön ayar dosyası testte doğrulanır")
});

pub fn built_in() -> &'static [PresetProfile] {
    &BUILT_IN
}

pub fn find<'a>(profiles: &'a [PresetProfile], id: &str) -> Option<&'a PresetProfile> {
    profiles
        .iter()
        .find(|p| p.id.to_lowercase() == id.to_lowercase())
}

fn reject_reserved(id: &str) -> Result<(), PresetError> {
    match find(built_in(), id) {
        Some(_) => Err(PresetError::new(PresetFileError::ReservedId, id)),
        None => Ok(()),
    }
}

pub fn import(text: &str) -> Result<Vec<PresetProfile>, PresetError> {
    let mut profiles = parse(text)?;
    for profile in &mut profiles {
        reject_reserved(&profile.id)?;
        profile.kind = PresetKind::User;
        profile.chip = None;
    }
    Ok(profiles)
}

pub fn save(
    existing: Vec<PresetProfile>,
    profile: PresetProfile,
) -> Result<Vec<PresetProfile>, PresetError> {
    reject_reserved(&profile.id)?;
    profile.validate(0)?;
    let stored = PresetProfile {
        kind: PresetKind::User,
        chip: None,
        ..profile
    };
    Ok(replaced(existing, stored, |p| &p.id))
}

pub fn delivered_container(container: Option<OutputContainer>) -> Option<OutputContainer> {
    container.filter(|c| *c != OutputContainer::WebM)
}

pub fn delivered_extension(container: Option<OutputContainer>) -> Option<&'static str> {
    delivered_container(container).map(extension_of)
}
