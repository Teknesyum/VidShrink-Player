mod draw;
mod paint;
mod window;
mod work;

use std::fs;
use std::path::Path;
use std::sync::Arc;

use vidshrink_core::setup::identity::FOLDER;
use vidshrink_core::setup::panel::LOG_FILE;
use vidshrink_core::setup::{ClassesRoot, Texts, paths};

pub use work::{CreateHost, Snapshot, Work};

use crate::Options;

const REHEARSAL_CLASSES: &str = r"Software\VidShrink-Prova\Classes";

pub fn rehearse(options: Options, scratch: &str) -> Options {
    Options {
        local_app_data: scratch.to_owned(),
        install_root: paths::default_root(scratch),
        classes: ClassesRoot::new(REHEARSAL_CLASSES),
        skip_shortcuts: true,
        no_launch: true,
        shortcut_folder: None,
        register_uninstall: false,
        add_to_path: false,
        remove_settings: false,
        ..options
    }
}

pub fn run(options: Options, rehearsal: bool, texts: Texts, create: Arc<CreateHost>) -> i32 {
    let folder = Path::new(&options.local_app_data).join(FOLDER);
    let _ = fs::create_dir_all(&folder);
    let options = Options {
        no_launch: true,
        ..options
    };
    window::run(options, rehearsal, texts, &folder.join(LOG_FILE), create)
}
