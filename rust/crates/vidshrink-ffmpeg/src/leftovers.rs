use std::fs::{self, File};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const PREFIX: &str = "vidshrink_";
const OWNER_PREFIX: &str = "vidshrink_sahip_";
const OWNER_SUFFIX: &str = ".kilit";
const FALLBACK: Duration = Duration::from_secs(3600);
const TICKS_PER_SECOND: u64 = 10_000_000;
const UNIX_EPOCH_TICKS: u64 = 621_355_968_000_000_000;

pub(crate) fn claim() {
    static LEASE: OnceLock<Option<File>> = OnceLock::new();
    LEASE.get_or_init(|| {
        let name = lease_name(std::process::id(), own_start_ticks());
        process::open_lease(&std::env::temp_dir().join(name)).ok()
    });
}

pub fn cleanup() {
    claim();
    cleanup_in(&std::env::temp_dir());
}

pub fn cleanup_in(folder: &Path) {
    let floor = live_owner_floor(folder);
    for (path, name) in files(folder) {
        if name.starts_with(PREFIX)
            && !name.starts_with(OWNER_PREFIX)
            && touched(&path).is_some_and(|time| time < floor)
        {
            let _ = fs::remove_file(path);
        }
    }
}

pub fn live_owner_floor(folder: &Path) -> SystemTime {
    let mut floor = None;
    for (path, name) in files(folder) {
        let Some((id, ticks)) = lease_of(&name) else {
            continue;
        };
        if is_owner_alive(id, ticks) {
            let started = from_ticks(ticks);
            floor = Some(floor.map_or(started, |f: SystemTime| f.min(started)));
        } else {
            let _ = fs::remove_file(path);
        }
    }
    floor.unwrap_or_else(|| SystemTime::now() - FALLBACK)
}

pub fn lease_name(process_id: u32, started_ticks: u64) -> String {
    format!("{OWNER_PREFIX}{process_id}_{started_ticks}{OWNER_SUFFIX}")
}

pub fn own_start_ticks() -> u64 {
    static STARTED: OnceLock<u64> = OnceLock::new();
    *STARTED.get_or_init(|| process::started(std::process::id()).unwrap_or_else(now_ticks))
}

fn now_ticks() -> u64 {
    let unix = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    UNIX_EPOCH_TICKS + (unix.as_nanos() / 100) as u64
}

fn is_owner_alive(id: u32, ticks: u64) -> bool {
    crate::journal::is_alive(id) && process::started(id).is_none_or(|started| started == ticks)
}

fn lease_of(name: &str) -> Option<(u32, u64)> {
    let (id, ticks) = name
        .strip_prefix(OWNER_PREFIX)?
        .strip_suffix(OWNER_SUFFIX)?
        .split_once('_')?;
    Some((id.parse().ok()?, ticks.parse().ok()?))
}

fn from_ticks(ticks: u64) -> SystemTime {
    let unix = ticks.saturating_sub(UNIX_EPOCH_TICKS);
    let nanos = (unix % TICKS_PER_SECOND) as u32 * 100;
    UNIX_EPOCH + Duration::new(unix / TICKS_PER_SECOND, nanos)
}

fn touched(path: &Path) -> Option<SystemTime> {
    let data = fs::metadata(path).ok()?;
    let written = data.modified().ok()?;
    Some(data.created().map_or(written, |c| c.max(written)))
}

fn files(folder: &Path) -> Vec<(PathBuf, String)> {
    let Ok(entries) = fs::read_dir(folder) else {
        return Vec::new();
    };
    entries
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_file()))
        .filter_map(|e| Some((e.path(), e.file_name().into_string().ok()?)))
        .collect()
}

#[cfg(windows)]
mod process {
    use std::fs::{File, OpenOptions};
    use std::io;
    use std::os::windows::fs::OpenOptionsExt;
    use std::path::Path;

    use windows_sys::Win32::Foundation::{CloseHandle, FILETIME};
    use windows_sys::Win32::Storage::FileSystem::FILE_FLAG_DELETE_ON_CLOSE;
    use windows_sys::Win32::System::Threading::{
        GetProcessTimes, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION,
    };

    const FILETIME_EPOCH_TICKS: u64 = 504_911_232_000_000_000;

    pub fn started(process_id: u32) -> Option<u64> {
        let mut times = [FILETIME::default(); 4];
        let [created, exited, kernel, user] = &mut times;
        // SAFETY: tutamaç yalnız burada açılır ve bir kez kapatılır; dört yapı da çağrı boyunca canlıdır.
        let read = unsafe {
            let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, process_id);
            if process.is_null() {
                return None;
            }
            let read = GetProcessTimes(process, created, exited, kernel, user);
            CloseHandle(process);
            read
        };
        let ticks = u64::from(created.dwHighDateTime) << 32 | u64::from(created.dwLowDateTime);
        (read != 0).then_some(ticks + FILETIME_EPOCH_TICKS)
    }

    pub fn open_lease(path: &Path) -> io::Result<File> {
        OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .custom_flags(FILE_FLAG_DELETE_ON_CLOSE)
            .open(path)
    }
}

#[cfg(not(windows))]
mod process {
    use std::fs::File;
    use std::io;
    use std::path::Path;

    pub fn started(_: u32) -> Option<u64> {
        None
    }

    pub fn open_lease(path: &Path) -> io::Result<File> {
        File::create(path)
    }
}
