use std::io;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::Duration;

use vidshrink_core::update::is_newer;

use crate::gate::{FolderGate, InstallSlot};
use crate::install::{Install, InstallError, Installed};
use crate::lock::UpdateLock;
use crate::source::Source;
use crate::stage::{Outcome, Request, StageError, Staged, stage};
use crate::store::{APP_VERSION_MARKER, now, read_marker, record_failure};

#[derive(Debug, Clone, Copy)]
pub struct Waits {
    pub slot: Duration,
    pub download_lock: Duration,
    pub budget: Duration,
    pub vacancy: Duration,
    pub install_lock: Duration,
}

pub const MANUAL: Waits = Waits {
    slot: Duration::from_secs(3),
    download_lock: Duration::from_secs(20),
    budget: Duration::from_secs(60),
    vacancy: Duration::from_secs(10),
    install_lock: Duration::from_secs(20),
};

pub struct Job<'a> {
    pub install: &'a Install,
    pub rid: &'a str,
    pub source: &'a Source,
    pub health: &'a Path,
    pub mutex: &'a str,
    pub rehearse: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Ran {
    AnotherIsWaiting,
    Current,
    Rehearsed,
    Installed(Installed),
}

#[derive(Debug, thiserror::Error)]
pub enum RunError {
    #[error("güncelleme kilidi boşalmadı")]
    LockBusy,
    #[error("uygulama klasörü boşalmadı")]
    FolderBusy,
    #[error("güncelleme süresinde inmedi")]
    TooSlow,
    #[error(transparent)]
    Stage(#[from] StageError),
    #[error(transparent)]
    Install(#[from] InstallError),
    #[error(transparent)]
    Io(#[from] io::Error),
}

pub fn update(job: &Job<'_>, waits: Waits) -> Result<Ran, RunError> {
    let result = attempt(job, waits);
    note(job.health, &result);
    result
}

pub fn install_vacant(
    job: &Job<'_>,
    staged: &Staged,
    vacancy: Duration,
    lock: Duration,
) -> Result<Ran, RunError> {
    let result = install(job, staged, vacancy, lock);
    note(job.health, &result);
    result
}

fn note(health: &Path, result: &Result<Ran, RunError>) {
    if let Err(
        error @ (RunError::LockBusy | RunError::FolderBusy | RunError::TooSlow | RunError::Io(_)),
    ) = result
    {
        let _ = record_failure(health, now(), &error.to_string());
    }
}

fn attempt(job: &Job<'_>, waits: Waits) -> Result<Ran, RunError> {
    let Some(_slot) = InstallSlot::take(&job.install.app, waits.slot)? else {
        return Ok(Ran::AnotherIsWaiting);
    };
    let staged = match download(job, waits)? {
        Outcome::Current(_) => return Ok(Ran::Current),
        Outcome::Ready(staged) => staged,
    };
    if job.rehearse {
        return Ok(Ran::Rehearsed);
    }
    install(job, &staged, waits.vacancy, waits.install_lock)
}

fn download(job: &Job<'_>, waits: Waits) -> Result<Outcome, RunError> {
    let lock = UpdateLock::take_named(&job.install.base, job.mutex, waits.download_lock)?
        .ok_or(RunError::LockBusy)?;
    let cancel = Arc::new(AtomicBool::new(false));
    let timer = Arc::clone(&cancel);
    thread::spawn(move || {
        thread::sleep(waits.budget);
        timer.store(true, Ordering::Relaxed);
    });
    let request = Request {
        install: job.install,
        rid: job.rid,
        source: job.source,
        throttle: None,
        cancel: &cancel,
        health: job.health,
    };
    stage(&lock, request, &mut |_| ()).map_err(|error| match error {
        StageError::Cancelled => RunError::TooSlow,
        error => error.into(),
    })
}

fn install(
    job: &Job<'_>,
    staged: &Staged,
    vacancy: Duration,
    lock: Duration,
) -> Result<Ran, RunError> {
    let install = job.install;
    let _gate = FolderGate::take_vacant(&install.app, vacancy)?.ok_or(RunError::FolderBusy)?;
    let lock = UpdateLock::take_named(&install.base, job.mutex, lock)?.ok_or(RunError::LockBusy)?;
    let version = &staged.manifest.version;
    let installed = read_marker(&install.app.join(APP_VERSION_MARKER))?;
    if installed.is_some_and(|installed| installed == *version || is_newer(&installed, version)) {
        return Ok(Ran::Current);
    }
    Ok(Ran::Installed(install.apply(&lock, staged, job.health)?))
}
