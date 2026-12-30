use std::fs;
use std::io;
use std::path::{Path, PathBuf};

pub const FLAG: &str = "--yeni-pencere";
pub const ENGLISH_FLAG: &str = "--new-window";
pub const FOLDER_NAME: &str = "pencereler";

pub fn is_flag(arg: &str) -> bool {
    arg == FLAG || arg == ENGLISH_FLAG
}

pub fn requested<S: AsRef<str>>(args: &[S]) -> bool {
    args.iter().any(|a| is_flag(a.as_ref()))
}

pub fn without(args: Vec<String>) -> Vec<String> {
    args.into_iter().filter(|a| !is_flag(a)).collect()
}

pub fn arguments(target: Option<&str>) -> Vec<String> {
    [Some(FLAG), target.filter(|t| !t.trim().is_empty())]
        .into_iter()
        .flatten()
        .map(str::to_owned)
        .collect()
}

fn root(settings: &Path) -> PathBuf {
    settings.parent().unwrap_or(Path::new("")).join(FOLDER_NAME)
}

pub fn snapshot_folder(settings: &Path, process_id: u32) -> PathBuf {
    root(settings).join(process_id.to_string())
}

pub fn sweep(settings: &Path, own_id: u32, is_alive: impl Fn(u32) -> bool) -> usize {
    let Ok(entries) = fs::read_dir(root(settings)) else {
        return 0;
    };
    entries
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
        .filter(|e| {
            e.file_name()
                .to_str()
                .filter(|n| n.bytes().all(|b| b.is_ascii_digit()))
                .and_then(|n| n.parse().ok())
                .is_some_and(|id: u32| id != own_id && !is_alive(id))
        })
        .filter(|e| fs::remove_dir_all(e.path()).is_ok())
        .count()
}

#[derive(Debug)]
pub struct WindowSession {
    folder: PathBuf,
    settings: PathBuf,
}

impl WindowSession {
    pub fn enter(
        settings: &Path,
        process_id: u32,
        excluded: &[&str],
        is_alive: impl Fn(u32) -> bool,
    ) -> io::Result<Self> {
        let name = settings
            .file_name()
            .ok_or_else(|| io::Error::from(io::ErrorKind::InvalidInput))?;
        sweep(settings, process_id, is_alive);
        let folder = snapshot_folder(settings, process_id);
        fs::create_dir_all(&folder)?;
        let session = Self {
            settings: folder.join(name),
            folder,
        };
        let source = settings.parent().unwrap_or(Path::new(""));
        for entry in fs::read_dir(source).into_iter().flatten().flatten() {
            let name = entry.file_name();
            let name = name.to_string_lossy();
            let is_json = Path::new(&*name)
                .extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("json"));
            let skipped = excluded.iter().any(|x| x.eq_ignore_ascii_case(&name));
            if is_json && !skipped && entry.path().is_file() {
                let _ = fs::copy(entry.path(), session.folder.join(entry.file_name()));
            }
        }
        Ok(session)
    }

    pub fn settings_file(&self) -> &Path {
        &self.settings
    }
}

impl Drop for WindowSession {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.folder);
    }
}
