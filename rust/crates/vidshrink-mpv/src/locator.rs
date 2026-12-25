use sha2::{Digest, Sha256};
use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum MpvLocateError {
    #[error(
        "libmpv bulunamadı; VIDSHRINK_LIBMPV ayarlayın veya libmpv'yi tools/libmpv içine koyun"
    )]
    NotFound,
    #[error("VIDSHRINK_LIBMPV geçersiz bir yol gösteriyor: {0}")]
    InvalidEnvPath(PathBuf),
    #[error("libmpv SHA-256 doğrulaması başarısız ({path}): beklenen {expected}, bulunan {actual}")]
    ChecksumMismatch {
        path: PathBuf,
        expected: String,
        actual: String,
    },
    #[error("libmpv SHA-256 dosyası geçersiz ({path}): {detail}")]
    ChecksumInvalid { path: PathBuf, detail: String },
    #[error("libmpv okunamadı ({path}): {source}")]
    Io {
        path: PathBuf,
        source: std::io::Error,
    },
}

pub fn lib_names() -> &'static [&'static str] {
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
        let trimmed = env_val.trim();
        if !trimmed.is_empty() {
            let p = PathBuf::from(trimmed);
            let found = check_candidate(&p).ok_or(MpvLocateError::InvalidEnvPath(p))?;
            verify_configured_sha256(&found)?;
            return Ok(found);
        }
    }

    let mut search_dirs: Vec<PathBuf> = Vec::new();
    if let Ok(exe) = std::env::current_exe()
        && let Some(exe_dir) = exe.parent()
    {
        search_dirs.push(exe_dir.to_path_buf());
        search_dirs.push(exe_dir.join("tools").join("libmpv"));
        if let Some(parent) = exe_dir.parent() {
            search_dirs.push(parent.join("tools").join("libmpv"));
        }
    }

    if cfg!(target_os = "macos") {
        for sys in ["/opt/homebrew/lib", "/usr/local/lib", "/opt/local/lib"] {
            search_dirs.push(PathBuf::from(sys));
        }
    } else if cfg!(target_os = "linux") {
        for sys in [
            "/usr/lib/x86_64-linux-gnu",
            "/usr/lib/aarch64-linux-gnu",
            "/usr/lib",
            "/usr/local/lib",
        ] {
            search_dirs.push(PathBuf::from(sys));
        }
    }

    for dir in search_dirs {
        if let Some(found) = check_candidate(&dir) {
            verify_configured_sha256(&found)?;
            return Ok(found);
        }
    }

    Err(MpvLocateError::NotFound)
}

pub fn sha256_file(path: &Path) -> Result<String, MpvLocateError> {
    let mut file = File::open(path).map_err(|source| MpvLocateError::Io {
        path: path.to_path_buf(),
        source,
    })?;
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 64 * 1024];
    loop {
        let n = file.read(&mut buf).map_err(|source| MpvLocateError::Io {
            path: path.to_path_buf(),
            source,
        })?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    let digest = hasher.finalize();
    let mut out = String::with_capacity(digest.len() * 2);
    for b in digest {
        out.push_str(&format!("{b:02x}"));
    }
    Ok(out)
}

pub fn normalize_sha256(raw: &str) -> Option<String> {
    let token = raw.split_whitespace().next()?;
    if token.len() == 64 && token.bytes().all(|b| b.is_ascii_hexdigit()) {
        Some(token.to_ascii_lowercase())
    } else {
        None
    }
}

pub fn verify_sha256(path: &Path, expected_hex: &str) -> Result<(), MpvLocateError> {
    let expected =
        normalize_sha256(expected_hex).ok_or_else(|| MpvLocateError::ChecksumInvalid {
            path: path.to_path_buf(),
            detail: "64 haneli onaltılık SHA-256 bekleniyordu".to_string(),
        })?;
    let actual = sha256_file(path)?;
    if actual != expected {
        return Err(MpvLocateError::ChecksumMismatch {
            path: path.to_path_buf(),
            expected,
            actual,
        });
    }
    Ok(())
}

fn verify_configured_sha256(path: &Path) -> Result<(), MpvLocateError> {
    if let Ok(expected) = std::env::var("VIDSHRINK_LIBMPV_SHA256")
        && !expected.trim().is_empty()
    {
        return verify_sha256(path, &expected);
    }
    let mut sidecar = path.as_os_str().to_os_string();
    sidecar.push(".sha256");
    let sidecar_path = PathBuf::from(sidecar);
    if sidecar_path.is_file() {
        let contents =
            std::fs::read_to_string(&sidecar_path).map_err(|source| MpvLocateError::Io {
                path: sidecar_path.clone(),
                source,
            })?;
        verify_sha256(path, &contents)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_file(name: &str, bytes: &[u8]) -> PathBuf {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("clock")
            .as_nanos();
        let path = std::env::temp_dir().join(format!("vidshrink-mpv-{name}-{stamp}"));
        let mut f = File::create(&path).expect("create temp");
        f.write_all(bytes).expect("write temp");
        path
    }

    #[test]
    fn sha256_matches_known_digest() {
        let path = temp_file("known", b"vidshrink-libmpv");
        let digest = sha256_file(&path).expect("hash");
        verify_sha256(&path, &digest.to_ascii_uppercase()).expect("uppercase match");
        verify_sha256(&path, &format!("{digest}  libmpv-2.dll\n")).expect("sidecar match");
        let wrong = "0".repeat(64);
        assert!(matches!(
            verify_sha256(&path, &wrong),
            Err(MpvLocateError::ChecksumMismatch { .. })
        ));
        assert!(matches!(
            verify_sha256(&path, "not-a-hash"),
            Err(MpvLocateError::ChecksumInvalid { .. })
        ));
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn check_candidate_accepts_direct_file_only_when_present() {
        let path = temp_file("cand", b"abc");
        assert_eq!(check_candidate(&path), Some(path.clone()));
        let _ = std::fs::remove_file(&path);
        assert_eq!(check_candidate(&path), None);
    }
}
