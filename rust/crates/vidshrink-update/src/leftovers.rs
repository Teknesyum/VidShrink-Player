use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::Path;

use vidshrink_core::json::Json;
use vidshrink_core::metin::upper;
use vidshrink_core::update::manifest::{file_list, stays_inside};

use crate::files::{read_text, write_text};
use crate::handover::has_pending_copy;
use crate::hashing::local_path;
use crate::stage::APP_HASHES;
use crate::swap;

pub const PACKAGE_LIST: &str = "package-files.json";
const SWEPT_LIST: &str = ".package-files.json";
const MANIFEST: &str = "manifest.json";

pub fn remove_dropped(app: &Path) -> io::Result<usize> {
    let Ok(text) = read_text(&app.join(PACKAGE_LIST)) else {
        return Ok(0);
    };
    let swept = app.join(SWEPT_LIST);
    let previous = read_text(&swept).unwrap_or_default();
    if previous == text || swap::has_pending(app) || has_pending_copy(app) {
        return Ok(0);
    }
    let current = listed(&text);
    if current.is_empty() || !current.values().all(|p| local_path(app, p).is_file()) {
        return Ok(0);
    }

    let mut known = listed(&previous);
    known.extend(from_manifest(app));
    known.extend(from_hash_cache(app));
    let mut removed = 0;
    for (key, path) in known {
        if current.contains_key(&key) || key == upper(MANIFEST) {
            continue;
        }
        let target = local_path(app, &path);
        match fs::remove_file(&target) {
            Ok(()) => removed += 1,
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(e) => return Err(e),
        }
        for folder in target.ancestors().skip(1).take_while(|f| *f != app) {
            if fs::remove_dir(folder).is_err() {
                break;
            }
        }
    }
    write_text(&swept, &text)?;
    Ok(removed)
}

fn listed(text: &str) -> BTreeMap<String, String> {
    let root = Json::parse(text).ok();
    let paths = root.as_ref().and_then(Json::items).unwrap_or_default();
    keyed(paths.iter().filter_map(Json::as_str))
}

fn from_manifest(app: &Path) -> BTreeMap<String, String> {
    let files = read_text(&app.join(MANIFEST))
        .ok()
        .and_then(|text| Json::parse(&text).ok())
        .and_then(|root| file_list(&root, "files").ok())
        .unwrap_or_default();
    keyed(files.iter().map(|f| f.path.as_str()))
}

fn from_hash_cache(app: &Path) -> BTreeMap<String, String> {
    let Some(root) = read_text(&app.join(APP_HASHES))
        .ok()
        .and_then(|text| Json::parse(&text).ok())
    else {
        return BTreeMap::new();
    };
    let prefix = slashed(&app.join("").to_string_lossy());
    let paths: Vec<String> = root
        .members()
        .unwrap_or_default()
        .iter()
        .map(|(path, _)| slashed(path))
        .collect();
    keyed(paths.iter().filter_map(|path| {
        let head = path.get(..prefix.len())?;
        (upper(head) == upper(&prefix)).then(|| &path[prefix.len()..])
    }))
}

fn slashed(path: &str) -> String {
    path.replace('\\', "/")
}

fn keyed<'a>(paths: impl Iterator<Item = &'a str>) -> BTreeMap<String, String> {
    paths
        .map(slashed)
        .filter(|path| stays_inside(path))
        .map(|path| (upper(&path), path))
        .collect()
}
