use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use vidshrink_core::MediaInfo;
use vidshrink_core::engine::arguments::BuildContext;
use vidshrink_core::engine::complexity::ComplexityProfile;
use vidshrink_core::engine::plan::{EncodePlan, EncoderAvailability};
use vidshrink_core::engine::preview::{
    PreviewError, PreviewQuality, PreviewRequest, WINDOW_SECONDS, segment,
};
use vidshrink_core::sayi::bicim;

use crate::attempts::{TempFile, unique_id};
use crate::capabilities::NULL_SINK;
use crate::leftovers;
use crate::tools::{Cancel, Captured, ToolError, Tools, run};

pub const DEBOUNCE: Duration = Duration::from_millis(400);
const KEEP_CLIPS: usize = 2;
const TEMP_PREFIX: &str = "vidshrink_preview";

#[derive(Debug, thiserror::Error)]
pub enum PreviewFailure {
    #[error("ffmpeg {0} koduyla bitti")]
    ExitCode(i32),
    #[error("{0}")]
    Engine(String),
    #[error("önizleme dosyası oluşmadı")]
    NoFile,
    #[error(transparent)]
    Window(#[from] PreviewError),
    #[error(transparent)]
    Tool(ToolError),
}

impl PreviewFailure {
    pub const fn key(&self) -> &'static str {
        match self {
            Self::ExitCode(_) => "playback.error.exit-code",
            Self::Engine(_) | Self::Tool(_) => "playback.error.engine",
            Self::NoFile => "playback.error.no-file",
            Self::Window(_) => "playback.error.window",
        }
    }
}

pub struct PreviewClip {
    source: TempFile,
    encoded: TempFile,
    pub start_seconds: f64,
    pub duration_seconds: f64,
    pub is_approximate: bool,
    pub crf: Option<i32>,
    pub quality: PreviewQuality,
    pub elapsed: Duration,
}

impl PreviewClip {
    pub fn source(&self) -> &Path {
        self.source.path()
    }

    pub fn encoded(&self) -> &Path {
        self.encoded.path()
    }

    pub fn end_seconds(&self) -> f64 {
        self.start_seconds + self.duration_seconds
    }
}

#[derive(Clone, Copy)]
pub struct ClipRequest<'a> {
    pub info: &'a MediaInfo,
    pub plan: &'a EncodePlan,
    pub start_seconds: f64,
    pub complexity: Option<&'a ComplexityProfile>,
    pub availability: Option<&'a dyn EncoderAvailability>,
    pub scene_seconds: Option<&'a [f64]>,
}

pub struct SegmentEncoder {
    tools: Tools,
    folder: PathBuf,
    gate: Mutex<()>,
    inflight: Mutex<Cancel>,
    live: Mutex<VecDeque<Arc<PreviewClip>>>,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

pub fn source_clip_arguments(source: &str, start: f64, duration: f64, output: &str) -> Vec<String> {
    let seconds = |value| bicim(value, "0.###");
    [
        "-hide_banner",
        "-loglevel",
        "error",
        "-nostdin",
        "-y",
        "-ss",
        &seconds(start),
        "-i",
        source,
        "-t",
        &seconds(duration),
        "-map",
        "0:v:0",
        "-an",
        "-sn",
        "-c:v",
        "libx264",
        "-preset",
        "ultrafast",
        "-qp",
        "0",
        output,
    ]
    .map(str::to_owned)
    .to_vec()
}

fn clamp_start(info: &MediaInfo, start: f64) -> f64 {
    let start = start.max(0.0);
    if info.duration_seconds > 0.0 {
        start.min((info.duration_seconds - WINDOW_SECONDS).max(0.0))
    } else {
        start
    }
}

fn finished(run: Result<Captured, ToolError>) -> Result<bool, PreviewFailure> {
    match run {
        Ok(run) if run.code == 0 => Ok(true),
        Ok(run) => match run.err().trim() {
            "" => Err(PreviewFailure::ExitCode(run.code)),
            text => Err(PreviewFailure::Engine(text.to_owned())),
        },
        Err(ToolError::Canceled) => Ok(false),
        Err(error) => Err(PreviewFailure::Tool(error)),
    }
}

impl SegmentEncoder {
    pub fn new(tools: Tools) -> Self {
        leftovers::claim();
        Self::in_folder(tools, std::env::temp_dir())
    }

    pub fn in_folder(tools: Tools, folder: PathBuf) -> Self {
        Self {
            tools,
            folder,
            gate: Mutex::default(),
            inflight: Mutex::default(),
            live: Mutex::default(),
        }
    }

    pub fn cancel(&self) {
        lock(&self.inflight).cancel();
    }

    pub fn encode(
        &self,
        request: ClipRequest<'_>,
    ) -> Result<Option<Arc<PreviewClip>>, PreviewFailure> {
        let cancel = Cancel::default();
        std::mem::replace(&mut *lock(&self.inflight), cancel.clone()).cancel();
        let _turn = lock(&self.gate);
        if cancel.is_canceled() {
            return Ok(None);
        }
        let Some(clip) = self.produce(request, &cancel)? else {
            return Ok(None);
        };
        let clip = Arc::new(clip);
        let mut live = lock(&self.live);
        live.push_back(clip.clone());
        while live.len() > KEEP_CLIPS {
            live.pop_front();
        }
        Ok(Some(clip))
    }

    fn produce(
        &self,
        request: ClipRequest<'_>,
        cancel: &Cancel,
    ) -> Result<Option<PreviewClip>, PreviewFailure> {
        let info = request.info;
        let id = unique_id();
        let file = |end: &str| {
            let name = format!("{TEMP_PREFIX}_{id}_{end}.mp4");
            TempFile::at(self.folder.join(name))
        };
        let (source, encoded) = (file("src"), file("out"));
        let start_seconds = clamp_start(info, request.start_seconds);
        let context = BuildContext {
            availability: request.availability,
            scene_seconds: request.scene_seconds,
            null_sink: NULL_SINK,
        };
        let window = PreviewRequest {
            start_seconds,
            duration_seconds: None,
            complexity: request.complexity,
        };
        let output = encoded.path().to_string_lossy();
        let segment = segment(info, request.plan, window, &output, context)?;
        let source_args = source_clip_arguments(
            &info.file_path,
            start_seconds,
            segment.duration_seconds,
            &source.path().to_string_lossy(),
        );
        let started = Instant::now();
        let ffmpeg = &self.tools.ffmpeg;
        let (left, right) = thread::scope(|scope| {
            let left = scope.spawn(|| run(ffmpeg, &source_args, None, cancel));
            let right = run(ffmpeg, &segment.arguments, None, cancel);
            let left = left
                .join()
                .unwrap_or_else(|panic| std::panic::resume_unwind(panic));
            (left, right)
        });
        let elapsed = started.elapsed();
        if cancel.is_canceled() || !finished(left)? || !finished(right)? {
            return Ok(None);
        }
        if !source.path().is_file() || !encoded.path().is_file() {
            return Err(PreviewFailure::NoFile);
        }
        Ok(Some(PreviewClip {
            source,
            encoded,
            start_seconds,
            duration_seconds: segment.duration_seconds,
            is_approximate: segment.is_approximate(),
            crf: segment.plan.crf,
            quality: segment.quality,
            elapsed,
        }))
    }
}

impl Drop for SegmentEncoder {
    fn drop(&mut self) {
        self.cancel();
    }
}
