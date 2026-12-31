use std::fs::{self, File};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

use vidshrink_core::update::{is_newer, manifest, names};
use zip::ZipArchive;

use crate::hashing::{hash_file, local_path};
use crate::source::Source;
use crate::stage::{Progress, StageError, discard, fetch_package};
use crate::store::{APP_VERSION_MARKER, write_marker};

pub const STAGE_FOLDER: &str = ".vidshrink-update";
pub const BUNDLE_SCRIPT: &str = "macos-app-bundle.sh";
pub const HOST_EXECUTABLE: &str = "VidShrinkPlayer";
pub const CARRIED_FOLDER: &str = "tools";
const PAYLOAD_FOLDER: &str = "payload";
const WRITE_PROBE: &str = ".vidshrink-write-probe";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Bundle {
    path: PathBuf,
    parent: PathBuf,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Fetched {
    Current(String),
    Payload { version: String, folder: PathBuf },
}

#[derive(Debug, Clone, Copy)]
pub struct Wanted<'a> {
    pub rid: &'a str,
    pub current_version: &'a str,
    pub source: &'a Source,
    pub cancel: &'a AtomicBool,
}

impl Bundle {
    pub fn of(executable: &Path) -> Option<Self> {
        let mac_os = executable.parent().filter(|p| p.ends_with("MacOS"))?;
        let contents = mac_os.parent().filter(|p| p.ends_with("Contents"))?;
        let path = contents.parent()?;
        path.file_name()?.to_str()?.strip_suffix(".app")?;
        Some(Self {
            path: path.to_owned(),
            parent: path.parent()?.to_owned(),
        })
    }

    pub fn running() -> Option<Self> {
        Self::of(&fs::canonicalize(std::env::current_exe().ok()?).ok()?)
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn is_translocated(&self) -> bool {
        self.path
            .components()
            .any(|c| c.as_os_str() == "AppTranslocation")
    }

    pub fn can_swap(&self) -> bool {
        if self.is_translocated() {
            return false;
        }
        let probe = self
            .parent
            .join(format!("{WRITE_PROBE}-{}", std::process::id()));
        File::create(&probe).is_ok() && fs::remove_file(&probe).is_ok()
    }

    pub fn stage_folder(&self) -> PathBuf {
        self.parent.join(STAGE_FOLDER)
    }

    pub fn staged(&self) -> PathBuf {
        self.stage_folder()
            .join(self.path.file_name().unwrap_or_default())
    }

    pub fn discard(&self) -> io::Result<()> {
        discard(&self.stage_folder())
    }

    pub fn fetch(
        &self,
        wanted: Wanted<'_>,
        report: &mut dyn FnMut(Progress),
    ) -> Result<Fetched, StageError> {
        report(Progress::Checking);
        let text = wanted
            .source
            .text(&names::manifest(wanted.rid))
            .map_err(StageError::Unreachable)?
            .ok_or(StageError::NoManifest)?;
        let manifest = manifest::parse(&text)?;
        if manifest.files.is_empty() {
            return Err(StageError::EmptyManifest);
        }
        let version = manifest.version;
        if !is_newer(&version, wanted.current_version) {
            return Ok(Fetched::Current(version));
        }
        let total = manifest.files.len();
        report(Progress::Found {
            version: version.clone(),
            files: total,
        });

        self.discard()?;
        let stage = self.stage_folder();
        let folder = stage.join(PAYLOAD_FOLDER);
        fs::create_dir_all(&folder)?;
        let archive = fetch_package(
            wanted.source,
            &names::app_archive(wanted.rid),
            &names::checksums(wanted.rid),
            &stage,
            None,
            wanted.cancel,
            report,
        )?;
        ZipArchive::new(File::open(&archive)?)?.extract(&folder)?;
        fs::remove_file(&archive)?;
        for (index, file) in manifest.files.iter().enumerate() {
            if wanted.cancel.load(Ordering::Relaxed) {
                return Err(StageError::Cancelled);
            }
            match hash_file(&local_path(&folder, &file.path)) {
                Ok(hash) if hash.eq_ignore_ascii_case(&file.sha256) => {}
                Ok(_) => return Err(StageError::FileHash(file.path.clone())),
                Err(e) if e.kind() == io::ErrorKind::NotFound => {
                    return Err(StageError::MissingInPackage(file.path.clone()));
                }
                Err(e) => return Err(e.into()),
            }
            report(Progress::Unpacked {
                done: index + 1,
                total,
            });
        }
        for needed in [HOST_EXECUTABLE, BUNDLE_SCRIPT] {
            if !folder.join(needed).is_file() {
                return Err(StageError::MissingInPackage(needed.to_owned()));
            }
        }
        carry(
            &self.path.join("Contents/MacOS").join(CARRIED_FOLDER),
            &folder.join(CARRIED_FOLDER),
        )?;
        write_marker(&folder.join(APP_VERSION_MARKER), &version)?;
        Ok(Fetched::Payload { version, folder })
    }
}

fn carry(from: &Path, to: &Path) -> io::Result<()> {
    let entries = match fs::read_dir(from) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
        entries => entries?,
    };
    fs::create_dir_all(to)?;
    for entry in entries {
        let entry = entry?;
        let target = to.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            carry(&entry.path(), &target)?;
        } else if !target.exists() {
            fs::copy(entry.path(), &target)?;
        }
    }
    Ok(())
}
