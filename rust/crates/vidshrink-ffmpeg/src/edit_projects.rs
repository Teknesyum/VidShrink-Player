use std::cmp::Reverse;
use std::io;
use std::path::{Path, PathBuf, absolute};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, SystemTime};
use std::{fs, thread};

use sha2::{Digest, Sha256};
use vidshrink_core::edit::project::{EXTENSION, EditProject};

use crate::preset_files::read_text;

pub const FOLDER_NAME: &str = "duzenleyici-projeleri";
pub const AUTOSAVE_DELAY: Duration = Duration::from_secs(1);

const COMMIT_ATTEMPTS: u32 = 3;
const COMMIT_RETRY: Duration = Duration::from_millis(20);

pub fn read(path: &Path) -> Option<EditProject> {
    let full = absolute(path).ok()?;
    let folder = full.parent();
    EditProject::parse(&read_text(&full).ok()?, |stored| find_lut(stored, folder))
}

pub fn write(path: &Path, project: &EditProject) -> io::Result<()> {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let full = absolute(path)?;
    if let Some(folder) = full.parent() {
        fs::create_dir_all(folder)?;
    }
    let mut temp = full.clone().into_os_string();
    let number = NEXT.fetch_add(1, Ordering::Relaxed);
    temp.push(format!(".{}-{number}.tmp", std::process::id()));
    let temp = PathBuf::from(temp);
    fs::write(&temp, project.to_json())
        .and_then(|()| commit(&temp, &full))
        .inspect_err(|_| {
            let _ = fs::remove_file(&temp);
        })
}

fn commit(temp: &Path, full: &Path) -> io::Result<()> {
    for _ in 1..COMMIT_ATTEMPTS {
        if fs::rename(temp, full).is_ok() {
            return Ok(());
        }
        thread::sleep(COMMIT_RETRY);
    }
    fs::rename(temp, full)
}

pub fn find_lut(stored: &str, folder: Option<&Path>) -> Option<String> {
    if stored.trim().is_empty() {
        return None;
    }
    let path = Path::new(stored);
    let direct = if path.is_absolute() {
        Some(path.to_owned())
    } else {
        folder.map(|f| f.join(path))
    };
    let name = stored.rsplit(['/', '\\']).next().filter(|n| !n.is_empty());
    let beside = folder.zip(name).map(|(f, n)| f.join(n));
    [direct, beside]
        .into_iter()
        .flatten()
        .find(|p| p.is_file())
        .and_then(|p| absolute(p).ok()?.into_os_string().into_string().ok())
}

pub fn file_name(full_source: &str, ignore_case: bool) -> String {
    let key = if ignore_case {
        upper(full_source)
    } else {
        full_source.to_owned()
    };
    let hash = Sha256::digest(key.as_bytes());
    let mut name: String = hash[..16].iter().map(|b| format!("{b:02x}")).collect();
    name.push_str(EXTENSION);
    name
}

fn upper(text: &str) -> String {
    text.chars()
        .map(|c| {
            let mut all = c.to_uppercase();
            match (c, all.next(), all.next()) {
                ('ı', ..) => c,
                (_, Some(one), None) => one,
                _ => c,
            }
        })
        .collect()
}

fn same_path(a: &str, b: &str) -> bool {
    let (Ok(a), Ok(b)) = (absolute(a), absolute(b)) else {
        return false;
    };
    if cfg!(any(windows, target_os = "macos")) {
        upper(&a.to_string_lossy()) == upper(&b.to_string_lossy())
    } else {
        a == b
    }
}

pub struct EditProjectStore {
    folder: PathBuf,
    cap: usize,
}

impl EditProjectStore {
    pub const DEFAULT_CAP: usize = 50;

    pub fn new(folder: PathBuf, cap: usize) -> io::Result<Self> {
        if folder.to_string_lossy().trim().is_empty() || cap == 0 {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        Ok(Self { folder, cap })
    }

    pub fn folder(&self) -> &Path {
        &self.folder
    }

    pub fn path_for(&self, source: &str) -> io::Result<PathBuf> {
        let full = absolute(source)?;
        let name = file_name(&full.to_string_lossy(), cfg!(windows));
        Ok(self.folder.join(name))
    }

    pub fn save(&self, project: &EditProject) -> io::Result<()> {
        write(&self.path_for(&project.source.path)?, project)?;
        self.prune();
        Ok(())
    }

    pub fn load(&self, source: &str) -> Option<EditProject> {
        let project = read(&self.path_for(source).ok()?)?;
        same_path(&project.source.path, source).then_some(project)
    }

    pub fn prune(&self) -> usize {
        let Ok(entries) = fs::read_dir(&self.folder) else {
            return 0;
        };
        let mut files: Vec<_> = entries
            .flatten()
            .filter_map(|e| {
                let name = e.file_name().into_string().ok()?;
                let meta = e.metadata().ok()?;
                let changed = meta.modified().unwrap_or(SystemTime::UNIX_EPOCH);
                (meta.is_file() && name.ends_with(EXTENSION)).then_some((Reverse(changed), name))
            })
            .collect();
        files.sort();
        files
            .iter()
            .skip(self.cap)
            .filter(|(_, name)| fs::remove_file(self.folder.join(name)).is_ok())
            .count()
    }
}
