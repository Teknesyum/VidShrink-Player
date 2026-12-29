use std::path::PathBuf;

use vidshrink_core::setup::{ClassesRoot, Pins};

#[derive(Debug, Clone)]
pub struct Options {
    pub install_root: String,
    pub local_app_data: String,
    pub work_root: PathBuf,
    pub classes: ClassesRoot,
    pub language: String,
    pub skip_shortcuts: bool,
    pub no_launch: bool,
    pub shortcut_folder: Option<PathBuf>,
    pub asset_source: Option<PathBuf>,
    pub tag: Option<String>,
    pub download_ffmpeg: bool,
    pub offline_tools: Option<PathBuf>,
    pub offline_rid: Option<String>,
    pub pins: Option<&'static Pins>,
    pub register_uninstall: bool,
    pub add_to_path: bool,
    pub remove_settings: bool,
    pub settings_folder: Option<PathBuf>,
}
