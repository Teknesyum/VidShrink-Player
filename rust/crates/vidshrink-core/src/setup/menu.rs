use std::io;

use super::identity::COMPACT;
use super::labels::Labels;
use super::lists::{ENQUEUE_FLAG, MEDIA, SHRINK_FLAG, SHRINK_TARGETS, open_menu};
use super::registry::{Registry, Value};
use super::roots::ClassesRoot;

pub const OPEN: &str = COMPACT;
pub const SHRINK: &str = "VidShrinkPlayerKucult";
pub const ENQUEUE: &str = "VidShrinkPlayerSirayaEkle";
const MENUS: &[&str] = &[OPEN, SHRINK, ENQUEUE];
const OPEN_CLSID: &str = "7B8B4A16-E3F5-4C4A-A8D2-26B2F895BE58";
const SHRINK_CLSID: &str = "565576F4-81A6-4FE2-B3E2-02E8072B334A";
const ITEM_TYPES: &str = "__ITEM_TYPES__";

fn associations(root: &ClassesRoot) -> String {
    format!("{}\\SystemFileAssociations", root.path())
}

fn shell_labels(labels: &Labels) -> Vec<(&'static str, &str)> {
    let mut all = vec![
        ("open", labels.open.as_str()),
        ("enqueue", labels.enqueue.as_str()),
        ("shrink", labels.shrink.as_str()),
    ];
    all.extend(
        SHRINK_TARGETS
            .iter()
            .zip(&labels.targets)
            .map(|(target, label)| (target.label_name, label.as_str())),
    );
    all
}

pub fn write(
    registry: &dyn Registry,
    root: &ClassesRoot,
    executable: &str,
    labels: &Labels,
) -> io::Result<usize> {
    remove(registry, root)?;
    let label_key = root.shell_labels();
    for (name, label) in shell_labels(labels) {
        registry.set(&label_key, name, &Value::text(label))?;
    }
    let associations = associations(root);
    let verb = |key: &str, label: &str, icon: bool| -> io::Result<()> {
        registry.set(key, "MUIVerb", &Value::text(label))?;
        if icon {
            registry.set(key, "Icon", &Value::text(executable))?;
        }
        registry.set(key, "MultiSelectModel", &Value::text("Player"))
    };
    let command =
        |key: &str, line: String| registry.set(&format!("{key}\\command"), "", &Value::text(line));
    for extension in open_menu() {
        let shell = format!("{associations}\\.{extension}\\shell");
        let open = format!("{shell}\\{OPEN}");
        verb(&open, &labels.open, true)?;
        command(&open, format!("\"{executable}\" \"%1\""))?;
        let enqueue = format!("{shell}\\{ENQUEUE}");
        verb(&enqueue, &labels.enqueue, true)?;
        command(&enqueue, format!("\"{executable}\" \"%1\" {ENQUEUE_FLAG}"))?;
    }
    let mut written = 0;
    for extension in MEDIA {
        let shrink = format!("{associations}\\.{extension}\\shell\\{SHRINK}");
        verb(&shrink, &labels.shrink, true)?;
        registry.set(&shrink, "SubCommands", &Value::text(""))?;
        for (target, label) in SHRINK_TARGETS.iter().zip(&labels.targets) {
            let entry = format!("{shrink}\\shell\\{}", target.key);
            verb(&entry, label, false)?;
            let megabytes = target.megabytes;
            command(
                &entry,
                format!("\"{executable}\" {SHRINK_FLAG} {megabytes} \"%1\""),
            )?;
            written += 1;
        }
    }
    Ok(written)
}

pub fn remove(registry: &dyn Registry, root: &ClassesRoot) -> io::Result<usize> {
    registry.delete_tree(&root.shell_labels())?;
    let associations = associations(root);
    let mut removed = 0;
    for name in registry.subkeys(&associations) {
        let association = format!("{associations}\\{name}");
        let shell = format!("{association}\\shell");
        let mut touched = false;
        for menu in MENUS {
            let key = format!("{shell}\\{menu}");
            if registry.exists(&key) {
                registry.delete_tree(&key)?;
                touched = true;
            }
        }
        removed += usize::from(touched);
        if registry.delete_if_empty(&shell)? {
            registry.delete_if_empty(&association)?;
        }
    }
    Ok(removed)
}

pub fn package_manifest(template: &str) -> String {
    let verbs: Vec<String> = MEDIA
        .iter()
        .map(|e| {
            format!(
                "            <desktop5:ItemType Type=\".{e}\"><desktop5:Verb Id=\"{OPEN}{e}\" Clsid=\"{OPEN_CLSID}\" /><desktop5:Verb Id=\"{SHRINK}{e}\" Clsid=\"{SHRINK_CLSID}\" /></desktop5:ItemType>"
            )
        })
        .collect();
    template.replace(ITEM_TYPES, &verbs.join("\r\n"))
}
