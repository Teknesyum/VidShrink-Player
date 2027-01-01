use std::path::{Path, PathBuf};

use crate::text::{number, pick};
use vidshrink_core::engine::plan::CodecPreference;
use vidshrink_core::engine::presets::{
    self, NoteOutcome, PresetFileError, PresetKind, PresetProfile, Translation,
};
use vidshrink_ffmpeg::preset_files::{self, PresetStoreError};

use crate::Request;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ProfilesRequest {
    pub export: Option<PathBuf>,
    pub ids: Vec<String>,
}

pub fn parse(args: &[String]) -> Result<ProfilesRequest, String> {
    let mut request = ProfilesRequest::default();
    let mut args = args.iter();
    while let Some(arg) = args.next() {
        let mut value = || {
            args.next()
                .ok_or_else(|| say!("{arg} bir değer bekliyor", "{arg} needs a value"))
        };
        match arg.as_str() {
            "--disa-aktar" | "--export" => request.export = Some(value()?.into()),
            "--profil" | "--profile" => request.ids.push(value()?.trim().to_owned()),
            other => {
                return Err(say!(
                    "bilinmeyen seçenek: {other}",
                    "unknown option: {other}"
                ));
            }
        }
    }
    if request.export.is_none() && !request.ids.is_empty() {
        return Err(pick(
            "profiller ile --profil, --disa-aktar DOSYA ister.",
            "presets with --profile needs --export FILE.",
        )
        .into());
    }
    Ok(request)
}

fn built_in_name(id: &str) -> Option<&'static str> {
    Some(match id {
        "archive" => pick("Arşiv", "Archive"),
        "size-8" => "8 MB",
        "whatsapp-chat" => pick("WhatsApp sohbet", "WhatsApp chat"),
        "size-25" => "25 MB",
        "size-100" => "100 MB",
        "share-uguu" => pick("Uguu bağlantısı", "Uguu link"),
        "whatsapp-web" => "WhatsApp Web",
        "half" => pick("Yarı boyut", "Half size"),
        "discord-free" => "Discord",
        "discord-nitro-basic" => "Discord Nitro Basic",
        "discord-nitro" => "Discord Nitro",
        "telegram" => "Telegram",
        "email-gmail" => "Gmail",
        "email-outlook" => "Outlook",
        "device-chromecast-gen1-2" => pick(
            "Chromecast 1. ve 2. nesil",
            "Chromecast 1st and 2nd generation",
        ),
        "device-chromecast-gen3" => pick("Chromecast 3. nesil", "Chromecast 3rd generation"),
        "device-nest-hub" => "Nest Hub",
        "device-apple-tv-hd" => "Apple TV HD",
        _ => return None,
    })
}

pub fn display_name(profile: &PresetProfile) -> &str {
    profile
        .name
        .as_deref()
        .or_else(|| built_in_name(&profile.id))
        .unwrap_or(&profile.id)
}

pub fn listing(user: &[PresetProfile]) -> String {
    let all: Vec<&PresetProfile> = presets::built_in().iter().chain(user).collect();
    let mut text = String::new();
    for (kind, title) in [
        (PresetKind::General, pick("Genel", "General")),
        (PresetKind::Platform, "Platform"),
        (PresetKind::Device, pick("Cihaz", "Device")),
        (
            PresetKind::User,
            pick("Kendi profilleriniz", "Your own profiles"),
        ),
    ] {
        let group: Vec<_> = all.iter().filter(|p| p.kind == kind).collect();
        if group.is_empty() {
            continue;
        }
        text += &format!("{title}\n");
        for profile in group {
            let size = profile
                .target_mb
                .map_or(pick("hedef boyut yok", "no target size").into(), |mb| {
                    format!("{} MB", number(mb, "0.##"))
                });
            let edge = profile.max_short_edge.map_or(String::new(), |n| {
                say!(", kısa kenar en çok {n} px", ", short edge at most {n} px")
            });
            let name = display_name(profile);
            let name = if name == size {
                String::new()
            } else {
                format!("{name}, ")
            };
            text += &format!("  {:<26}{name}{size}{edge}\n", profile.id);
        }
        text.push('\n');
    }
    text + pick(
        "Kullanımı: vidshrink kucult video.mp4 --profil <kimlik>\n",
        "Usage: vidshrink shrink video.mp4 --profile <id>\n",
    )
}

pub fn select_export(user: &[PresetProfile], ids: &[String]) -> Result<Vec<PresetProfile>, String> {
    if ids.is_empty() {
        return if user.is_empty() {
            Err(pick(
                "Dışa aktarılacak kendi profiliniz yok.",
                "You have no profile of your own to export.",
            )
            .into())
        } else {
            Ok(user.to_vec())
        };
    }
    ids.iter()
        .map(|id| {
            by_id_or_name(user, id).cloned().ok_or_else(|| {
                if presets::find(presets::built_in(), id).is_some() {
                    say!(
                        "{id} yerleşik bir profil; her kurulumda var, dışa aktarılmaz.",
                        "{id} is a built-in profile; every install has it, it is not exported."
                    )
                } else {
                    unknown(id)
                }
            })
        })
        .collect()
}

fn unknown(id: &str) -> String {
    say!(
        "bilinmeyen profil: {id}. Kütüphaneyi görmek için: vidshrink profiller",
        "unknown profile: {id}. To see the library: vidshrink presets"
    )
}

fn by_id_or_name<'a>(profiles: &'a [PresetProfile], id: &str) -> Option<&'a PresetProfile> {
    presets::find(profiles, id).or_else(|| {
        profiles.iter().find(|p| {
            p.name
                .as_ref()
                .is_some_and(|n| n.to_lowercase() == id.to_lowercase())
        })
    })
}

pub fn store_message(error: &PresetStoreError) -> String {
    match error {
        PresetStoreError::Io(error) => error.to_string(),
        PresetStoreError::Preset(error) => match error.error {
            PresetFileError::NotJson => pick("JSON değil", "is not JSON"),
            PresetFileError::SchemaTooNew => pick(
                "daha yeni bir VidShrink yazmış",
                "was written by a newer VidShrink",
            ),
            PresetFileError::NotPresetFile
            | PresetFileError::HandBrakeFile
            | PresetFileError::NoHandBrakePreset => pick(
                "içinde VidShrink ya da HandBrake ön ayarı yok",
                "holds no VidShrink or HandBrake preset",
            ),
            _ => pick("geçersiz bir değer taşıyor", "holds an invalid value"),
        }
        .into(),
    }
}

fn note_lines(translation: &Translation) -> Vec<String> {
    let fields = |outcome| {
        translation
            .notes
            .iter()
            .filter(|n| n.outcome == outcome)
            .map(|n| n.field.as_str())
            .collect::<Vec<_>>()
    };
    let (carried, near, dropped) = (
        fields(NoteOutcome::Carried),
        fields(NoteOutcome::Approximated),
        fields(NoteOutcome::Dropped),
    );
    let mut lines = vec![say!(
        "HandBrake ön ayarı {}: {} alan aktarıldı, {} yaklaşık, {} düştü.",
        "HandBrake preset {}: {} fields carried over, {} approximate, {} dropped.",
        translation.preset_name,
        carried.len(),
        near.len(),
        dropped.len()
    )];
    if !near.is_empty() {
        lines.push(say!("  Yaklaşık: {}", "  Approximate: {}", near.join(", ")));
    }
    if !dropped.is_empty() {
        lines.push(say!("  Düşen: {}", "  Dropped: {}", dropped.join(", ")));
    }
    lines
}

fn read_file(path: &Path) -> Result<Vec<(PresetProfile, Vec<String>)>, String> {
    let failed = |error: PresetStoreError| {
        say!(
            "ön ayar dosyası okunamadı {}: {}.",
            "the preset file could not be read {}: {}.",
            path.display(),
            store_message(&error)
        )
    };
    match preset_files::import(path) {
        Ok(list) => Ok(list.into_iter().map(|p| (p, Vec::new())).collect()),
        Err(PresetStoreError::Preset(error)) if error.error == PresetFileError::HandBrakeFile => {
            Ok(preset_files::translate(path)
                .map_err(failed)?
                .into_iter()
                .map(|t| {
                    let lines = note_lines(&t);
                    (t.profile, lines)
                })
                .collect())
        }
        Err(error) => Err(failed(error)),
    }
}

#[derive(Debug, Clone, Default)]
pub struct Resolved {
    pub profile: Option<PresetProfile>,
    pub notes: Vec<String>,
}

pub fn resolve(request: &Request, folder: Option<&Path>) -> Result<Resolved, String> {
    let from_file = match &request.preset_file {
        Some(path) => read_file(path)?,
        None => Vec::new(),
    };
    let found = match &request.profile {
        None if from_file.len() > 1 => {
            let ids: Vec<_> = from_file.iter().map(|(p, _)| p.id.as_str()).collect();
            return Err(say!(
                "ön ayar dosyasında birden çok profil var; --profil ile birini seçin: {}",
                "the preset file holds more than one profile; pick one with --profile: {}",
                ids.join(", ")
            ));
        }
        None => from_file.into_iter().next(),
        Some(id) => {
            let list: Vec<_> = from_file.iter().map(|(p, _)| p.clone()).collect();
            if let Some(hit) = by_id_or_name(&list, id) {
                from_file.into_iter().find(|(p, _)| p.id == hit.id)
            } else if let Some(hit) = presets::find(presets::built_in(), id) {
                Some((hit.clone(), Vec::new()))
            } else {
                let user = folder
                    .map(preset_files::load_user)
                    .transpose()
                    .map_err(|e| {
                        say!(
                            "kendi profilleriniz okunamadı: {}",
                            "your own profiles could not be read: {}",
                            store_message(&e)
                        )
                    })?
                    .unwrap_or_default();
                let hit = by_id_or_name(&user, id).ok_or_else(|| unknown(id))?;
                Some((hit.clone(), Vec::new()))
            }
        }
    };
    let Some((profile, notes)) = found else {
        return if request.preset_file.is_some() {
            Err(pick(
                "ön ayar dosyasında profil yok",
                "the preset file holds no profile",
            )
            .into())
        } else {
            Ok(Resolved::default())
        };
    };
    if request.target_mb.is_none()
        && request.tuning.quality.is_none()
        && profile.target_mb.is_none()
    {
        return Err(say!(
            "{} profilinde hedef boyut yok; --hedef ya da --kalite verin.",
            "profile {} has no target size; give --target or --quality.",
            profile.id
        ));
    }
    Ok(Resolved {
        profile: Some(profile),
        notes,
    })
}

impl Request {
    pub fn plan_options_with(
        &self,
        profile: Option<&PresetProfile>,
    ) -> vidshrink_core::engine::options::PlanOptions {
        let mut options = self.plan_options();
        let Some(profile) = profile else {
            return options;
        };
        let base = profile.plan_options(options.target_mb);
        if self.target_mb.is_none() {
            options.target_mb = base.target_mb;
        }
        options.intent = base.intent;
        options.fill_policy = base.fill_policy;
        options.fixed_resolution = base.fixed_resolution;
        options.locked_audio_kbps = base.locked_audio_kbps;
        options.drop_metadata |= base.drop_metadata;
        if options.codec == CodecPreference::Auto && options.locked_codec.is_none() {
            options.codec = base.codec;
            options.locked_codec = base.locked_codec;
        }
        options.delivered_container = options
            .delivered_container
            .or_else(|| presets::delivered_container(profile.container));
        options
    }
}
