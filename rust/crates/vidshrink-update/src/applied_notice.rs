use std::fs;
use std::io;
use std::path::{Path, PathBuf};

pub use crate::install::APPLIED_MARKER;

pub struct AppliedUpdateNotice {
    marker: PathBuf,
    version: Option<String>,
}

impl AppliedUpdateNotice {
    pub fn new(app_directory: &Path) -> Self {
        Self {
            marker: app_directory.join(APPLIED_MARKER),
            version: None,
        }
    }

    pub fn write(app_directory: &Path, version: &str) -> io::Result<()> {
        crate::store::write_marker(&app_directory.join(APPLIED_MARKER), version)
    }

    pub fn version(&self) -> Option<&str> {
        self.version.as_deref()
    }

    pub fn is_pending(&self) -> bool {
        self.version.is_some()
    }

    pub fn load(&mut self) -> bool {
        let Some(version) = current(&self.marker) else {
            return false;
        };
        self.version = Some(version);
        true
    }

    pub fn shown(&self) {
        if self.is_pending() && current(&self.marker) == self.version {
            let _ = fs::remove_file(&self.marker);
        }
    }
}

fn current(marker: &Path) -> Option<String> {
    crate::store::read_marker(marker)
        .ok()
        .flatten()
        .filter(|version| !version.is_empty())
}
