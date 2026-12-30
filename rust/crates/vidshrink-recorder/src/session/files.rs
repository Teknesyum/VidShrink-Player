use super::*;
use std::io::{Read, Write};

pub(crate) struct Stage {
    pub path: PathBuf,
    lock: Option<File>,
}

impl Stage {
    pub(crate) fn new(target: &Path) -> io::Result<Self> {
        let parent = target
            .parent()
            .ok_or_else(|| invalid("missing output directory"))?;
        fs::create_dir_all(parent)?;
        for _ in 0..64 {
            let id = SERIAL.fetch_add(1, Ordering::Relaxed);
            let path = parent.join(format!("{PREFIX}{}-{id}", std::process::id()));
            match fs::create_dir(&path) {
                Ok(()) => {
                    let result = (|| {
                        let lock = OpenOptions::new()
                            .read(true)
                            .write(true)
                            .create_new(true)
                            .open(path.join("active"))?;
                        lock.try_lock().map_err(io::Error::from)?;
                        Ok(lock)
                    })();
                    return match result {
                        Ok(lock) => Ok(Self {
                            path,
                            lock: Some(lock),
                        }),
                        Err(error) => {
                            let _ = fs::remove_dir_all(path);
                            Err(error)
                        }
                    };
                }
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
                Err(error) => return Err(error),
            }
        }
        Err(io::Error::new(
            io::ErrorKind::AlreadyExists,
            "no vacant staging directory",
        ))
    }

    pub(crate) fn remove(&mut self) -> io::Result<()> {
        self.lock.take();
        match fs::remove_dir_all(&self.path) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
            result => result,
        }
    }
}

pub(crate) fn invalid(message: impl Into<String>) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, message.into())
}

pub(crate) fn ffmpeg_error(exit: &Exit) -> io::Error {
    io::Error::other(format!(
        "ffmpeg exited with {}: {}",
        exit.code, exit.stderr_tail
    ))
}

pub(crate) fn text(path: &Path) -> io::Result<&str> {
    path.to_str().ok_or_else(|| invalid("path must be UTF-8"))
}

pub(crate) fn size(path: &Path) -> io::Result<u64> {
    match fs::metadata(path) {
        Ok(metadata) if metadata.is_file() => Ok(metadata.len()),
        Ok(_) => Err(invalid("expected an ordinary recording file")),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(0),
        Err(error) => Err(error),
    }
}

pub(crate) fn vacant(path: &Path) -> io::Result<()> {
    match fs::symlink_metadata(path) {
        Ok(_) => Err(io::Error::new(
            io::ErrorKind::AlreadyExists,
            "destination exists",
        )),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error),
    }
}

pub(crate) fn check_cancel(cancel: &Cancel) -> io::Result<()> {
    if cancel.is_canceled() {
        Err(io::Error::new(
            io::ErrorKind::Interrupted,
            "recording delivery canceled",
        ))
    } else {
        Ok(())
    }
}

pub(crate) fn copy_bytes(
    input: &mut impl Read,
    output: &mut impl Write,
    cancel: &Cancel,
) -> io::Result<u64> {
    let mut bytes = 0;
    let mut buffer = vec![0; 256 * 1024];
    loop {
        check_cancel(cancel)?;
        let count = input.read(&mut buffer)?;
        if count == 0 {
            return Ok(bytes);
        }
        output.write_all(&buffer[..count])?;
        bytes += count as u64;
    }
}

pub(crate) fn run(
    backend: &mut impl RecordingBackend,
    command: &[String],
    output: &Path,
    cancel: &Cancel,
) -> io::Result<()> {
    check_cancel(cancel)?;
    let exit = backend.run(command, cancel)?;
    check_cancel(cancel)?;
    if exit.code != 0 {
        return Err(ffmpeg_error(&exit));
    }
    if size(output)? == 0 {
        return Err(io::Error::other("ffmpeg produced an empty file"));
    }
    Ok(())
}

pub(crate) fn deliver(
    backend: &mut impl RecordingBackend,
    source: &Path,
    target: &Path,
    fps: i32,
    stage: &Path,
    chapters: &[vidshrink_core::engine::chapters::OutputChapter],
    cancel: &Cancel,
) -> io::Result<usize> {
    check_cancel(cancel)?;
    vacant(target)?;
    let container = arguments::container_of(text(target)?)
        .ok_or_else(|| invalid("unsupported delivery container"))?;
    let id = SERIAL.fetch_add(1, Ordering::Relaxed);
    let output = stage.join(format!("delivery-{id}.{}", arguments::extension(container)));
    if !chapters.is_empty() && crate::chapters::carries(container) {
        let metadata = stage.join(format!("chapters-{id}.txt"));
        fs::write(&metadata, crate::chapters::metadata(chapters))?;
        let command = crate::chapters::build_remux(text(source)?, text(&metadata)?, text(&output)?);
        if run(backend, &command, &output, cancel).is_ok() {
            publish(&output, target, cancel)?;
            return Ok(chapters.len() - 1);
        }
        check_cancel(cancel)?;
    }
    match container {
        RecorderContainer::Mkv => {
            publish(source, target, cancel)?;
            return Ok(0);
        }
        RecorderContainer::Gif => {
            let filter = format!(
                "fps={},split[a][b];[a]palettegen[p];[b][p]paletteuse",
                fps.clamp(1, vidshrink_core::engine::gif::MAX_FPS),
            );
            run(
                backend,
                &args([
                    "-hide_banner",
                    "-y",
                    "-nostdin",
                    "-i",
                    text(source)?,
                    "-vf",
                    &filter,
                    "-loop",
                    "0",
                    text(&output)?,
                ]),
                &output,
                cancel,
            )?;
        }
        RecorderContainer::Mp4 | RecorderContainer::Mov => {
            run(
                backend,
                &arguments::build_matroska_delivery(text(source)?, text(&output)?),
                &output,
                cancel,
            )?;
        }
    }
    publish(&output, target, cancel)?;
    Ok(0)
}

pub(crate) fn publish(source: &Path, target: &Path, cancel: &Cancel) -> io::Result<()> {
    check_cancel(cancel)?;
    match fs::hard_link(source, target) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == io::ErrorKind::AlreadyExists => Err(error),
        Err(_) => {
            let mut input = File::open(source)?;
            let mut output = OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(target)?;
            let result =
                copy_bytes(&mut input, &mut output, cancel).and_then(|_| output.sync_all());
            drop(output);
            if result.is_err() {
                let _ = fs::remove_file(target);
            }
            result
        }
    }
}

fn lock_stage(directory: &Path) -> io::Result<Option<File>> {
    let file = OpenOptions::new()
        .read(true)
        .write(true)
        .open(directory.join("active"))?;
    match file.try_lock() {
        Ok(()) => Ok(Some(file)),
        Err(std::fs::TryLockError::WouldBlock) => Ok(None),
        Err(error) => Err(error.into()),
    }
}

fn legacy_lock(path: &Path) -> io::Result<File> {
    let mut options = OpenOptions::new();
    options.read(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        options.share_mode(1);
    }
    let file = options.open(path)?;
    #[cfg(not(windows))]
    file.try_lock_shared().map_err(io::Error::from)?;
    Ok(file)
}

fn recoverable(path: &Path) -> io::Result<bool> {
    Ok(arguments::is_matroska_capture(&path.to_string_lossy()) && size(path)? > 0)
}

pub fn find_orphan_captures(folder: &Path) -> io::Result<Vec<PathBuf>> {
    if !folder.is_dir() {
        return Ok(Vec::new());
    }
    let mut files = Vec::new();
    for entry in fs::read_dir(folder)? {
        let entry = entry?;
        let kind = entry.file_type()?;
        let path = entry.path();
        if kind.is_dir() && entry.file_name().to_string_lossy().starts_with(PREFIX) {
            if let Ok(Some(_lock)) = lock_stage(&path) {
                for capture in fs::read_dir(path)? {
                    let capture = capture?;
                    if capture.file_type()?.is_file() && recoverable(&capture.path())? {
                        files.push(capture.path());
                    }
                }
            }
        } else if kind.is_file() && recoverable(&path)? && legacy_lock(&path).is_ok() {
            files.push(path);
        }
    }
    files.sort();
    Ok(files)
}

pub fn recover(
    backend: &mut impl RecordingBackend,
    source: &Path,
    target: &Path,
) -> io::Result<PathBuf> {
    recover_with_cancel(backend, source, target, &Cancel::default())
}

pub fn recover_with_cancel(
    backend: &mut impl RecordingBackend,
    source: &Path,
    target: &Path,
    cancel: &Cancel,
) -> io::Result<PathBuf> {
    check_cancel(cancel)?;
    let parent = source.parent().filter(|p| {
        p.file_name()
            .and_then(|name| name.to_str())
            .and_then(|name| name.strip_prefix(PREFIX))
            .and_then(|name| name.split_once('-'))
            .is_some_and(|(pid, serial)| {
                pid.parse::<u32>().is_ok() && serial.parse::<u64>().is_ok()
            })
    });
    let lock = match parent {
        Some(parent) => Some(lock_stage(parent)?.ok_or_else(|| {
            io::Error::new(io::ErrorKind::WouldBlock, "recording is still active")
        })?),
        None => Some(legacy_lock(source)?),
    };
    if !recoverable(source)? {
        return Err(invalid("source is not a recoverable Matroska recording"));
    }
    let target = std::path::absolute(target)?;
    if !matches!(
        arguments::container_of(text(&target)?),
        Some(RecorderContainer::Mp4 | RecorderContainer::Mov | RecorderContainer::Mkv)
    ) {
        return Err(invalid("recovery target must be MP4, MOV or MKV"));
    }
    let mut stage = Stage::new(&target)?;
    let result = deliver(backend, source, &target, 30, &stage.path, &[], cancel);
    stage.remove()?;
    result?;
    if let Some(parent) = parent {
        fs::remove_file(source)?;
        if fs::read_dir(parent)?
            .collect::<Result<Vec<_>, _>>()?
            .iter()
            .all(|entry| {
                let name = entry.file_name();
                let name = name.to_string_lossy();
                entry.file_type().is_ok_and(|kind| kind.is_file())
                    && (matches!(name.as_ref(), "active" | "joined.mkv" | "parts.txt")
                        || name.starts_with("delivery-")
                        || name.starts_with("chapters-"))
            })
        {
            Stage {
                path: parent.to_path_buf(),
                lock,
            }
            .remove()?;
        }
    } else {
        drop(lock);
        fs::remove_file(source)?;
    }
    Ok(target)
}

#[derive(Default)]
pub(crate) struct Auxiliary {
    paths: Vec<PathBuf>,
}

impl Auxiliary {
    pub(crate) fn reserve(request: &mut RecorderRequest) -> io::Result<Self> {
        let mut files = Self::default();
        for value in [&mut request.preview_path, &mut request.frame_path] {
            if let Some(raw) = value.as_mut().filter(|raw| !raw.trim().is_empty()) {
                let path = std::path::absolute(raw.as_str())?;
                let display = text(&path)?.to_owned();
                OpenOptions::new()
                    .write(true)
                    .create_new(true)
                    .open(&path)?;
                files.paths.push(path);
                *raw = display;
            }
        }
        Ok(files)
    }

    pub(crate) fn retain(&mut self) {
        self.paths.clear();
    }

    pub(crate) fn remove(&mut self) -> io::Result<()> {
        let mut failure = None;
        self.paths.retain(|path| match fs::remove_file(path) {
            Ok(()) => false,
            Err(error) if error.kind() == io::ErrorKind::NotFound => false,
            Err(error) => {
                failure.get_or_insert(error);
                true
            }
        });
        failure.map_or(Ok(()), Err)
    }
}

impl Drop for Auxiliary {
    fn drop(&mut self) {
        let _ = self.remove();
    }
}
