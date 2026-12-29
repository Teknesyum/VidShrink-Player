use std::fs::OpenOptions;
use std::io::Write;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread;

use vidshrink_core::setup::identity::LAUNCHER;
use vidshrink_core::setup::panel::{Lines, line};
use vidshrink_core::setup::{InstallState, Progress, Texts};
use windows_sys::Win32::System::SystemInformation::GetLocalTime;

use crate::host::{Log, Step};
use crate::{Host, Options, Result, install};

pub type CreateHost = dyn Fn(Box<Log>, Box<Step>) -> Result<Host> + Send + Sync;

#[derive(Default)]
struct State {
    progress: Progress,
    lines: Lines,
    launch: Option<PathBuf>,
}

pub struct Snapshot {
    pub bar: f64,
    pub percent: f64,
    pub step: String,
    pub state: InstallState,
    pub lines: Vec<String>,
}

#[derive(Clone)]
pub struct Work {
    log_path: Arc<Path>,
    state: Arc<Mutex<State>>,
}

fn now() -> (u16, u16, u16) {
    // SAFETY: yapı sıfırdan geçerlidir ve çağrı onu doldurur.
    let time = unsafe {
        let mut time = std::mem::zeroed();
        GetLocalTime(&mut time);
        time
    };
    (time.wHour, time.wMinute, time.wSecond)
}

impl Work {
    pub fn new(log_path: &Path) -> Self {
        Self {
            log_path: log_path.into(),
            state: Arc::default(),
        }
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn log(&self, message: &str) {
        let line = line(now(), message);
        let mut state = self.lock();
        let _ = OpenOptions::new()
            .create(true)
            .append(true)
            .open(&self.log_path)
            .and_then(|mut file| write!(file, "{line}\r\n"));
        state.lines.push(line);
    }

    pub fn step(&self, percent: u8, ceiling: u8, text: &str) {
        let mut state = self.lock();
        if state.progress.state() == InstallState::Running {
            state.progress.step(percent.into(), ceiling.into(), text);
        }
    }

    pub fn finish(&self, succeeded: bool, text: &str) {
        self.log(text);
        self.lock().progress.finish(succeeded, text);
    }

    pub fn launch_target(&self) -> Option<PathBuf> {
        self.lock().launch.clone()
    }

    pub fn advance(&self, milliseconds: f64) -> Snapshot {
        let mut state = self.lock();
        state.progress.advance(milliseconds);
        let progress = &state.progress;
        Snapshot {
            bar: progress.bar(),
            percent: progress.percent(),
            step: progress.history().last().cloned().unwrap_or_default(),
            state: progress.state(),
            lines: state.lines.visible().to_vec(),
        }
    }

    pub fn start(
        &self,
        options: Options,
        create: Arc<CreateHost>,
        texts: Texts,
    ) -> thread::JoinHandle<()> {
        let work = self.clone();
        thread::spawn(move || {
            let (log, step) = (work.clone(), work.clone());
            let attempt = catch_unwind(AssertUnwindSafe(|| {
                let host = create(
                    Box::new(move |message| log.log(message)),
                    Box::new(move |percent, ceiling, text| step.step(percent, ceiling, text)),
                )?;
                install(&options, &host)
            }));
            let reason = match attempt {
                Ok(Ok(installed)) => {
                    work.lock().launch = Some(Path::new(&installed.root).join(LAUNCHER));
                    let done = texts.with("setup.step.done", &[&installed.version]);
                    return work.finish(true, &done);
                }
                Ok(Err(error)) => error.to_string(),
                Err(cause) => cause
                    .downcast_ref::<String>()
                    .cloned()
                    .or_else(|| cause.downcast_ref::<&str>().map(|text| (*text).to_owned()))
                    .unwrap_or_else(|| "panic".to_owned()),
            };
            work.finish(false, &texts.with("setup.panel.failed", &[&reason]));
            work.log(&texts.with("setup.panel.log-path", &[&work.log_path.display()]));
        })
    }
}
