use std::path::{Path, PathBuf, absolute};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use vidshrink_core::engine::calculator;
use vidshrink_core::engine::options::PlanOptions;
use vidshrink_core::engine::plan::CodecPreference;
use vidshrink_core::engine::retry::megabytes;
use vidshrink_core::engine::streams::{OutputContainer, extension_of};
use vidshrink_core::sayi::bicim;
use vidshrink_ffmpeg::attempts::{EncodeError, EncodeJob};
use vidshrink_ffmpeg::capabilities::Capabilities;
use vidshrink_ffmpeg::command::EncodeProgress;
use vidshrink_ffmpeg::probe_media;
use vidshrink_ffmpeg::runner::Runner;
use vidshrink_ffmpeg::tools::{Cancel, Tools};

const SPACE_MULTIPLIER: f64 = 3.0;
const SPACE_BUFFER_MB: f64 = 200.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ShrinkCodec {
    #[default]
    Auto,
    H264,
    Hevc,
    Av1,
    Vp9,
}

impl ShrinkCodec {
    pub const ALL: [Self; 5] = [Self::Auto, Self::H264, Self::Hevc, Self::Av1, Self::Vp9];

    pub fn label(self) -> &'static str {
        match self {
            Self::Auto => "Otomatik",
            Self::H264 => "H.264",
            Self::Hevc => "HEVC",
            Self::Av1 => "AV1",
            Self::Vp9 => "VP9",
        }
    }

    pub fn apply(self, target_mb: f64) -> PlanOptions {
        PlanOptions {
            target_mb,
            codec: match self {
                Self::H264 => CodecPreference::Compatible,
                Self::Av1 => CodecPreference::MaxCompression,
                _ => CodecPreference::Auto,
            },
            locked_codec: match self {
                Self::Hevc => Some("libx265".into()),
                Self::Vp9 => Some("libvpx-vp9".into()),
                _ => None,
            },
            ..PlanOptions::default()
        }
    }
}

#[derive(Debug, Clone)]
pub struct ShrinkProgressSnapshot {
    pub stage: String,
    pub fraction: f64,
    pub remaining: Option<Duration>,
    pub output_mb: f64,
}

#[derive(Debug, Clone)]
pub enum ShrinkStatus {
    InBand,
    UnderBand,
    CeilingExceeded,
    Canceled,
    Failed,
}

impl ShrinkStatus {
    pub fn label(&self) -> &'static str {
        match self {
            Self::InBand => "Hedef bantta tamamlandı",
            Self::UnderBand => "Hedefin altında tamamlandı",
            Self::CeilingExceeded => "Hedef boyut aşıldı",
            Self::Canceled => "İptal edildi",
            Self::Failed => "Hata oluştu",
        }
    }
}

#[derive(Debug, Clone)]
pub struct ShrinkOutcome {
    pub status: ShrinkStatus,
    pub input_mb: f64,
    pub output_mb: f64,
    pub output_path: Option<PathBuf>,
    pub target_mb: f64,
    pub message: Option<String>,
}

#[derive(Default)]
pub struct ShrinkJobState {
    pub running: bool,
    pub progress: Option<ShrinkProgressSnapshot>,
    pub outcome: Option<ShrinkOutcome>,
}

pub struct ShrinkHandle {
    pub cancel: Cancel,
    pub state: Arc<Mutex<ShrinkJobState>>,
}

impl ShrinkHandle {
    pub fn start(input: PathBuf, target_mb: f64, codec: ShrinkCodec) -> Self {
        let cancel = Cancel::default();
        let state = Arc::new(Mutex::new(ShrinkJobState {
            running: true,
            progress: Some(ShrinkProgressSnapshot {
                stage: "Hazırlanıyor".to_string(),
                fraction: 0.0,
                remaining: None,
                output_mb: 0.0,
            }),
            outcome: None,
        }));

        let bg_cancel = cancel.clone();
        let bg_state = Arc::clone(&state);
        thread::Builder::new()
            .name("vidshrink-shrink".to_string())
            .spawn(move || {
                let outcome = run_shrink(&input, target_mb, codec, &bg_cancel, &bg_state);
                let mut guard = bg_state.lock().unwrap_or_else(|e| e.into_inner());
                guard.running = false;
                guard.outcome = Some(outcome);
            })
            .ok();

        Self { cancel, state }
    }

    pub fn cancel(&self) {
        self.cancel.cancel();
    }

    pub fn snapshot(&self) -> (bool, Option<ShrinkProgressSnapshot>, Option<ShrinkOutcome>) {
        let guard = self.state.lock().unwrap_or_else(|e| e.into_inner());
        (guard.running, guard.progress.clone(), guard.outcome.clone())
    }
}

pub fn parse_size_mb(text: &str) -> Option<f64> {
    let lower = text.trim().to_ascii_lowercase();
    let (number, factor) = if let Some(n) = lower.strip_suffix("gb") {
        (n, 1024.0)
    } else if let Some(n) = lower.strip_suffix('g') {
        (n, 1024.0)
    } else {
        let n = lower.strip_suffix("mb").or_else(|| lower.strip_suffix('m'));
        (n.unwrap_or(&lower), 1.0)
    };
    let mb = number.trim().replace(',', ".").parse::<f64>().ok()? * factor;
    (mb.is_finite() && (0.1..=65536.0).contains(&mb)).then_some(mb)
}

pub fn unique_output_path(input: &Path, extension: &str) -> PathBuf {
    let name = input
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    let cut = name.len().saturating_sub("_kucult".len());
    let stem = match name.get(cut..) {
        Some(tail) if tail.eq_ignore_ascii_case("_kucult") => &name[..cut],
        _ => &name,
    };
    let mut candidate = input.with_file_name(format!("{stem}_kucult.{extension}"));
    let mut index = 2;
    while candidate == input || candidate.exists() {
        candidate = input.with_file_name(format!("{stem}_kucult_{index}.{extension}"));
        index += 1;
    }
    candidate
}

pub fn run_shrink(
    input_path: &Path,
    target_mb: f64,
    codec: ShrinkCodec,
    cancel: &Cancel,
    state: &Arc<Mutex<ShrinkJobState>>,
) -> ShrinkOutcome {
    let input_mb = std::fs::metadata(input_path)
        .map(|m| megabytes(m.len()))
        .unwrap_or(0.0);

    let fail = |msg: String| ShrinkOutcome {
        status: if cancel.is_canceled() {
            ShrinkStatus::Canceled
        } else {
            ShrinkStatus::Failed
        },
        input_mb,
        output_mb: 0.0,
        output_path: None,
        target_mb,
        message: Some(msg),
    };

    if !input_path.is_file() {
        return fail("Seçilen dosya bulunamadı.".to_string());
    }

    let tools = match Tools::locate(None) {
        Ok(t) => t,
        Err(err) => return fail(err.to_string()),
    };
    let input = match absolute(input_path) {
        Ok(p) => p,
        Err(err) => return fail(err.to_string()),
    };
    let info = match probe_media(&tools, &input, false, cancel) {
        Ok(i) => i,
        Err(err) => return fail(err.to_string()),
    };
    let capabilities = match Capabilities::load(&tools, cancel) {
        Ok(c) => c,
        Err(err) => return fail(err.to_string()),
    };
    let options = codec.apply(target_mb);
    let decided = match calculator::build(&info, &options, None, Some(&capabilities)) {
        Ok(d) => d,
        Err(err) => return fail(err.to_string()),
    };
    let container = decided
        .plan
        .streams
        .as_ref()
        .map_or(OutputContainer::Mp4, |s| s.container);
    let output = unique_output_path(&input, extension_of(container));
    let same = matches!(
        (input.canonicalize(), output.canonicalize()),
        (Ok(a), Ok(b)) if a == b
    );
    if same || input == output {
        return fail("Çıktı, kaynak dosyanın kendisi olamaz.".to_string());
    }

    let needed = target_mb * SPACE_MULTIPLIER + SPACE_BUFFER_MB;
    if let Some(free) = available_space_mb(&output)
        && free < needed
    {
        return fail(format!(
            "Diskte en az {} MB boş yer gerekiyor (mevcut: {} MB).",
            bicim(needed, "0"),
            bicim(free, "0")
        ));
    }

    let mut report = |progress: &EncodeProgress| {
        let mut guard = state.lock().unwrap_or_else(|e| e.into_inner());
        guard.progress = Some(ShrinkProgressSnapshot {
            stage: progress.stage.clone(),
            fraction: progress.fraction.clamp(0.0, 1.0),
            remaining: progress.remaining,
            output_mb: progress.output_mb,
        });
    };

    let runner = Runner {
        tools: &tools,
        capabilities: &capabilities,
        cancel,
    };
    let job = EncodeJob {
        info: &info,
        output: &output,
        target_mb,
        fill_policy: options.fill_policy,
    };
    let outcome = runner.encode(&job, decided.plan, Some(&mut report), None);
    let result = match outcome {
        Ok(delivery) => delivery.result,
        Err(EncodeError::Canceled) => {
            return ShrinkOutcome {
                status: ShrinkStatus::Canceled,
                input_mb,
                output_mb: 0.0,
                output_path: None,
                target_mb,
                message: Some("İşlem iptal edildi; yarım dosya bırakılmadı.".to_string()),
            };
        }
        Err(err) => return fail(err.to_string()),
    };

    let status = if result.ceiling_exceeded {
        ShrinkStatus::CeilingExceeded
    } else if !result.success {
        ShrinkStatus::Failed
    } else if result.under_band {
        ShrinkStatus::UnderBand
    } else {
        ShrinkStatus::InBand
    };

    ShrinkOutcome {
        status,
        input_mb,
        output_mb: result.output_mb,
        output_path: result.success.then_some(result.output_path),
        target_mb,
        message: result.error,
    }
}

#[cfg(target_os = "windows")]
fn available_space_mb(output: &Path) -> Option<f64> {
    use std::os::windows::ffi::OsStrExt;
    unsafe extern "system" {
        fn GetDiskFreeSpaceExW(
            lpDirectoryName: *const u16,
            lpFreeBytesAvailableToCaller: *mut u64,
            lpTotalNumberOfBytes: *mut u64,
            lpTotalNumberOfFreeBytes: *mut u64,
        ) -> i32;
    }
    let dir = output.parent()?;
    let wide: Vec<u16> = dir.as_os_str().encode_wide().chain(Some(0)).collect();
    let mut free_bytes: u64 = 0;
    let ok = unsafe {
        GetDiskFreeSpaceExW(
            wide.as_ptr(),
            &mut free_bytes,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
        )
    };
    if ok != 0 {
        Some(megabytes(free_bytes))
    } else {
        None
    }
}

#[cfg(not(target_os = "windows"))]
fn available_space_mb(_output: &Path) -> Option<f64> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::Command as ProcessCommand;

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "vidshrink-shrink-test-{name}-{}",
            std::process::id()
        ));
        let _ = std::fs::create_dir_all(&dir);
        dir
    }

    fn has_partial_files(dir: &Path) -> bool {
        std::fs::read_dir(dir)
            .into_iter()
            .flatten()
            .flatten()
            .any(|e| {
                e.file_name()
                    .to_string_lossy()
                    .starts_with("vidshrink_partial_")
            })
    }

    #[test]
    fn shrink_cancel_leaves_no_partial_files() {
        let Ok(tools) = Tools::locate(None) else {
            eprintln!("SKIPPED: ffmpeg/ffprobe bulunamadı");
            return;
        };
        let dir = temp_dir("cancel");
        let input = dir.join("sample.mp4");
        let created = ProcessCommand::new(&tools.ffmpeg)
            .args([
                "-y",
                "-v",
                "error",
                "-f",
                "lavfi",
                "-i",
                "testsrc2=size=640x360:rate=30:duration=4",
                "-f",
                "lavfi",
                "-i",
                "sine=frequency=440:duration=4",
                "-c:v",
                "libx264",
                "-preset",
                "ultrafast",
                "-pix_fmt",
                "yuv420p",
                "-c:a",
                "aac",
                "-shortest",
            ])
            .arg(&input)
            .status()
            .is_ok_and(|s| s.success());
        if !created {
            eprintln!("SKIPPED: test videosu üretilemedi");
            let _ = std::fs::remove_dir_all(&dir);
            return;
        }
        let cancel = Cancel::default();
        cancel.cancel();
        let state = Arc::new(Mutex::new(ShrinkJobState::default()));
        let outcome = run_shrink(&input, 1.0, ShrinkCodec::H264, &cancel, &state);
        assert!(matches!(outcome.status, ShrinkStatus::Canceled));
        assert!(!has_partial_files(&dir));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn unique_output_path_never_matches_input() {
        let dir = temp_dir("unique");
        let input = dir.join("video.mp4");
        let out = unique_output_path(&input, "mp4");
        assert_ne!(out, input);
        assert!(
            out.file_name()
                .unwrap()
                .to_string_lossy()
                .contains("_kucult")
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn parse_size_mb_matches_cli_formats() {
        assert_eq!(parse_size_mb("25"), Some(25.0));
        assert_eq!(parse_size_mb("25MB"), Some(25.0));
        assert_eq!(parse_size_mb("1.5GB"), Some(1536.0));
        assert_eq!(parse_size_mb("12,5m"), Some(12.5));
        assert_eq!(parse_size_mb("0"), None);
        assert_eq!(parse_size_mb("abc"), None);
    }

    #[test]
    fn shrink_real_clip_lands_under_target() {
        let Ok(tools) = Tools::locate(None) else {
            eprintln!("SKIPPED: ffmpeg/ffprobe bulunamadı");
            return;
        };
        let dir = temp_dir("real-encode");
        let input = dir.join("source.mp4");
        let created = ProcessCommand::new(&tools.ffmpeg)
            .args([
                "-y",
                "-v",
                "error",
                "-f",
                "lavfi",
                "-i",
                "testsrc2=size=640x360:rate=30:duration=4",
                "-f",
                "lavfi",
                "-i",
                "sine=frequency=440:duration=4",
                "-c:v",
                "libx264",
                "-preset",
                "ultrafast",
                "-b:v",
                "4000k",
                "-pix_fmt",
                "yuv420p",
                "-c:a",
                "aac",
                "-shortest",
            ])
            .arg(&input)
            .status()
            .is_ok_and(|s| s.success());
        if !created {
            eprintln!("SKIPPED: test videosu üretilemedi");
            let _ = std::fs::remove_dir_all(&dir);
            return;
        }
        let source_len = std::fs::metadata(&input).expect("source meta").len();
        let cancel = Cancel::default();
        let state = Arc::new(Mutex::new(ShrinkJobState::default()));
        let outcome = run_shrink(&input, 1.0, ShrinkCodec::H264, &cancel, &state);
        assert!(
            matches!(
                outcome.status,
                ShrinkStatus::InBand | ShrinkStatus::UnderBand
            ),
            "unexpected shrink status: {:?} ({:?})",
            outcome.status,
            outcome.message
        );
        assert!(outcome.output_mb > 0.0 && outcome.output_mb <= 1.05);
        let out_path = outcome.output_path.expect("output path should exist");
        assert!(out_path.is_file());
        assert_eq!(
            std::fs::metadata(&input).expect("source meta after").len(),
            source_len
        );
        assert!(!has_partial_files(&dir));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
