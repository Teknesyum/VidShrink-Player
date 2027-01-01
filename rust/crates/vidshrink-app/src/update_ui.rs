use std::path::{Path, PathBuf};
#[cfg(any(windows, target_os = "macos"))]
use std::process::Command;
#[cfg(target_os = "macos")]
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use vidshrink_core::update::BadgeState;
use vidshrink_update::{
    Folders, Install, Outcome, Progress, Request, Source, StageError, Staged, UpdateLock, stage,
};

pub const UPDATE_DISABLED_ENV: &str = "VIDSHRINK_UPDATE_DISABLED";

pub fn is_auto_update_allowed(auto_update: bool, env_disabled: Option<&str>) -> bool {
    auto_update && env_disabled.map(str::trim) != Some("1")
}

#[cfg_attr(not(any(target_os = "macos", test)), allow(dead_code))]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MacUpdateDecision {
    Disabled,
    ManualDownload,
    SelfUpdate,
}

pub fn decide_mac_startup_discard(is_extra_window: bool, env_disabled: Option<&str>) -> bool {
    !is_extra_window && env_disabled.map(str::trim) != Some("1")
}

#[cfg_attr(not(any(target_os = "macos", test)), allow(dead_code))]
pub fn decide_mac_update(
    is_extra_window: bool,
    env_disabled: Option<&str>,
    auto_update: bool,
    has_bundle: bool,
    can_swap: bool,
) -> MacUpdateDecision {
    if is_extra_window || env_disabled.map(str::trim) == Some("1") || !auto_update {
        return MacUpdateDecision::Disabled;
    }
    if !has_bundle || !can_swap {
        return MacUpdateDecision::ManualDownload;
    }
    MacUpdateDecision::SelfUpdate
}

#[cfg_attr(not(any(target_os = "macos", test)), allow(dead_code))]
pub fn decide_mac_manual_stage(
    is_extra_window: bool,
    env_disabled: Option<&str>,
    has_bundle: bool,
    can_swap: bool,
) -> MacUpdateDecision {
    if is_extra_window || env_disabled.map(str::trim) == Some("1") {
        return MacUpdateDecision::Disabled;
    }
    if !has_bundle || !can_swap {
        return MacUpdateDecision::ManualDownload;
    }
    MacUpdateDecision::SelfUpdate
}

#[cfg_attr(not(any(target_os = "macos", test)), allow(dead_code))]
pub const MAC_RELAUNCH_SCRIPT: &str = "i=0; while kill -0 \"$1\" 2>/dev/null && [ \"$i\" -lt 100 ]; do sleep 0.1; i=$((i+1)); done; exec /usr/bin/open -n \"$2\"";

#[cfg_attr(not(any(target_os = "macos", test)), allow(dead_code))]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MacRelaunchPlan {
    pub program: String,
    pub args: Vec<String>,
}

#[cfg_attr(not(any(target_os = "macos", test)), allow(dead_code))]
pub fn decide_mac_relaunch(
    relaunch: bool,
    commit_ok: bool,
    bundle_path: &Path,
    current_pid: u32,
) -> Option<MacRelaunchPlan> {
    if !relaunch || !commit_ok || bundle_path.as_os_str().is_empty() {
        return None;
    }
    Some(MacRelaunchPlan {
        program: "/bin/sh".to_string(),
        args: vec![
            "-c".to_string(),
            MAC_RELAUNCH_SCRIPT.to_string(),
            "_".to_string(),
            current_pid.to_string(),
            bundle_path.to_string_lossy().into_owned(),
        ],
    })
}

#[cfg_attr(not(any(target_os = "macos", test)), allow(dead_code))]
pub fn mac_lock_and_health_paths(settings_file: &Path) -> (PathBuf, PathBuf) {
    let settings_dir = settings_file
        .parent()
        .map(Path::to_path_buf)
        .unwrap_or_else(|| PathBuf::from("."));
    let health_file = settings_file.with_file_name(vidshrink_core::update::health::FILE_NAME);
    (settings_dir, health_file)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum UpdatePhase {
    #[default]
    Idle,
    Checking,
    Downloading,
    Ready,
    #[cfg_attr(not(any(windows, target_os = "macos")), allow(dead_code))]
    ReadyOnExit,
    Installing,
    UpToDate,
    Offline,
    LockBusy,
    NotInstalled,
    #[cfg_attr(not(target_os = "macos"), allow(dead_code))]
    ManualDownload,
    Failed,
}

#[derive(Debug, Clone, Default)]
pub struct UpdateSnapshot {
    pub phase: UpdatePhase,
    pub badge: Option<BadgeState>,
    pub busy: bool,
    pub fraction: f64,
    pub found_version: Option<String>,
    pub ready: bool,
    pub install_on_exit: bool,
    pub should_quit: bool,
    pub error: Option<String>,
}

#[cfg(target_os = "macos")]
#[derive(Clone)]
struct MacStagedState {
    bundle: vidshrink_update::bundle::Bundle,
    settings_dir: PathBuf,
    health_file: PathBuf,
    is_extra_window: bool,
}

struct Shared {
    snapshot: Mutex<UpdateSnapshot>,
    staged: Mutex<Option<Staged>>,
    #[cfg(target_os = "macos")]
    mac_staged: Mutex<Option<MacStagedState>>,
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
                #[cfg(target_os = "macos")]
                mac_staged: Mutex::new(None),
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

    pub fn discard_macos_leftovers_on_startup(&self, is_extra_window: bool) {
        let env_disabled = std::env::var(UPDATE_DISABLED_ENV).ok();
        if decide_mac_startup_discard(is_extra_window, env_disabled.as_deref()) {
            #[cfg(target_os = "macos")]
            if let Some(bundle) = vidshrink_update::bundle::Bundle::running() {
                let _ = bundle.discard();
            }
        }
    }

    pub fn start_silent_auto_update(
        &self,
        auto_update: bool,
        is_extra_window: bool,
        current_version: String,
        settings_file: PathBuf,
    ) -> bool {
        let env_disabled = std::env::var(UPDATE_DISABLED_ENV).ok();
        #[cfg(target_os = "macos")]
        {
            if self.is_busy() {
                return false;
            }
            let bundle = vidshrink_update::bundle::Bundle::running();
            let can_swap = bundle
                .as_ref()
                .is_some_and(vidshrink_update::bundle::Bundle::can_swap);
            match decide_mac_update(
                is_extra_window,
                env_disabled.as_deref(),
                auto_update,
                bundle.is_some(),
                can_swap,
            ) {
                MacUpdateDecision::Disabled => return false,
                MacUpdateDecision::ManualDownload => {
                    let mut s = self
                        .shared
                        .snapshot
                        .lock()
                        .unwrap_or_else(|e| e.into_inner());
                    s.phase = UpdatePhase::ManualDownload;
                    s.badge = None;
                    s.busy = false;
                    return false;
                }
                MacUpdateDecision::SelfUpdate => {}
            }
            let Some(bundle) = bundle else {
                return false;
            };
            self.cancel.store(false, Ordering::Release);
            let shared = Arc::clone(&self.shared);
            let cancel = Arc::clone(&self.cancel);
            let (settings_dir, health_file) = mac_lock_and_health_paths(&settings_file);
            thread::spawn(move || {
                thread::sleep(Duration::from_secs(2));
                if cancel.load(Ordering::Acquire) {
                    return;
                }
                let lock = match UpdateLock::take(&settings_dir, Duration::from_secs(1)) {
                    Ok(Some(l)) => l,
                    Ok(None) => return,
                    Err(err) => {
                        let _ = vidshrink_update::store::record_failure(
                            &health_file,
                            crate::core_bridges::current_moment(),
                            &err.to_string(),
                        );
                        return;
                    }
                };
                let source = Source::from_environment();
                let wanted = vidshrink_update::bundle::Wanted {
                    rid: current_rid(),
                    current_version: &current_version,
                    source: &source,
                    cancel: &cancel,
                };
                let mut ignore_progress = |_p: Progress| {};
                if let Ok(vidshrink_update::mac::Prepared::Ready(version)) =
                    vidshrink_update::mac::prepare(
                        &lock,
                        &bundle,
                        wanted,
                        &health_file,
                        &mut ignore_progress,
                    )
                {
                    *shared.mac_staged.lock().unwrap_or_else(|e| e.into_inner()) =
                        Some(MacStagedState {
                            bundle,
                            settings_dir,
                            health_file,
                            is_extra_window,
                        });
                    let mut s = shared.snapshot.lock().unwrap_or_else(|e| e.into_inner());
                    s.phase = UpdatePhase::ReadyOnExit;
                    s.badge = Some(BadgeState::Ready);
                    s.found_version = Some(version);
                    s.fraction = 1.0;
                    s.ready = true;
                    s.install_on_exit = true;
                    s.busy = false;
                    s.error = None;
                }
            });
            return true;
        }
        #[cfg(not(target_os = "macos"))]
        {
            let _ = (&current_version, &settings_file);
            if !is_auto_update_allowed(auto_update && !is_extra_window, env_disabled.as_deref()) {
                return false;
            }
            #[cfg(not(windows))]
            {
                false
            }
            #[cfg(windows)]
            {
                if self.is_busy() {
                    return false;
                }
                let Some((install, health, settings_path)) = locate_install_health_and_settings()
                else {
                    return false;
                };
                if !vidshrink_update::store::load_settings(&settings_path).auto_update {
                    return false;
                }
                self.cancel.store(false, Ordering::Release);
                let shared = Arc::clone(&self.shared);
                let cancel = Arc::clone(&self.cancel);
                thread::spawn(move || {
                    thread::sleep(Duration::from_secs(2));
                    if cancel.load(Ordering::Acquire) {
                        return;
                    }
                    let Ok(Some(lock)) = UpdateLock::take(&install.base, Duration::from_secs(1))
                    else {
                        return;
                    };
                    let source = Source::from_environment();
                    let req = Request {
                        install: &install,
                        rid: current_rid(),
                        source: &source,
                        throttle: None,
                        cancel: &cancel,
                        health: &health,
                    };
                    let mut ignore_progress = |_p: Progress| {};
                    if let Ok(Outcome::Ready(staged)) = stage(&lock, req, &mut ignore_progress) {
                        let version = staged.manifest.version.clone();
                        *shared.staged.lock().unwrap_or_else(|e| e.into_inner()) = Some(*staged);
                        let mut s = shared.snapshot.lock().unwrap_or_else(|e| e.into_inner());
                        s.phase = UpdatePhase::ReadyOnExit;
                        s.badge = Some(BadgeState::Ready);
                        s.found_version = Some(version);
                        s.fraction = 1.0;
                        s.ready = true;
                        s.install_on_exit = true;
                        s.busy = false;
                        s.error = None;
                    }
                });
                true
            }
        }
    }

    pub fn manual_check(&self, current_version: String, settings_file: PathBuf) {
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
                phase: UpdatePhase::Checking,
                badge: Some(BadgeState::Checking),
                busy: true,
                fraction: 0.0,
                found_version: None,
                ready: false,
                install_on_exit: false,
                should_quit: false,
                error: None,
            };
        }
        let shared = Arc::clone(&self.shared);
        let cancel = Arc::clone(&self.cancel);
        thread::spawn(move || {
            let rid = current_rid();
            let health_file =
                settings_file.with_file_name(vidshrink_core::update::health::FILE_NAME);
            let now = crate::core_bridges::current_moment();
            let outcome = vidshrink_update::manual_check::check(
                || fetch_manifest_for_manual_check(rid, &cancel),
                &current_version,
                Some(&health_file),
                now,
            );
            let mut s = shared.snapshot.lock().unwrap_or_else(|e| e.into_inner());
            s.busy = false;
            match outcome {
                Ok(notice) => match notice.status {
                    vidshrink_update::manual_check::Status::Current => {
                        s.phase = UpdatePhase::UpToDate;
                        s.badge = Some(BadgeState::UpToDate);
                        s.found_version = notice.version;
                        s.fraction = 1.0;
                    }
                    vidshrink_update::manual_check::Status::NewVersion => {
                        s.phase = UpdatePhase::Idle;
                        s.badge = Some(BadgeState::NewVersion);
                        s.found_version = notice.version;
                        s.fraction = 0.0;
                    }
                    vidshrink_update::manual_check::Status::Failed => {
                        s.phase = UpdatePhase::Offline;
                        s.badge = Some(BadgeState::Offline);
                        s.error = notice.reason;
                    }
                },
                Err(vidshrink_update::manual_check::FetchError::Canceled) => {
                    s.phase = UpdatePhase::Idle;
                    s.badge = None;
                }
                Err(vidshrink_update::manual_check::FetchError::Failed(reason)) => {
                    s.phase = UpdatePhase::Failed;
                    s.badge = Some(BadgeState::Offline);
                    s.error = Some(reason);
                }
            }
        });
    }

    pub fn check_and_stage(
        &self,
        current_version: String,
        settings_file: PathBuf,
        is_extra_window: bool,
    ) {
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
                phase: UpdatePhase::Checking,
                badge: Some(BadgeState::Checking),
                busy: true,
                fraction: 0.0,
                found_version: None,
                ready: false,
                install_on_exit: false,
                should_quit: false,
                error: None,
            };
        }

        let shared = Arc::clone(&self.shared);
        let cancel = Arc::clone(&self.cancel);

        #[cfg(target_os = "macos")]
        {
            thread::spawn(move || {
                let env_disabled = std::env::var(UPDATE_DISABLED_ENV).ok();
                let bundle = vidshrink_update::bundle::Bundle::running();
                let can_swap = bundle
                    .as_ref()
                    .is_some_and(vidshrink_update::bundle::Bundle::can_swap);
                match decide_mac_manual_stage(
                    is_extra_window,
                    env_disabled.as_deref(),
                    bundle.is_some(),
                    can_swap,
                ) {
                    MacUpdateDecision::Disabled => {
                        let mut s = shared.snapshot.lock().unwrap_or_else(|e| e.into_inner());
                        s.busy = false;
                        s.phase = UpdatePhase::Idle;
                        s.badge = None;
                        return;
                    }
                    MacUpdateDecision::ManualDownload => {
                        let mut s = shared.snapshot.lock().unwrap_or_else(|e| e.into_inner());
                        s.busy = false;
                        s.phase = UpdatePhase::ManualDownload;
                        s.badge = None;
                        return;
                    }
                    MacUpdateDecision::SelfUpdate => {}
                }
                let Some(bundle) = bundle else {
                    return;
                };
                let (settings_dir, health_file) = mac_lock_and_health_paths(&settings_file);
                let lock = match UpdateLock::take(&settings_dir, Duration::from_secs(3)) {
                    Ok(Some(l)) => l,
                    Ok(None) => {
                        let mut s = shared.snapshot.lock().unwrap_or_else(|e| e.into_inner());
                        s.busy = false;
                        s.phase = UpdatePhase::LockBusy;
                        s.badge = None;
                        return;
                    }
                    Err(err) => {
                        let _ = vidshrink_update::store::record_failure(
                            &health_file,
                            crate::core_bridges::current_moment(),
                            &err.to_string(),
                        );
                        let mut s = shared.snapshot.lock().unwrap_or_else(|e| e.into_inner());
                        s.busy = false;
                        s.phase = UpdatePhase::Failed;
                        s.badge = None;
                        s.error = Some(err.to_string());
                        return;
                    }
                };
                let source = Source::from_environment();
                let wanted = vidshrink_update::bundle::Wanted {
                    rid: current_rid(),
                    current_version: &current_version,
                    source: &source,
                    cancel: &cancel,
                };
                let shared_prog = Arc::clone(&shared);
                let mut on_progress = |p: Progress| {
                    let mut s = shared_prog
                        .snapshot
                        .lock()
                        .unwrap_or_else(|e| e.into_inner());
                    s.fraction = p.part();
                    match p {
                        Progress::Checking => {
                            s.phase = UpdatePhase::Checking;
                            s.badge = Some(BadgeState::Checking);
                        }
                        Progress::Found { version, .. } => {
                            s.phase = UpdatePhase::Downloading;
                            s.badge = Some(BadgeState::Downloading);
                            s.found_version = Some(version);
                        }
                        Progress::Receiving { .. } | Progress::Unpacked { .. } => {
                            s.phase = UpdatePhase::Downloading;
                            s.badge = Some(BadgeState::Downloading);
                        }
                    }
                };
                let outcome = vidshrink_update::mac::prepare(
                    &lock,
                    &bundle,
                    wanted,
                    &health_file,
                    &mut on_progress,
                );
                let mut s = shared.snapshot.lock().unwrap_or_else(|e| e.into_inner());
                s.busy = false;
                match outcome {
                    Ok(vidshrink_update::mac::Prepared::Current(ver)) => {
                        s.phase = UpdatePhase::UpToDate;
                        s.badge = Some(BadgeState::UpToDate);
                        s.found_version = Some(ver);
                        s.fraction = 1.0;
                    }
                    Ok(vidshrink_update::mac::Prepared::Ready(ver)) => {
                        s.phase = UpdatePhase::ReadyOnExit;
                        s.badge = Some(BadgeState::Ready);
                        s.found_version = Some(ver);
                        s.fraction = 1.0;
                        s.ready = true;
                        s.install_on_exit = true;
                        *shared.mac_staged.lock().unwrap_or_else(|e| e.into_inner()) =
                            Some(MacStagedState {
                                bundle,
                                settings_dir,
                                health_file,
                                is_extra_window,
                            });
                    }
                    Err(vidshrink_update::mac::MacError::Stage(StageError::Cancelled)) => {
                        s.phase = UpdatePhase::Idle;
                        s.badge = None;
                    }
                    Err(vidshrink_update::mac::MacError::Stage(StageError::Unreachable(_))) => {
                        s.phase = UpdatePhase::Offline;
                        s.badge = Some(BadgeState::Offline);
                    }
                    Err(err) => {
                        s.phase = UpdatePhase::Failed;
                        s.badge = None;
                        s.error = Some(err.to_string());
                    }
                }
            });
            return;
        }

        #[cfg(not(target_os = "macos"))]
        {
            let _ = (current_version, settings_file, is_extra_window);
            thread::spawn(move || {
                let Some((install, health)) = locate_install_and_health() else {
                    let mut s = shared.snapshot.lock().unwrap_or_else(|e| e.into_inner());
                    s.busy = false;
                    s.phase = UpdatePhase::NotInstalled;
                    s.badge = None;
                    return;
                };
                let lock = match UpdateLock::take(&install.base, Duration::from_secs(3)) {
                    Ok(Some(l)) => l,
                    Ok(None) => {
                        let mut s = shared.snapshot.lock().unwrap_or_else(|e| e.into_inner());
                        s.busy = false;
                        s.phase = UpdatePhase::LockBusy;
                        s.badge = None;
                        return;
                    }
                    Err(err) => {
                        let mut s = shared.snapshot.lock().unwrap_or_else(|e| e.into_inner());
                        s.busy = false;
                        s.phase = UpdatePhase::Failed;
                        s.badge = None;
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
                        Progress::Checking => {
                            s.phase = UpdatePhase::Checking;
                            s.badge = Some(BadgeState::Checking);
                        }
                        Progress::Found { version, .. } => {
                            s.phase = UpdatePhase::Downloading;
                            s.badge = Some(BadgeState::Downloading);
                            s.found_version = Some(version);
                        }
                        Progress::Receiving { .. } | Progress::Unpacked { .. } => {
                            s.phase = UpdatePhase::Downloading;
                            s.badge = Some(BadgeState::Downloading);
                        }
                    }
                };
                let outcome = stage(&lock, req, &mut on_progress);
                let mut s = shared.snapshot.lock().unwrap_or_else(|e| e.into_inner());
                s.busy = false;
                match outcome {
                    Ok(Outcome::Current(ver)) => {
                        s.phase = UpdatePhase::UpToDate;
                        s.badge = Some(BadgeState::UpToDate);
                        s.found_version = Some(ver);
                        s.fraction = 1.0;
                    }
                    Ok(Outcome::Ready(staged)) => {
                        s.phase = UpdatePhase::Ready;
                        s.badge = Some(BadgeState::Ready);
                        s.found_version = Some(staged.manifest.version.clone());
                        s.fraction = 1.0;
                        s.ready = true;
                        s.install_on_exit = false;
                        *shared.staged.lock().unwrap_or_else(|e| e.into_inner()) = Some(*staged);
                    }
                    Err(StageError::Cancelled) => {
                        s.phase = UpdatePhase::Idle;
                        s.badge = None;
                    }
                    Err(StageError::Unreachable(_)) => {
                        s.phase = UpdatePhase::Offline;
                        s.badge = Some(BadgeState::Offline);
                    }
                    Err(err) => {
                        s.phase = UpdatePhase::Failed;
                        s.badge = None;
                        s.error = Some(err.to_string());
                    }
                }
            });
        }
    }

    pub fn apply_ready_async(&self) {
        if self.is_busy() {
            return;
        }
        #[cfg(target_os = "macos")]
        {
            let mac_state = self
                .shared
                .mac_staged
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .clone();
            let Some(state) = mac_state else {
                let mut s = self
                    .shared
                    .snapshot
                    .lock()
                    .unwrap_or_else(|e| e.into_inner());
                s.ready = false;
                s.phase = UpdatePhase::Idle;
                s.badge = None;
                return;
            };
            {
                let mut s = self
                    .shared
                    .snapshot
                    .lock()
                    .unwrap_or_else(|e| e.into_inner());
                s.busy = true;
                s.phase = UpdatePhase::Installing;
                s.badge = Some(BadgeState::Installing);
                s.error = None;
            }
            let shared = Arc::clone(&self.shared);
            thread::spawn(move || {
                let result = commit_mac_staged(&state);
                let mut s = shared.snapshot.lock().unwrap_or_else(|e| e.into_inner());
                s.busy = false;
                match result {
                    Ok(()) => {
                        if let Some(plan) =
                            decide_mac_relaunch(true, true, state.bundle.path(), std::process::id())
                        {
                            let _ = spawn_mac_relaunch(&plan);
                        }
                        *shared.mac_staged.lock().unwrap_or_else(|e| e.into_inner()) = None;
                        s.ready = false;
                        s.install_on_exit = false;
                        s.should_quit = true;
                    }
                    Err(err) => {
                        s.ready = true;
                        s.phase = UpdatePhase::ReadyOnExit;
                        s.badge = Some(BadgeState::Ready);
                        s.error = Some(err);
                    }
                }
            });
            return;
        }
        #[cfg(not(target_os = "macos"))]
        {
            let staged_clone = self
                .shared
                .staged
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .clone();
            let Some(staged) = staged_clone else {
                let mut s = self
                    .shared
                    .snapshot
                    .lock()
                    .unwrap_or_else(|e| e.into_inner());
                s.ready = false;
                s.phase = UpdatePhase::Idle;
                s.badge = None;
                return;
            };
            {
                let mut s = self
                    .shared
                    .snapshot
                    .lock()
                    .unwrap_or_else(|e| e.into_inner());
                s.busy = true;
                s.phase = UpdatePhase::Installing;
                s.badge = Some(BadgeState::Installing);
                s.error = None;
            }
            let shared = Arc::clone(&self.shared);
            thread::spawn(move || {
                let result = apply_staged_once(&staged, true);
                let mut s = shared.snapshot.lock().unwrap_or_else(|e| e.into_inner());
                s.busy = false;
                match result {
                    Ok(_version) => {
                        *shared.staged.lock().unwrap_or_else(|e| e.into_inner()) = None;
                        s.ready = false;
                        s.install_on_exit = false;
                        s.should_quit = true;
                    }
                    Err(err) => {
                        s.ready = true;
                        s.phase = UpdatePhase::Ready;
                        s.badge = Some(BadgeState::Ready);
                        s.error = Some(err);
                    }
                }
            });
        }
    }

    pub fn install_on_exit(&self) {
        let should_run = {
            let s = self
                .shared
                .snapshot
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            s.install_on_exit && s.ready
        };
        if !should_run {
            return;
        }
        #[cfg(target_os = "macos")]
        {
            let mac_state = self
                .shared
                .mac_staged
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .take();
            if let Some(state) = mac_state {
                let env_disabled = std::env::var(UPDATE_DISABLED_ENV).ok();
                if decide_mac_startup_discard(state.is_extra_window, env_disabled.as_deref()) {
                    let _ = commit_mac_staged(&state);
                }
            }
            return;
        }
        #[cfg(not(target_os = "macos"))]
        {
            let staged = self
                .shared
                .staged
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .clone();
            let Some(staged) = staged else {
                return;
            };
            if apply_staged_once(&staged, false).is_ok() {
                *self.shared.staged.lock().unwrap_or_else(|e| e.into_inner()) = None;
                return;
            }
            let _ = spawn_launcher_on_exit();
        }
    }
}

#[cfg(target_os = "macos")]
fn commit_mac_staged(state: &MacStagedState) -> Result<(), String> {
    let lock = match UpdateLock::take(&state.settings_dir, Duration::from_secs(5)) {
        Ok(Some(l)) => l,
        Ok(None) => {
            let _ = vidshrink_update::store::record_failure(
                &state.health_file,
                crate::core_bridges::current_moment(),
                "lock_busy",
            );
            return Err("lock_busy".to_string());
        }
        Err(err) => {
            let msg = err.to_string();
            let _ = vidshrink_update::store::record_failure(
                &state.health_file,
                crate::core_bridges::current_moment(),
                &msg,
            );
            return Err(msg);
        }
    };
    vidshrink_update::mac::commit(&lock, &state.bundle, &state.health_file)
        .map_err(|e| e.to_string())
}

#[cfg(target_os = "macos")]
fn spawn_mac_relaunch(plan: &MacRelaunchPlan) -> bool {
    Command::new(&plan.program)
        .args(&plan.args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .is_ok()
}

fn apply_staged_once(staged: &Staged, relaunch: bool) -> Result<String, String> {
    let Some((install, health)) = locate_install_and_health() else {
        return Err("not_installed".to_string());
    };
    let lock = UpdateLock::take(&install.base, Duration::from_secs(5))
        .map_err(|e| e.to_string())?
        .ok_or_else(|| "lock_busy".to_string())?;
    let installed = install
        .apply(&lock, staged, &health)
        .map_err(|e| e.to_string())?;
    if relaunch {
        let _ = spawn_launcher(&install.base, &[]);
    }
    Ok(installed.version)
}

fn spawn_launcher(base: &Path, extra_args: &[String]) -> bool {
    #[cfg(windows)]
    {
        let launcher = base.join(vidshrink_update::launch::LAUNCHER_EXECUTABLE);
        if !launcher.is_file() {
            return false;
        }
        Command::new(launcher)
            .current_dir(base)
            .args(extra_args)
            .spawn()
            .is_ok()
    }
    #[cfg(not(windows))]
    {
        let _ = (base, extra_args);
        false
    }
}

fn spawn_launcher_on_exit() -> bool {
    #[cfg(windows)]
    {
        let Some((install, _)) = locate_install_and_health() else {
            return false;
        };
        let args = vec![
            vidshrink_update::launch::INSTALL_ON_EXIT_ARGUMENT.to_string(),
            std::process::id().to_string(),
        ];
        spawn_launcher(&install.base, &args)
    }
    #[cfg(not(windows))]
    {
        false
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

fn locate_install_health_and_settings() -> Option<(Install, PathBuf, PathBuf)> {
    let exe = std::env::current_exe().ok()?;
    let app = exe.parent()?.to_path_buf();
    let base = app.parent()?.to_path_buf();
    let folders = Folders::locate(&app)?;
    let health = folders.health_file();
    let settings = folders.settings_file();
    if !has_launcher(&base) {
        return None;
    }
    Some((Install { base, app }, health, settings))
}

fn locate_install_and_health() -> Option<(Install, PathBuf)> {
    let (install, health, _) = locate_install_health_and_settings()?;
    Some((install, health))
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

fn fetch_manifest_for_manual_check(
    rid: &str,
    cancel: &AtomicBool,
) -> Result<Option<String>, vidshrink_update::manual_check::FetchError> {
    use std::io::Read;
    use vidshrink_update::manual_check::{FetchError, manifest_url};

    if cancel.load(Ordering::Acquire) {
        return Err(FetchError::Canceled);
    }
    let source = Source::from_environment();
    match source {
        Source::Folder(dir) => {
            let asset = vidshrink_core::update::names::manifest(rid);
            match std::fs::read_to_string(dir.join(asset)) {
                Ok(text) => Ok(Some(text.trim_start_matches('\u{feff}').to_owned())),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
                Err(e) => Err(FetchError::Failed(e.to_string())),
            }
        }
        Source::Web { agent, base } => {
            let url = match base {
                Some(b) => format!("{b}/{}", vidshrink_core::update::names::manifest(rid)),
                None => manifest_url(rid),
            };
            let resp = agent
                .get(&url)
                .call()
                .map_err(|e| FetchError::Failed(e.to_string()))?;
            if cancel.load(Ordering::Acquire) {
                return Err(FetchError::Canceled);
            }
            match resp.status().as_u16() {
                200 => {
                    let mut text = String::new();
                    resp.into_body()
                        .into_reader()
                        .read_to_string(&mut text)
                        .map_err(|e| FetchError::Failed(e.to_string()))?;
                    Ok(Some(text.trim_start_matches('\u{feff}').to_owned()))
                }
                404 => Ok(None),
                code => Err(FetchError::Failed(format!("HTTP {code}"))),
            }
        }
    }
}

pub fn load_applied_update_notice(
    app_dir: &Path,
) -> Option<vidshrink_update::applied_notice::AppliedUpdateNotice> {
    let mut notice = vidshrink_update::applied_notice::AppliedUpdateNotice::new(app_dir);
    notice.load().then_some(notice)
}

#[cfg(test)]
mod tests {
    use super::*;
    use vidshrink_core::update::Manifest;

    #[test]
    fn silent_auto_update_respects_setting_and_env_guard() {
        assert!(!is_auto_update_allowed(false, None));
        assert!(!is_auto_update_allowed(false, Some("0")));
        assert!(!is_auto_update_allowed(true, Some("1")));
        assert!(!is_auto_update_allowed(true, Some(" 1 ")));
        assert!(is_auto_update_allowed(true, None));
        assert!(is_auto_update_allowed(true, Some("0")));

        let controller = UpdateController::default();
        assert!(!controller.start_silent_auto_update(
            false,
            false,
            "0.1.0".to_string(),
            PathBuf::from("settings-v2.json"),
        ));
    }

    #[test]
    fn macos_startup_discard_runs_even_when_auto_update_off_but_skips_extra_window_and_env() {
        assert!(decide_mac_startup_discard(false, None));
        assert!(decide_mac_startup_discard(false, Some("0")));
        assert!(!decide_mac_startup_discard(true, None));
        assert!(!decide_mac_startup_discard(false, Some("1")));
        assert!(!decide_mac_startup_discard(false, Some(" 1 ")));
        assert!(!decide_mac_startup_discard(true, Some("1")));
    }

    #[test]
    fn macos_update_decision_falls_back_to_manual_download_when_bundle_missing_or_unswappable() {
        assert_eq!(
            decide_mac_update(false, None, true, true, true),
            MacUpdateDecision::SelfUpdate
        );
        assert_eq!(
            decide_mac_update(false, None, true, false, false),
            MacUpdateDecision::ManualDownload
        );
        assert_eq!(
            decide_mac_update(false, None, true, true, false),
            MacUpdateDecision::ManualDownload
        );
        assert_eq!(
            decide_mac_update(false, None, false, true, true),
            MacUpdateDecision::Disabled
        );
        assert_eq!(
            decide_mac_update(true, None, true, true, true),
            MacUpdateDecision::Disabled
        );
        assert_eq!(
            decide_mac_update(false, Some("1"), true, true, true),
            MacUpdateDecision::Disabled
        );

        assert_eq!(
            decide_mac_manual_stage(false, None, true, true),
            MacUpdateDecision::SelfUpdate
        );
        assert_eq!(
            decide_mac_manual_stage(false, None, false, false),
            MacUpdateDecision::ManualDownload
        );
        assert_eq!(
            decide_mac_manual_stage(false, None, true, false),
            MacUpdateDecision::ManualDownload
        );
        assert_eq!(
            decide_mac_manual_stage(true, None, true, true),
            MacUpdateDecision::Disabled
        );
        assert_eq!(
            decide_mac_manual_stage(false, Some("1"), true, true),
            MacUpdateDecision::Disabled
        );
    }

    #[test]
    fn macos_lock_and_health_live_in_settings_folder_and_record_failures() {
        let dir =
            std::env::temp_dir().join(format!("vidshrink-mac-upd-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("mkdir");
        let settings_file = dir.join("settings-v2.json");
        let (lock_dir, health_file) = mac_lock_and_health_paths(&settings_file);
        assert_eq!(lock_dir, dir);
        assert_eq!(
            health_file,
            dir.join(vidshrink_core::update::health::FILE_NAME)
        );

        let now = crate::core_bridges::current_moment();
        let health =
            vidshrink_update::store::record_failure(&health_file, now, "lock_busy").expect("rec");
        assert_eq!(health.failures, 1);
        let health2 =
            vidshrink_update::store::record_failure(&health_file, now, "swap_err").expect("rec2");
        assert_eq!(health2.failures, 2);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn failed_apply_keeps_staged_package_for_retry() {
        let controller = UpdateController::default();
        let fake_staged = Staged {
            manifest: Manifest {
                version: "9.9.9".to_string(),
                rid: "win-x64".to_string(),
                commit: String::new(),
                built: None,
                files: Vec::new(),
                launcher: Vec::new(),
                shell: Vec::new(),
            },
            folder: PathBuf::from("nonexistent"),
            app: Vec::new(),
            launcher: Vec::new(),
            shell: Vec::new(),
        };
        *controller
            .shared
            .staged
            .lock()
            .unwrap_or_else(|e| e.into_inner()) = Some(fake_staged);
        {
            let mut s = controller
                .shared
                .snapshot
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            s.ready = true;
            s.phase = UpdatePhase::Ready;
            s.badge = Some(BadgeState::Ready);
        }

        controller.apply_ready_async();
        let deadline = std::time::Instant::now() + Duration::from_secs(3);
        while controller.is_busy() && std::time::Instant::now() < deadline {
            thread::sleep(Duration::from_millis(20));
        }

        let snap = controller.snapshot();
        assert!(!snap.busy);
        assert!(snap.ready);
        assert!(snap.error.is_some());
        assert!(!snap.should_quit);
        assert!(
            controller
                .shared
                .staged
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .is_some()
        );
    }

    #[test]
    fn uninstalled_check_does_not_report_up_to_date_or_offline() {
        let controller = UpdateController::default();
        controller.check_and_stage(
            "0.1.0".to_string(),
            PathBuf::from("settings-v2.json"),
            false,
        );
        let deadline = std::time::Instant::now() + Duration::from_secs(3);
        while controller.is_busy() && std::time::Instant::now() < deadline {
            thread::sleep(Duration::from_millis(20));
        }
        let snap = controller.snapshot();
        assert_eq!(snap.phase, UpdatePhase::NotInstalled);
        assert_ne!(snap.badge, Some(BadgeState::UpToDate));
        assert_ne!(snap.badge, Some(BadgeState::Offline));
    }

    #[cfg(windows)]
    #[test]
    fn hand_over_redirects_to_launcher_when_pending_in_installed_copy() {
        use std::ffi::OsString;
        use std::fs;
        use vidshrink_update::handover::COPY_JOURNAL;
        use vidshrink_update::launch::{LAUNCHED_VARIABLE, LAUNCHER_EXECUTABLE, hand_over};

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

    #[test]
    fn applied_update_notice_loads_once_and_consumes_on_shown() {
        let dir =
            std::env::temp_dir().join(format!("vidshrink-applied-notice-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("mkdir");
        vidshrink_update::applied_notice::AppliedUpdateNotice::write(&dir, "0.0.5")
            .expect("write marker");

        let notice = load_applied_update_notice(&dir).expect("loaded");
        assert_eq!(notice.version(), Some("0.0.5"));
        notice.shown();

        assert!(load_applied_update_notice(&dir).is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn manual_check_reports_current_new_version_and_cancel() {
        let now = crate::core_bridges::current_moment();
        let manifest_json = r#"{"version":"0.0.9","files":[]}"#;
        let res = vidshrink_update::manual_check::check(
            || Ok(Some(manifest_json.to_string())),
            "0.0.4",
            None,
            now,
        )
        .expect("check");
        assert_eq!(
            res.status,
            vidshrink_update::manual_check::Status::NewVersion
        );
        assert_eq!(res.version.as_deref(), Some("0.0.9"));

        let same = vidshrink_update::manual_check::check(
            || Ok(Some(manifest_json.to_string())),
            "0.0.9",
            None,
            now,
        )
        .expect("same");
        assert_eq!(same.status, vidshrink_update::manual_check::Status::Current);

        let canceled = vidshrink_update::manual_check::check(
            || Err(vidshrink_update::manual_check::FetchError::Canceled),
            "0.0.4",
            None,
            now,
        );
        assert!(matches!(
            canceled,
            Err(vidshrink_update::manual_check::FetchError::Canceled)
        ));
    }

    #[test]
    fn macos_relaunch_decision_opens_bundle_after_pid_exit_only_for_apply_now() {
        let bundle = Path::new("/Applications/VidShrink Player.app");
        let plan = decide_mac_relaunch(true, true, bundle, 4242)
            .expect("apply_now after successful commit must relaunch");
        assert_eq!(plan.program, "/bin/sh");
        assert_eq!(plan.args[0], "-c");
        assert!(plan.args[1].contains("kill -0 \"$1\""));
        assert!(plan.args[1].contains("/usr/bin/open -n \"$2\""));
        assert_eq!(plan.args[2], "_");
        assert_eq!(plan.args[3], "4242");
        assert_eq!(plan.args[4], "/Applications/VidShrink Player.app");

        assert!(
            decide_mac_relaunch(false, true, bundle, 4242).is_none(),
            "install_on_exit must not relaunch"
        );
        assert!(
            decide_mac_relaunch(true, false, bundle, 4242).is_none(),
            "failed commit must not relaunch"
        );
        assert!(
            decide_mac_relaunch(true, true, Path::new(""), 4242).is_none(),
            "empty bundle path must not relaunch"
        );
    }
}
