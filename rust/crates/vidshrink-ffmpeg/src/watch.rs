use std::collections::{HashMap, HashSet};
use std::ffi::OsString;
use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Component, MAIN_SEPARATOR, Path, PathBuf, Prefix, absolute};
use std::sync::{LazyLock, Mutex, PoisonError};
use std::thread;
use std::time::{Duration, Instant, SystemTime};

use sha2::{Digest, Sha256};
use vidshrink_core::engine::watch::{
    DEFAULT_INTERVAL_TICKS, FileStamp, STATE_FILE_NAME, STATE_KEY_LENGTH, StateFiles,
    StateLocation, WatchFiles, WatchFolder, WatchHost, WatchOptions, WatchState, open_state,
};
use vidshrink_core::metin::upper;

use crate::edit_assets::utc_ticks;
use crate::preset_files::read_text;
use crate::tools::Cancel;

pub const IGNORE_CASE: bool = cfg!(any(windows, target_os = "macos"));
pub const PARTIAL_PREFIX: &str = "vidshrink_partial_";
pub const SHORT_PATH_LENGTH: usize = 44;
const WAIT_SLICE: Duration = Duration::from_millis(50);

pub fn full_path(path: &Path) -> io::Result<PathBuf> {
    let mut full = PathBuf::new();
    for part in absolute(path)?.components() {
        match part {
            Component::ParentDir => {
                full.pop();
            }
            Component::CurDir => {}
            other => full.push(other),
        }
    }
    Ok(full)
}

fn fold(path: &str, ignore_case: bool) -> String {
    if ignore_case {
        upper(path)
    } else {
        path.to_owned()
    }
}

fn folded(path: &Path, ignore_case: bool) -> io::Result<String> {
    Ok(fold(&full_path(path)?.to_string_lossy(), ignore_case))
}

pub fn same_folder(a: &Path, b: &Path) -> io::Result<bool> {
    Ok(folded(a, IGNORE_CASE)? == folded(b, IGNORE_CASE)?)
}

pub fn state_key(folder: &Path, ignore_case: bool) -> io::Result<String> {
    let digest = Sha256::digest(folded(folder, ignore_case)?.as_bytes());
    let mut key: String = digest.iter().map(|b| format!("{b:02x}")).collect();
    key.truncate(STATE_KEY_LENGTH);
    Ok(key)
}

pub fn state_candidates(
    folder: &Path,
    output: &Path,
    fallback: Option<&Path>,
) -> io::Result<Vec<String>> {
    let key = state_key(folder, IGNORE_CASE)?;
    let mut paths = vec![
        folder.join(STATE_FILE_NAME),
        output.join(format!(".vidshrink-izle-{key}.json")),
    ];
    paths.extend(fallback.map(|f| f.join(format!("izle-{key}.json"))));
    Ok(paths
        .iter()
        .map(|p| p.to_string_lossy().into_owned())
        .collect())
}

fn write_atomic(path: &Path, text: &str) -> io::Result<()> {
    let mut temp: OsString = path.into();
    temp.push(".tmp");
    let temp = PathBuf::from(temp);
    let write = || {
        let mut file = File::create(&temp)?;
        file.write_all(text.as_bytes())?;
        file.sync_all()
    };
    write()
        .and_then(|()| fs::rename(&temp, path))
        .inspect_err(|_| {
            let _ = fs::remove_file(&temp);
        })
}

#[derive(Debug, Clone, Copy, Default)]
pub struct Disk;

impl StateFiles for Disk {
    fn exists(&self, path: &str) -> bool {
        Path::new(path).is_file()
    }

    fn read(&self, path: &str) -> io::Result<String> {
        match read_text(Path::new(path)) {
            Err(error) if error.kind() == io::ErrorKind::InvalidData => Ok(String::new()),
            other => other,
        }
    }

    fn can_write(&self, path: &str) -> bool {
        let probe = PathBuf::from(format!("{path}.yoklama"));
        let write = || {
            if let Some(folder) = probe.parent() {
                fs::create_dir_all(folder)?;
            }
            write_atomic(&probe, "")?;
            fs::remove_file(&probe)
        };
        write().is_ok()
    }

    fn rename(&self, from: &str, to: &str) -> io::Result<()> {
        fs::rename(from, to)
    }
}

impl WatchFiles for Disk {
    fn list(&self, folder: &str) -> Vec<String> {
        let Ok(entries) = fs::read_dir(folder) else {
            return Vec::new();
        };
        entries
            .flatten()
            .filter(|e| e.path().is_file())
            .filter_map(|e| e.path().to_str().map(str::to_owned))
            .collect()
    }

    fn stat(&self, path: &str) -> Option<FileStamp> {
        let file = fs::metadata(path).ok().filter(fs::Metadata::is_file)?;
        Some(FileStamp {
            length: i64::try_from(file.len()).ok()?,
            modified_utc_ticks: utc_ticks(file.modified().ok()?),
        })
    }

    fn is_locked(&self, path: &str) -> bool {
        let mut options = File::options();
        options.read(true);
        #[cfg(windows)]
        std::os::windows::fs::OpenOptionsExt::share_mode(
            &mut options,
            windows_sys::Win32::Storage::FileSystem::FILE_SHARE_READ,
        );
        options.open(path).is_err()
    }
}

pub struct DiskHost<'a> {
    pub cancel: &'a Cancel,
}

impl WatchFiles for DiskHost<'_> {
    fn list(&self, folder: &str) -> Vec<String> {
        Disk.list(folder)
    }

    fn stat(&self, path: &str) -> Option<FileStamp> {
        Disk.stat(path)
    }

    fn is_locked(&self, path: &str) -> bool {
        Disk.is_locked(path)
    }
}

impl WatchHost for DiskHost<'_> {
    fn now_utc_ticks(&self) -> i64 {
        now()
    }

    fn is_canceled(&self) -> bool {
        self.cancel.is_canceled()
    }

    fn wait(&self, ticks: i64) {
        wait(self.cancel, ticks);
    }

    fn save(&self, path: &str, text: &str) -> io::Result<()> {
        write_atomic(Path::new(path), text)
    }

    fn discard(&self, path: &str) {
        let _ = fs::remove_file(path);
    }
}

fn now() -> i64 {
    utc_ticks(SystemTime::now())
}

fn wait(cancel: &Cancel, ticks: i64) {
    let total = Duration::from_nanos(u64::try_from(ticks).unwrap_or(0).saturating_mul(100));
    let started = Instant::now();
    while !cancel.is_canceled() {
        let left = total.saturating_sub(started.elapsed());
        if left.is_zero() {
            return;
        }
        thread::sleep(left.min(WAIT_SLICE));
    }
}

pub fn open_disk_state(
    folder: &Path,
    output: &Path,
    fallback: Option<&Path>,
) -> io::Result<StateLocation> {
    open_state(&Disk, &state_candidates(folder, output, fallback)?, now())
}

static OWN: LazyLock<Mutex<HashSet<String>>> = LazyLock::new(Mutex::default);

fn own_key(path: &Path) -> Option<String> {
    folded(path, IGNORE_CASE).ok()
}

pub fn mark_own(path: &Path) {
    if let Some(key) = own_key(path) {
        let mut own = OWN.lock().unwrap_or_else(PoisonError::into_inner);
        own.insert(key);
    }
}

pub fn is_own(path: &Path) -> bool {
    let partial = path
        .file_name()
        .is_some_and(|n| upper(&n.to_string_lossy()).starts_with(&upper(PARTIAL_PREFIX)));
    partial
        || own_key(path).is_some_and(|key| {
            let own = OWN.lock().unwrap_or_else(PoisonError::into_inner);
            own.contains(&key)
        })
}

#[derive(Default)]
struct Sieve(HashMap<String, FileStamp>);

impl Sieve {
    fn remember(&mut self, path: &str) {
        if let Some(stamp) = Disk.stat(path) {
            self.0.insert(fold(path, IGNORE_CASE), stamp);
        }
    }

    fn is_fresh(&self, path: &str) -> bool {
        if is_own(Path::new(path)) {
            return false;
        }
        match self.0.get(&fold(path, IGNORE_CASE)) {
            Some(known) => Disk.stat(path) != Some(*known),
            None => true,
        }
    }
}

impl WatchFiles for Sieve {
    fn list(&self, folder: &str) -> Vec<String> {
        let mut files = Disk.list(folder);
        files.retain(|f| self.is_fresh(f));
        files
    }

    fn stat(&self, path: &str) -> Option<FileStamp> {
        Disk.stat(path)
    }

    fn is_locked(&self, path: &str) -> bool {
        Disk.is_locked(path)
    }
}

pub struct QueueWatch {
    watch: WatchFolder,
    sieve: Sieve,
}

impl QueueWatch {
    pub fn new(folder: &Path) -> io::Result<Self> {
        Self::with_interval(folder, DEFAULT_INTERVAL_TICKS)
    }

    pub fn with_interval(folder: &Path, ticks: i64) -> io::Result<Self> {
        let folder = full_path(folder)?.to_string_lossy().into_owned();
        let mut sieve = Sieve::default();
        for path in Disk.list(&folder) {
            sieve.remember(&path);
        }
        let options = WatchOptions {
            folder,
            state_path: String::new(),
            interval_ticks: ticks,
            stable_ticks: ticks,
            once: false,
            ignore_case: IGNORE_CASE,
        };
        Ok(Self {
            watch: WatchFolder::new(options, WatchState::default()),
            sieve,
        })
    }

    pub fn folder(&self) -> &str {
        &self.watch.options().folder
    }

    pub fn step(&mut self, now_utc_ticks: i64) -> Option<Vec<PathBuf>> {
        if !Path::new(self.folder()).is_dir() {
            return None;
        }
        let ready = self.watch.poll(&self.sieve, now_utc_ticks, &mut |_| {});
        for path in &ready {
            self.sieve.remember(path);
        }
        Some(ready.into_iter().map(PathBuf::from).collect())
    }

    pub fn run(mut self, cancel: &Cancel, mut found: impl FnMut(PathBuf), lost: impl FnOnce()) {
        while !cancel.is_canceled() {
            let Some(ready) = self.step(now()) else {
                lost();
                return;
            };
            ready.into_iter().for_each(&mut found);
            wait(cancel, self.watch.options().interval_ticks);
        }
    }
}

pub fn shorten(path: &str, max: usize) -> String {
    let length = |text: &str| text.encode_utf16().count();
    if length(path) <= max {
        return path.to_owned();
    }
    let mut root = PathBuf::new();
    let mut parts = Vec::new();
    let mut share = false;
    for part in Path::new(path).components() {
        match part {
            Component::Prefix(prefix) => {
                share = matches!(prefix.kind(), Prefix::UNC(..) | Prefix::VerbatimUNC(..));
                root.push(part);
            }
            Component::RootDir if share => {}
            Component::RootDir => root.push(part),
            other => parts.push(other.as_os_str().to_string_lossy()),
        }
    }
    let root = root.to_string_lossy();
    let mut tail = String::new();
    for part in parts.iter().rev() {
        let next = format!("{MAIN_SEPARATOR}{part}{tail}");
        if !tail.is_empty() && length(&root) + 1 + length(&next) > max {
            break;
        }
        tail = next;
    }
    format!("{root}…{tail}")
}
