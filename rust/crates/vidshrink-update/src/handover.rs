use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::thread::sleep;
use std::time::{Duration, Instant};

use vidshrink_core::json::Json;
use vidshrink_core::update::{ManifestFile, file_list, is_newer};

use crate::files::read_text;
use crate::hashing::local_path;
use crate::install::{LAUNCHER_VERSION_MARKER, same, without_build};
use crate::stage::discard;
use crate::store::{read_marker, write_marker};

pub const COPY_JOURNAL: &str = ".update-pending.json";
pub const LAUNCHER_JOURNAL: &str = ".launcher-pending.json";
const POLL: Duration = Duration::from_millis(100);

pub fn has_pending_copy(app: &Path) -> bool {
    app.join(COPY_JOURNAL).exists()
}

pub fn resume_copy(app: &Path) -> io::Result<bool> {
    let journal = app.join(COPY_JOURNAL);
    let Some((root, files)) = read_journal(&journal)? else {
        return Ok(false);
    };
    let stage = root.get("stage").and_then(Json::as_str).map(PathBuf::from);
    let ready = stage.filter(|stage| {
        !files.is_empty()
            && files
                .iter()
                .all(|file| same(&local_path(stage, &file.path), file))
    });
    if let Some(stage) = &ready {
        for file in &files {
            let target = local_path(app, &file.path);
            if let Some(folder) = target.parent() {
                fs::create_dir_all(folder)?;
            }
            fs::copy(local_path(stage, &file.path), target)?;
        }
    }
    fs::remove_file(&journal)?;
    if let Some(stage) = &ready {
        let _ = discard(stage);
    }
    Ok(ready.is_some())
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LauncherSwap {
    version: String,
    files: Vec<ManifestFile>,
}

pub fn pending_launcher(base: &Path) -> io::Result<Option<LauncherSwap>> {
    let journal = base.join(LAUNCHER_JOURNAL);
    let Some((root, files)) = read_journal(&journal)? else {
        return Ok(None);
    };
    let version = root.get("version").and_then(Json::as_str).unwrap_or("");
    let swap = LauncherSwap {
        version: without_build(version).to_owned(),
        files,
    };
    let installed = read_marker(&base.join(LAUNCHER_VERSION_MARKER))?;
    let wanted = installed.is_none_or(|installed| is_newer(&swap.version, &installed));
    let ready = swap.files.iter().all(|file| {
        same(&local_path(base, &file.path), file) || same(&incoming(base, &file.path), file)
    });
    if swap.version.is_empty() || swap.files.is_empty() || !wanted || !ready {
        forget(base, &swap)?;
        return Ok(None);
    }
    Ok(Some(swap))
}

pub fn commit_launcher(base: &Path, wait: Duration) -> io::Result<bool> {
    let Some(swap) = pending_launcher(base)? else {
        return Ok(false);
    };
    let deadline = Instant::now() + wait;
    for file in &swap.files {
        let target = local_path(base, &file.path);
        if !same(&target, file) {
            replace(&incoming(base, &file.path), &target, deadline)?;
        }
    }
    write_marker(&base.join(LAUNCHER_VERSION_MARKER), &swap.version)?;
    forget(base, &swap)?;
    Ok(true)
}

pub fn incoming(base: &Path, path: &str) -> PathBuf {
    marked(&local_path(base, path), ".new")
}

fn marked(path: &Path, marker: &str) -> PathBuf {
    let mut name = path.file_stem().unwrap_or_default().to_owned();
    name.push(marker);
    if let Some(extension) = path.extension() {
        name.push(".");
        name.push(extension);
    }
    path.with_file_name(name)
}

fn replace(from: &Path, to: &Path, deadline: Instant) -> io::Result<()> {
    loop {
        match fs::rename(from, to) {
            Err(_) if Instant::now() < deadline => sleep(POLL),
            result => return result,
        }
    }
}

fn forget(base: &Path, swap: &LauncherSwap) -> io::Result<()> {
    for file in &swap.files {
        let _ = fs::remove_file(incoming(base, &file.path));
        let _ = fs::remove_file(marked(&local_path(base, &file.path), ".old"));
    }
    fs::remove_file(base.join(LAUNCHER_JOURNAL))
}

fn read_journal(path: &Path) -> io::Result<Option<(Json, Vec<ManifestFile>)>> {
    let text = match read_text(path) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(e) if e.kind() == io::ErrorKind::InvalidData => String::new(),
        result => result?,
    };
    let read = Json::parse(&text).ok().and_then(|root| {
        let files = file_list(&root, "files").ok()?;
        Some((root, files))
    });
    if read.is_none() {
        fs::remove_file(path)?;
    }
    Ok(read)
}
