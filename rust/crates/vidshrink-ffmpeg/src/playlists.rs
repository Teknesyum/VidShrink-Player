use std::collections::BTreeMap;
use std::ffi::OsString;
use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

use vidshrink_core::engine::watch::is_candidate;
use vidshrink_core::metin::upper;
use vidshrink_core::playlist::{
    self, NAMED_EXTENSION, NAMED_FOLDER, PathStyle, PlaylistEntry, clean_name,
};
use vidshrink_core::setup::lists::AUDIO;

use crate::watch::full_path;

static TEMPORARY: AtomicU32 = AtomicU32::new(0);

fn beside(path: &Path) -> PathBuf {
    let count = TEMPORARY.fetch_add(1, Ordering::Relaxed);
    let mut temp: OsString = path.into();
    temp.push(format!(".{:x}-{count:x}.tmp", std::process::id()));
    temp.into()
}

fn folder_of(full: &Path) -> String {
    full.parent()
        .unwrap_or(Path::new(""))
        .to_string_lossy()
        .into_owned()
}

pub fn read(path: &Path, ansi_code_page: i32) -> io::Result<Vec<String>> {
    let full = full_path(path)?;
    let text = playlist::decode(&fs::read(&full)?, ansi_code_page);
    let kind = full.extension().unwrap_or_default().to_string_lossy();
    Ok(playlist::parse(
        &text,
        &kind,
        &folder_of(&full),
        PathStyle::NATIVE,
    ))
}

pub fn read_playable(path: &Path, ansi_code_page: i32) -> io::Result<Vec<String>> {
    let mut entries = read(path, ansi_code_page)?;
    entries.retain(|entry| playlist::is_remote(entry) || Path::new(entry).is_file());
    Ok(entries)
}

pub fn write(path: &Path, entries: &[PlaylistEntry]) -> io::Result<()> {
    let full = full_path(path)?;
    let text = playlist::format(entries, &folder_of(&full), PathStyle::NATIVE);
    let temp = beside(&full);
    let save = || {
        let mut file = File::create_new(&temp)?;
        file.write_all(text.as_bytes())?;
        file.sync_all()?;
        fs::rename(&temp, &full)
    };
    save().inspect_err(|_| {
        let _ = fs::remove_file(&temp);
    })
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NamedPlaylistEntry {
    pub path: String,
    pub missing: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NamedPlaylist {
    pub name: String,
    pub file: PathBuf,
    pub count: usize,
    pub missing: usize,
}

#[derive(Debug, thiserror::Error)]
pub enum NamedPlaylistError {
    #[error("the playlist name is not usable")]
    BadName,
    #[error("the playlist is empty")]
    Empty,
    #[error("another playlist has this name")]
    Taken,
    #[error("there is no such playlist")]
    NotFound,
    #[error(transparent)]
    Io(#[from] io::Error),
}

type Named<T> = Result<T, NamedPlaylistError>;

#[derive(Debug, Clone)]
pub struct NamedPlaylists {
    folder: PathBuf,
    ansi_code_page: i32,
}

impl NamedPlaylists {
    pub fn in_settings(settings_folder: &Path, ansi_code_page: i32) -> Self {
        Self {
            folder: settings_folder.join(NAMED_FOLDER),
            ansi_code_page,
        }
    }

    pub fn folder(&self) -> &Path {
        &self.folder
    }

    fn file_for(&self, name: &str) -> PathBuf {
        self.folder.join(format!("{name}{NAMED_EXTENSION}"))
    }

    pub fn list(&self) -> Vec<NamedPlaylist> {
        let mut lists: Vec<NamedPlaylist> = self
            .files()
            .map(|(name, file)| {
                let entries = self.entries(&file).unwrap_or_default();
                NamedPlaylist {
                    name,
                    file,
                    count: entries.len(),
                    missing: entries.iter().filter(|entry| entry.missing).count(),
                }
            })
            .collect();
        lists.sort_by_cached_key(|list| upper(&list.name));
        lists
    }

    fn files(&self) -> impl Iterator<Item = (String, PathBuf)> {
        fs::read_dir(&self.folder)
            .into_iter()
            .flatten()
            .flatten()
            .map(|item| item.path())
            .filter(|file| {
                file.extension()
                    .is_some_and(|e| e.eq_ignore_ascii_case(&NAMED_EXTENSION[1..]))
                    && file.is_file()
            })
            .filter_map(|file| Some((file.file_stem()?.to_str()?.to_owned(), file)))
    }

    fn find(&self, name: &str) -> Option<(String, PathBuf)> {
        let wanted = upper(name);
        self.files().find(|(name, _)| upper(name) == wanted)
    }

    pub fn entries(&self, file: &Path) -> io::Result<Vec<NamedPlaylistEntry>> {
        Ok(read(file, self.ansi_code_page)?
            .into_iter()
            .map(|path| NamedPlaylistEntry {
                missing: !playlist::is_remote(&path) && !Path::new(&path).is_file(),
                path,
            })
            .collect())
    }

    pub fn save(&self, name: &str, entries: &[PlaylistEntry]) -> Named<String> {
        let clean = clean_name(name).ok_or(NamedPlaylistError::BadName)?;
        if entries.is_empty() {
            return Err(NamedPlaylistError::Empty);
        }
        let name = self.find(&clean).map_or(clean, |(existing, _)| existing);
        fs::create_dir_all(&self.folder)?;
        write(&self.file_for(&name), entries)?;
        Ok(name)
    }

    pub fn rename(&self, name: &str, new_name: &str) -> Named<String> {
        let (current, file) = self.find(name).ok_or(NamedPlaylistError::NotFound)?;
        let clean = clean_name(new_name).ok_or(NamedPlaylistError::BadName)?;
        if current == clean {
            return Ok(clean);
        }
        if upper(&current) != upper(&clean) && self.find(&clean).is_some() {
            return Err(NamedPlaylistError::Taken);
        }
        fs::rename(&file, self.file_for(&clean))?;
        Ok(clean)
    }

    pub fn delete(&self, name: &str) -> Named<()> {
        let (_, file) = self.find(name).ok_or(NamedPlaylistError::NotFound)?;
        Ok(fs::remove_file(file)?)
    }

    pub fn import(&self, source: &Path) -> Named<String> {
        let entries: Vec<PlaylistEntry> = read(source, self.ansi_code_page)?
            .into_iter()
            .map(PlaylistEntry::new)
            .collect();
        let stem = source.file_stem().unwrap_or_default().to_string_lossy();
        let stem = clean_name(&stem).ok_or(NamedPlaylistError::BadName)?;
        let mut name = stem.clone();
        let mut number = 2;
        while self.find(&name).is_some() {
            name = format!("{stem} ({number})");
            number += 1;
        }
        self.save(&name, &entries)
    }

    pub fn export(&self, name: &str, target: &Path) -> Named<()> {
        let (_, file) = self.find(name).ok_or(NamedPlaylistError::NotFound)?;
        let entries: Vec<PlaylistEntry> = read(&file, self.ansi_code_page)?
            .into_iter()
            .map(PlaylistEntry::new)
            .collect();
        if entries.is_empty() {
            return Err(NamedPlaylistError::Empty);
        }
        Ok(write(target, &entries)?)
    }
}

pub fn is_audio(path: &Path) -> bool {
    path.extension()
        .is_some_and(|kind| AUDIO.iter().any(|e| kind.eq_ignore_ascii_case(e)))
}

pub fn dropped_media(
    paths: impl IntoIterator<Item = PathBuf>,
    include_audio: bool,
) -> Vec<PathBuf> {
    let wanted = |path: &Path| {
        let hidden = path
            .file_name()
            .is_none_or(|name| name.to_string_lossy().starts_with('.'));
        is_candidate(&path.to_string_lossy()) || (include_audio && !hidden && is_audio(path))
    };
    let mut found = BTreeMap::new();
    let mut keep = |path: PathBuf| {
        if wanted(&path) && path.is_file() {
            let key: Vec<u16> = upper(&path.to_string_lossy()).encode_utf16().collect();
            found.entry(key).or_insert(path);
        }
    };
    for path in paths {
        if path.is_dir() {
            fs::read_dir(&path)
                .into_iter()
                .flatten()
                .flatten()
                .for_each(|item| keep(item.path()));
        } else {
            keep(path);
        }
    }
    found.into_values().collect()
}
