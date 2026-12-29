use std::env;
use std::ffi::{OsStr, OsString};
use std::io;
use std::path::{Path, PathBuf};
use std::process::{Child, Command};

use crate::gate::FolderGate;
use crate::handover::has_pending_copy;
use crate::install::Install;
use crate::swap;

pub const LAUNCHER_EXECUTABLE: &str = "VidShrinkPlayer.exe";
pub const APP_EXECUTABLE: &str = "VidShrinkPlayer.App.exe";
pub const LAUNCHED_VARIABLE: &str = "VIDSHRINK_BASLATICIDAN";
pub const COMMIT_ARGUMENT: &str = "--commit-launcher";
pub const UPDATE_NOW_ARGUMENT: &str = "--update-now";
pub const INSTALL_ON_EXIT_ARGUMENT: &str = "--install-on-exit";
pub const MAINTENANCE_ARGUMENT: &str = "--bakim";

pub fn has_pending(app: &Path) -> bool {
    swap::has_pending(app) || has_pending_copy(app)
}

pub fn tools_folder(base: &Path) -> PathBuf {
    base.join("tools").join("ffmpeg")
}

pub fn start_app(install: &Install, arguments: &[OsString]) -> io::Result<Child> {
    let mut path = tools_folder(&install.base).into_os_string();
    path.push(";");
    path.push(env::var_os("PATH").unwrap_or_default());
    Command::new(install.app.join(APP_EXECUTABLE))
        .current_dir(&install.app)
        .env("PATH", path)
        .env(LAUNCHED_VARIABLE, "1")
        .args(arguments)
        .spawn()
}

pub fn hand_over(app: &Path, arguments: &[OsString]) -> io::Result<bool> {
    if env::var_os(LAUNCHED_VARIABLE).is_some_and(|v| v != OsStr::new("")) {
        return Ok(false);
    }
    let Some(base) = app.parent() else {
        return Ok(false);
    };
    let launcher = base.join(LAUNCHER_EXECUTABLE);
    if !launcher.is_file() || !(has_pending(app) || FolderGate::is_held(app)?) {
        return Ok(false);
    }
    Command::new(launcher)
        .current_dir(base)
        .args(arguments)
        .spawn()?;
    Ok(true)
}
