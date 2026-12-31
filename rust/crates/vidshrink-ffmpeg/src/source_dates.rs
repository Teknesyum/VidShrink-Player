use std::fs::{self, FileTimes};
use std::io;
use std::path::Path;

pub fn copy_source_dates(source: &Path, target: &Path) -> io::Result<()> {
    if source.canonicalize()? == target.canonicalize()? {
        return Ok(());
    }
    let source = fs::metadata(source)?;
    let times = FileTimes::new().set_modified(source.modified()?);

    #[cfg(windows)]
    {
        use std::os::windows::fs::{FileTimesExt, OpenOptionsExt};
        use windows_sys::Win32::Storage::FileSystem::FILE_WRITE_ATTRIBUTES;

        let times = source
            .created()
            .map_or(times, |created| times.set_created(created));
        let target = fs::OpenOptions::new()
            .access_mode(FILE_WRITE_ATTRIBUTES)
            .open(target)?;
        if target.set_times(times).is_ok() {
            return Ok(());
        }
        target.set_times(FileTimes::new().set_modified(source.modified()?))
    }
    #[cfg(not(windows))]
    fs::File::open(target)?.set_times(times)
}
