use crate::tools::{self, Cancel, ToolError, Tools};
use std::{
    fs, io,
    path::{Path, PathBuf},
    process::Child,
    sync::atomic::{AtomicU64, Ordering},
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use vidshrink_core::{
    engine::{
        codec,
        performance::{self, Context, EncoderCost, PerformanceResult},
        plan::{EncodePriority, EncoderAvailability, EncoderProbeState},
    },
    sayi::{bicim, genel},
};

pub const SAMPLE_WIDTH: i32 = 1920;
pub const SAMPLE_HEIGHT: i32 = 1080;
pub const SAMPLE_FPS: f64 = 60.0;
pub const SAMPLE_SECONDS: f64 = 6.0;
pub const BUDGET_MS: i64 = 20_000;
pub const CPU_CALIBRATION_MS: u64 = 600;
pub const TEMP_PREFIX: &str = "vidshrink_perfcheck_";
pub const HARDWARE_CANDIDATES: [&str; 7] = [
    "h264_nvenc",
    "h264_qsv",
    "h264_amf",
    "hevc_nvenc",
    "hevc_qsv",
    "hevc_amf",
    "av1_nvenc",
];
pub const SOFTWARE_CODEC: &str = "libx264";
pub const SOFTWARE_PRESET: &str = "veryfast";

pub fn select_hardware_codec(
    availability: &dyn EncoderAvailability,
    mut elapsed_ms: impl FnMut() -> i64,
    budget_ms: i64,
) -> Option<&'static str> {
    let built: Vec<_> = HARDWARE_CANDIDATES
        .into_iter()
        .filter(|codec| availability.has_encoder(codec))
        .collect();
    for &candidate in &built {
        if budget_ms > 0 && elapsed_ms() >= budget_ms {
            break;
        }
        if availability.encoder_state(candidate) != EncoderProbeState::NotWorking {
            return Some(candidate);
        }
    }
    built.first().copied()
}

fn strings<const N: usize>(args: [&str; N]) -> Vec<String> {
    args.into_iter().map(str::to_owned).collect()
}

pub fn sample_arguments(output: &str) -> Vec<String> {
    let rate = bicim(SAMPLE_FPS, "0.###");
    let seconds = genel(SAMPLE_SECONDS);
    let source =
        format!("testsrc2=size={SAMPLE_WIDTH}x{SAMPLE_HEIGHT}:rate={rate}:duration={seconds}");
    strings([
        "-y",
        "-hide_banner",
        "-loglevel",
        "error",
        "-f",
        "lavfi",
        "-i",
        &source,
        "-c:v",
        SOFTWARE_CODEC,
        "-preset",
        "ultrafast",
        "-crf",
        "18",
        "-pix_fmt",
        "yuv420p",
        output,
    ])
}

pub fn measure_arguments(sample: &str, codec: Option<&str>, single_thread: bool) -> Vec<String> {
    let mut args = strings(["-hide_banner", "-loglevel", "error"]);
    if single_thread {
        args.extend(strings(["-threads", "1"]));
    }
    args.extend(strings(["-i", sample]));
    if let Some(codec) = codec {
        args.extend(strings(["-an", "-c:v", codec]));
        if single_thread {
            args.extend(strings(["-threads", "1"]));
        }
        if !codec::is_hardware(codec) {
            args.extend(strings(["-preset", SOFTWARE_PRESET]));
        }
    }
    args.extend(strings(["-f", "null", "-"]));
    args
}

pub fn subtract(mut measured: EncoderCost, baseline: &EncoderCost) -> EncoderCost {
    let cpu_ms = measured.cpu_ms - baseline.cpu_ms;
    measured.cpu_ms = if cpu_ms < 0.0 { 0.0 } else { cpu_ms };
    measured.wall_ms = measured.wall_ms.saturating_sub(baseline.wall_ms).max(0);
    measured
}

#[derive(Debug, Default, Clone, Copy)]
pub struct Run {
    pub succeeded: bool,
    pub cpu_ms: f64,
    pub wall_ms: i64,
}

pub trait ProbeBackend {
    fn elapsed_ms(&self) -> i64;
    fn calibrate(&mut self, remaining: Duration) -> f64;
    fn execute(&mut self, args: &[String], timeout: Duration) -> Result<Run, ToolError>;
    fn sample_exists(&self, path: &Path) -> bool;
}

fn remaining(backend: &impl ProbeBackend, budget: i64) -> Duration {
    Duration::from_millis(if budget <= 0 {
        i32::MAX as u64
    } else {
        budget.saturating_sub(backend.elapsed_ms()).max(0) as u64
    })
}

pub fn run_with(
    backend: &mut impl ProbeBackend,
    availability: &dyn EncoderAvailability,
    sample: &Path,
    logical_cores: i32,
    budget_ms: i64,
) -> PerformanceResult {
    let codec = select_hardware_codec(availability, || backend.elapsed_ms(), budget_ms);
    let cpu_factor = backend.calibrate(remaining(backend, budget_ms));
    let sample_path = sample.to_string_lossy();
    let result = (|| -> Result<_, ToolError> {
        let mut run = |args: &[String]| {
            let timeout = remaining(backend, budget_ms);
            if timeout.is_zero() {
                return Ok(Run::default());
            }
            match backend.execute(args, timeout) {
                Err(ToolError::TimedOut(ms)) => Ok(Run {
                    wall_ms: i64::try_from(ms).unwrap_or(i64::MAX),
                    ..Run::default()
                }),
                other => other,
            }
        };
        let generated = run(&sample_arguments(&sample_path))?;
        if !generated.succeeded || !backend.sample_exists(sample) {
            return Ok((None, None, None));
        }
        let mut measure = |codec: Option<&str>, single| -> Result<Option<EncoderCost>, ToolError> {
            let timeout = remaining(backend, budget_ms);
            if timeout.is_zero() {
                return Ok(None);
            }
            let run =
                match backend.execute(&measure_arguments(&sample_path, codec, single), timeout) {
                    Err(ToolError::TimedOut(ms)) => Run {
                        wall_ms: i64::try_from(ms).unwrap_or(i64::MAX),
                        ..Run::default()
                    },
                    other => other?,
                };
            Ok(Some(EncoderCost {
                codec: codec.unwrap_or("taban").into(),
                succeeded: run.succeeded,
                cpu_ms: run.cpu_ms,
                wall_ms: run.wall_ms,
                video_ms: SAMPLE_SECONDS * 1000.0,
            }))
        };
        let Some(baseline) = measure(None, true)?.filter(|cost| cost.succeeded) else {
            return Ok((None, None, None));
        };
        let (single, free) = if let Some(codec) = codec {
            (
                measure(Some(codec), true)?.map(|m| subtract(m, &baseline)),
                measure(Some(codec), false)?.map(|m| subtract(m, &baseline)),
            )
        } else {
            (None, None)
        };
        let software = measure(Some(SOFTWARE_CODEC), true)?.map(|m| subtract(m, &baseline));
        Ok((software, single, free))
    })();
    let (software, single, free) = result.unwrap_or_default();
    performance::evaluate(
        software.as_ref(),
        single.as_ref(),
        free.as_ref(),
        Context {
            logical_cores,
            elapsed_ms: backend.elapsed_ms(),
            budget_ms,
            hardware_encoder_present: codec.is_some(),
            cpu_accounting_factor: cpu_factor,
        },
    )
}

pub fn run(
    tools: &Tools,
    availability: &dyn EncoderAvailability,
    scratch: &Path,
    logical_cores: i32,
    budget_ms: i64,
    cancel: &Cancel,
) -> PerformanceResult {
    let started = Instant::now();
    let Ok(directory) = SampleDirectory::reserve(scratch) else {
        return performance::evaluate(
            None,
            None,
            None,
            Context {
                logical_cores,
                elapsed_ms: ms(started),
                budget_ms,
                hardware_encoder_present: false,
                cpu_accounting_factor: 0.0,
            },
        );
    };
    run_with(
        &mut Local {
            started,
            tools,
            cancel,
        },
        availability,
        &directory.sample(),
        logical_cores,
        budget_ms,
    )
}

fn ms(started: Instant) -> i64 {
    i64::try_from(started.elapsed().as_millis()).unwrap_or(i64::MAX)
}

struct Local<'a> {
    started: Instant,
    tools: &'a Tools,
    cancel: &'a Cancel,
}

impl ProbeBackend for Local<'_> {
    fn elapsed_ms(&self) -> i64 {
        ms(self.started)
    }
    fn calibrate(&mut self, remaining: Duration) -> f64 {
        calibrate_cpu_clock(
            remaining.min(Duration::from_millis(CPU_CALIBRATION_MS)),
            self.cancel,
        )
    }
    fn execute(&mut self, args: &[String], timeout: Duration) -> Result<Run, ToolError> {
        if self.cancel.is_canceled() {
            return Err(ToolError::Canceled);
        }
        let started = Instant::now();
        let mut child = tools::spawn(&self.tools.ffmpeg, args, EncodePriority::Normal)?;
        let tracked = self.cancel.track(&child);
        let stdout = child.stdout.take();
        let stderr = child.stderr.take();
        let (status, wall_ms) = thread::scope(|scope| {
            scope.spawn(move || {
                if let Some(mut pipe) = stdout {
                    let _ = io::copy(&mut pipe, &mut io::sink());
                }
            });
            scope.spawn(move || {
                if let Some(mut pipe) = stderr {
                    let _ = io::copy(&mut pipe, &mut io::sink());
                }
            });
            loop {
                if self.cancel.is_canceled() {
                    tools::stop(&mut child);
                    return (Err(ToolError::Canceled), ms(started));
                }
                match child.try_wait() {
                    Ok(Some(status)) => return (Ok(status), ms(started)),
                    Ok(None) => {}
                    Err(error) => {
                        tools::stop(&mut child);
                        return (Err(error.into()), ms(started));
                    }
                }
                if started.elapsed() >= timeout {
                    tools::stop(&mut child);
                    let elapsed = started.elapsed().as_millis();
                    return (Err(ToolError::TimedOut(elapsed)), ms(started));
                }
                thread::sleep(
                    Duration::from_millis(5).min(timeout.saturating_sub(started.elapsed())),
                );
            }
        });
        drop(tracked);
        Ok(Run {
            succeeded: status?.success(),
            cpu_ms: process_cpu_ms(&child),
            wall_ms,
        })
    }
    fn sample_exists(&self, path: &Path) -> bool {
        path.is_file()
    }
}

struct SampleDirectory(PathBuf);

impl SampleDirectory {
    fn reserve(scratch: &Path) -> io::Result<Self> {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        for _ in 0..16 {
            let id = NEXT.fetch_add(1, Ordering::Relaxed);
            let dir = scratch.join(format!(
                "{TEMP_PREFIX}{now:x}{:x}{id:x}",
                std::process::id()
            ));
            match fs::create_dir(&dir) {
                Ok(()) => return Ok(Self(dir)),
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
                Err(error) => return Err(error),
            }
        }
        Err(io::ErrorKind::AlreadyExists.into())
    }
    fn sample(&self) -> PathBuf {
        self.0.join("ornek.mp4")
    }
}

impl Drop for SampleDirectory {
    fn drop(&mut self) {
        let _ = fs::remove_file(self.sample());
        let _ = fs::remove_dir(&self.0);
    }
}

#[cfg(windows)]
fn process_cpu_ms(child: &Child) -> f64 {
    use std::os::windows::io::AsRawHandle;
    use windows_sys::Win32::System::Threading::GetProcessTimes;
    times_ms(child.as_raw_handle(), GetProcessTimes)
}

#[cfg(not(windows))]
fn process_cpu_ms(_: &Child) -> f64 {
    0.0
}

#[cfg(windows)]
fn times_ms(
    handle: windows_sys::Win32::Foundation::HANDLE,
    read: unsafe extern "system" fn(
        windows_sys::Win32::Foundation::HANDLE,
        *mut windows_sys::Win32::Foundation::FILETIME,
        *mut windows_sys::Win32::Foundation::FILETIME,
        *mut windows_sys::Win32::Foundation::FILETIME,
        *mut windows_sys::Win32::Foundation::FILETIME,
    ) -> i32,
) -> f64 {
    use windows_sys::Win32::Foundation::FILETIME;
    let (mut created, mut exited, mut kernel, mut user) = (
        FILETIME::default(),
        FILETIME::default(),
        FILETIME::default(),
        FILETIME::default(),
    );
    // SAFETY: Sistem çağrısı için canlı süreç veya iş parçacığı tanıtıcısı ve dört yazılabilir FILETIME verilir.
    if unsafe { read(handle, &mut created, &mut exited, &mut kernel, &mut user) } == 0 {
        return 0.0;
    }
    let ticks =
        |value: FILETIME| (u64::from(value.dwHighDateTime) << 32) | u64::from(value.dwLowDateTime);
    ticks(kernel).saturating_add(ticks(user)) as f64 / 10_000.0
}

#[cfg(windows)]
fn calibrate_cpu_clock(duration: Duration, cancel: &Cancel) -> f64 {
    use windows_sys::Win32::System::Threading::{GetCurrentThread, GetThreadTimes};
    if duration.is_zero() || cancel.is_canceled() {
        return 0.0;
    }
    // SAFETY: Sahte tanıtıcı yalnız çağıran iş parçacığında ve GetThreadTimes ile kullanılır.
    let handle = unsafe { GetCurrentThread() };
    let started = Instant::now();
    let before = times_ms(handle, GetThreadTimes);
    let mut n = 1.0_f64;
    while started.elapsed() < duration {
        if cancel.is_canceled() {
            return 0.0;
        }
        n = (n + 1.0).sqrt() * 1.000001;
        std::hint::black_box(n);
    }
    let wall = ms(started);
    let charged = times_ms(handle, GetThreadTimes) - before;
    if charged <= 0.0 || wall <= 0 {
        0.0
    } else {
        wall as f64 / charged
    }
}

#[cfg(not(windows))]
fn calibrate_cpu_clock(_: Duration, _: &Cancel) -> f64 {
    0.0
}
