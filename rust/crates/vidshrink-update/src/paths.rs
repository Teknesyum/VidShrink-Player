use std::env;
use std::ffi::OsString;
use std::path::{Path, PathBuf};

use vidshrink_core::update::{health, settings};

pub const FOLDER_NAME: &str = "VidShrink Player";
pub const PORTABLE_MARKER: &str = "VidShrink.portable";
pub const PORTABLE_FOLDER: &str = "data";
pub const SETTINGS_PATH_VARIABLE: &str = "VIDSHRINK_SETTINGS_PATH";

pub fn is_portable(app_folder: &Path) -> bool {
    app_folder.join(PORTABLE_MARKER).is_file()
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Folders {
    pub roaming: PathBuf,
    pub local: PathBuf,
    settings_override: Option<PathBuf>,
}

impl Folders {
    pub fn locate(app_folder: &Path) -> Option<Self> {
        Self::resolve(app_folder, |name| env::var_os(name))
    }

    pub fn resolve(app_folder: &Path, variable: impl Fn(&str) -> Option<OsString>) -> Option<Self> {
        let read = |name: &str| {
            variable(name)
                .filter(|v| !v.to_string_lossy().trim().is_empty())
                .map(PathBuf::from)
        };
        let (roaming, local) = if is_portable(app_folder) {
            let data = app_folder.join(PORTABLE_FOLDER);
            (data.clone(), data)
        } else {
            let (roaming, local) = system_folders(&read)?;
            (roaming.join(FOLDER_NAME), local.join(FOLDER_NAME))
        };
        Some(Self {
            roaming,
            local,
            settings_override: read(SETTINGS_PATH_VARIABLE),
        })
    }

    pub fn settings_file(&self) -> PathBuf {
        self.settings_override
            .clone()
            .unwrap_or_else(|| self.roaming.join(settings::FILE_NAME))
    }

    pub fn health_file(&self) -> PathBuf {
        self.settings_file().with_file_name(health::FILE_NAME)
    }
}

#[cfg(windows)]
fn system_folders(read: &dyn Fn(&str) -> Option<PathBuf>) -> Option<(PathBuf, PathBuf)> {
    Some((read("APPDATA")?, read("LOCALAPPDATA")?))
}

#[cfg(target_os = "macos")]
fn system_folders(read: &dyn Fn(&str) -> Option<PathBuf>) -> Option<(PathBuf, PathBuf)> {
    let support = read("HOME")?.join("Library/Application Support");
    Some((support.clone(), support))
}

#[cfg(all(unix, not(target_os = "macos")))]
fn system_folders(read: &dyn Fn(&str) -> Option<PathBuf>) -> Option<(PathBuf, PathBuf)> {
    let folder = |variable, below: &str| {
        read(variable)
            .filter(|p| p.is_absolute())
            .or_else(|| Some(read("HOME")?.join(below)))
    };
    Some((
        folder("XDG_CONFIG_HOME", ".config")?,
        folder("XDG_DATA_HOME", ".local/share")?,
    ))
}
