use std::collections::{HashMap, HashSet};
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf, absolute};
use std::sync::{Arc, LazyLock, Mutex, PoisonError};
use std::time::{Duration, Instant, SystemTime};

use sha2::{Digest, Sha256};
use thiserror::Error;
use vidshrink_core::edit::filters::Size;
use vidshrink_core::edit::peaks::{self, AudioPeaks, PeakBuilder};
use vidshrink_core::edit::project::{EXTENSION, SourceStamp};
use vidshrink_core::edit::silence::{self, SilenceCutOptions, SilenceScan};
use vidshrink_core::edit::{EditError, preview_clip, proxy, still};
use vidshrink_core::engine::plan::EncodePriority;
use vidshrink_core::metin::upper;

use crate::attempts::{EncodeError, unique_id};
use crate::command::{Command, OnProgress, follow, run_command};
use crate::edit_assets::{APP_FOLDER, source_stamp};
use crate::edit_projects::{self, file_name};
use crate::journal::is_alive;
use crate::tools::{Cancel, ToolError, run_with};

pub const PEAK_CACHE_LIMIT: usize = 32;
pub const PROXY_STAGE: &str = "proxy";

#[derive(Debug, Error)]
pub enum EditMediaError {
    #[error(transparent)]
    Edit(#[from] EditError),
    #[error(transparent)]
    Encode(#[from] EncodeError),
    #[error("'{0}' could not be read")]
    Source(String),
    #[error("the scan failed ({code}): {text}")]
    Scan { code: i32, text: String },
}

impl EditMediaError {
    pub fn is_canceled(&self) -> bool {
        matches!(self, Self::Encode(EncodeError::Canceled))
    }
}

impl From<ToolError> for EditMediaError {
    fn from(error: ToolError) -> Self {
        Self::Encode(error.into())
    }
}

impl From<std::io::Error> for EditMediaError {
    fn from(error: std::io::Error) -> Self {
        Self::Encode(error.into())
    }
}

type PeakCache = Mutex<HashMap<(String, i64, i64), Arc<AudioPeaks>>>;
static PEAKS: LazyLock<PeakCache> = LazyLock::new(PeakCache::default);

fn stamp_of(source: &str) -> Result<SourceStamp, EditMediaError> {
    source_stamp(source).ok_or_else(|| EditMediaError::Source(source.to_owned()))
}

pub fn load_peaks(
    ffmpeg: &Path,
    source: &str,
    cancel: &Cancel,
) -> Result<Arc<AudioPeaks>, EditMediaError> {
    let stamp = stamp_of(source)?;
    let path = if cfg!(windows) {
        upper(&stamp.path)
    } else {
        stamp.path.clone()
    };
    let key = (path, stamp.size, stamp.modified_utc_ticks);
    let cache = || PEAKS.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(hit) = cache().get(&key) {
        return Ok(hit.clone());
    }
    let peaks = Arc::new(read_peaks(ffmpeg, &stamp.path, cancel)?);
    let mut cache = cache();
    if cache.len() >= PEAK_CACHE_LIMIT {
        cache.clear();
    }
    cache.insert(key, peaks.clone());
    Ok(peaks)
}

pub fn read_peaks(
    ffmpeg: &Path,
    source: &str,
    cancel: &Cancel,
) -> Result<AudioPeaks, EditMediaError> {
    let args = peaks::arguments(source).map(str::to_owned);
    let read = |mut pipe: std::process::ChildStdout| {
        let mut builder = PeakBuilder::default();
        let mut buffer = [0; 16 * 1024];
        while let Ok(count @ 1..) = pipe.read(&mut buffer) {
            builder.add_bytes(&buffer[..count]);
        }
        builder
    };
    let priority = EncodePriority::BelowNormal;
    let (code, builder, stderr) = run_with(ffmpeg, &args, priority, None, cancel, read)?;
    let text = String::from_utf8_lossy(&stderr);
    if code == 0 {
        Ok(builder.build())
    } else if builder.sample_count() == 0 && peaks::reports_no_audio(&text) {
        Ok(AudioPeaks::default())
    } else {
        Err(failed(code, &text))
    }
}

fn failed(code: i32, text: &str) -> EditMediaError {
    EditMediaError::Scan {
        code,
        text: text.trim().to_owned(),
    }
}

pub fn scan_silence(
    ffmpeg: &Path,
    source: &str,
    options: &SilenceCutOptions,
    duration_seconds: f64,
    cancel: &Cancel,
    mut progress: impl FnMut(f64),
) -> Result<SilenceScan, EditMediaError> {
    let args = silence::arguments(source, options)?;
    let mut on_line = |line: &str| {
        if duration_seconds > 0.0
            && let Some(done) = silence::parse_progress(line)
        {
            progress((done / duration_seconds).clamp(0.0, 1.0));
        }
    };
    let priority = EncodePriority::BelowNormal;
    let (status, errors) = follow(ffmpeg, &args, priority, cancel, &mut on_line)?;
    let text = errors.join("\n");
    let mut scan = SilenceScan {
        silence: Vec::new(),
        black: Vec::new(),
        options: options.clone(),
    };
    if !status.success() {
        return if peaks::reports_no_audio(&text) {
            Ok(scan)
        } else {
            Err(failed(status.code().unwrap_or(-1), &text))
        };
    }
    progress(1.0);
    if options.silence {
        scan.silence = silence::parse_silence(&text, duration_seconds);
    }
    if options.black {
        scan.black = silence::parse_black(&text);
    }
    Ok(scan)
}

fn short_hash(text: &str, bytes: usize) -> String {
    Sha256::digest(text)[..bytes]
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

pub fn still_name(kind: &str, key: &[&str]) -> String {
    format!("{kind}-{}.mp4", short_hash(&key.join("|"), 8))
}

fn path_key(path: &str) -> String {
    let full = absolute(path).map_or_else(|_| path.into(), |p| p.to_string_lossy().into_owned());
    if cfg!(any(windows, target_os = "macos")) {
        upper(&full)
    } else {
        full
    }
}

pub fn prune_stills(folder: &Path, keep: &[String], now: SystemTime, grace: Duration) -> usize {
    let keep: HashSet<_> = keep
        .iter()
        .filter(|k| !k.is_empty())
        .map(|k| path_key(k))
        .collect();
    let Ok(entries) = fs::read_dir(folder) else {
        return 0;
    };
    entries
        .flatten()
        .filter(|entry| {
            let old = entry
                .metadata()
                .ok()
                .filter(fs::Metadata::is_file)
                .and_then(|m| now.duration_since(m.modified().ok()?).ok())
                .is_some_and(|age| age >= grace);
            old && !keep.contains(&path_key(&entry.path().to_string_lossy()))
        })
        .filter(|entry| fs::remove_file(entry.path()).is_ok())
        .count()
}

pub fn prune_project_stills(projects: &Path, in_use: &[String]) -> usize {
    let folder = projects.join(still::FOLDER_NAME);
    let mut keep = in_use.to_vec();
    if !folder.is_dir() {
        return 0;
    }
    let Ok(entries) = fs::read_dir(projects) else {
        return 0;
    };
    for entry in entries {
        let Ok(entry) = entry else {
            return 0;
        };
        if !entry.file_name().to_string_lossy().ends_with(EXTENSION) || entry.path().is_dir() {
            continue;
        }
        let Some(project) = edit_projects::read(&entry.path()) else {
            return 0;
        };
        keep.push(project.source.path);
        keep.extend(project.extra_sources.into_iter().map(|e| e.stamp.path));
    }
    let grace = Duration::from_secs(still::PRUNE_GRACE_SECONDS);
    prune_stills(&folder, &keep, SystemTime::now(), grace)
}

pub fn preview_root() -> PathBuf {
    std::env::temp_dir().join(APP_FOLDER).join("gecis")
}

pub fn preview_folder(root: &Path) -> PathBuf {
    root.join(std::process::id().to_string())
}

pub fn preview_name(args: &[String]) -> String {
    let inputs = args.split_last().map_or(args, |(_, rest)| rest);
    short_hash(&inputs.join("\n"), 12) + preview_clip::EXTENSION
}

pub fn remove_preview_folder(folder: &Path) -> bool {
    !folder.exists() || fs::remove_dir_all(folder).is_ok()
}

pub fn sweep_previews(root: &Path) -> usize {
    let Ok(entries) = fs::read_dir(root) else {
        return 0;
    };
    entries
        .flatten()
        .filter(|entry| entry.file_type().is_ok_and(|t| t.is_dir()))
        .filter(|entry| {
            let name = entry.file_name();
            name.to_str()
                .filter(|n| n.bytes().all(|b| b.is_ascii_digit()))
                .and_then(|n| n.parse::<i32>().ok())
                .is_some_and(|id| {
                    id as u32 != std::process::id() && (id == 0 || !is_alive(id as u32))
                })
        })
        .filter(|entry| remove_preview_folder(&entry.path()))
        .count()
}

pub fn proxy_key(source: &str) -> String {
    let full = absolute(source).unwrap_or_else(|_| source.into());
    let name = file_name(&full.to_string_lossy(), cfg!(windows));
    name.trim_end_matches(EXTENSION).to_owned()
}

pub fn proxy_path(folder: &Path, stamp: &SourceStamp) -> PathBuf {
    folder.join(format!(
        "{}-{}-{}{}",
        proxy_key(&stamp.path),
        stamp.size,
        stamp.modified_utc_ticks,
        proxy::EXTENSION
    ))
}

pub fn find_proxy(folder: &Path, source: &str) -> Option<PathBuf> {
    if folder.as_os_str().is_empty() || source.is_empty() {
        return None;
    }
    Some(proxy_path(folder, &source_stamp(source)?)).filter(|p| p.is_file())
}

pub fn preview_paths(folder: &Path, sources: &[String]) -> Vec<String> {
    sources
        .iter()
        .map(|source| {
            find_proxy(folder, source)
                .and_then(|p| p.into_os_string().into_string().ok())
                .unwrap_or_else(|| source.clone())
        })
        .collect()
}

pub fn delete_proxies(folder: &Path, source: &str, keep: Option<&Path>) -> usize {
    let prefix = proxy_key(source) + "-";
    let keep = keep.map(|k| path_key(&k.to_string_lossy()));
    let Ok(entries) = fs::read_dir(folder) else {
        return 0;
    };
    entries
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().starts_with(&prefix))
        .map(|e| e.path())
        .filter(|p| keep.as_deref() != Some(path_key(&p.to_string_lossy()).as_str()))
        .filter(|p| fs::remove_file(p).is_ok())
        .count()
}

pub fn create_proxy(
    ffmpeg: &Path,
    source: &str,
    folder: &Path,
    duration_seconds: f64,
    frame: Size,
    cancel: &Cancel,
    progress: Option<OnProgress>,
) -> Result<PathBuf, EditMediaError> {
    let stamp = stamp_of(source)?;
    fs::create_dir_all(folder)?;
    let output = proxy_path(folder, &stamp);
    let partial = folder.join(format!(
        "{}-partial-{}{}",
        proxy_key(source),
        unique_id(),
        proxy::EXTENSION
    ));
    let args = proxy::arguments(source, &partial.to_string_lossy(), frame)?;
    let command = Command {
        ffmpeg,
        args: &args,
        duration_seconds: duration_seconds.max(0.001),
        stage: PROXY_STAGE,
        span: (0.0, 1.0),
        started: Instant::now(),
        priority: EncodePriority::BelowNormal,
    };
    let result = run_command(&command, cancel, progress)
        .and_then(|_| {
            if cancel.is_canceled() {
                return Err(EncodeError::Canceled);
            }
            Ok(fs::rename(&partial, &output)?)
        })
        .inspect_err(|_| {
            let _ = fs::remove_file(&partial);
        });
    result?;
    delete_proxies(folder, source, Some(&output));
    Ok(output)
}
