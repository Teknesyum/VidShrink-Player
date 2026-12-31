use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

use vidshrink_core::update::manifest::{self, ManifestError};
use vidshrink_core::update::{Manifest, ManifestFile, names};
use zip::ZipArchive;
use zip::result::ZipError;

use crate::hashing::{HashCache, changed_files, hash_file, local_path};
use crate::install::Install;
use crate::lock::UpdateLock;
use crate::source::{Source, SourceError};
use crate::store::{now, read_marker, record_failure, record_success, write_marker};
use crate::swap::{Recovery, recover};
use crate::throttle::Throttle;

pub const STAGE_FOLDER: &str = "update-stage";
pub const APP_FOLDER: &str = "app";
pub const LAUNCHER_FOLDER: &str = "launcher";
pub const SHELL_FOLDER: &str = "shell-incoming";
pub const APP_HASHES: &str = ".update-hashes.json";
pub(crate) const STAGE_HASHES: &str = ".stage-hashes.json";
const STAGE_VERSION: &str = ".stage-version";
const CHUNK: usize = 64 * 1024;

#[derive(Debug, thiserror::Error)]
pub enum StageError {
    #[error("güncelleme iptal edildi")]
    Cancelled,
    #[error("manifest yayında yok")]
    NoManifest,
    #[error("manifest okunamadı: {0}")]
    Unreachable(SourceError),
    #[error(transparent)]
    Manifest(#[from] ManifestError),
    #[error("manifest boş")]
    EmptyManifest,
    #[error("yayında güncelleme paketi ya da özeti yok: {0}")]
    NoPackage(String),
    #[error("güncelleme paketinin özeti tutmadı: {0}")]
    PackageHash(String),
    #[error("pakette yok: {0}")]
    MissingInPackage(String),
    #[error("paketteki dosyanın özeti tutmadı: {0}")]
    FileHash(String),
    #[error("yarım kalan önceki güncelleme geri alınamadı")]
    Stuck,
    #[error(transparent)]
    Source(#[from] SourceError),
    #[error("paket açılamadı: {0}")]
    Zip(#[from] ZipError),
    #[error(transparent)]
    Io(#[from] io::Error),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Progress {
    Checking,
    Found { version: String, files: usize },
    Receiving { received: u64, length: Option<u64> },
    Unpacked { done: usize, total: usize },
}

impl Progress {
    pub fn part(&self) -> f64 {
        let share = |done: f64, total: f64| {
            if total > 0.0 {
                (done / total).clamp(0.0, 1.0)
            } else {
                0.0
            }
        };
        match self {
            Self::Checking => 0.0,
            Self::Found { .. } => 0.1,
            Self::Receiving { received, length } => {
                0.1 + 0.7 * share(*received as f64, length.unwrap_or(0) as f64)
            }
            Self::Unpacked { done, total } => 0.8 + 0.2 * share(*done as f64, *total as f64),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Staged {
    pub manifest: Manifest,
    pub folder: PathBuf,
    pub app: Vec<ManifestFile>,
    pub launcher: Vec<ManifestFile>,
    pub shell: Vec<ManifestFile>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    Current(String),
    Ready(Box<Staged>),
}

pub struct Request<'a> {
    pub install: &'a Install,
    pub rid: &'a str,
    pub source: &'a Source,
    pub throttle: Option<Throttle>,
    pub cancel: &'a AtomicBool,
    pub health: &'a Path,
}

pub fn stage(
    _lock: &UpdateLock,
    request: Request<'_>,
    report: &mut dyn FnMut(Progress),
) -> Result<Outcome, StageError> {
    let health = request.health;
    let result = prepare(request, report);
    let _ = match &result {
        Ok(Outcome::Current(_)) => record_success(health, now()).map(drop),
        Ok(Outcome::Ready(_)) | Err(StageError::Cancelled) => Ok(()),
        Err(error) => record_failure(health, now(), &error.to_string()).map(drop),
    };
    result
}

fn prepare(
    mut request: Request<'_>,
    report: &mut dyn FnMut(Progress),
) -> Result<Outcome, StageError> {
    let install = request.install;
    if recover(&install.app) == Recovery::Stuck {
        return Err(StageError::Stuck);
    }
    report(Progress::Checking);
    let text = request
        .source
        .text(&names::manifest(request.rid))
        .map_err(StageError::Unreachable)?
        .ok_or(StageError::NoManifest)?;
    let manifest = manifest::parse(&text)?;
    if manifest.files.is_empty() {
        return Err(StageError::EmptyManifest);
    }
    let version = manifest.version.clone();
    if install.is_current(&manifest)? {
        return Ok(Outcome::Current(version));
    }

    let mut cache = HashCache::open(&install.app.join(APP_HASHES));
    let app = changed_files(&install.app, &manifest.files, &mut cache)?;
    let launcher = changed_files(&install.base, &manifest.launcher, &mut cache)?;
    let shell = changed_files(&install.base, &manifest.shell, &mut cache)?;
    let _ = cache.save();
    let total = app.len() + launcher.len() + shell.len();
    if total == 0 {
        install.write_markers(&manifest)?;
        return Ok(Outcome::Current(version));
    }
    report(Progress::Found {
        version: version.clone(),
        files: total,
    });

    let folder = install.stage_folder();
    if read_marker(&folder.join(STAGE_VERSION)).ok().flatten() != Some(version.clone()) {
        discard(&folder)?;
        fs::create_dir_all(&folder)?;
        write_marker(&folder.join(STAGE_VERSION), &version)?;
    }
    let staged = Staged {
        manifest,
        folder,
        app,
        launcher,
        shell,
    };
    let mut seal = HashCache::open(&staged.folder.join(STAGE_HASHES));
    if staged.first_mismatch(&mut seal)?.is_some() {
        let package = fetch_package(
            request.source,
            &names::package(request.rid),
            &names::checksums(request.rid),
            &staged.folder,
            request.throttle.as_mut(),
            request.cancel,
            report,
        )?;
        let unpacked = unpack(&package, &staged, &mut seal, request.cancel, report);
        let _ = seal.save();
        unpacked?;
        let _ = fs::remove_file(&package);
    } else {
        let _ = seal.save();
    }
    Ok(Outcome::Ready(Box::new(staged)))
}

impl Staged {
    pub(crate) fn entries(&self) -> impl Iterator<Item = (&ManifestFile, &'static str, PathBuf)> {
        let group = |files, package, folder: &str| {
            let root = self.folder.join(folder);
            <[ManifestFile]>::iter(files)
                .map(move |file| (file, package, local_path(&root, &file.path)))
        };
        group(&self.app, "app", APP_FOLDER)
            .chain(group(&self.launcher, "launcher", LAUNCHER_FOLDER))
            .chain(group(&self.shell, "launcher", SHELL_FOLDER))
    }

    pub(crate) fn first_mismatch(&self, seal: &mut HashCache) -> io::Result<Option<String>> {
        for (file, _, path) in self.entries() {
            if !matches(&path, file, seal)? {
                return Ok(Some(file.path.clone()));
            }
        }
        Ok(None)
    }
}

fn matches(path: &Path, file: &ManifestFile, seal: &mut HashCache) -> io::Result<bool> {
    match fs::metadata(path) {
        Ok(info) if info.is_file() && i64::try_from(info.len()) == Ok(file.size) => {
            Ok(seal.hash(path)?.eq_ignore_ascii_case(&file.sha256))
        }
        Ok(_) => Ok(false),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(e),
    }
}

pub(crate) fn discard(folder: &Path) -> io::Result<()> {
    match fs::remove_dir_all(folder) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}

pub fn parse_checksums(text: &str) -> BTreeMap<String, String> {
    text.lines()
        .filter_map(|line| {
            let (hash, rest) = line.split_at_checked(64)?;
            let name = rest.trim_start();
            if name.len() == rest.len() || !hash.bytes().all(|b| b.is_ascii_hexdigit()) {
                return None;
            }
            let name = name.strip_prefix('*').unwrap_or(name).trim_end();
            (!name.is_empty()).then(|| (name.to_owned(), hash.to_ascii_lowercase()))
        })
        .collect()
}

pub(crate) fn fetch_package(
    source: &Source,
    name: &str,
    checksums: &str,
    folder: &Path,
    mut throttle: Option<&mut Throttle>,
    cancel: &AtomicBool,
    report: &mut dyn FnMut(Progress),
) -> Result<PathBuf, StageError> {
    let expected = source
        .text(checksums)?
        .and_then(|text| parse_checksums(&text).remove(name))
        .ok_or_else(|| StageError::NoPackage(name.to_owned()))?;
    let path = folder.join(format!("{name}.download"));
    if hash_file(&path).is_ok_and(|hash| hash == expected) {
        return Ok(path);
    }
    let have = fs::metadata(&path).map_or(0, |info| info.len());
    let mut download = source
        .open(name, have)?
        .ok_or_else(|| StageError::NoPackage(name.to_owned()))?;
    let mut output = if download.start > 0 {
        File::options().append(true).open(&path)?
    } else {
        File::create(&path)?
    };
    let mut received = download.start;
    let mut buffer = vec![0; CHUNK];
    loop {
        report(Progress::Receiving {
            received,
            length: download.length,
        });
        if cancel.load(Ordering::Relaxed) {
            return Err(StageError::Cancelled);
        }
        let count = match download.reader.read(&mut buffer) {
            Ok(0) => break,
            Ok(count) => count,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(e.into()),
        };
        output.write_all(&buffer[..count])?;
        received += count as u64;
        if let Some(throttle) = throttle.as_mut() {
            throttle.pace(count as u64, cancel);
        }
    }
    drop(output);
    if download.length.is_some_and(|length| received < length) {
        return Err(io::Error::from(io::ErrorKind::UnexpectedEof).into());
    }
    if hash_file(&path)? != expected {
        fs::remove_file(&path)?;
        return Err(StageError::PackageHash(name.to_owned()));
    }
    Ok(path)
}

fn unpack(
    package: &Path,
    staged: &Staged,
    seal: &mut HashCache,
    cancel: &AtomicBool,
    report: &mut dyn FnMut(Progress),
) -> Result<(), StageError> {
    let mut archive = ZipArchive::new(File::open(package)?)?;
    let total = staged.entries().count();
    for (index, (file, package_folder, target)) in staged.entries().enumerate() {
        if cancel.load(Ordering::Relaxed) {
            return Err(StageError::Cancelled);
        }
        if !matches(&target, file, seal)? {
            let name = format!("{package_folder}/{}", file.path);
            let entry = match archive.by_name(&name) {
                Ok(entry) => entry,
                Err(ZipError::FileNotFound) => return Err(StageError::MissingInPackage(name)),
                Err(e) => return Err(e.into()),
            };
            if let Some(parent) = target.parent() {
                fs::create_dir_all(parent)?;
            }
            let limit = u64::try_from(file.size).unwrap_or(0).saturating_add(1);
            #[cfg(unix)]
            let mode = entry.unix_mode();
            let mut output = File::create(&target)?;
            io::copy(&mut entry.take(limit), &mut output)?;
            #[cfg(unix)]
            if let Some(mode) = mode {
                use std::os::unix::fs::PermissionsExt;
                output.set_permissions(fs::Permissions::from_mode(mode & 0o777))?;
            }
            output.sync_all()?;
            drop(output);
            if !matches(&target, file, seal)? {
                let _ = fs::remove_file(&target);
                return Err(StageError::FileHash(name));
            }
        }
        report(Progress::Unpacked {
            done: index + 1,
            total,
        });
    }
    Ok(())
}
