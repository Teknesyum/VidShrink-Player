use std::collections::{BTreeSet, HashSet};
use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use vidshrink_core::diagnostics::{LOG_BACKUP, LOG_FILE, LOG_FOLDER};
use zip::{ZipArchive, ZipWriter, write::SimpleFileOptions};

use crate::{Error, disk, ledger};

pub const ENTRY_NAMES: &[&str] = &[
    "settings.json",
    "player-settings.json",
    "player-advanced.json",
    "player-recent.json",
    "player-tools.json",
    "recorder-settings.json",
    "player-history.json",
    "playback-history-v2.json",
    "player-queue-v2.json",
    "layout.json",
    "dismissed-update.txt",
    crate::keymap::FILE_NAME,
];

const SECRET_FILES: &[&str] = &[
    ledger::FILE_NAME,
    "opensubtitles-session.dat",
    vidshrink_recorder::desktop::STATE_FILE_NAME,
];
const SECRET_KEY: &str = "openSubtitlesApiKey";
const PENDING: &str = ".userdata-restore";
const JOURNAL: &str = "journal.json";
const COMMITTED: &str = "committed";
const MAX_ENTRIES: usize = 128;
const TOTAL_BYTES: u64 = 64 * 1024 * 1024;
const ZIP_BYTES: u64 = TOTAL_BYTES + 1024 * 1024;

pub struct DataFolder {
    root: PathBuf,
    settings_name: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingsRecovery {
    None,
    Restored,
    Defaulted,
}

#[derive(Deserialize, Serialize)]
struct Journal {
    settings_name: String,
    changes: Vec<Change>,
}

#[derive(Deserialize, Serialize)]
struct Change {
    name: String,
    existed: bool,
}

impl DataFolder {
    pub fn new(root: impl AsRef<Path>) -> Self {
        Self {
            root: root.as_ref().to_owned(),
            settings_name: "settings.json".into(),
        }
    }

    pub fn with_settings_name(mut self, name: &str) -> Result<Self, Error> {
        if !flat(name)
            || !name.to_ascii_lowercase().ends_with(".json")
            || (name != "settings.json"
                && ENTRY_NAMES
                    .iter()
                    .chain(SECRET_FILES)
                    .any(|known| known.eq_ignore_ascii_case(name)))
        {
            return Err(Error::UnsafePath);
        }
        self.settings_name = name.into();
        Ok(self)
    }

    pub fn export(&self, destination: &Path) -> Result<Vec<String>, Error> {
        let _lock = self.lock()?;
        self.recover_locked()?;
        disk::checked_dirs(disk::parent(destination))?;
        disk::regular(destination)?;
        let mut file = tempfile::NamedTempFile::new_in(disk::parent(destination))?;
        let mut names = Vec::new();
        let mut total = 0;
        {
            let mut zip = ZipWriter::new(file.as_file_mut());
            let options =
                SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
            for &name in ENTRY_NAMES {
                let Some(mut bytes) = disk::read(&self.target(name))? else {
                    continue;
                };
                if name == "settings.json" {
                    let mut settings = object(&bytes).unwrap_or_default();
                    remove_secret(&mut settings);
                    bytes = encode(&settings)?;
                    if bytes.len() as u64 > disk::FILE_LIMIT {
                        return Err(Error::Limit);
                    }
                }
                add_size(&mut total, bytes.len() as u64)?;
                zip.start_file(name, options)
                    .map_err(|_| Error::InvalidData)?;
                zip.write_all(&bytes)?;
                names.push(name.to_owned());
            }
            zip.finish().map_err(|_| Error::InvalidData)?;
        }
        file.as_file().sync_all()?;
        file.persist(destination).map_err(|error| error.error)?;
        disk::sync_dir(disk::parent(destination))?;
        Ok(names)
    }

    pub fn import(&self, source: &Path) -> Result<Vec<String>, Error> {
        self.import_with(source, |_| Ok(()))
    }

    fn import_with(
        &self,
        source: &Path,
        mut before_replace: impl FnMut(usize) -> Result<(), Error>,
    ) -> Result<Vec<String>, Error> {
        let _lock = self.lock()?;
        self.recover_locked()?;
        disk::checked_dirs(disk::parent(source))?;
        if !disk::regular(source)? {
            return Err(Error::InvalidData);
        }
        let file = File::open(source)?;
        if file.metadata()?.len() > ZIP_BYTES {
            return Err(Error::Limit);
        }
        let mut zip = ZipArchive::new(file).map_err(|_| Error::InvalidData)?;
        if zip.len() > MAX_ENTRIES {
            return Err(Error::Limit);
        }
        let stage = tempfile::Builder::new()
            .prefix(".userdata-stage-")
            .tempdir_in(&self.root)?;
        let mut total = 0;
        let mut actual_total = 0;
        let mut seen = HashSet::new();
        let mut journal = Journal {
            settings_name: self.settings_name.clone(),
            changes: Vec::new(),
        };
        for idx in 0..zip.len() {
            let mut entry = zip.by_index(idx).map_err(|_| Error::InvalidData)?;
            let raw = entry.name().map_err(|_| Error::UnsafePath)?;
            if !safe_entry(&raw)
                || entry.is_symlink()
                || entry
                    .unix_mode()
                    .is_some_and(|mode| !matches!(mode & 0o170000, 0 | 0o100000 | 0o040000))
            {
                return Err(Error::UnsafePath);
            }
            add_size(&mut total, entry.size())?;
            let Some(name) = ENTRY_NAMES
                .iter()
                .copied()
                .find(|name| name.eq_ignore_ascii_case(&raw))
            else {
                continue;
            };
            if !entry.is_file() || !seen.insert(name) {
                return Err(Error::InvalidData);
            }
            let mut bytes =
                disk::collect(&mut entry, disk::FILE_LIMIT.min(TOTAL_BYTES - actual_total))?;
            add_size(&mut actual_total, bytes.len() as u64)?;
            let target = self.target(name);
            let existing = disk::read(&target)?;
            if name == "settings.json" {
                let mut settings = object(&bytes).ok_or(Error::InvalidData)?;
                remove_secret(&mut settings);
                if let Some(original) = existing.as_deref().and_then(object)
                    && let Some(secret) = original
                        .into_iter()
                        .find(|(key, _)| key.eq_ignore_ascii_case(SECRET_KEY))
                        .map(|(_, value)| value)
                    && !secret.is_null()
                {
                    settings.insert(SECRET_KEY.into(), secret);
                }
                bytes = encode(&settings)?;
                if bytes.len() as u64 > disk::FILE_LIMIT {
                    return Err(Error::Limit);
                }
            }
            let number = journal.changes.len();
            save_new(&new_path(stage.path(), number), &bytes)?;
            let existed = if let Some(old) = existing {
                save_new(&old_path(stage.path(), number), &old)?;
                true
            } else {
                false
            };
            journal.changes.push(Change {
                name: name.into(),
                existed,
            });
        }
        if journal.changes.is_empty() {
            return Ok(Vec::new());
        }
        save_new(
            &stage.path().join(JOURNAL),
            &serde_json::to_vec(&journal).map_err(|_| Error::InvalidData)?,
        )?;
        disk::sync_dir(stage.path())?;
        let pending = self.root.join(PENDING);
        fs::rename(stage.path(), &pending)?;
        let result = (|| {
            disk::sync_dir(&self.root)?;
            for (number, entry) in journal.changes.iter().enumerate() {
                before_replace(number)?;
                let destination = self.target(&entry.name);
                disk::regular(&destination)?;
                fs::rename(new_path(&pending, number), destination)?;
            }
            disk::sync_dir(&self.root)?;
            save_new(&pending.join(COMMITTED), b"")?;
            Ok(())
        })();
        if let Err(error) = result {
            if self.rollback(&pending, &journal).is_err() {
                return Err(Error::RecoveryRequired);
            }
            return Err(error);
        }
        let _ = disk::sync_dir(&pending);
        let _ = self.retire(&pending);
        Ok(journal.changes.into_iter().map(|c| c.name).collect())
    }

    pub fn recover_import(&self) -> Result<(), Error> {
        let _lock = self.lock()?;
        self.recover_locked()
    }

    fn recover_locked(&self) -> Result<(), Error> {
        let pending = self.root.join(PENDING);
        if !directory(&pending)? {
            return Ok(());
        }
        if disk::regular(&pending.join(COMMITTED))? {
            return self.retire(&pending);
        }
        let bytes = disk::read(&pending.join(JOURNAL))?.ok_or(Error::RecoveryRequired)?;
        let journal: Journal =
            serde_json::from_slice(&bytes).map_err(|_| Error::RecoveryRequired)?;
        let mut names = HashSet::new();
        if journal.settings_name != self.settings_name
            || journal.changes.is_empty()
            || journal
                .changes
                .iter()
                .any(|c| !ENTRY_NAMES.contains(&c.name.as_str()) || !names.insert(c.name.as_str()))
        {
            return Err(Error::RecoveryRequired);
        }
        self.rollback(&pending, &journal)
            .map_err(|_| Error::RecoveryRequired)
    }

    fn rollback(&self, pending: &Path, journal: &Journal) -> Result<(), Error> {
        for (number, entry) in journal.changes.iter().enumerate().rev() {
            if disk::regular(&new_path(pending, number))? {
                continue;
            }
            let target = self.target(&entry.name);
            if entry.existed {
                let backup = old_path(pending, number);
                if disk::regular(&backup)? {
                    disk::regular(&target)?;
                    fs::rename(backup, target)?;
                }
            } else if disk::regular(&target)? {
                fs::remove_file(target)?;
            }
        }
        disk::sync_dir(&self.root)?;
        self.retire(pending)
    }

    fn retire(&self, pending: &Path) -> Result<(), Error> {
        let discard = tempfile::Builder::new()
            .prefix(".userdata-discard-")
            .tempdir_in(&self.root)?;
        fs::rename(pending, discard.path().join("transaction"))?;
        disk::sync_dir(&self.root)?;
        Ok(())
    }

    pub fn recover_settings(&self) -> Result<SettingsRecovery, Error> {
        let _lock = self.lock()?;
        self.recover_locked()?;
        let settings = self.target("settings.json");
        let backup = self.root.join(format!("{}.yedek", self.settings_name));
        let Some(data) = disk::read(&settings)? else {
            return Ok(SettingsRecovery::None);
        };
        if object(&data).is_some() {
            disk::replace(&backup, &data)?;
            return Ok(SettingsRecovery::None);
        }

        let prefix = format!("{}.bozuk-", self.settings_name);
        let mut broken = tempfile::Builder::new()
            .prefix(&prefix)
            .tempfile_in(&self.root)?;
        broken.write_all(&data)?;
        broken.as_file().sync_all()?;
        let _ = broken.keep().map_err(|error| error.error)?;
        if let Some(bytes) = disk::read(&backup)?.filter(|bytes| object(bytes).is_some()) {
            disk::replace(&settings, &bytes)?;
            return Ok(SettingsRecovery::Restored);
        }
        fs::remove_file(settings)?;
        Ok(SettingsRecovery::Defaulted)
    }

    pub fn reset(&self) -> Result<Vec<PathBuf>, Error> {
        let _lock = self.lock()?;
        self.recover_locked()?;
        let mut paths = BTreeSet::new();
        for name in ENTRY_NAMES.iter().chain(SECRET_FILES) {
            paths.insert(self.root.join(name));
        }
        paths.insert(self.root.join(&self.settings_name));
        for name in ["settings.json", self.settings_name.as_str()] {
            paths.insert(self.root.join(format!("{name}.yedek")));
        }
        for item in fs::read_dir(&self.root)? {
            let item = item?;
            let name = item.file_name().to_string_lossy().to_ascii_lowercase();
            if name.starts_with(ledger::BROKEN_PREFIX)
                || name.starts_with("settings.json.bozuk-")
                || name.starts_with(&format!(
                    "{}.bozuk-",
                    self.settings_name.to_ascii_lowercase()
                ))
            {
                paths.insert(item.path());
            }
        }
        let logs = self.root.join(LOG_FOLDER);
        if directory(&logs)? {
            paths.extend([logs.join(LOG_FILE), logs.join(LOG_BACKUP)]);
        }
        let projects = self.root.join(vidshrink_ffmpeg::edit_projects::FOLDER_NAME);
        if directory(&projects)? {
            for item in fs::read_dir(&projects)? {
                let item = item?;
                if item
                    .file_name()
                    .to_string_lossy()
                    .ends_with(vidshrink_core::edit::project::EXTENSION)
                {
                    paths.insert(item.path());
                }
            }
        }
        let mut removed = Vec::new();
        for path in paths {
            if disk::regular(&path)? {
                removed.push(path);
            }
        }
        for path in &removed {
            fs::remove_file(path)?;
        }
        for path in [logs, projects] {
            if directory(&path)? && fs::read_dir(&path)?.next().is_none() {
                fs::remove_dir(path)?;
            }
        }
        Ok(removed)
    }

    fn lock(&self) -> Result<File, Error> {
        if self.root.as_os_str().is_empty() {
            return Err(Error::UnsafePath);
        }
        disk::lock(&self.root.join(".userdata.lock"))
    }

    fn target(&self, name: &str) -> PathBuf {
        self.root.join(if name == "settings.json" {
            &self.settings_name
        } else {
            name
        })
    }
}

fn flat(name: &str) -> bool {
    !name.is_empty()
        && name != "."
        && name != ".."
        && !name.ends_with(['.', ' '])
        && !name.contains(['/', '\\', ':', '\0'])
        && !name.chars().any(char::is_control)
}

fn safe_entry(name: &str) -> bool {
    !name.starts_with('/')
        && !name.contains(['\\', ':', '\0'])
        && name.strip_suffix('/').unwrap_or(name).split('/').all(flat)
}

fn directory(path: &Path) -> Result<bool, Error> {
    match fs::symlink_metadata(path) {
        Ok(metadata) if metadata.is_dir() && !disk::linked(&metadata) => Ok(true),
        Ok(_) => Err(Error::UnsafePath),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(error) => Err(error.into()),
    }
}

fn object(data: &[u8]) -> Option<Map<String, Value>> {
    serde_json::from_slice(disk::json(data)).ok()
}

fn encode(settings: &Map<String, Value>) -> Result<Vec<u8>, Error> {
    serde_json::to_vec_pretty(settings).map_err(|_| Error::InvalidData)
}

fn remove_secret(settings: &mut Map<String, Value>) {
    settings.retain(|key, _| !key.eq_ignore_ascii_case(SECRET_KEY));
}

fn add_size(total: &mut u64, add: u64) -> Result<(), Error> {
    *total = total
        .checked_add(add)
        .filter(|total| *total <= TOTAL_BYTES)
        .ok_or(Error::Limit)?;
    Ok(())
}

fn save_new(path: &Path, data: &[u8]) -> Result<(), Error> {
    let mut file = File::options().write(true).create_new(true).open(path)?;
    file.write_all(data)?;
    file.sync_all()?;
    Ok(())
}

fn new_path(root: &Path, idx: usize) -> PathBuf {
    root.join(format!("new-{idx}"))
}
fn old_path(root: &Path, idx: usize) -> PathBuf {
    root.join(format!("old-{idx}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ikinci_dosya_yazilamazsa_ilk_yazim_geri_alinir() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().join("data");
        fs::create_dir(&root).unwrap();
        fs::write(root.join("settings.json"), br#"{"old":true}"#).unwrap();
        let input = temp.path().join("sample.zip");
        let mut zip = ZipWriter::new(File::create(&input).unwrap());
        zip.start_file("settings.json", SimpleFileOptions::default())
            .unwrap();
        zip.write_all(br#"{"new":true}"#).unwrap();
        zip.start_file("layout.json", SimpleFileOptions::default())
            .unwrap();
        zip.write_all(b"new").unwrap();
        zip.finish().unwrap();
        let folder = DataFolder::new(&root);
        assert!(
            folder
                .import_with(&input, |i| if i == 1 {
                    Err(Error::InvalidData)
                } else {
                    Ok(())
                })
                .is_err()
        );
        assert_eq!(
            fs::read(root.join("settings.json")).unwrap(),
            br#"{"old":true}"#
        );
        assert!(!root.join("layout.json").exists());
        assert!(!root.join(PENDING).exists());
    }

    #[test]
    fn interrupted_import_restores_old_files_and_removes_new_files() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        let pending = root.join(PENDING);
        fs::create_dir(&pending).unwrap();
        fs::write(root.join("settings.json"), br#"{"new":true}"#).unwrap();
        fs::write(root.join("layout.json"), b"new layout").unwrap();
        fs::write(old_path(&pending, 0), br#"{"old":true}"#).unwrap();
        fs::write(new_path(&pending, 2), b"still staged").unwrap();
        let journal = Journal {
            settings_name: "settings.json".into(),
            changes: vec![
                Change {
                    name: "settings.json".into(),
                    existed: true,
                },
                Change {
                    name: "layout.json".into(),
                    existed: false,
                },
                Change {
                    name: "player-settings.json".into(),
                    existed: false,
                },
            ],
        };
        fs::write(pending.join(JOURNAL), serde_json::to_vec(&journal).unwrap()).unwrap();
        let folder = DataFolder::new(root);
        folder.recover_import().unwrap();
        assert_eq!(
            fs::read(root.join("settings.json")).unwrap(),
            br#"{"old":true}"#
        );
        assert!(!root.join("layout.json").exists());
        assert!(!root.join("player-settings.json").exists());
        assert!(!pending.exists());
        folder.recover_import().unwrap();
    }
}
