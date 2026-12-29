use super::identity::{APP, APP_FOLDER, FOLDER, LAUNCHER};
use crate::metin::upper;

fn separator(c: char) -> bool {
    matches!(c, '\\' | '/')
}

pub fn same_text(a: &str, b: &str) -> bool {
    upper(a) == upper(b)
}

pub fn starts_with(text: &str, prefix: &str) -> bool {
    upper(text).starts_with(&upper(prefix))
}

pub fn file_name(path: &str) -> &str {
    path.rsplit(separator).next().unwrap_or(path)
}

pub fn parent(path: &str) -> Option<&str> {
    let end = path.rfind(separator)?;
    let head = path[..end].trim_end_matches(separator);
    (!head.is_empty()).then_some(head)
}

pub fn join(folder: &str, name: &str) -> String {
    format!("{}\\{name}", folder.trim_end_matches(separator))
}

pub fn normalize(path: &str) -> String {
    let path = path.replace('/', "\\");
    let (prefix, rest) = match path.strip_prefix("\\\\") {
        Some(rest) => ("\\\\", rest),
        None => ("", path.as_str()),
    };
    let floor = if prefix.is_empty() { 1 } else { 2 };
    let mut parts: Vec<&str> = Vec::new();
    for part in rest.split('\\') {
        match part {
            ".." if parts.len() > floor => {
                parts.pop();
            }
            ".." => {}
            _ => match part.trim_end_matches(['.', ' ']) {
                "" => {}
                part => parts.push(part),
            },
        }
    }
    let body = parts.join("\\");
    if prefix.is_empty() && parts.len() == 1 {
        return body + "\\";
    }
    format!("{prefix}{body}")
}

pub fn same(a: &str, b: &str) -> bool {
    !a.is_empty() && !b.is_empty() && same_text(&normalize(a), &normalize(b))
}

pub fn programs(local_app_data: &str) -> String {
    normalize(&join(local_app_data, "Programs"))
}

pub fn default_root(local_app_data: &str) -> String {
    join(&programs(local_app_data), FOLDER)
}

pub fn under_programs(root: &str, local_app_data: &str) -> bool {
    let root = normalize(root);
    starts_with(&root, &(programs(local_app_data) + "\\"))
}

pub fn picked_root(picked: &str, local_app_data: &str) -> Option<String> {
    if picked.trim().is_empty() {
        return None;
    }
    let full = normalize(picked);
    let root = if same_text(file_name(&full), FOLDER) {
        full
    } else {
        join(&full, FOLDER)
    };
    under_programs(&root, local_app_data).then_some(root)
}

pub fn open_target(executable: &str) -> String {
    if !same_text(file_name(executable), LAUNCHER) {
        return executable.to_owned();
    }
    match parent(executable) {
        Some(folder) => join(&join(folder, APP_FOLDER), APP),
        None => format!("{APP_FOLDER}\\{APP}"),
    }
}

pub fn installed_launcher(app: &str) -> Option<String> {
    if !same_text(file_name(app), APP) {
        return None;
    }
    let folder = parent(app)?;
    if !same_text(file_name(folder), APP_FOLDER) {
        return None;
    }
    Some(join(parent(folder)?, LAUNCHER))
}

pub fn command_executable(command: &str) -> Option<&str> {
    let text = command.trim_start();
    if text.is_empty() {
        return None;
    }
    match text.strip_prefix('"') {
        Some(rest) => rest
            .find('"')
            .filter(|end| *end > 0)
            .map(|end| &rest[..end]),
        None => text.split(' ').next(),
    }
}
