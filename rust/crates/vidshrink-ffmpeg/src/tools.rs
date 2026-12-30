use std::env;
use std::ffi::OsStr;
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdout, Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use thiserror::Error;
use vidshrink_core::engine::plan::EncodePriority;

const POLL: Duration = Duration::from_millis(5);
const MAC_DIRS: [&str; 3] = ["/opt/homebrew/bin", "/usr/local/bin", "/opt/local/bin"];

#[derive(Debug, Error)]
pub enum ToolError {
    #[error(
        "{0} was not found. Place it in tools\\ffmpeg next to the executable, or install it on PATH."
    )]
    NotFound(String),
    #[error("{0}")]
    Io(#[from] io::Error),
    #[error("canceled")]
    Canceled,
    #[error("the process did not finish within {0} ms")]
    TimedOut(u128),
}

#[derive(Debug, Clone, Default)]
pub struct Cancel(Arc<AtomicBool>);

impl Cancel {
    pub fn cancel(&self) {
        self.0.store(true, Ordering::SeqCst);
    }

    pub fn is_canceled(&self) -> bool {
        self.0.load(Ordering::SeqCst)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tools {
    pub ffmpeg: PathBuf,
    pub ffprobe: PathBuf,
}

pub struct Captured {
    pub code: i32,
    pub stdout: Vec<u8>,
    pub stderr: Vec<u8>,
}

impl Captured {
    pub fn out(&self) -> String {
        String::from_utf8_lossy(&self.stdout).into_owned()
    }

    pub fn err(&self) -> String {
        String::from_utf8_lossy(&self.stderr).into_owned()
    }
}

fn exe(name: &str) -> String {
    format!("{name}{}", env::consts::EXE_SUFFIX)
}

fn find(base: &Path, path_env: Option<&OsStr>, name: &str) -> Option<PathBuf> {
    let file = exe(name);
    let mut candidates = vec![
        base.join("tools").join("ffmpeg").join(&file),
        base.join(&file),
    ];
    let in_app = base
        .file_name()
        .and_then(OsStr::to_str)
        .is_some_and(|n| n.eq_ignore_ascii_case("app"));
    if let Some(parent) = base.parent().filter(|_| in_app) {
        candidates.push(parent.join("tools").join("ffmpeg").join(&file));
    }
    if let Some(path) = path_env {
        candidates.extend(
            env::split_paths(path)
                .filter(|d| !d.as_os_str().is_empty())
                .map(|d| d.join(&file)),
        );
    }
    if cfg!(target_os = "macos") {
        candidates.extend(MAC_DIRS.iter().map(|d| Path::new(d).join(&file)));
    }
    candidates.into_iter().find(|p| p.is_file())
}

impl Tools {
    pub fn locate(manual_ffmpeg: Option<&Path>) -> Result<Self, ToolError> {
        let base = env::current_exe()?
            .parent()
            .map_or_else(PathBuf::new, Path::to_path_buf);
        Self::locate_in(&base, env::var_os("PATH").as_deref(), manual_ffmpeg)
    }

    pub fn locate_in(
        base: &Path,
        path_env: Option<&OsStr>,
        manual_ffmpeg: Option<&Path>,
    ) -> Result<Self, ToolError> {
        if let Some(ffmpeg) = manual_ffmpeg.filter(|p| p.is_file()) {
            let ffprobe = ffmpeg.with_file_name(exe("ffprobe"));
            if ffprobe.is_file() {
                return Ok(Self {
                    ffmpeg: ffmpeg.to_path_buf(),
                    ffprobe,
                });
            }
        }
        let bul = |name: &str| {
            find(base, path_env, name).ok_or_else(|| ToolError::NotFound(name.to_owned()))
        };
        Ok(Self {
            ffmpeg: bul("ffmpeg")?,
            ffprobe: bul("ffprobe")?,
        })
    }
}

#[cfg(windows)]
fn configure(command: &mut Command, priority: EncodePriority) {
    use std::os::windows::process::CommandExt;
    use windows_sys::Win32::System::Threading::{
        ABOVE_NORMAL_PRIORITY_CLASS, BELOW_NORMAL_PRIORITY_CLASS, CREATE_NO_WINDOW,
        IDLE_PRIORITY_CLASS,
    };
    command.creation_flags(
        CREATE_NO_WINDOW
            | match priority {
                EncodePriority::Normal => 0,
                EncodePriority::BelowNormal => BELOW_NORMAL_PRIORITY_CLASS,
                EncodePriority::Low => IDLE_PRIORITY_CLASS,
                EncodePriority::AboveNormal => ABOVE_NORMAL_PRIORITY_CLASS,
            },
    );
}

#[cfg(not(windows))]
fn configure(_: &mut Command, _: EncodePriority) {}

#[cfg(windows)]
mod job {
    use std::ffi::c_void;
    use std::mem::{size_of, zeroed};
    use std::os::windows::io::AsRawHandle;
    use std::process::Child;
    use std::ptr::null;
    use std::sync::OnceLock;

    use windows_sys::Win32::Foundation::HANDLE;
    use windows_sys::Win32::System::JobObjects::{
        AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
        JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectExtendedLimitInformation,
        SetInformationJobObject,
    };

    static JOB: OnceLock<usize> = OnceLock::new();

    fn create() -> usize {
        // SAFETY: tanımlayıcı süreç boyunca açık kalır; yapı sıfırdan geçerlidir ve boyu doğru verilir.
        unsafe {
            let job = CreateJobObjectW(null(), null());
            if job.is_null() {
                return 0;
            }
            let mut limits: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = zeroed();
            limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            SetInformationJobObject(
                job,
                JobObjectExtendedLimitInformation,
                (&raw const limits).cast::<c_void>(),
                size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
            );
            job as usize
        }
    }

    pub fn adopt(child: &Child) {
        let job = *JOB.get_or_init(create);
        if job != 0 {
            // SAFETY: iki tanımlayıcı da canlı; başarısızlık yalnız sahipsiz kalma korumasını düşürür.
            unsafe {
                AssignProcessToJobObject(job as HANDLE, child.as_raw_handle() as HANDLE);
            }
        }
    }
}

pub fn spawn(program: &Path, args: &[String], priority: EncodePriority) -> io::Result<Child> {
    spawn_with(program, args, priority, Stdio::null())
}

pub(crate) fn spawn_with(
    program: &Path,
    args: &[String],
    priority: EncodePriority,
    stdin: Stdio,
) -> io::Result<Child> {
    let mut command = Command::new(program);
    command
        .args(args)
        .stdin(stdin)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    configure(&mut command, priority);
    let child = command.spawn()?;
    #[cfg(windows)]
    job::adopt(&child);
    Ok(child)
}

pub(crate) fn read_all(mut pipe: impl Read) -> Vec<u8> {
    let mut all = Vec::new();
    let _ = pipe.read_to_end(&mut all);
    all
}

pub fn stop(child: &mut Child) {
    let _ = child.kill();
    let _ = child.wait();
}

pub fn run(
    program: &Path,
    args: &[String],
    timeout: Option<Duration>,
    cancel: &Cancel,
) -> Result<Captured, ToolError> {
    let priority = EncodePriority::Normal;
    let (code, stdout, stderr) = run_with(program, args, priority, timeout, cancel, read_all)?;
    Ok(Captured {
        code,
        stdout,
        stderr,
    })
}

pub(crate) fn run_with<T: Default + Send + 'static>(
    program: &Path,
    args: &[String],
    priority: EncodePriority,
    timeout: Option<Duration>,
    cancel: &Cancel,
    read: impl FnOnce(ChildStdout) -> T + Send + 'static,
) -> Result<(i32, T, Vec<u8>), ToolError> {
    if cancel.is_canceled() {
        return Err(ToolError::Canceled);
    }
    let started = Instant::now();
    let mut child = spawn(program, args, priority)?;
    let stdout = child.stdout.take().map(|p| thread::spawn(|| read(p)));
    let stderr = child.stderr.take().map(|p| thread::spawn(|| read_all(p)));
    let status = loop {
        if let Some(status) = child.try_wait()? {
            break status;
        }
        if cancel.is_canceled() {
            stop(&mut child);
            return Err(ToolError::Canceled);
        }
        if let Some(limit) = timeout.filter(|t| started.elapsed() >= *t) {
            stop(&mut child);
            return Err(ToolError::TimedOut(limit.as_millis()));
        }
        thread::sleep(POLL);
    };
    Ok((
        status.code().unwrap_or(-1),
        stdout.and_then(|t| t.join().ok()).unwrap_or_default(),
        stderr.and_then(|t| t.join().ok()).unwrap_or_default(),
    ))
}
