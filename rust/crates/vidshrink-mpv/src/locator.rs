use std::path::{Path, PathBuf};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum MpvLocateError {
    #[error("libmpv not found; set VIDSHRINK_LIBMPV or place libmpv in tools/libmpv")]
    NotFound,
}

fn lib_names() -> &'static [&'static str] {
    if cfg!(target_os = "windows") {
        &["libmpv-2.dll", "mpv-2.dll", "libmpv-1.dll"]
    } else if cfg!(target_os = "macos") {
        &["libmpv.2.dylib", "libmpv.dylib"]
    } else {
        &["libmpv.so.2", "libmpv.so"]
    }
}

fn check_candidate(path: &Path) -> Option<PathBuf> {
    if path.is_file() {
        return Some(path.to_path_buf());
    }
    if path.is_dir() {
        for name in lib_names() {
            let full = path.join(name);
            if full.is_file() {
                return Some(full);
            }
        }
    }
    None
}

pub fn locate_libmpv() -> Result<PathBuf, MpvLocateError> {
    if let Ok(env_val) = std::env::var("VIDSHRINK_LIBMPV") {
        let p = PathBuf::from(env_val);
        if let Some(found) = check_candidate(&p) {
            return Ok(found);
        }
    }

    if let Ok(exe) = std::env::current_exe() {
        let mut dir = exe.parent();
        for _ in 0..6 {
            let Some(d) = dir else { break };
            if let Some(found) = check_candidate(d) {
                return Ok(found);
            }
            if let Some(found) = check_candidate(&d.join("tools").join("libmpv")) {
                return Ok(found);
            }
            dir = d.parent();
        }
    }

    if let Ok(cwd) = std::env::current_dir() {
        let mut dir = Some(cwd.as_path());
        for _ in 0..5 {
            let Some(d) = dir else { break };
            if let Some(found) = check_candidate(&d.join("tools").join("libmpv")) {
                return Ok(found);
            }
            dir = d.parent();
        }
    }

    if cfg!(target_os = "macos") {
        for sys in ["/opt/homebrew/lib", "/usr/local/lib", "/opt/local/lib"] {
            if let Some(found) = check_candidate(Path::new(sys)) {
                return Ok(found);
            }
        }
    } else if cfg!(target_os = "linux") {
        for sys in [
            "/usr/lib/x86_64-linux-gnu",
            "/usr/lib/aarch64-linux-gnu",
            "/usr/lib",
            "/usr/local/lib",
        ] {
            if let Some(found) = check_candidate(Path::new(sys)) {
                return Ok(found);
            }
        }
    }

    Err(MpvLocateError::NotFound)
}
