use std::fs::{self, File, TryLockError};
use std::io;
use std::path::Path;
use std::thread::sleep;
use std::time::{Duration, Instant};

pub const LOCK_NAME: &str = ".update.lock";
pub const SHARED_MUTEX: &str = r"Global\Teknesyum.VidShrink.Update";
const POLL: Duration = Duration::from_millis(50);

#[derive(Debug)]
pub struct UpdateLock {
    _file: File,
    #[cfg(windows)]
    _mutex: crate::mutex::NamedMutex,
}

impl UpdateLock {
    pub fn take(base: &Path, wait: Duration) -> io::Result<Option<Self>> {
        Self::take_named(base, SHARED_MUTEX, wait)
    }

    #[cfg_attr(not(windows), expect(unused_variables))]
    pub fn take_named(base: &Path, mutex: &str, wait: Duration) -> io::Result<Option<Self>> {
        let deadline = Instant::now() + wait;
        #[cfg(windows)]
        let Some(_mutex) = crate::mutex::NamedMutex::take(mutex, wait)? else {
            return Ok(None);
        };
        fs::create_dir_all(base)?;
        let file = File::options()
            .create(true)
            .truncate(false)
            .write(true)
            .open(base.join(LOCK_NAME))?;
        loop {
            match file.try_lock() {
                Ok(()) => break,
                Err(TryLockError::Error(e)) => return Err(e),
                Err(TryLockError::WouldBlock) if Instant::now() >= deadline => return Ok(None),
                Err(TryLockError::WouldBlock) => sleep(POLL),
            }
        }
        Ok(Some(Self {
            _file: file,
            #[cfg(windows)]
            _mutex,
        }))
    }
}
