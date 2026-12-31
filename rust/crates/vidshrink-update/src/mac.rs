use std::ffi::{CString, c_char, c_int, c_uint};
use std::io;
use std::os::unix::ffi::OsStrExt;
use std::path::Path;
use std::process::{Command, Stdio};

use crate::bundle::{BUNDLE_SCRIPT, Bundle, Fetched, HOST_EXECUTABLE, Wanted};
use crate::lock::UpdateLock;
use crate::stage::{Progress, StageError, discard};
use crate::store::{now, record_failure, record_success};

const RENAME_SWAP: c_uint = 0x0000_0002;

unsafe extern "C" {
    fn renamex_np(from: *const c_char, to: *const c_char, flags: c_uint) -> c_int;
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Prepared {
    Current(String),
    Ready(String),
}

#[derive(Debug, thiserror::Error)]
pub enum MacError {
    #[error(transparent)]
    Stage(#[from] StageError),
    #[error("uygulama paketi üretilemedi: {0}")]
    Packaging(String),
    #[error("hazırlanan paketin imzası geçersiz")]
    Signature,
    #[error("hazırlanmış paket yok")]
    NotStaged,
    #[error("paket takası düştü: {0}")]
    Swap(io::Error),
    #[error(transparent)]
    Io(#[from] io::Error),
}

pub fn prepare(
    _lock: &UpdateLock,
    bundle: &Bundle,
    wanted: Wanted<'_>,
    health: &Path,
    report: &mut dyn FnMut(Progress),
) -> Result<Prepared, MacError> {
    let result = build(bundle, wanted, report);
    let _ = match &result {
        Ok(Prepared::Current(_)) => record_success(health, now()).map(drop),
        Ok(Prepared::Ready(_)) => Ok(()),
        Err(error) => {
            let _ = bundle.discard();
            match error {
                MacError::Stage(StageError::Cancelled) => Ok(()),
                error => record_failure(health, now(), &error.to_string()).map(drop),
            }
        }
    };
    result
}

pub fn commit(_lock: &UpdateLock, bundle: &Bundle, health: &Path) -> Result<(), MacError> {
    let result = swap(bundle);
    let _ = match &result {
        Ok(()) => record_success(health, now()),
        Err(error) => record_failure(health, now(), &error.to_string()),
    };
    result
}

pub fn signature_valid(bundle: &Path) -> io::Result<bool> {
    Ok(Command::new("/usr/bin/codesign")
        .args(["--verify", "--strict"])
        .arg(bundle)
        .stdin(Stdio::null())
        .output()?
        .status
        .success())
}

fn build(
    bundle: &Bundle,
    wanted: Wanted<'_>,
    report: &mut dyn FnMut(Progress),
) -> Result<Prepared, MacError> {
    let (version, folder) = match bundle.fetch(wanted, report)? {
        Fetched::Current(version) => return Ok(Prepared::Current(version)),
        Fetched::Payload { version, folder } => (version, folder),
    };
    let staged = bundle.staged();
    let output = Command::new("/bin/sh")
        .arg(folder.join(BUNDLE_SCRIPT))
        .arg(&folder)
        .args([HOST_EXECUTABLE, &version])
        .arg(&staged)
        .stdin(Stdio::null())
        .output()?;
    if !output.status.success() {
        let text = String::from_utf8_lossy(&output.stderr).trim().to_owned();
        return Err(MacError::Packaging(text));
    }
    if !signature_valid(&staged)? {
        return Err(MacError::Signature);
    }
    discard(&folder)?;
    Ok(Prepared::Ready(version))
}

fn swap(bundle: &Bundle) -> Result<(), MacError> {
    let staged = bundle.staged();
    if !staged.is_dir() {
        return Err(MacError::NotStaged);
    }
    if !signature_valid(&staged)? {
        let _ = bundle.discard();
        return Err(MacError::Signature);
    }
    let text = |path: &Path| CString::new(path.as_os_str().as_bytes()).map_err(io::Error::from);
    let (from, to) = (text(&staged)?, text(bundle.path())?);
    // SAFETY: iki işaretçi de çağrı boyunca yaşayan, NUL ile biten CString'lerden gelir.
    match unsafe { renamex_np(from.as_ptr(), to.as_ptr(), RENAME_SWAP) } {
        0 => Ok(()),
        _ => Err(MacError::Swap(io::Error::last_os_error())),
    }
}
