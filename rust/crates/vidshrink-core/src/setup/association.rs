use std::io;

use super::identity::{APP, LAUNCHER, NAME, PROG_ID, VENDOR_KEY, VENDOR_PATH};
use super::lists::{DEFAULT_APP, MEDIA};
use super::paths::{command_executable, installed_launcher, open_target};
use super::registry::{Registry, Value};
use super::roots::ClassesRoot;

fn capabilities(root: &ClassesRoot) -> String {
    format!("{}\\{VENDOR_PATH}\\Capabilities", root.software())
}

fn registered(root: &ClassesRoot) -> String {
    format!("{}\\RegisteredApplications", root.software())
}

pub fn write(
    registry: &dyn Registry,
    root: &ClassesRoot,
    executable: &str,
    file_exists: &dyn Fn(&str) -> bool,
) -> io::Result<usize> {
    remove_stale_application(registry, root, file_exists)?;
    let classes = root.path();
    let set = |key: &str, name: &str, value: &str| registry.set(key, name, &Value::text(value));
    let command = format!("\"{}\" \"%1\"", open_target(executable));
    let prog_id = format!("{classes}\\{PROG_ID}");
    set(&prog_id, "", NAME)?;
    set(&prog_id, "FriendlyTypeName", NAME)?;
    set(
        &format!("{prog_id}\\DefaultIcon"),
        "",
        &format!("{executable},0"),
    )?;
    set(&format!("{prog_id}\\shell\\open\\command"), "", &command)?;
    let application = format!("{classes}\\Applications\\{LAUNCHER}");
    set(&application, "FriendlyAppName", NAME)?;
    set(
        &format!("{application}\\shell\\open\\command"),
        "",
        &command,
    )?;
    for extension in MEDIA {
        let types = format!("{application}\\SupportedTypes");
        set(&types, &format!(".{extension}"), "")?;
    }
    for extension in MEDIA {
        let list = format!("{classes}\\.{extension}\\OpenWithProgids");
        registry.set(&list, PROG_ID, &Value::Empty)?;
    }
    let capabilities = capabilities(root);
    set(&capabilities, "ApplicationName", NAME)?;
    set(&capabilities, "ApplicationDescription", NAME)?;
    let defaults = format!("{capabilities}\\FileAssociations");
    registry.delete_tree(&defaults)?;
    for extension in DEFAULT_APP {
        set(&defaults, &format!(".{extension}"), PROG_ID)?;
    }
    set(&registered(root), NAME, &capabilities)?;
    Ok(MEDIA.len())
}

pub fn remove(registry: &dyn Registry, root: &ClassesRoot) -> io::Result<usize> {
    let classes = root.path();
    let mut removed = 0;
    for extension in MEDIA {
        let list = format!("{classes}\\.{extension}\\OpenWithProgids");
        if !registry.exists(&list) {
            continue;
        }
        if registry.get(&list, PROG_ID).is_some() {
            registry.delete_value(&list, PROG_ID)?;
            removed += 1;
        }
        registry.delete_if_empty(&list)?;
        registry.delete_if_empty(&format!("{classes}\\.{extension}"))?;
    }
    registry.delete_tree(&format!("{classes}\\{PROG_ID}"))?;
    registry.delete_tree(&format!("{classes}\\Applications\\{LAUNCHER}"))?;
    registry.delete_if_empty(&format!("{classes}\\Applications"))?;
    let software = root.software();
    registry.delete_tree(&capabilities(root))?;
    registry.delete_if_empty(&format!("{software}\\{VENDOR_PATH}"))?;
    registry.delete_if_empty(&format!("{software}\\{VENDOR_KEY}"))?;
    let registered = registered(root);
    if registry.get(&registered, NAME).is_some() {
        registry.delete_value(&registered, NAME)?;
    }
    if !root.is_default() {
        registry.delete_if_empty(&registered)?;
    }
    Ok(removed)
}

pub fn remove_stale_application(
    registry: &dyn Registry,
    root: &ClassesRoot,
    file_exists: &dyn Fn(&str) -> bool,
) -> io::Result<bool> {
    let applications = format!("{}\\Applications", root.path());
    let stale = format!("{applications}\\{APP}");
    if !registry.exists(&stale) {
        return Ok(false);
    }
    let live = registry
        .get(&format!("{stale}\\shell\\open\\command"), "")
        .as_ref()
        .and_then(Value::as_text)
        .and_then(command_executable)
        .and_then(installed_launcher)
        .is_some_and(|launcher| file_exists(&launcher));
    if live {
        return Ok(false);
    }
    registry.delete_tree(&stale)?;
    registry.delete_if_empty(&applications)?;
    Ok(true)
}
