use std::fs;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use vidshrink_recorder::arguments::container_of;

use crate::disk;

pub const LIMIT: usize = 20;
pub const PREFIX: &str = "kayit_";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Recording {
    pub path: PathBuf,
    pub bytes: u64,
    pub written_at: SystemTime,
}

pub fn list(folder: &Path, max: usize) -> Vec<Recording> {
    if max == 0 || folder.as_os_str().is_empty() || disk::checked_dirs(folder).is_err() {
        return Vec::new();
    }
    scan(folder, max).unwrap_or_default()
}

fn scan(folder: &Path, max: usize) -> std::io::Result<Vec<Recording>> {
    let folder = std::path::absolute(folder)?;
    let mut entries = Vec::new();
    for item in fs::read_dir(folder)? {
        let item = item?;
        let name = item.file_name();
        let name = name.to_string_lossy();
        let named = if cfg!(windows) {
            name.get(..PREFIX.len())
                .is_some_and(|prefix| prefix.eq_ignore_ascii_case(PREFIX))
        } else {
            name.starts_with(PREFIX)
        };
        let path = item.path();
        if !named
            || path
                .extension()
                .and_then(|ext| ext.to_str())
                .and_then(container_of)
                .is_none()
        {
            continue;
        }

        let meta = fs::symlink_metadata(&path)?;
        if meta.is_file() && !disk::linked(&meta) {
            entries.push(Recording {
                path,
                bytes: meta.len(),
                written_at: meta.modified()?,
            });
        }
    }
    entries.sort_by(|a, b| {
        b.written_at.cmp(&a.written_at).then_with(|| {
            a.path
                .to_string_lossy()
                .encode_utf16()
                .cmp(b.path.to_string_lossy().encode_utf16())
        })
    });
    entries.truncate(max);
    Ok(entries)
}
