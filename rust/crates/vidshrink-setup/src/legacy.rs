use std::collections::HashSet;
use std::env;
use std::fs;
use std::io;
use std::os::windows::fs::MetadataExt;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use vidshrink_core::setup::identity::{APP_FOLDER, FOLDER, legacy};
use vidshrink_core::setup::paths::{
    join, normalize, parent, programs, same, same_text, starts_with, under_programs,
};
use vidshrink_core::setup::roots::DEFAULT;
use vidshrink_core::setup::{ClassesRoot, Registry, Texts, Value};
use vidshrink_core::update::health;
use vidshrink_update::install::APPLIED_MARKER;
use vidshrink_update::paths::{SETTINGS_PATH_VARIABLE, is_portable};
use vidshrink_update::store::{APP_VERSION_MARKER, now, record_failure};
use vidshrink_update::{Folders, UpdateLock};
use windows_sys::Win32::Storage::FileSystem::{
    FILE_ATTRIBUTE_DIRECTORY, FILE_ATTRIBUTE_REPARSE_POINT,
};
use windows_sys::Win32::System::Threading::CREATE_NO_WINDOW;

use crate::host::Shortcuts;
use crate::registry::UserRegistry;
use crate::shortcuts::ShellShortcuts;
use crate::{process, system};

pub const MOVED_MARKER: &str = "moved-to.txt";
pub const DATA_COPY_FAILED: &str = "goc-veri-dustu";
pub const UNINSTALLER_MISSING: &str = "goc-eski-kaldirici-yok";
pub const PROCESSES_STILL_RUNNING: &str = "goc-eski-surec-kapanmadi";
pub const UPDATE_LOCK_BUSY: &str = "goc-kilit-alinamadi";
pub const UNINSTALL_FAILED: &str = "goc-kaldirma-dustu";
pub const LEFTOVER_PROCESS_RUNNING: &str = "goc-artik-eski-surec-acik";
pub const LEFTOVER_LOCKED: &str = "goc-artik-kilitli";

const POLL: Duration = Duration::from_secs(1);
const LOCK_WAIT: Duration = Duration::from_secs(30);
const RUN_WAIT: Duration = Duration::from_secs(120);
const RUN_POLL: Duration = Duration::from_millis(100);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DataFolder {
    pub old: PathBuf,
    pub new: PathBuf,
}

pub fn data_folders(roaming: &Path, local: &Path) -> Vec<DataFolder> {
    let mut folders = Vec::new();
    for root in [roaming, local] {
        let pair = DataFolder {
            old: root.join(legacy::FOLDER),
            new: root.join(FOLDER),
        };
        if !root.as_os_str().is_empty() && !folders.contains(&pair) {
            folders.push(pair);
        }
    }
    folders
}

pub fn excluded(name: &str) -> bool {
    [
        health::FILE_NAME,
        APPLIED_MARKER,
        MOVED_MARKER,
        legacy::SETUP,
    ]
    .iter()
    .any(|excluded| same_text(name, excluded))
        || name
            .rsplit_once('.')
            .and_then(|(head, _)| head.rfind('.'))
            .is_some_and(|dot| same_text(&name[dot + 1..], health::FILE_NAME))
}

pub fn migrate_data(folders: &[DataFolder], health: &Path) -> bool {
    let mut moved = true;
    for folder in folders {
        if let Err(e) = copy_data(folder) {
            fail(health, &format!("{DATA_COPY_FAILED}={:?}", e.kind()));
            moved = false;
        }
    }
    moved
}

fn copy_data(folder: &DataFolder) -> io::Result<()> {
    let marker = folder.old.join(MOVED_MARKER);
    if !folder.old.is_dir() || marker.is_file() || same(&text(&folder.old), &text(&folder.new)) {
        return Ok(());
    }
    copy_tree(&folder.old, &folder.new)?;
    fs::write(marker, text(&folder.new))
}

fn copy_tree(source: &Path, target: &Path) -> io::Result<()> {
    fs::create_dir_all(target)?;
    for entry in fs::read_dir(source)? {
        let entry = entry?;
        let destination = target.join(entry.file_name());
        if entry.path().is_dir() {
            if !is_link(&entry.path())? {
                copy_tree(&entry.path(), &destination)?;
            }
        } else if !excluded(&entry.file_name().to_string_lossy()) && !destination.exists() {
            copy_whole(&entry.path(), &destination)?;
        }
    }
    Ok(())
}

fn copy_whole(source: &Path, destination: &Path) -> io::Result<()> {
    let mut partial = destination.as_os_str().to_owned();
    partial.push(format!(".{}.tmp", std::process::id()));
    let partial = PathBuf::from(partial);
    fs::copy(source, &partial)
        .and_then(|_| fs::rename(&partial, destination))
        .inspect_err(|_| {
            let _ = fs::remove_file(&partial);
        })
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LegacyInstall {
    pub root: String,
    pub uninstaller: PathBuf,
    pub registered: Option<String>,
}

pub fn legacy_default_root(local: &str) -> String {
    join(&programs(local), legacy::FOLDER)
}

pub fn find(key: bool, location: Option<&str>, local: &str) -> Option<LegacyInstall> {
    let fallback = legacy_default_root(local);
    let registered = location
        .map(|location| location.trim().trim_matches('"'))
        .filter(|location| !location.is_empty())
        .map(str::to_owned);
    if !key && !Path::new(&fallback).is_dir() {
        return None;
    }
    Some(LegacyInstall {
        root: registered.clone().unwrap_or(fallback),
        uninstaller: Path::new(local).join(legacy::FOLDER).join(legacy::SETUP),
        registered,
    })
}

fn within(path: &str, folder: &str) -> bool {
    let (path, folder) = (normalize(path), normalize(folder));
    same_text(&path, &folder) || starts_with(&path, &(folder + "\\"))
}

impl LegacyInstall {
    pub fn runs(&self, app_folder: &str) -> bool {
        within(app_folder, &self.root)
    }

    pub fn arguments(&self) -> [&str; 3] {
        ["--uninstall", "--install-root", &self.root]
    }
}

pub struct Cleanup {
    pub local: String,
    pub app_folder: String,
    pub moved_marker: PathBuf,
    pub health: PathBuf,
    pub shortcuts: Vec<PathBuf>,
    pub process_wait: Duration,
    pub key_exists: Box<dyn Fn() -> bool>,
    pub running: Box<dyn Fn() -> bool>,
    pub delay: Box<dyn Fn(Duration)>,
    pub lock: Box<dyn Fn() -> Option<UpdateLock>>,
    pub run: Box<RunUninstaller>,
    pub target: Box<ReadTarget>,
}

pub type RunUninstaller = dyn Fn(&Path, &[&str]) -> Option<i32>;
pub type ReadTarget = dyn Fn(&Path) -> Option<String>;

fn fail(health: &Path, reason: &str) -> bool {
    let _ = record_failure(health, now(), reason);
    false
}

impl Cleanup {
    pub fn run(&self, install: &LegacyInstall) -> bool {
        let present = (self.key_exists)() || install.uninstaller.is_file();
        let uninstalled = !present || self.uninstall(install);
        let cleared = self.clear(install);
        uninstalled && cleared
    }

    pub fn uninstall(&self, install: &LegacyInstall) -> bool {
        if !install.uninstaller.is_file() {
            return fail(&self.health, UNINSTALLER_MISSING);
        }
        let mut waited = Duration::ZERO;
        while (self.running)() {
            if waited >= self.process_wait {
                return fail(&self.health, PROCESSES_STILL_RUNNING);
            }
            (self.delay)(POLL);
            waited += POLL;
        }
        let Some(_lock) = (self.lock)() else {
            return fail(&self.health, UPDATE_LOCK_BUSY);
        };
        match (self.run)(&install.uninstaller, &install.arguments()) {
            Some(0) => true,
            code => {
                let code = code.map_or("yok".to_owned(), |code| code.to_string());
                fail(&self.health, &format!("{UNINSTALL_FAILED}={code}"))
            }
        }
    }

    pub fn leftover_root(&self, install: &LegacyInstall) -> Option<String> {
        let root = normalize(&install.root);
        let known = same(&root, &legacy_default_root(&self.local))
            || install.registered.as_ref().is_some_and(|r| same(&root, r));
        let app = normalize(&self.app_folder);
        let own = install.runs(&app)
            || within(&root, &app)
            || parent(&app).is_some_and(|base| within(&root, base));
        let safe = known
            && under_programs(&root, &self.local)
            && !own
            && !(self.key_exists)()
            && self.moved_marker.is_file()
            && identity(&root).iter().any(|file| file.is_file());
        safe.then_some(root)
    }

    pub fn clear(&self, install: &LegacyInstall) -> bool {
        if !Path::new(&install.root).is_dir() {
            return true;
        }
        let Some(root) = self.leftover_root(install) else {
            return true;
        };
        if (self.running)() {
            return fail(&self.health, LEFTOVER_PROCESS_RUNNING);
        }
        let folder = Path::new(&root);
        let keep: HashSet<PathBuf> = identity(&root)
            .into_iter()
            .filter(|file| file.is_file())
            .collect();
        let mut failed = self.remove_shortcuts(&root) + sweep(folder, &keep);
        if failed == 0 {
            failed += keep
                .iter()
                .map(|file| count(fs::remove_file(file)))
                .sum::<u32>();
        }
        if failed == 0 {
            failed += sweep(folder, &HashSet::new());
        }
        failed == 0 || fail(&self.health, &format!("{LEFTOVER_LOCKED}={failed}"))
    }

    fn remove_shortcuts(&self, root: &str) -> u32 {
        let mut failed = 0;
        for shortcut in self.shortcuts.iter().filter(|link| link.is_file()) {
            if !(self.target)(shortcut).is_some_and(|target| within(&target, root)) {
                continue;
            }
            let removed = count(fs::remove_file(shortcut));
            failed += removed;
            let folder = shortcut.parent().filter(|folder| {
                folder
                    .file_name()
                    .is_some_and(|name| same_text(&name.to_string_lossy(), legacy::FOLDER))
            });
            if removed == 0
                && let Some(folder) = folder
            {
                failed += match fs::read_dir(folder).map(|mut entries| entries.next().is_none()) {
                    Ok(true) => count(fs::remove_dir(folder)),
                    Ok(false) => 0,
                    Err(_) => 1,
                };
            }
        }
        failed
    }
}

fn identity(root: &str) -> [PathBuf; 2] {
    let root = Path::new(root);
    [
        root.join(legacy::LAUNCHER),
        root.join(APP_FOLDER).join(legacy::APP),
    ]
}

fn text(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

fn is_link(path: &Path) -> io::Result<bool> {
    let attributes = fs::symlink_metadata(path)?.file_attributes();
    Ok(attributes & FILE_ATTRIBUTE_REPARSE_POINT != 0)
}

fn count(result: io::Result<()>) -> u32 {
    match result {
        Ok(()) => 0,
        Err(e) if e.kind() == io::ErrorKind::NotFound => 0,
        Err(_) => 1,
    }
}

fn sweep(folder: &Path, keep: &HashSet<PathBuf>) -> u32 {
    let entries = fs::read_dir(folder).and_then(|entries| entries.collect::<io::Result<Vec<_>>>());
    let entries = match entries {
        Ok(entries) => entries,
        Err(e) => return count(Err(e)),
    };
    let mut failed = 0;
    for path in entries.into_iter().map(|entry| entry.path()) {
        failed += match fs::symlink_metadata(&path).map(|m| m.file_attributes()) {
            Err(e) => count(Err(e)),
            Ok(attributes) => {
                let link = attributes & FILE_ATTRIBUTE_REPARSE_POINT != 0;
                let directory = attributes & FILE_ATTRIBUTE_DIRECTORY != 0;
                match (directory, link) {
                    (true, true) => count(fs::remove_dir(&path)),
                    (true, false) => sweep(&path, keep),
                    (false, _) if keep.contains(&path) => 0,
                    (false, _) => count(fs::remove_file(&path)),
                }
            }
        };
    }
    if failed == 0 && !keep.iter().any(|file| file.starts_with(folder)) {
        failed += count(fs::remove_dir(folder));
    }
    failed
}

fn run_uninstaller(executable: &Path, arguments: &[&str]) -> Option<i32> {
    let mut child = Command::new(executable)
        .args(arguments)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()
        .ok()?;
    let deadline = Instant::now() + RUN_WAIT;
    loop {
        if let Some(status) = child.try_wait().ok()? {
            return status.code();
        }
        if Instant::now() >= deadline {
            return None;
        }
        thread::sleep(RUN_POLL);
    }
}

fn legacy_key() -> String {
    let current = ClassesRoot::new(DEFAULT).uninstall_key();
    join(parent(&current).unwrap_or_default(), legacy::UNINSTALL_KEY)
}

pub fn on_start(app_folder: &Path) {
    let redirected = env::var_os(SETTINGS_PATH_VARIABLE)
        .is_some_and(|value| !value.to_string_lossy().trim().is_empty());
    if redirected || is_portable(app_folder) || !app_folder.join(APP_VERSION_MARKER).is_file() {
        return;
    }
    let Some(folders) = Folders::locate(app_folder) else {
        return;
    };
    let (Some(roaming), Some(local)) = (folders.roaming.parent(), folders.local.parent()) else {
        return;
    };
    let health = folders.health_file();
    if !migrate_data(&data_folders(roaming, local), &health)
        || !UserRegistry.exists(&ClassesRoot::new(DEFAULT).uninstall_key())
    {
        return;
    }
    let key = legacy_key();
    let location = match UserRegistry.get(&key, "InstallLocation") {
        Some(Value::Text(location) | Value::Expand(location)) => Some(location),
        _ => None,
    };
    let local = text(local);
    let app = text(app_folder);
    let found = find(UserRegistry.exists(&key), location.as_deref(), &local);
    let Some(install) = found.filter(|install| !install.runs(&app)) else {
        return;
    };
    let moved_marker = roaming.join(legacy::FOLDER).join(MOVED_MARKER);
    let base = app_folder.parent().unwrap_or(app_folder).to_owned();
    thread::spawn(move || {
        let (desktop, programs) = system::shortcut_folders();
        let cleanup = Cleanup {
            local,
            app_folder: app,
            moved_marker,
            health,
            shortcuts: [
                desktop.map(|folder| folder.join(legacy::SHORTCUT)),
                programs.map(|folder| folder.join(legacy::FOLDER).join(legacy::SHORTCUT)),
            ]
            .into_iter()
            .flatten()
            .collect(),
            process_wait: RUN_WAIT,
            key_exists: Box::new(move || UserRegistry.exists(&key)),
            running: Box::new(|| process::running(&[legacy::APP, legacy::LAUNCHER])),
            delay: Box::new(thread::sleep),
            lock: Box::new(move || UpdateLock::take(&base, LOCK_WAIT).ok().flatten()),
            run: Box::new(run_uninstaller),
            target: Box::new(|link| {
                let texts = Texts::new("en");
                ShellShortcuts { texts }.target(link)
            }),
        };
        cleanup.run(&install);
    });
}
