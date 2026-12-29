use super::paths::same_text;
use super::registry::{Registry, Value};

const NAME: &str = "Path";

fn split(value: &str) -> impl Iterator<Item = &str> {
    value.split(';').map(str::trim).filter(|p| !p.is_empty())
}

fn bare(entry: &str) -> &str {
    entry.trim().trim_matches('"').trim_end_matches(['\\', '/'])
}

fn same(a: &str, b: &str) -> bool {
    same_text(bare(a), bare(b))
}

pub fn contains(value: &str, folder: &str) -> bool {
    split(value).any(|entry| same(entry, folder))
}

pub fn add(value: &str, folder: &str) -> String {
    if contains(value, folder) {
        return value.to_owned();
    }
    if value.trim().is_empty() {
        return folder.to_owned();
    }
    format!("{};{folder}", value.trim_end().trim_end_matches(';'))
}

pub fn remove(value: &str, folder: &str) -> String {
    if !contains(value, folder) {
        return value.to_owned();
    }
    let kept: Vec<&str> = split(value).filter(|e| !same(e, folder)).collect();
    kept.join(";")
}

pub fn read(registry: &dyn Registry, key: &str) -> Option<String> {
    registry.get(key, NAME)?.as_text().map(str::to_owned)
}

fn change(
    registry: &dyn Registry,
    key: &str,
    edit: impl Fn(&str) -> String,
) -> std::io::Result<bool> {
    let old = registry.get(key, NAME);
    let text = match &old {
        None => "",
        Some(value) => match value.as_text() {
            Some(text) => text,
            None => return Ok(false),
        },
    };
    let new = edit(text);
    if new == text {
        return Ok(false);
    }
    if new.is_empty() {
        registry.delete_value(key, NAME)?;
        return Ok(true);
    }
    let value = match &old {
        Some(Value::Text(_)) => Value::Text(new),
        _ => Value::Expand(new),
    };
    registry.set(key, NAME, &value).map(|()| true)
}

pub fn register(registry: &dyn Registry, key: &str, folder: &str) -> std::io::Result<bool> {
    change(registry, key, |text| add(text, folder))
}

pub fn unregister(registry: &dyn Registry, key: &str, folder: &str) -> std::io::Result<bool> {
    change(registry, key, |text| remove(text, folder))
}
