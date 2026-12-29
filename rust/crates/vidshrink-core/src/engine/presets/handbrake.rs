use super::{PresetError, PresetFileError, PresetProfile, fields};
use crate::engine::options::FillPolicy;
use crate::engine::plan::CodecPreference;
use crate::engine::streams::OutputContainer;
use crate::json::Json;
use crate::sayi::genel;

const VP9: &str = "libvpx-vp9";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NoteOutcome {
    Carried,
    Approximated,
    Dropped,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NoteReason {
    None,
    SizeFromName,
    EngineDecides,
    UnsupportedCodec,
    Structural,
    NoEquivalent,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FieldNote {
    pub field: String,
    pub outcome: NoteOutcome,
    pub reason: NoteReason,
    pub value: Option<String>,
}

impl FieldNote {
    pub fn locale_key(&self) -> String {
        let outcome = match self.outcome {
            NoteOutcome::Carried => "carried",
            NoteOutcome::Approximated if self.reason == NoteReason::NoEquivalent => {
                return "main.preset.handbrake.approximated.none".to_owned();
            }
            NoteOutcome::Approximated => "approximated",
            NoteOutcome::Dropped => "dropped",
        };
        let reason = match self.reason {
            NoteReason::None => "none",
            NoteReason::SizeFromName => "size-from-name",
            NoteReason::EngineDecides => "engine-decides",
            NoteReason::UnsupportedCodec => "unsupported-codec",
            NoteReason::Structural => "structural",
            NoteReason::NoEquivalent => "no-equivalent",
        };
        format!("main.preset.handbrake.{outcome}.{reason}")
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Translation {
    pub preset_name: String,
    pub profile: PresetProfile,
    pub notes: Vec<FieldNote>,
}

pub fn looks_like(root: &Json) -> bool {
    let named = |v: &Json| v.get("PresetName").is_some();
    named(root)
        || root.get("PresetList").is_some()
        || root.items().is_some_and(|items| items.iter().any(named))
}

pub fn translate(text: &str) -> Result<Vec<Translation>, PresetError> {
    let root = fields::document(text)?;
    let mut found = Vec::new();
    collect(root.get("PresetList").unwrap_or(&root), &mut found);
    if found.is_empty() {
        return Err(PresetError::new(
            PresetFileError::NoHandBrakePreset,
            "PresetName",
        ));
    }
    Ok(found
        .into_iter()
        .map(|(name, preset)| translate_one(name, preset))
        .collect())
}

fn collect<'a>(element: &'a Json, sink: &mut Vec<(&'a str, &'a Json)>) {
    if let Some(items) = element.items() {
        items.iter().for_each(|item| collect(item, sink));
        return;
    }
    if let Some(children) = element.get("ChildrenArray").filter(|c| c.items().is_some()) {
        collect(children, sink);
    }
    let folder = element.get("Folder").and_then(Json::as_bool) == Some(true);
    if let Some(name) = element.get("PresetName").and_then(Json::as_str)
        && !folder
    {
        sink.push((name, element));
    }
}

fn raw_text(value: &Json) -> Option<String> {
    match value {
        Json::Obj(_) | Json::Arr(_) => None,
        Json::Null => Some(String::new()),
        Json::Bool(true) => Some("True".to_owned()),
        Json::Bool(false) => Some("False".to_owned()),
        Json::Num(raw) | Json::Str(raw) => Some(raw.clone()),
    }
}

fn size_in_name(name: &str) -> Option<f64> {
    let digits = |s: &str| s.bytes().take_while(u8::is_ascii_digit).count();
    let followed = |s: &str| {
        s.trim_start()
            .strip_prefix("MB")
            .is_some_and(|t| !t.starts_with(|c: char| c.is_alphanumeric() || c == '_'))
    };
    (0..name.len())
        .filter(|i| name.as_bytes()[*i].is_ascii_digit())
        .find_map(|start| {
            let rest = &name[start..];
            let whole = digits(rest);
            let fraction = rest[whole..].strip_prefix('.').map_or(0, digits);
            let end = if fraction > 0 {
                whole + 1 + fraction
            } else {
                whole
            };
            followed(&rest[end..]).then(|| rest[..end].parse().ok())
        })
        .flatten()
        .filter(|mb| *mb > 0.0)
}

fn slug(name: &str) -> String {
    let mut out = String::new();
    for c in name.chars() {
        let mut lower = c.to_lowercase();
        let c = match (lower.next(), lower.next()) {
            (Some(single), None) => single,
            _ => c,
        };
        if c.is_ascii_alphanumeric() {
            out.push(c);
        } else if !out.is_empty() && !out.ends_with('-') {
            out.push('-');
        }
    }
    out.trim_end_matches('-').to_owned()
}

fn encoder_family(encoder: &str) -> Option<CodecPreference> {
    if encoder.contains("264") {
        Some(CodecPreference::Compatible)
    } else if encoder.contains("265") || encoder.contains("hevc") {
        Some(CodecPreference::Auto)
    } else if encoder.contains("av1") {
        Some(CodecPreference::MaxCompression)
    } else {
        None
    }
}

fn container_of(format: &str) -> Option<OutputContainer> {
    let format = format.to_lowercase();
    match format.strip_prefix("av_").unwrap_or(&format) {
        "mp4" => Some(OutputContainer::Mp4),
        "mkv" => Some(OutputContainer::Mkv),
        "webm" => Some(OutputContainer::WebM),
        "mov" => Some(OutputContainer::Mov),
        _ => None,
    }
}

fn translate_one(name: &str, preset: &Json) -> Translation {
    use NoteOutcome::{Approximated, Carried, Dropped};

    let mut notes: Vec<FieldNote> = Vec::new();
    let mut note = |field: &str, outcome, reason, value: Option<String>| {
        notes.push(FieldNote {
            field: field.to_owned(),
            outcome,
            reason,
            value,
        });
    };
    let target_mb = size_in_name(name);
    let mut codec = CodecPreference::Auto;
    let mut encoder_named = false;
    let mut locked_codec = None;
    let mut container = None;
    let mut audio_kbps = None;
    let mut quality_mode = false;

    let members = preset.members().unwrap_or_default();
    for (i, (field, value)) in members.iter().enumerate() {
        if members[..i].iter().any(|(k, _)| k == field) {
            continue;
        }
        let raw = raw_text(value);
        match field.as_str() {
            "PresetName" => {
                note(field, Carried, NoteReason::None, raw);
                if let Some(mb) = target_mb {
                    note(
                        "PresetName:MB",
                        Approximated,
                        NoteReason::SizeFromName,
                        Some(genel(mb)),
                    );
                }
            }
            "VideoEncoder" => {
                let encoder = raw.as_deref().unwrap_or_default().to_lowercase();
                if encoder.contains("vp9") {
                    locked_codec = Some(VP9.to_owned());
                    encoder_named = true;
                    let outcome = if encoder == "vp9" {
                        Carried
                    } else {
                        Approximated
                    };
                    note(field, outcome, NoteReason::None, raw);
                } else if let Some(family) = encoder_family(&encoder) {
                    codec = family;
                    encoder_named = true;
                    note(field, Approximated, NoteReason::None, raw);
                } else {
                    note(field, Dropped, NoteReason::UnsupportedCodec, raw);
                }
            }
            "PictureWidth" | "PictureHeight" => {}
            "FileFormat" => {
                container = raw.as_deref().and_then(container_of);
                match container {
                    Some(_) => note(field, Carried, NoteReason::None, raw),
                    None => note(field, Dropped, NoteReason::NoEquivalent, raw),
                }
            }
            "AudioList" => {
                audio_kbps = value
                    .items()
                    .and_then(|items| items.first()?.get("AudioBitrate")?.as_i32())
                    .filter(|k| *k > 0);
                match audio_kbps {
                    Some(kbps) => note(
                        field,
                        Approximated,
                        NoteReason::None,
                        Some(kbps.to_string()),
                    ),
                    None => note(field, Dropped, NoteReason::NoEquivalent, None),
                }
            }
            "VideoQualityType" => {
                quality_mode = value.as_i32() == Some(2);
                note(field, Approximated, NoteReason::None, raw);
            }
            "VideoAvgBitrate"
            | "VideoQualitySlider"
            | "VideoMultiPass"
            | "VideoTurboMultiPass"
            | "VideoPreset"
            | "VideoFramerate"
            | "VideoFramerateMode" => note(field, Dropped, NoteReason::EngineDecides, raw),
            "ChildrenArray" | "Default" | "Folder" | "FolderOpen" | "Type" => {
                note(field, Dropped, NoteReason::Structural, raw);
            }
            _ => note(field, Dropped, NoteReason::NoEquivalent, raw),
        }
    }

    let edge = |field| preset.get(field).map(Json::as_i32);
    let (width, height) = (edge("PictureWidth"), edge("PictureHeight"));
    let max_short_edge = match (width.flatten(), height.flatten()) {
        (Some(w), Some(h)) if w > 0 && h > 0 => Some(w.min(h) - w.min(h) % 2),
        _ => None,
    };
    let (outcome, reason) = match max_short_edge {
        Some(_) => (Carried, NoteReason::None),
        None => (Dropped, NoteReason::NoEquivalent),
    };
    for (field, value) in [("PictureWidth", width), ("PictureHeight", height)] {
        if let Some(value) = value {
            note(field, outcome, reason, value.map(|n| n.to_string()));
        }
    }

    if container == Some(OutputContainer::WebM) && locked_codec.is_none() {
        if !encoder_named {
            locked_codec = Some(VP9.to_owned());
        } else if let Some(format) = notes.iter_mut().find(|n| n.field == "FileFormat") {
            format.outcome = Approximated;
            format.reason = NoteReason::NoEquivalent;
        }
    }

    let size_capped = target_mb.is_some() && !quality_mode;
    Translation {
        preset_name: name.to_owned(),
        profile: PresetProfile {
            id: format!("hb-{}", slug(name)),
            name: Some(name.to_owned()),
            target_mb: target_mb.filter(|_| size_capped),
            size_capped,
            codec,
            fill: if size_capped {
                FillPolicy::FillTarget
            } else {
                FillPolicy::QualityCeiling
            },
            max_short_edge,
            audio_kbps,
            container,
            locked_codec,
            ..PresetProfile::default()
        },
        notes,
    }
}
