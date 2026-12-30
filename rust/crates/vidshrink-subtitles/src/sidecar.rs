use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

pub(crate) fn write(media: &Path, language: &str, bytes: &[u8]) -> io::Result<PathBuf> {
    let media = std::path::absolute(media)?;
    let name = media
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or(io::ErrorKind::InvalidInput)?;
    let stem = name.rsplit_once('.').map_or(name, |(stem, _)| stem);
    let tag: String = language
        .trim()
        .to_lowercase()
        .chars()
        .filter(|c| c.is_alphanumeric() || matches!(c, '-' | '_'))
        .collect();
    let base = match tag.as_str() {
        "" => stem.to_owned(),
        tag => format!("{stem}.{tag}"),
    };
    let mut target = media.with_file_name(format!("{base}.srt"));
    let mut counter = 2;
    let mut file = loop {
        match OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&target)
        {
            Ok(file) => break file,
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists || target.is_dir() => {
                target.set_file_name(format!("{base}.{counter}.srt"));
                counter += 1;
            }
            Err(e) => return Err(e),
        }
    };
    if let Err(e) = file.write_all(bytes) {
        drop(file);
        let _ = fs::remove_file(&target);
        return Err(e);
    }
    Ok(target)
}
