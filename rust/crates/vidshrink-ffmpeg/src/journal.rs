use std::collections::HashSet;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

use vidshrink_core::engine::queue::{JournalJob, read_journal, write_journal};

use crate::preset_files::{read_text, write_text};

pub const FOLDER_NAME: &str = "queue";

pub struct QueueJournal {
    folder: PathBuf,
    process_id: u32,
    owners: Mutex<Vec<(String, Vec<JournalJob>)>>,
}

impl QueueJournal {
    pub fn new(folder: PathBuf, process_id: u32) -> Self {
        Self {
            folder,
            process_id,
            owners: Mutex::default(),
        }
    }

    pub fn file(&self) -> PathBuf {
        self.folder.join(format!("{}.json", self.process_id))
    }

    pub fn update(&self, owner: &str, jobs: Vec<JournalJob>) -> io::Result<()> {
        let mut owners = self.owners.lock().unwrap_or_else(PoisonError::into_inner);
        match owners.iter_mut().find(|(name, _)| name == owner) {
            Some((_, current)) => *current = jobs,
            None => owners.push((owner.to_owned(), jobs)),
        }
        owners.retain(|(_, jobs)| !jobs.is_empty());
        if owners.is_empty() {
            return match fs::remove_file(self.file()) {
                Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
                _ => Ok(()),
            };
        }
        let all: Vec<JournalJob> = owners.iter().flat_map(|(_, jobs)| jobs).cloned().collect();
        write_text(&self.file(), &write_journal(&all))
    }

    pub fn take_orphans(
        &self,
        alive: impl Fn(u32) -> bool,
        exists: impl Fn(&Path) -> bool,
    ) -> Vec<JournalJob> {
        let Ok(entries) = fs::read_dir(&self.folder) else {
            return Vec::new();
        };
        let mut files: Vec<PathBuf> = entries.flatten().map(|e| e.path()).collect();
        files.sort();
        let mut taken = Vec::new();
        for file in files {
            let Some(id) = process_of(&file) else {
                continue;
            };
            if id == self.process_id || alive(id) {
                continue;
            }
            if let Ok(text) = read_text(&file) {
                taken.extend(read_journal(&text));
            }
            let _ = fs::remove_file(&file);
        }
        let mut seen = HashSet::new();
        taken.retain(|job: &JournalJob| {
            exists(Path::new(&job.path)) && seen.insert(job.path.to_uppercase())
        });
        taken
    }
}

fn process_of(file: &Path) -> Option<u32> {
    let stem = file.file_name()?.to_str()?.strip_suffix(".json")?;
    let digits = stem.bytes().all(|b| b.is_ascii_digit());
    stem.parse().ok().filter(|_| digits)
}

#[cfg(windows)]
pub fn is_alive(process_id: u32) -> bool {
    use windows_sys::Win32::Foundation::{
        CloseHandle, ERROR_ACCESS_DENIED, GetLastError, WAIT_TIMEOUT,
    };
    use windows_sys::Win32::System::Threading::{
        OpenProcess, PROCESS_SYNCHRONIZE, WaitForSingleObject,
    };

    // SAFETY: tanımlayıcı yalnız burada açılır, boş değilse bir kez kapatılır.
    unsafe {
        let process = OpenProcess(PROCESS_SYNCHRONIZE, 0, process_id);
        if process.is_null() {
            return GetLastError() == ERROR_ACCESS_DENIED;
        }
        let running = WaitForSingleObject(process, 0) == WAIT_TIMEOUT;
        CloseHandle(process);
        running
    }
}

#[cfg(not(windows))]
pub fn is_alive(process_id: u32) -> bool {
    use std::process::{Command, Stdio};

    Command::new("ps")
        .args(["-p", &process_id.to_string()])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map_or(true, |status| status.success())
}
