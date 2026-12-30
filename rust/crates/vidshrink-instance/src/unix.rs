use std::env;
use std::fs::{self, DirBuilder, File};
use std::io::{self, BufRead, BufReader, Read, Write};
use std::os::unix::fs::{DirBuilderExt, MetadataExt};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::PathBuf;
use std::thread;
use std::time::{Duration, Instant};

use fs4::fs_std::FileExt;

use crate::MAX_LINE;

fn folder() -> io::Result<PathBuf> {
    let set = |name: &str| {
        env::var_os(name)
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
    };
    let folder = if cfg!(target_os = "macos") {
        env::temp_dir()
    } else {
        set("XDG_RUNTIME_DIR")
            .or_else(|| Some(set("HOME")?.join(".cache")))
            .ok_or(io::ErrorKind::NotFound)?
    }
    .join("vidshrink");
    DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(&folder)?;
    let parent = folder.parent().map(fs::metadata).transpose()?;
    let own = fs::symlink_metadata(&folder)?;
    let safe = own.is_dir() && parent.is_none_or(|p| p.uid() == own.uid());
    safe.then_some(folder)
        .ok_or_else(|| io::ErrorKind::PermissionDenied.into())
}

#[derive(Debug)]
pub struct Lock(#[allow(dead_code)] File);

impl Lock {
    pub fn take(channel: &str) -> Option<Self> {
        let path = folder().ok()?.join(format!("{channel}.kilit"));
        let file = File::options()
            .create(true)
            .truncate(false)
            .write(true)
            .open(path)
            .ok()?;
        matches!(FileExt::try_lock_exclusive(&file), Ok(true)).then_some(Self(file))
    }
}

#[derive(Debug)]
pub struct Server(UnixListener);

impl Server {
    pub fn open(name: &str) -> io::Result<Self> {
        let path = folder()?.join(name);
        match fs::remove_file(&path) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
            _ => {}
        }
        UnixListener::bind(path).map(Self)
    }

    pub fn accept(self, _name: &str) -> io::Result<(Stream, Option<Self>)> {
        let (stream, _) = self.0.accept()?;
        Ok((Stream(stream), Some(self)))
    }
}

#[derive(Debug)]
pub struct Stream(UnixStream);

impl Stream {
    pub fn connect(name: &str, deadline: Instant) -> io::Result<Self> {
        let path = folder()?.join(name);
        loop {
            match UnixStream::connect(&path) {
                Ok(stream) => return Ok(Self(stream)),
                Err(e) if Instant::now() >= deadline => return Err(e),
                Err(_) => thread::sleep(Duration::from_millis(10)),
            }
        }
    }

    pub fn read_line(&mut self, deadline: Instant) -> io::Result<String> {
        self.0.set_read_timeout(Some(remaining(deadline)?))?;
        let mut line = Vec::new();
        BufReader::new((&self.0).take(MAX_LINE as u64)).read_until(b'\n', &mut line)?;
        crate::line_text(line)
    }

    pub fn write_line(&mut self, line: &str, deadline: Instant) -> io::Result<()> {
        self.0.set_write_timeout(Some(remaining(deadline)?))?;
        self.0.write_all(format!("{line}\n").as_bytes())
    }

    pub fn finish(self) {}
}

fn remaining(deadline: Instant) -> io::Result<Duration> {
    deadline
        .checked_duration_since(Instant::now())
        .filter(|d| !d.is_zero())
        .ok_or_else(|| io::ErrorKind::TimedOut.into())
}

pub fn is_timeout(error: &io::Error) -> bool {
    matches!(
        error.kind(),
        io::ErrorKind::TimedOut | io::ErrorKind::WouldBlock
    )
}
