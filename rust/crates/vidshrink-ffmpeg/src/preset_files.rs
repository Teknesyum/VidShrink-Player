use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use vidshrink_core::engine::presets::{
    self, CONVERSION_USER_FILE, ConversionPreset, PresetError, PresetProfile, Translation,
    USER_FILE,
};

#[derive(Debug, thiserror::Error)]
pub enum PresetStoreError {
    #[error(transparent)]
    Io(#[from] io::Error),
    #[error(transparent)]
    Preset(#[from] PresetError),
}

pub fn read_text(path: &Path) -> io::Result<String> {
    let text = fs::read_to_string(path)?;
    Ok(text
        .strip_prefix('\u{feff}')
        .map(str::to_owned)
        .unwrap_or(text))
}

pub fn write_text(path: &Path, text: &str) -> io::Result<()> {
    if let Some(folder) = path.parent() {
        fs::create_dir_all(folder)?;
    }
    let mut temp = path.as_os_str().to_owned();
    temp.push(format!(".{}.tmp", std::process::id()));
    let temp = PathBuf::from(temp);
    fs::write(&temp, text)
        .and_then(|()| fs::rename(&temp, path))
        .inspect_err(|_| {
            let _ = fs::remove_file(&temp);
        })
}

fn load<T>(
    path: &Path,
    parse: impl Fn(&str) -> Result<Vec<T>, PresetError>,
) -> Result<Vec<T>, PresetStoreError> {
    match read_text(path) {
        Ok(text) => Ok(parse(&text)?),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(e) => Err(e.into()),
    }
}

pub fn load_user(folder: &Path) -> Result<Vec<PresetProfile>, PresetStoreError> {
    load(&folder.join(USER_FILE), presets::parse)
}

pub fn save_user(
    folder: &Path,
    profile: PresetProfile,
) -> Result<Vec<PresetProfile>, PresetStoreError> {
    let list = presets::save(load_user(folder)?, profile)?;
    export(&folder.join(USER_FILE), &list)?;
    Ok(list)
}

pub fn export(path: &Path, profiles: &[PresetProfile]) -> io::Result<()> {
    write_text(path, &presets::serialize(profiles))
}

pub fn import(path: &Path) -> Result<Vec<PresetProfile>, PresetStoreError> {
    Ok(presets::import(&read_text(path)?)?)
}

pub fn translate(path: &Path) -> Result<Vec<Translation>, PresetStoreError> {
    Ok(presets::translate(&read_text(path)?)?)
}

pub fn load_conversion(folder: &Path) -> Result<Vec<ConversionPreset>, PresetStoreError> {
    load(
        &folder.join(CONVERSION_USER_FILE),
        presets::parse_conversion,
    )
}

pub fn save_conversion(
    folder: &Path,
    preset: ConversionPreset,
) -> Result<Vec<ConversionPreset>, PresetStoreError> {
    let list = presets::save_conversion(load_conversion(folder)?, preset)?;
    export_conversion(&folder.join(CONVERSION_USER_FILE), &list)?;
    Ok(list)
}

pub fn export_conversion(path: &Path, presets: &[ConversionPreset]) -> io::Result<()> {
    write_text(path, &presets::serialize_conversion(presets))
}
