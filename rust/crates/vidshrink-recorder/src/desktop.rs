#[cfg(any(windows, test))]
use std::fs::{self, OpenOptions};
use std::io;
use std::path::{Path, PathBuf};

pub const STATE_FILE_NAME: &str = "masaustu-simgeleri.gizlendi";

pub fn capture_affinity_supported() -> bool {
    crate::app_audio::supported()
}

pub fn exclude_from_capture(hwnd: isize) -> io::Result<()> {
    #[cfg(windows)]
    {
        platform::exclude(hwnd)
    }
    #[cfg(not(windows))]
    {
        let _ = hwnd;
        Err(io::ErrorKind::Unsupported.into())
    }
}

pub fn icon_state_path(settings_path: &Path) -> Option<PathBuf> {
    settings_path
        .parent()
        .filter(|path| !path.as_os_str().is_empty())
        .map(|path| path.join(STATE_FILE_NAME))
}

pub struct DesktopIconGuard {
    state: PathBuf,
    owns_marker: bool,
}

impl DesktopIconGuard {
    pub fn hide(state: &Path) -> io::Result<Option<Self>> {
        #[cfg(windows)]
        {
            if !hide(state, &platform::Icons)? {
                return Ok(None);
            }
            Ok(Some(Self {
                state: state.to_owned(),
                owns_marker: true,
            }))
        }
        #[cfg(not(windows))]
        {
            let _ = state;
            Err(io::ErrorKind::Unsupported.into())
        }
    }

    pub fn restore(&mut self) -> io::Result<bool> {
        if !self.owns_marker {
            return Ok(false);
        }
        let restored = recover_icons(&self.state)?;
        self.owns_marker = false;
        Ok(restored)
    }
}

impl Drop for DesktopIconGuard {
    fn drop(&mut self) {
        let _ = self.restore();
    }
}

pub fn recover_icons(state: &Path) -> io::Result<bool> {
    #[cfg(windows)]
    {
        restore(state, &platform::Icons)
    }
    #[cfg(not(windows))]
    {
        let _ = state;
        Err(io::ErrorKind::Unsupported.into())
    }
}

#[cfg(any(windows, test))]
trait Icons {
    fn visible(&self) -> io::Result<bool>;
    fn toggle(&self) -> io::Result<()>;
}

#[cfg(any(windows, test))]
fn hide(state: &Path, icons: &impl Icons) -> io::Result<bool> {
    if state.try_exists()? || !icons.visible()? {
        return Ok(false);
    }
    if let Some(parent) = state.parent().filter(|p| !p.as_os_str().is_empty()) {
        fs::create_dir_all(parent)?;
    }
    match OpenOptions::new().write(true).create_new(true).open(state) {
        Ok(file) => file.sync_all()?,
        Err(err) if err.kind() == io::ErrorKind::AlreadyExists => return Ok(false),
        Err(err) => return Err(err),
    }
    icons.toggle()?;
    Ok(true)
}

#[cfg(any(windows, test))]
fn restore(state: &Path, icons: &impl Icons) -> io::Result<bool> {
    if !state.try_exists()? {
        return Ok(false);
    }
    if !icons.visible()? {
        icons.toggle()?;
        if !icons.visible()? {
            return Err(io::Error::other("desktop icons did not become visible"));
        }
    }
    fs::remove_file(state)?;
    Ok(true)
}

#[cfg(windows)]
mod platform;

#[cfg(test)]
mod tests {
    use super::*;

    struct Fake(std::cell::Cell<Option<bool>>);

    impl Icons for Fake {
        fn visible(&self) -> io::Result<bool> {
            self.0.get().ok_or(io::ErrorKind::NotFound.into())
        }
        fn toggle(&self) -> io::Result<()> {
            self.0.set(Some(!self.visible()?));
            Ok(())
        }
    }

    #[test]
    fn hidden_before_capture_and_crash_recovery() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../../.calisma/codex-kayit-yardimcilari/icon-state-tests");
        fs::create_dir_all(&path).unwrap();
        let state = path.join(format!("{}-{STATE_FILE_NAME}", std::process::id()));
        let icons = Fake(std::cell::Cell::new(Some(false)));
        assert!(!hide(&state, &icons).unwrap());
        assert!(!state.exists());
        icons.0.set(Some(true));
        assert!(hide(&state, &icons).unwrap());
        assert!(!icons.visible().unwrap());
        assert!(!hide(&state, &icons).unwrap());
        icons.0.set(None);
        assert!(restore(&state, &icons).is_err());
        assert!(state.exists());
        icons.0.set(Some(false));
        assert!(restore(&state, &icons).unwrap());
        assert!(icons.visible().unwrap());
        assert!(!restore(&state, &icons).unwrap());
    }
}
