use std::path::{Path, PathBuf, absolute};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use vidshrink_core::MediaInfo;
use vidshrink_core::engine::codec::crf_range;
use vidshrink_core::engine::conversion::{
    self, ConversionPlan, ConversionQualityMode, default_audio_codec,
};
use vidshrink_core::engine::intermediate;
use vidshrink_core::engine::retry::megabytes;
use vidshrink_ffmpeg::attempts::EncodeError;
use vidshrink_ffmpeg::capabilities::Capabilities;
use vidshrink_ffmpeg::command::EncodeProgress;
use vidshrink_ffmpeg::convert::writes_folder;
use vidshrink_ffmpeg::probe_media;
use vidshrink_ffmpeg::runner::Runner;
use vidshrink_ffmpeg::tools::{Cancel, Tools};

pub const CONVERT_CONTAINERS: [(&str, &str); 14] = [
    ("mp4", "MP4"),
    ("mkv", "MKV"),
    ("webm", "WebM"),
    ("mov", "MOV"),
    ("avi", "AVI"),
    ("gif", "GIF"),
    ("webp", "WebP"),
    ("mp3", "MP3"),
    ("m4a", "M4A"),
    ("wav", "WAV"),
    ("flac", "FLAC"),
    ("opus", "Opus"),
    ("png", "PNG"),
    ("jpg", "JPG"),
];

pub const CONVERT_VIDEO_CODECS: [(&str, &str); 7] = [
    ("libx264", "H.264"),
    ("libx265", "H.265"),
    ("libvpx-vp9", "VP9"),
    ("libsvtav1", "AV1"),
    ("copy", "Kopyala"),
    ("prores_ks:standard", "ProRes"),
    ("dnxhd:dnxhr_sq", "DNxHR"),
];

pub const CONVERT_AUDIO_CODECS: [(Option<&str>, &str); 7] = [
    (Some("aac"), "AAC"),
    (Some("libopus"), "Opus"),
    (Some("libmp3lame"), "MP3"),
    (Some("pcm_s16le"), "PCM"),
    (Some("flac"), "FLAC"),
    (Some("copy"), "Kopyala"),
    (None, "Ses Yok"),
];

#[derive(Debug, Clone, PartialEq)]
pub struct ConvertUiOptions {
    pub container: String,
    pub video_codec_id: String,
    pub audio_codec: Option<String>,
    pub quality_mode: ConversionQualityMode,
    pub crf: i32,
    pub video_bitrate_k: i32,
    pub audio_bitrate_k: i32,
}

impl Default for ConvertUiOptions {
    fn default() -> Self {
        Self {
            container: "mp4".to_string(),
            video_codec_id: "libx264".to_string(),
            audio_codec: Some("aac".to_string()),
            quality_mode: ConversionQualityMode::Crf,
            crf: 23,
            video_bitrate_k: 2500,
            audio_bitrate_k: 128,
        }
    }
}

impl ConvertUiOptions {
    pub fn select_container(&mut self, container: &str) {
        self.container = container.to_string();
        if let Some(fixed) = default_audio_codec(container) {
            self.audio_codec = Some(fixed.to_string());
        } else if container == "webm" {
            if !matches!(
                self.video_codec_id.as_str(),
                "libvpx-vp9" | "libsvtav1" | "copy"
            ) {
                self.video_codec_id = "libvpx-vp9".to_string();
            }
            if self.audio_codec.is_some() {
                self.audio_codec = Some("libopus".to_string());
            }
        } else if container == "avi" && !matches!(self.video_codec_id.as_str(), "libx264" | "copy")
        {
            self.video_codec_id = "libx264".to_string();
        }
        self.clamp_crf();
    }

    pub fn select_video_codec(&mut self, codec_id: &str) {
        self.video_codec_id = codec_id.to_string();
        self.clamp_crf();
    }

    pub fn clamp_crf(&mut self) {
        let (codec, _) = self.resolved_video_codec();
        let (min, max) = crf_range(&codec);
        self.crf = self.crf.clamp(min, max);
    }

    pub fn crf_bounds(&self) -> (i32, i32) {
        let (codec, _) = self.resolved_video_codec();
        crf_range(&codec)
    }

    fn resolved_video_codec(&self) -> (String, Option<String>) {
        if let Some(profile) = intermediate::from_id(&self.video_codec_id) {
            (
                profile.encoder.to_string(),
                Some(profile.profile.to_string()),
            )
        } else {
            (self.video_codec_id.clone(), None)
        }
    }

    pub fn to_plan(&self) -> ConversionPlan {
        let (video_codec, video_profile) = self.resolved_video_codec();
        let audio_codec = match default_audio_codec(&self.container) {
            Some(fixed) => Some(fixed.to_string()),
            None => self.audio_codec.clone(),
        };
        ConversionPlan {
            container: self.container.clone(),
            video_codec,
            video_profile,
            quality_mode: self.quality_mode,
            crf: self.crf,
            video_bitrate_k: self.video_bitrate_k,
            audio_codec,
            audio_bitrate_k: self.audio_bitrate_k,
            ..ConversionPlan::default()
        }
    }
}

#[derive(Debug, Clone)]
pub struct ConvertSourceInfo {
    pub path: PathBuf,
    pub info: MediaInfo,
    pub size_mb: f64,
}

#[derive(Debug, Clone)]
pub struct ConvertProgressSnapshot {
    pub stage: String,
    pub fraction: f64,
    pub remaining: Option<Duration>,
    pub output_mb: f64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConvertStatus {
    Completed,
    Canceled,
    Failed,
}

#[derive(Debug, Clone)]
pub struct ConvertOutcome {
    pub status: ConvertStatus,
    pub input_mb: f64,
    pub output_mb: f64,
    pub output_path: Option<PathBuf>,
    pub message: Option<String>,
}

#[derive(Default)]
pub struct ConvertJobState {
    pub running: bool,
    pub progress: Option<ConvertProgressSnapshot>,
    pub outcome: Option<ConvertOutcome>,
}

pub type ConvertSnapshot = (
    bool,
    Option<ConvertProgressSnapshot>,
    Option<ConvertOutcome>,
);

pub struct ConvertHandle {
    cancel: Cancel,
    state: Arc<Mutex<ConvertJobState>>,
}

impl ConvertHandle {
    pub fn start(input_path: PathBuf, options: ConvertUiOptions) -> Self {
        let cancel = Cancel::default();
        let state = Arc::new(Mutex::new(ConvertJobState {
            running: true,
            progress: Some(ConvertProgressSnapshot {
                stage: "Hazırlanıyor".to_string(),
                fraction: 0.0,
                remaining: None,
                output_mb: 0.0,
            }),
            outcome: None,
        }));
        let worker_cancel = cancel.clone();
        let worker_state = Arc::clone(&state);
        thread::spawn(move || {
            let outcome = run_convert(&input_path, &options, &worker_cancel, &worker_state);
            let mut guard = worker_state.lock().unwrap_or_else(|e| e.into_inner());
            guard.outcome = Some(outcome);
            guard.running = false;
        });
        Self { cancel, state }
    }

    pub fn cancel(&self) {
        self.cancel.cancel();
    }

    pub fn snapshot(&self) -> ConvertSnapshot {
        let guard = self.state.lock().unwrap_or_else(|e| e.into_inner());
        (guard.running, guard.progress.clone(), guard.outcome.clone())
    }
}

pub fn probe_convert_source(input_path: &Path) -> Result<ConvertSourceInfo, String> {
    let tools = Tools::locate(None).map_err(|e| e.to_string())?;
    let input = absolute(input_path).map_err(|e| e.to_string())?;
    let cancel = Cancel::default();
    let info = probe_media(&tools, &input, false, &cancel).map_err(|e| e.to_string())?;
    let size_mb = std::fs::metadata(&input)
        .map(|m| megabytes(m.len()))
        .unwrap_or(0.0);
    Ok(ConvertSourceInfo {
        path: input,
        info,
        size_mb,
    })
}

pub fn unique_convert_output(input: &Path, plan: &ConversionPlan) -> PathBuf {
    let name = input
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    let suffix = "_converted";
    let cut = name.len().saturating_sub(suffix.len());
    let stem = match name.get(cut..) {
        Some(tail) if tail.eq_ignore_ascii_case(suffix) => &name[..cut],
        _ => &name,
    };
    if writes_folder(plan) {
        let mut candidate = input.with_file_name(format!("{stem}_frames"));
        let mut index = 2;
        while candidate == input || candidate.exists() {
            candidate = input.with_file_name(format!("{stem}_frames_{index}"));
            index += 1;
        }
        return candidate;
    }
    let ext = &plan.container;
    let mut candidate = input.with_file_name(format!("{stem}{suffix}.{ext}"));
    let mut index = 2;
    while candidate == input || candidate.exists() {
        candidate = input.with_file_name(format!("{stem}{suffix}_{index}.{ext}"));
        index += 1;
    }
    candidate
}

fn same_file(input: &Path, output: &Path) -> bool {
    let same = matches!(
        (input.canonicalize(), output.canonicalize()),
        (Ok(a), Ok(b)) if a == b
    );
    same || input == output
}

pub fn run_convert(
    input_path: &Path,
    options: &ConvertUiOptions,
    cancel: &Cancel,
    state: &Arc<Mutex<ConvertJobState>>,
) -> ConvertOutcome {
    let input_mb = std::fs::metadata(input_path)
        .map(|m| megabytes(m.len()))
        .unwrap_or(0.0);
    let fail = |msg: String| ConvertOutcome {
        status: if cancel.is_canceled() {
            ConvertStatus::Canceled
        } else {
            ConvertStatus::Failed
        },
        input_mb,
        output_mb: 0.0,
        output_path: None,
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
        Err(err) => {
            if cancel.is_canceled() {
                return ConvertOutcome {
                    status: ConvertStatus::Canceled,
                    input_mb,
                    output_mb: 0.0,
                    output_path: None,
                    message: Some("Dönüştürme iptal edildi; yarım dosya bırakılmadı.".to_string()),
                };
            }
            return fail(err.to_string());
        }
    };

    let plan = options.to_plan();
    let capabilities = match Capabilities::load(&tools, cancel) {
        Ok(c) => c,
        Err(err) => {
            if cancel.is_canceled() {
                return ConvertOutcome {
                    status: ConvertStatus::Canceled,
                    input_mb,
                    output_mb: 0.0,
                    output_path: None,
                    message: Some("Dönüştürme iptal edildi; yarım dosya bırakılmadı.".to_string()),
                };
            }
            return fail(err.to_string());
        }
    };

    if !conversion::container_available(&plan.container, Some(&capabilities)) {
        return fail(format!("Bu ffmpeg {} yazamıyor.", plan.container));
    }

    let errors = conversion::validate(&info, &plan);
    if !errors.is_empty() {
        return fail(format!("Bu seçimle dönüştürülemez: {}", errors.join(" ")));
    }

    let output = unique_convert_output(&input, &plan);
    if same_file(&input, &output) {
        return fail("Çıktı, kaynak dosyanın kendisi olamaz.".to_string());
    }

    let mut report = |progress: &EncodeProgress| {
        let mut guard = state.lock().unwrap_or_else(|e| e.into_inner());
        guard.progress = Some(ConvertProgressSnapshot {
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
    match runner.convert(&info, &plan, &output, Some(&mut report)) {
        Ok(bytes) => ConvertOutcome {
            status: ConvertStatus::Completed,
            input_mb,
            output_mb: megabytes(bytes),
            output_path: Some(output),
            message: None,
        },
        Err(EncodeError::Canceled) => ConvertOutcome {
            status: ConvertStatus::Canceled,
            input_mb,
            output_mb: 0.0,
            output_path: None,
            message: Some("Dönüştürme iptal edildi; yarım dosya bırakılmadı.".to_string()),
        },
        Err(err) => fail(err.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::Command as ProcessCommand;
    use vidshrink_core::engine::conversion::ConversionContext;
    use vidshrink_ffmpeg::capabilities::NULL_SINK;

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "vidshrink-convert-test-{name}-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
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

    fn generate_sample(ffmpeg: &Path, path: &Path, duration_secs: u32) -> bool {
        ProcessCommand::new(ffmpeg)
            .args([
                "-y",
                "-v",
                "error",
                "-f",
                "lavfi",
                "-i",
                &format!("testsrc2=size=640x360:rate=30:duration={duration_secs}"),
                "-f",
                "lavfi",
                "-i",
                &format!("sine=frequency=440:duration={duration_secs}"),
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
            .arg(path)
            .status()
            .is_ok_and(|s| s.success())
    }

    #[test]
    fn unique_convert_output_never_matches_input() {
        let input = PathBuf::from("C:/tmp/ornek_converted.mp4");
        let plan = ConvertUiOptions::default().to_plan();
        let out = unique_convert_output(&input, &plan);
        assert_ne!(out, input);
        assert_eq!(
            out.file_name().and_then(|s| s.to_str()),
            Some("ornek_converted_2.mp4")
        );
    }

    #[test]
    fn convert_plan_and_ffmpeg_args_match_cli_exactly() {
        let Ok(tools) = Tools::locate(None) else {
            eprintln!("SKIPPED: ffmpeg/ffprobe bulunamadı");
            return;
        };
        let dir = temp_dir("cli-parity");
        let input = dir.join("source.mp4");
        if !generate_sample(&tools.ffmpeg, &input, 2) {
            eprintln!("SKIPPED: test videosu üretilemedi");
            let _ = std::fs::remove_dir_all(&dir);
            return;
        }
        let cancel = Cancel::default();
        let info = probe_media(&tools, &input, false, &cancel).expect("probe");
        let capabilities = Capabilities::load(&tools, &cancel).expect("caps");
        let ctx = ConversionContext {
            palette: None,
            availability: Some(&capabilities),
            pass: 0,
            pass_log: None,
            null_sink: NULL_SINK,
        };

        let cases: Vec<(ConvertUiOptions, ConversionPlan)> = vec![
            (ConvertUiOptions::default(), ConversionPlan::default()),
            (
                ConvertUiOptions {
                    container: "mkv".to_string(),
                    video_codec_id: "libx265".to_string(),
                    audio_codec: Some("libopus".to_string()),
                    crf: 26,
                    ..ConvertUiOptions::default()
                },
                ConversionPlan {
                    container: "mkv".to_string(),
                    video_codec: "libx265".to_string(),
                    audio_codec: Some("libopus".to_string()),
                    crf: 26,
                    ..ConversionPlan::default()
                },
            ),
            (
                ConvertUiOptions {
                    container: "webm".to_string(),
                    video_codec_id: "libvpx-vp9".to_string(),
                    audio_codec: Some("libopus".to_string()),
                    crf: 32,
                    ..ConvertUiOptions::default()
                },
                ConversionPlan {
                    container: "webm".to_string(),
                    video_codec: "libvpx-vp9".to_string(),
                    audio_codec: Some("libopus".to_string()),
                    crf: 32,
                    ..ConversionPlan::default()
                },
            ),
            (
                ConvertUiOptions {
                    container: "mp3".to_string(),
                    ..ConvertUiOptions::default()
                },
                ConversionPlan {
                    container: "mp3".to_string(),
                    audio_codec: Some("libmp3lame".to_string()),
                    ..ConversionPlan::default()
                },
            ),
            (
                ConvertUiOptions {
                    container: "mov".to_string(),
                    video_codec_id: "prores_ks:standard".to_string(),
                    audio_codec: Some("pcm_s16le".to_string()),
                    ..ConvertUiOptions::default()
                },
                ConversionPlan {
                    container: "mov".to_string(),
                    video_codec: "prores_ks".to_string(),
                    video_profile: Some("standard".to_string()),
                    audio_codec: Some("pcm_s16le".to_string()),
                    ..ConversionPlan::default()
                },
            ),
        ];

        for (ui_opts, cli_plan) in cases {
            let ui_plan = ui_opts.to_plan();
            assert_eq!(ui_plan, cli_plan);
            let out_str = dir
                .join(format!("out.{}", ui_plan.container))
                .to_string_lossy()
                .into_owned();
            let ui_args = conversion::build(&info, &ui_plan, &out_str, ctx).expect("ui args");
            let cli_args = conversion::build(&info, &cli_plan, &out_str, ctx).expect("cli args");
            assert_eq!(ui_args, cli_args);
        }

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn real_file_converts_and_keeps_source_intact() {
        let Ok(tools) = Tools::locate(None) else {
            eprintln!("SKIPPED: ffmpeg/ffprobe bulunamadı");
            return;
        };
        let dir = temp_dir("real");
        let input = dir.join("sample.mp4");
        if !generate_sample(&tools.ffmpeg, &input, 2) {
            eprintln!("SKIPPED: test videosu üretilemedi");
            let _ = std::fs::remove_dir_all(&dir);
            return;
        }
        let source_len = std::fs::metadata(&input).expect("source meta").len();
        let cancel = Cancel::default();
        let state = Arc::new(Mutex::new(ConvertJobState::default()));
        let opts = ConvertUiOptions {
            container: "mkv".to_string(),
            video_codec_id: "copy".to_string(),
            audio_codec: Some("copy".to_string()),
            ..ConvertUiOptions::default()
        };
        let outcome = run_convert(&input, &opts, &cancel, &state);
        assert_eq!(
            outcome.status,
            ConvertStatus::Completed,
            "{:?}",
            outcome.message
        );
        let out_path = outcome.output_path.expect("output path");
        assert_ne!(out_path, input);
        assert!(out_path.is_file());
        assert!(std::fs::metadata(&out_path).expect("out meta").len() > 0);
        assert_eq!(
            std::fs::metadata(&input).expect("source meta after").len(),
            source_len
        );
        assert!(!has_partial_files(&dir));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn convert_cancel_leaves_no_partial_files() {
        let Ok(tools) = Tools::locate(None) else {
            eprintln!("SKIPPED: ffmpeg/ffprobe bulunamadı");
            return;
        };
        let dir = temp_dir("cancel");
        let input = dir.join("sample.mp4");
        if !generate_sample(&tools.ffmpeg, &input, 8) {
            eprintln!("SKIPPED: test videosu üretilemedi");
            let _ = std::fs::remove_dir_all(&dir);
            return;
        }
        let cancel = Cancel::default();
        let cancel_trigger = cancel.clone();
        let state = Arc::new(Mutex::new(ConvertJobState::default()));
        let opts = ConvertUiOptions {
            container: "mkv".to_string(),
            video_codec_id: "libx265".to_string(),
            audio_codec: Some("aac".to_string()),
            crf: 23,
            ..ConvertUiOptions::default()
        };
        let killer = thread::spawn(move || {
            thread::sleep(Duration::from_millis(120));
            cancel_trigger.cancel();
        });
        let outcome = run_convert(&input, &opts, &cancel, &state);
        let _ = killer.join();
        assert_eq!(outcome.status, ConvertStatus::Canceled);
        assert!(outcome.output_path.is_none());
        assert!(!has_partial_files(&dir));
        let leftovers: Vec<_> = std::fs::read_dir(&dir)
            .into_iter()
            .flatten()
            .flatten()
            .filter(|e| e.path() != input)
            .collect();
        assert!(
            leftovers.is_empty(),
            "iptal sonrası artık dosya kaldı: {leftovers:?}"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
