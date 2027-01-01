use std::fs::{self, File, Metadata, OpenOptions};
use std::io::{Read, Write};
use std::path::Path;

use crate::Error;

pub const FILE_LIMIT: u64 = 16 * 1024 * 1024;

pub fn parent(path: &Path) -> &Path {
    path.parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."))
}

pub fn linked(metadata: &Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        metadata.file_attributes() & 0x400 != 0
    }
    #[cfg(not(windows))]
    {
        metadata.file_type().is_symlink()
    }
}

pub fn regular(path: &Path) -> Result<bool, Error> {
    match fs::symlink_metadata(path) {
        Ok(metadata) if metadata.is_file() && !linked(&metadata) => Ok(true),
        Ok(_) => Err(Error::UnsafePath),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(error) => Err(error.into()),
    }
}

pub fn checked_dirs(path: &Path) -> Result<(), Error> {
    for item in path.ancestors().filter(|item| !item.as_os_str().is_empty()) {
        match fs::symlink_metadata(item) {
            Ok(metadata) if !metadata.is_dir() || linked(&metadata) => {
                return Err(Error::UnsafePath);
            }
            Ok(_) => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => return Err(error.into()),
        }
    }
    Ok(())
}

pub fn collect(reader: impl Read, limit: u64) -> Result<Vec<u8>, Error> {
    let mut data = Vec::new();
    reader.take(limit + 1).read_to_end(&mut data)?;
    if data.len() as u64 > limit {
        return Err(Error::Limit);
    }
    Ok(data)
}

pub fn read(path: &Path) -> Result<Option<Vec<u8>>, Error> {
    checked_dirs(parent(path))?;
    if regular(path)? {
        return collect(File::open(path)?, FILE_LIMIT).map(Some);
    }
    Ok(None)
}

pub fn json(bytes: &[u8]) -> &[u8] {
    bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(bytes)
}

pub fn replace(path: &Path, bytes: &[u8]) -> Result<(), Error> {
    if bytes.len() as u64 > FILE_LIMIT {
        return Err(Error::Limit);
    }
    checked_dirs(parent(path))?;
    regular(path)?;
    fs::create_dir_all(parent(path))?;
    let mut file = tempfile::NamedTempFile::new_in(parent(path))?;
    file.write_all(bytes)?;
    file.as_file().sync_all()?;
    file.persist(path).map_err(|error| error.error)?;
    sync_dir(parent(path))?;
    Ok(())
}

pub fn lock(path: &Path) -> Result<File, Error> {
    checked_dirs(parent(path))?;
    regular(path)?;
    fs::create_dir_all(parent(path))?;
    let file = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(path)?;
    file.lock()?;
    Ok(file)
}

pub fn sync_dir(path: &Path) -> Result<(), Error> {
    #[cfg(unix)]
    File::open(path)?.sync_all()?;
    #[cfg(not(unix))]
    let _ = path;
    Ok(())
}
