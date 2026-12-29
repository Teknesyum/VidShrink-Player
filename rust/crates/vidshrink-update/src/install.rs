use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use vidshrink_core::update::{Manifest, ManifestFile};

use crate::hashing::{HashCache, hash_file, local_path};
use crate::lock::UpdateLock;
use crate::stage::{STAGE_FOLDER, STAGE_HASHES, Staged, discard};
use crate::store::{
    APP_VERSION_MARKER, now, read_marker, record_failure, record_success, write_marker,
};
use crate::swap::{Replacement, SwapError, has_pending, retired_name, swap, sweep};

pub const LAUNCHER_VERSION_MARKER: &str = ".launcher-version";
pub const APPLIED_MARKER: &str = ".update-applied";
const MARKERS_FOLDER: &str = "markers";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Install {
    pub base: PathBuf,
    pub app: PathBuf,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Installed {
    pub version: String,
    pub shell_pending: Vec<String>,
}

#[derive(Debug, thiserror::Error)]
pub enum InstallError {
    #[error("sahnedeki dosyanın özeti tutmadı: {0}")]
    Mismatch(String),
    #[error(transparent)]
    Swap(#[from] SwapError),
    #[error(transparent)]
    Io(#[from] io::Error),
}

impl Install {
    pub fn stage_folder(&self) -> PathBuf {
        self.base.join(STAGE_FOLDER)
    }

    pub fn is_current(&self, manifest: &Manifest) -> io::Result<bool> {
        let version = Some(manifest.version.as_str());
        let app = read_marker(&self.app.join(APP_VERSION_MARKER))?;
        let launcher = read_marker(&self.base.join(LAUNCHER_VERSION_MARKER))?;
        Ok(app.as_deref() == version
            && (manifest.launcher.is_empty()
                || launcher.as_deref() == Some(without_build(&manifest.version)))
            && manifest
                .shell
                .iter()
                .all(|file| same(&local_path(&self.base, &file.path), file)))
    }

    pub(crate) fn write_markers(&self, manifest: &Manifest) -> io::Result<()> {
        write_marker(&self.app.join(APP_VERSION_MARKER), &manifest.version)?;
        if !manifest.launcher.is_empty() {
            let version = without_build(&manifest.version);
            write_marker(&self.base.join(LAUNCHER_VERSION_MARKER), version)?;
        }
        Ok(())
    }

    pub fn apply(
        &self,
        _lock: &UpdateLock,
        staged: &Staged,
        health: &Path,
    ) -> Result<Installed, InstallError> {
        let result = self.replace(staged);
        let _ = match &result {
            Ok(_) => record_success(health, now()),
            Err(error) => record_failure(health, now(), &error.to_string()),
        };
        result
    }

    fn replace(&self, staged: &Staged) -> Result<Installed, InstallError> {
        let mut seal = HashCache::open(&staged.folder.join(STAGE_HASHES));
        if let Some(path) = staged.first_mismatch(&mut seal)? {
            discard(&staged.folder)?;
            return Err(InstallError::Mismatch(path));
        }
        fs::create_dir_all(&self.app)?;
        let mut items = self.markers(staged)?;
        let files = staged.app.len() + staged.launcher.len();
        items.extend(
            staged
                .entries()
                .take(files)
                .enumerate()
                .map(|(index, (file, _, path))| {
                    let root = if index < staged.app.len() {
                        &self.app
                    } else {
                        &self.base
                    };
                    Replacement {
                        target: local_path(root, &file.path),
                        staged: path,
                    }
                }),
        );
        swap(&self.app, &staged.folder, &items)?;
        let shell_pending = staged
            .entries()
            .skip(files)
            .filter(|(file, _, path)| copy_over(path, &local_path(&self.base, &file.path)).is_err())
            .map(|(file, _, _)| file.path.clone())
            .collect();
        let _ = discard(&staged.folder);
        Ok(Installed {
            version: staged.manifest.version.clone(),
            shell_pending,
        })
    }

    pub fn sweep_retired(&self) -> usize {
        if has_pending(&self.app) {
            return 0;
        }
        sweep(&self.app, true) + sweep(&self.base, false)
    }

    fn markers(&self, staged: &Staged) -> io::Result<Vec<Replacement>> {
        let version = staged.manifest.version.as_str();
        let previous = read_marker(&self.app.join(APP_VERSION_MARKER))?;
        let mut markers = vec![(&self.app, APP_VERSION_MARKER, version)];
        if previous.is_some_and(|previous| previous != version) {
            markers.push((&self.app, APPLIED_MARKER, version));
        }
        if !staged.manifest.launcher.is_empty() {
            markers.push((&self.base, LAUNCHER_VERSION_MARKER, without_build(version)));
        }
        let folder = staged.folder.join(MARKERS_FOLDER);
        fs::create_dir_all(&folder)?;
        markers
            .into_iter()
            .map(|(root, name, text)| {
                let path = folder.join(name);
                write_marker(&path, text)?;
                Ok(Replacement {
                    target: root.join(name),
                    staged: path,
                })
            })
            .collect()
    }
}

pub(crate) fn without_build(version: &str) -> &str {
    version.split('+').next().unwrap_or(version).trim()
}

pub(crate) fn same(path: &Path, file: &ManifestFile) -> bool {
    fs::metadata(path).is_ok_and(|info| i64::try_from(info.len()) == Ok(file.size))
        && hash_file(path).is_ok_and(|hash| hash.eq_ignore_ascii_case(&file.sha256))
}

fn copy_over(from: &Path, to: &Path) -> io::Result<()> {
    if let Some(folder) = to.parent() {
        fs::create_dir_all(folder)?;
    }
    if fs::copy(from, to).is_ok() {
        return Ok(());
    }
    let retired = retired_name(to);
    fs::rename(to, &retired)?;
    fs::copy(from, to).map(drop).inspect_err(|_| {
        let _ = fs::rename(&retired, to);
    })
}
