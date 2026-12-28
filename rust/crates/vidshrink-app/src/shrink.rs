use std::path::{Path, PathBuf, absolute};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use vidshrink_core::MediaInfo;
use vidshrink_core::engine::calculator;
use vidshrink_core::engine::filters::{
    DeinterlaceMode, DenoiseFilter, SharpenMode, TransposeMode, VideoFilterOptions,
};
use vidshrink_core::engine::options::{AdviceCode, FillPolicy, PlanOptions};
use vidshrink_core::engine::plan::{
    AudioChannelOverride, CodecPreference, EncodeMode, EncoderPathOverride, HdrPolicy, Intent,
};
use vidshrink_core::engine::retry::megabytes;
use vidshrink_core::engine::strategy::{CompressionRegime, SpeedMode};
use vidshrink_core::engine::streams::{OutputContainer, extension_of};
use vidshrink_core::engine::trim::TrimWindow;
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
}

#[derive(Debug, Clone, PartialEq)]
pub struct ShrinkUiOptions {
    pub target_mb: f64,
    pub codec: ShrinkCodec,
    pub intent: Intent,
    pub fill_policy: FillPolicy,
    pub speed_mode: SpeedMode,
    pub encoder_path: EncoderPathOverride,
    pub container: Option<OutputContainer>,
    pub hdr_policy: HdrPolicy,
    pub allow_resolution_drop: bool,
    pub allow_fps_drop: bool,
    pub audio_channels: AudioChannelOverride,
    pub audio_loudnorm: bool,
    pub audio_denoise: bool,
    pub keep_all_tracks: bool,
    pub drop_metadata: bool,
    pub trim_start_sec: Option<f64>,
    pub trim_end_sec: Option<f64>,
    pub transpose: TransposeMode,
    pub denoise: DenoiseFilter,
    pub sharpen: SharpenMode,
    pub deinterlace: DeinterlaceMode,
    pub grayscale: bool,
}

impl Default for ShrinkUiOptions {
    fn default() -> Self {
        Self {
            target_mb: 25.0,
            codec: ShrinkCodec::Auto,
            intent: Intent::Sharing,
            fill_policy: FillPolicy::FillTarget,
            speed_mode: SpeedMode::Quality,
            encoder_path: EncoderPathOverride::Auto,
            container: None,
            hdr_policy: HdrPolicy::Preserve,
            allow_resolution_drop: true,
            allow_fps_drop: true,
            audio_channels: AudioChannelOverride::Auto,
            audio_loudnorm: false,
            audio_denoise: false,
            keep_all_tracks: false,
            drop_metadata: false,
            trim_start_sec: None,
            trim_end_sec: None,
            transpose: TransposeMode::None,
            denoise: DenoiseFilter::Off,
            sharpen: SharpenMode::Off,
            deinterlace: DeinterlaceMode::Auto,
            grayscale: false,
        }
    }
}

impl ShrinkUiOptions {
    pub fn to_plan_options(&self, source_duration_sec: f64) -> PlanOptions {
        let trim = TrimWindow::of(self.trim_start_sec, self.trim_end_sec, source_duration_sec)
            .ok()
            .flatten();
        PlanOptions {
            target_mb: self.target_mb,
            intent: self.intent,
            codec: match self.codec {
                ShrinkCodec::H264 => CodecPreference::Compatible,
                ShrinkCodec::Av1 => CodecPreference::MaxCompression,
                _ => CodecPreference::Auto,
            },
            locked_codec: match self.codec {
                ShrinkCodec::Hevc => Some("libx265".into()),
                ShrinkCodec::Vp9 => Some("libvpx-vp9".into()),
                _ => None,
            },
            fill_policy: self.fill_policy,
            speed_mode: self.speed_mode,
            encoder_path: self.encoder_path,
            delivered_container: self.container,
            hdr_policy: self.hdr_policy,
            allow_resolution_drop: self.allow_resolution_drop,
            allow_fps_drop: self.allow_fps_drop,
            audio_channels: self.audio_channels,
            audio_loudnorm: self.audio_loudnorm,
            audio_denoise: self.audio_denoise,
            keep_all_tracks: self.keep_all_tracks,
            drop_metadata: self.drop_metadata,
            trim,
            filters: VideoFilterOptions {
                transpose: self.transpose,
                denoise: self.denoise,
                sharpen: self.sharpen,
                deinterlace: self.deinterlace,
                grayscale: self.grayscale,
                ..VideoFilterOptions::default()
            },
            ..PlanOptions::default()
        }
    }
}

#[derive(Debug, Clone)]
pub struct ShrinkPreview {
    pub source_width: i32,
    pub source_height: i32,
    pub source_fps: f64,
    pub source_duration: f64,
    pub source_mb: f64,
    pub source_codec: String,
    pub plan_codec: String,
    pub plan_mode: &'static str,
    pub plan_width: i32,
    pub plan_height: i32,
    pub plan_fps: f64,
    pub video_bitrate_k: i32,
    pub audio_bitrate_k: i32,
    pub regime_label: &'static str,
    pub predicted_quality: f64,
    pub advice_notes: Vec<String>,
}

fn advice_text(code: AdviceCode) -> &'static str {
    match code {
        AdviceCode::BudgetIsGenerous => "Bütçe geniş; yüksek kalite korunabilir.",
        AdviceCode::QualityCeilingReached => "Kaynak kalite tavanına ulaşıldı.",
        AdviceCode::CodecUpgradeRecommended => "Daha iyi kalite için modern kodek önerilir.",
        AdviceCode::HardwareCodecCostsQuality => "Donanım kodlayıcı kaliteyi bir miktar düşürür.",
        AdviceCode::ResolutionReduced => "Hedef boyut için çözünürlük düşürüldü.",
        AdviceCode::FrameRateReduced => "Hedef boyut için kare hızı düşürüldü.",
        AdviceCode::AudioReduced => "Hedef bütçe için ses bit hızı düşürüldü.",
        AdviceCode::AudioMono => "Ses yer açmak için mono yapıldı.",
        AdviceCode::TargetEnforcedTwoPass => "Hedef boyut için 2-geçişli kodlama seçildi.",
        AdviceCode::ExtremeRatioWarning => {
            "Aşırı sıkıştırma oranı: kalite kaybı belirgin olabilir."
        }
        AdviceCode::ContentIsSimple => "İçerik sade; kolay sıkışıyor.",
        AdviceCode::ContentIsComplex => "İçerik hareketli/karmaşık; bit bütçesi zorlanıyor.",
        AdviceCode::ScaleSavesLittle => "Çözünürlük düşürmek çok az alan kazandırıyor.",
        AdviceCode::ScaleSavesMuch => "Çözünürlük düşürmek belirgin alan kazandırıyor.",
        AdviceCode::TargetBelowCodecFloor => "Hedef boyut kodeğin güvenli alt sınırının altında.",
        AdviceCode::FrameRateCutForFloor => "Alt sınıra sığmak için FPS azaltıldı.",
        AdviceCode::MotionCutIsCheap => "FPS azaltmak bu klipte düşük maliyetli.",
        AdviceCode::MotionCutIsExpensive => "FPS azaltmak akıcılığı belirgin azaltır.",
        AdviceCode::EncoderFallback => "Seçili kodlayıcı bulunamadı; yedeğe geçildi.",
        AdviceCode::HdrTonemapped => "HDR görüntü SDR renk alanına dönüştürülecek.",
    }
}

pub struct ProbeCache {
    pub capabilities: Capabilities,
    pub info: MediaInfo,
    pub input_path: PathBuf,
}

impl ProbeCache {
    pub fn load(input_path: &Path) -> Result<Self, String> {
        let tools = Tools::locate(None).map_err(|e| e.to_string())?;
        let input = absolute(input_path).map_err(|e| e.to_string())?;
        let cancel = Cancel::default();
        let info = probe_media(&tools, &input, false, &cancel).map_err(|e| e.to_string())?;
        let capabilities = Capabilities::load(&tools, &cancel).map_err(|e| e.to_string())?;
        Ok(Self {
            capabilities,
            info,
            input_path: input,
        })
    }

    pub fn preview(&self, opts: &ShrinkUiOptions) -> Result<ShrinkPreview, String> {
        let plan_opts = opts.to_plan_options(self.info.duration_seconds);
        let decided = calculator::build(&self.info, &plan_opts, None, Some(&self.capabilities))
            .map_err(|e| e.to_string())?;
        let p = &decided.plan;
        let source_mb = std::fs::metadata(&self.input_path)
            .map(|m| megabytes(m.len()))
            .unwrap_or(0.0);
        let regime = CompressionRegime::of(source_mb, opts.target_mb);
        let regime_label = match regime {
            CompressionRegime::Light => "Hafif",
            CompressionRegime::Balanced => "Dengeli",
            CompressionRegime::Aggressive => "Agresif",
            CompressionRegime::Extreme => "Aşırı",
        };
        let plan_mode = match p.mode {
            EncodeMode::Crf => "CRF",
            EncodeMode::TwoPass => "2-Geçiş",
            EncodeMode::PassThrough => "Doğrudan Kopya",
        };
        Ok(ShrinkPreview {
            source_width: self.info.width,
            source_height: self.info.height,
            source_fps: self.info.fps,
            source_duration: self.info.duration_seconds,
            source_mb,
            source_codec: self.info.video_codec.clone(),
            plan_codec: p.codec.clone(),
            plan_mode,
            plan_width: p.width,
            plan_height: p.height,
            plan_fps: p.fps,
            video_bitrate_k: p.video_bitrate_k,
            audio_bitrate_k: p.audio_bitrate_k,
            regime_label,
            predicted_quality: decided.predicted_quality,
            advice_notes: decided
                .advice
                .notes
                .iter()
                .map(|c| advice_text(*c).to_string())
                .collect(),
        })
    }
}

#[derive(Debug, Clone)]
pub struct ShrinkProgressSnapshot {
    pub stage: String,
    pub fraction: f64,
    pub remaining: Option<Duration>,
    pub output_mb: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShrinkStatus {
    Pending,
    Running,
    InBand,
    UnderBand,
    CeilingExceeded,
    Canceled,
    Failed,
}

impl ShrinkStatus {
    pub fn label(self) -> &'static str {
        match self {
            Self::Pending => "Bekliyor",
            Self::Running => "İşleniyor",
            Self::InBand => "Hedef bantta",
            Self::UnderBand => "Hedefin altında",
            Self::CeilingExceeded => "Hedef aşıldı",
            Self::Canceled => "İptal edildi",
            Self::Failed => "Hata",
        }
    }
}

#[derive(Debug, Clone)]
pub struct ShrinkOutcome {
    pub status: ShrinkStatus,
    pub input_path: PathBuf,
    pub input_mb: f64,
    pub output_mb: f64,
    pub output_path: Option<PathBuf>,
    pub target_mb: f64,
    pub message: Option<String>,
}

#[derive(Debug, Clone)]
pub struct ShrinkQueueItem {
    pub input_path: PathBuf,
    pub input_mb: f64,
    pub status: ShrinkStatus,
    pub output_mb: f64,
    pub output_path: Option<PathBuf>,
    pub message: Option<String>,
}

impl ShrinkQueueItem {
    pub fn new(input_path: PathBuf) -> Self {
        let input_mb = std::fs::metadata(&input_path)
            .map(|m| megabytes(m.len()))
            .unwrap_or(0.0);
        Self {
            input_path,
            input_mb,
            status: ShrinkStatus::Pending,
            output_mb: 0.0,
            output_path: None,
            message: None,
        }
    }
}

#[derive(Default)]
pub struct ShrinkJobState {
    pub running: bool,
    pub active_index: Option<usize>,
    pub items: Vec<ShrinkQueueItem>,
    pub progress: Option<ShrinkProgressSnapshot>,
    pub outcome: Option<ShrinkOutcome>,
}

pub struct ShrinkBatchHandle {
    pub cancel: Cancel,
    pub state: Arc<Mutex<ShrinkJobState>>,
}

impl ShrinkBatchHandle {
    pub fn start(paths: Vec<PathBuf>, options: ShrinkUiOptions) -> Self {
        let cancel = Cancel::default();
        let items: Vec<ShrinkQueueItem> = paths.into_iter().map(ShrinkQueueItem::new).collect();
        let state = Arc::new(Mutex::new(ShrinkJobState {
            running: !items.is_empty(),
            active_index: None,
            items,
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
            .name("vidshrink-shrink-batch".to_string())
            .spawn(move || {
                let count = {
                    let guard = bg_state.lock().unwrap_or_else(|e| e.into_inner());
                    guard.items.len()
                };
                for idx in 0..count {
                    if bg_cancel.is_canceled() {
                        let mut guard = bg_state.lock().unwrap_or_else(|e| e.into_inner());
                        guard.items[idx].status = ShrinkStatus::Canceled;
                        guard.items[idx].message = Some("İptal edildi.".to_string());
                        continue;
                    }
                    let input_path = {
                        let mut guard = bg_state.lock().unwrap_or_else(|e| e.into_inner());
                        guard.active_index = Some(idx);
                        guard.items[idx].status = ShrinkStatus::Running;
                        guard.progress = Some(ShrinkProgressSnapshot {
                            stage: "Hazırlanıyor".to_string(),
                            fraction: 0.0,
                            remaining: None,
                            output_mb: 0.0,
                        });
                        guard.items[idx].input_path.clone()
                    };
                    let outcome = run_shrink(&input_path, &options, &bg_cancel, &bg_state);
                    let mut guard = bg_state.lock().unwrap_or_else(|e| e.into_inner());
                    guard.items[idx].status = outcome.status;
                    guard.items[idx].output_mb = outcome.output_mb;
                    guard.items[idx].output_path = outcome.output_path.clone();
                    guard.items[idx].message = outcome.message.clone();
                    guard.outcome = Some(outcome);
                }
                let mut guard = bg_state.lock().unwrap_or_else(|e| e.into_inner());
                guard.running = false;
                guard.active_index = None;
            })
            .ok();

        Self { cancel, state }
    }

    pub fn cancel(&self) {
        self.cancel.cancel();
    }

    pub fn snapshot(
        &self,
    ) -> (
        bool,
        Option<usize>,
        Vec<ShrinkQueueItem>,
        Option<ShrinkProgressSnapshot>,
        Option<ShrinkOutcome>,
    ) {
        let guard = self.state.lock().unwrap_or_else(|e| e.into_inner());
        (
            guard.running,
            guard.active_index,
            guard.items.clone(),
            guard.progress.clone(),
            guard.outcome.clone(),
        )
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
    options: &ShrinkUiOptions,
    cancel: &Cancel,
    state: &Arc<Mutex<ShrinkJobState>>,
) -> ShrinkOutcome {
    let target_mb = options.target_mb;
    let input_mb = std::fs::metadata(input_path)
        .map(|m| megabytes(m.len()))
        .unwrap_or(0.0);

    let fail = |msg: String| ShrinkOutcome {
        status: if cancel.is_canceled() {
            ShrinkStatus::Canceled
        } else {
            ShrinkStatus::Failed
        },
        input_path: input_path.to_path_buf(),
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
    let plan_options = options.to_plan_options(info.duration_seconds);
    let decided = match calculator::build(&info, &plan_options, None, Some(&capabilities)) {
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
        scene_seconds: None,
        info: &info,
        output: &output,
        target_mb,
        fill_policy: plan_options.fill_policy,
    };
    let outcome = runner.encode(&job, decided.plan, Some(&mut report), None);
    let result = match outcome {
        Ok(delivery) => delivery.result,
        Err(EncodeError::Canceled) => {
            return ShrinkOutcome {
                status: ShrinkStatus::Canceled,
                input_path: input_path.to_path_buf(),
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
        input_path: input_path.to_path_buf(),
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
    fn ui_options_map_to_plan_options_with_trim() {
        let opts = ShrinkUiOptions {
            target_mb: 12.0,
            codec: ShrinkCodec::Hevc,
            intent: Intent::Archive,
            speed_mode: SpeedMode::Fast,
            encoder_path: EncoderPathOverride::Software,
            audio_channels: AudioChannelOverride::Stereo,
            audio_loudnorm: true,
            trim_start_sec: Some(2.0),
            trim_end_sec: Some(8.0),
            ..ShrinkUiOptions::default()
        };
        let plan_opts = opts.to_plan_options(20.0);
        assert_eq!(plan_opts.target_mb, 12.0);
        assert_eq!(plan_opts.locked_codec.as_deref(), Some("libx265"));
        assert_eq!(plan_opts.intent, Intent::Archive);
        assert_eq!(plan_opts.speed_mode, SpeedMode::Fast);
        assert_eq!(plan_opts.encoder_path, EncoderPathOverride::Software);
        assert_eq!(plan_opts.audio_channels, AudioChannelOverride::Stereo);
        assert!(plan_opts.audio_loudnorm);
        assert!(plan_opts.trim.is_some());
        assert_eq!(plan_opts.trim.unwrap().duration_seconds(), 6.0);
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
        let opts = ShrinkUiOptions {
            target_mb: 1.0,
            codec: ShrinkCodec::H264,
            ..ShrinkUiOptions::default()
        };
        let outcome = run_shrink(&input, &opts, &cancel, &state);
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
        let opts = ShrinkUiOptions {
            target_mb: 1.0,
            codec: ShrinkCodec::H264,
            ..ShrinkUiOptions::default()
        };
        let outcome = run_shrink(&input, &opts, &cancel, &state);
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

    #[test]
    fn preview_computes_live_plan_for_real_clip() {
        let Ok(tools) = Tools::locate(None) else {
            eprintln!("SKIPPED: ffmpeg/ffprobe bulunamadı");
            return;
        };
        let dir = temp_dir("preview");
        let input = dir.join("source.mp4");
        let created = ProcessCommand::new(&tools.ffmpeg)
            .args([
                "-y",
                "-v",
                "error",
                "-f",
                "lavfi",
                "-i",
                "testsrc2=size=640x360:rate=30:duration=2",
                "-c:v",
                "libx264",
                "-preset",
                "ultrafast",
                "-pix_fmt",
                "yuv420p",
            ])
            .arg(&input)
            .status()
            .is_ok_and(|s| s.success());
        if !created {
            eprintln!("SKIPPED: test videosu üretilemedi");
            let _ = std::fs::remove_dir_all(&dir);
            return;
        }
        let cache = ProbeCache::load(&input).expect("ProbeCache should load");
        let preview = cache
            .preview(&ShrinkUiOptions {
                target_mb: 1.0,
                ..ShrinkUiOptions::default()
            })
            .expect("preview should succeed");
        assert_eq!(preview.source_width, 640);
        assert_eq!(preview.source_height, 360);
        assert!(preview.plan_width > 0 && preview.plan_height > 0);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
