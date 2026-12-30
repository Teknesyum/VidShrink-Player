use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use vidshrink_core::update::BadgeState;
use vidshrink_update::store::now;
use vidshrink_update::{
    Folders, Install, Outcome, Progress, Request, Source, StageError, Staged, UpdateLock, stage,
};

#[derive(Debug, Clone)]
pub struct UpdateSnapshot {
    pub badge: Option<BadgeState>,
    pub busy: bool,
    pub fraction: f64,
    pub found_version: Option<String>,
    pub detail: Option<String>,
    pub ready: bool,
    pub error: Option<String>,
}

impl Default for UpdateSnapshot {
    fn default() -> Self {
        Self {
            badge: None,
            busy: false,
            fraction: 0.0,
            found_version: None,
            detail: None,
            ready: false,
            error: None,
        }
    }
}

struct Shared {
    snapshot: Mutex<UpdateSnapshot>,
    staged: Mutex<Option<Staged>>,
}

pub struct UpdateController {
    shared: Arc<Shared>,
    cancel: Arc<AtomicBool>,
}

impl Default for UpdateController {
    fn default() -> Self {
        Self {
            shared: Arc::new(Shared {
                snapshot: Mutex::new(UpdateSnapshot::default()),
                staged: Mutex::new(None),
            }),
            cancel: Arc::new(AtomicBool::new(false)),
        }
    }
}

impl UpdateController {
    pub fn snapshot(&self) -> UpdateSnapshot {
        self.shared
            .snapshot
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }

    pub fn is_busy(&self) -> bool {
        self.snapshot().busy
    }

    pub fn cancel(&self) {
        self.cancel.store(true, Ordering::Release);
    }

    pub fn check_and_stage(&self) {
        if self.is_busy() {
            return;
        }
        self.cancel.store(false, Ordering::Release);
        {
            let mut s = self
                .shared
                .snapshot
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            *s = UpdateSnapshot {
                badge: Some(BadgeState::Checking),
                busy: true,
                fraction: 0.0,
                found_version: None,
                detail: None,
                ready: false,
                error: None,
            };
        }

        let shared = Arc::clone(&self.shared);
        let cancel = Arc::clone(&self.cancel);
        thread::spawn(move || {
            let Some((install, health)) = locate_install_and_health() else {
                let mut s = shared.snapshot.lock().unwrap_or_else(|e| e.into_inner());
                s.busy = false;
                s.badge = Some(BadgeState::UpToDate);
                s.detail = Some(BadgeState::UpToDate.compose("portable", now()));
                return;
            };
            let lock = match UpdateLock::take(&install.base, Duration::from_secs(3)) {
                Ok(Some(l)) => l,
                Ok(None) => {
                    let mut s = shared.snapshot.lock().unwrap_or_else(|e| e.into_inner());
                    s.busy = false;
                    s.badge = Some(BadgeState::Offline);
                    return;
                }
                Err(err) => {
                    let mut s = shared.snapshot.lock().unwrap_or_else(|e| e.into_inner());
                    s.busy = false;
                    s.error = Some(err.to_string());
                    return;
                }
            };
            let source = Source::from_environment();
            let rid = current_rid();
            let req = Request {
                install: &install,
                rid,
                source: &source,
                throttle: None,
                cancel: &cancel,
                health: &health,
            };
            let shared_prog = Arc::clone(&shared);
            let mut on_progress = |p: Progress| {
                let mut s = shared_prog
                    .snapshot
                    .lock()
                    .unwrap_or_else(|e| e.into_inner());
                s.fraction = p.part();
                match p {
                    Progress::Checking => s.badge = Some(BadgeState::Checking),
                    Progress::Found { version, .. } => {
                        s.badge = Some(BadgeState::Downloading);
                        s.found_version = Some(version);
                    }
                    Progress::Receiving { .. } | Progress::Unpacked { .. } => {
                        s.badge = Some(BadgeState::Downloading);
                    }
                }
            };
            let outcome = stage(&lock, req, &mut on_progress);
            let mut s = shared.snapshot.lock().unwrap_or_else(|e| e.into_inner());
            s.busy = false;
            match outcome {
                Ok(Outcome::Current(ver)) => {
                    s.badge = Some(BadgeState::UpToDate);
                    s.found_version = Some(ver);
                    s.fraction = 1.0;
                }
                Ok(Outcome::Ready(staged)) => {
                    s.badge = Some(BadgeState::Ready);
                    s.found_version = Some(staged.manifest.version.clone());
                    s.fraction = 1.0;
                    s.ready = true;
                    *shared.staged.lock().unwrap_or_else(|e| e.into_inner()) = Some(*staged);
                }
                Err(StageError::Cancelled) => {
                    s.badge = None;
                }
                Err(StageError::Unreachable(_)) => {
                    s.badge = Some(BadgeState::Offline);
                }
                Err(err) => {
                    s.badge = None;
                    s.error = Some(err.to_string());
                }
            }
        });
    }

    pub fn apply_ready(&self) -> Result<String, String> {
        let staged = self
            .shared
            .staged
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .take()
            .ok_or_else(|| "Hazır güncelleme yok.".to_string())?;
        let Some((install, health)) = locate_install_and_health() else {
            return Err("Kurulum klasörü bulunamadı.".to_string());
        };
        let lock = UpdateLock::take(&install.base, Duration::from_secs(5))
            .map_err(|e| e.to_string())?
            .ok_or_else(|| "Güncelleme kilidi alınamadı.".to_string())?;
        let installed = install
            .apply(&lock, &staged, &health)
            .map_err(|e| e.to_string())?;
        let mut s = self
            .shared
            .snapshot
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        s.ready = false;
        s.badge = Some(BadgeState::Installing);
        Ok(installed.version)
    }
}

fn current_rid() -> &'static str {
    #[cfg(all(target_os = "windows", target_arch = "aarch64"))]
    {
        "win-arm64"
    }
    #[cfg(all(target_os = "windows", not(target_arch = "aarch64")))]
    {
        "win-x64"
    }
    #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
    {
        "osx-arm64"
    }
    #[cfg(all(target_os = "macos", not(target_arch = "aarch64")))]
    {
        "osx-x64"
    }
    #[cfg(all(
        not(target_os = "windows"),
        not(target_os = "macos"),
        target_arch = "aarch64"
    ))]
    {
        "linux-arm64"
    }
    #[cfg(all(
        not(target_os = "windows"),
        not(target_os = "macos"),
        not(target_arch = "aarch64")
    ))]
    {
        "linux-x64"
    }
}

fn locate_install_and_health() -> Option<(Install, PathBuf)> {
    let exe = std::env::current_exe().ok()?;
    let app = exe.parent()?.to_path_buf();
    let base = app.parent()?.to_path_buf();
    let folders = Folders::locate(&app)?;
    let health = folders.health_file();
    if !has_launcher(&base) {
        return None;
    }
    Some((Install { base, app }, health))
}

fn has_launcher(base: &Path) -> bool {
    #[cfg(windows)]
    {
        base.join(vidshrink_update::launch::LAUNCHER_EXECUTABLE)
            .is_file()
    }
    #[cfg(not(windows))]
    {
        let _ = base;
        false
    }
}

#[cfg(all(test, windows))]
mod tests {
    use std::ffi::OsString;
    use std::fs;
    use vidshrink_update::handover::COPY_JOURNAL;
    use vidshrink_update::launch::{LAUNCHED_VARIABLE, LAUNCHER_EXECUTABLE, hand_over};

    #[test]
    fn hand_over_redirects_to_launcher_when_pending_in_installed_copy() {
        if std::env::var_os(LAUNCHED_VARIABLE).is_some() {
            return;
        }
        let root =
            std::env::temp_dir().join(format!("vidshrink-handover-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let app = root.join("app");
        fs::create_dir_all(&app).expect("create app dir");

        let cmd_exe = std::env::var_os("COMSPEC")
            .map(std::path::PathBuf::from)
            .unwrap_or_else(|| std::path::PathBuf::from(r"C:\Windows\System32\cmd.exe"));
        fs::copy(&cmd_exe, root.join(LAUNCHER_EXECUTABLE)).expect("copy dummy launcher");
        fs::write(app.join(COPY_JOURNAL), "{}").expect("write pending marker");

        let args = vec![OsString::from("/c"), OsString::from("exit 0")];
        let handed = hand_over(&app, &args).expect("hand_over call");
        assert!(handed);

        let _ = fs::remove_dir_all(&root);
    }
}
