use std::io;

use super::identity::{FOLDER, NAME, PUBLISHER, ROOT_UNINSTALLER, SETUP};
use super::paths::{file_name, join, same_text};
use super::registry::{Registry, Value};

pub fn setup_copy(local_app_data: &str) -> String {
    join(&join(local_app_data, FOLDER), SETUP)
}

pub fn arguments(root: &str) -> String {
    format!(
        "--uninstall --install-root \"{}\"",
        root.trim_end_matches(['\\', '/'])
    )
}

pub fn command(setup: &str, root: &str) -> String {
    format!("\"{setup}\" {}", arguments(root))
}

pub fn is_root_uninstaller(process: &str) -> bool {
    same_text(file_name(process), ROOT_UNINSTALLER)
}

pub fn write(
    registry: &dyn Registry,
    key: &str,
    setup: &str,
    root: &str,
    launcher: &str,
    version: &str,
) -> io::Result<()> {
    let command = command(setup, root);
    for (name, value) in [
        ("DisplayName", NAME.to_owned()),
        ("DisplayVersion", version.to_owned()),
        ("Publisher", PUBLISHER.to_owned()),
        ("DisplayIcon", format!("{launcher},0")),
        ("InstallLocation", root.to_owned()),
        ("UninstallString", command.clone()),
        ("QuietUninstallString", format!("{command} --silent")),
    ] {
        registry.set(key, name, &Value::Text(value))?;
    }
    registry.set(key, "NoModify", &Value::Number(1))?;
    registry.set(key, "NoRepair", &Value::Number(1))
}

pub fn remove(registry: &dyn Registry, key: &str) -> io::Result<bool> {
    if !registry.exists(key) {
        return Ok(false);
    }
    registry.delete_tree(key).map(|()| true)
}
