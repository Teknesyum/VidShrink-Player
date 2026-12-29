use std::fs::{self, File, TryLockError};
use std::io;
use std::path::Path;

pub const LOCK_NAME: &str = ".update.lock";

#[derive(Debug)]
pub struct UpdateLock(#[expect(dead_code)] File);

impl UpdateLock {
    pub fn try_take(base: &Path) -> io::Result<Option<Self>> {
        fs::create_dir_all(base)?;
        let file = File::options()
            .create(true)
            .truncate(false)
            .write(true)
            .open(base.join(LOCK_NAME))?;
        match file.try_lock() {
            Ok(()) => Ok(Some(Self(file))),
            Err(TryLockError::WouldBlock) => Ok(None),
            Err(TryLockError::Error(e)) => Err(e),
        }
    }
}
