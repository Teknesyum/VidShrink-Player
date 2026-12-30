use std::collections::{HashMap, HashSet};
use std::io;

use crate::edit::export::paths::{extension, file_name};
use crate::json::Json;
use crate::metin::upper;
use crate::update::Moment;

pub const STATE_FILE_NAME: &str = ".vidshrink-izle.json";
pub const STABLE_CONFIRMATIONS: u32 = 2;
pub const STATE_KEY_LENGTH: usize = 16;
pub const DEFAULT_INTERVAL_TICKS: i64 = 20_000_000;
const VIDEO_EXTENSIONS: [&str; 15] = [
    ".mp4", ".mov", ".mkv", ".webm", ".avi", ".m4v", ".wmv", ".flv", ".mts", ".m2ts", ".ts",
    ".mpg", ".mpeg", ".3gp", ".gif",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FileStamp {
    pub length: i64,
    pub modified_utc_ticks: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WatchEntry {
    pub name: String,
    pub length: i64,
    pub failed: bool,
    pub retried: bool,
    pub exit_code: i32,
    pub output: Option<String>,
    pub error: Option<String>,
    pub processed_utc_ticks: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WatchState {
    pub version: i32,
    pub processed: Vec<WatchEntry>,
}

impl Default for WatchState {
    fn default() -> Self {
        Self {
            version: 1,
            processed: Vec::new(),
        }
    }
}

fn field<T>(json: &Json, key: &str, default: T, read: impl Fn(&Json) -> Option<T>) -> Option<T> {
    json.get(key).map_or(Some(default), read)
}

fn long(json: &Json) -> Option<i64> {
    match json {
        Json::Num(raw) => raw.parse().ok(),
        _ => None,
    }
}

fn text(json: &Json) -> Option<Option<String>> {
    match json {
        Json::Null => Some(None),
        Json::Str(s) => Some(Some(s.clone())),
        _ => None,
    }
}

impl WatchEntry {
    fn read(json: &Json) -> Option<Self> {
        json.members()?;
        let name = field(json, "name", None, text)??;
        if name.trim().is_empty() {
            return None;
        }
        Some(Self {
            name,
            length: field(json, "length", 0, long)?,
            failed: field(json, "failed", false, Json::as_bool)?,
            retried: field(json, "retried", false, Json::as_bool)?,
            exit_code: field(json, "exitCode", 0, Json::as_i32)?,
            output: field(json, "output", None, text)?,
            error: field(json, "error", None, text)?,
            processed_utc_ticks: field(json, "processedUtc", 0, |v| {
                Moment::parse(v.as_str()?).map(Moment::utc_ticks)
            })?,
        })
    }

    fn json(&self) -> Json {
        let optional = |v: &Option<String>| v.as_deref().map_or(Json::Null, Json::from);
        let moment = Moment::new(self.processed_utc_ticks, 0).utc_text();
        Json::Obj(vec![
            ("name".into(), self.name.as_str().into()),
            ("length".into(), self.length.into()),
            ("failed".into(), self.failed.into()),
            ("retried".into(), self.retried.into()),
            ("exitCode".into(), self.exit_code.into()),
            ("output".into(), optional(&self.output)),
            ("error".into(), optional(&self.error)),
            ("processedUtc".into(), moment.as_str().into()),
        ])
    }
}

impl WatchState {
    pub fn parse(text: &str) -> Option<Self> {
        let json = Json::parse(text).ok()?;
        json.members()?;
        Some(Self {
            version: field(&json, "version", 0, Json::as_i32)?,
            processed: field(&json, "processed", None, |v| {
                let entries: Option<Vec<_>> = v.items()?.iter().map(WatchEntry::read).collect();
                entries.map(Some)
            })??,
        })
    }

    pub fn serialize(&self) -> String {
        Json::Obj(vec![
            ("version".into(), self.version.into()),
            (
                "processed".into(),
                Json::Arr(self.processed.iter().map(WatchEntry::json).collect()),
            ),
        ])
        .to_indented()
    }
}

pub trait StateFiles {
    fn exists(&self, path: &str) -> bool;
    fn read(&self, path: &str) -> io::Result<String>;
    fn can_write(&self, path: &str) -> bool;
    fn rename(&self, from: &str, to: &str) -> io::Result<()>;
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StateLocation {
    pub path: String,
    pub writable: bool,
    pub state: WatchState,
    pub corrupt_backup: Option<String>,
}

pub fn open_state(
    files: &impl StateFiles,
    candidates: &[String],
    now_utc_ticks: i64,
) -> io::Result<StateLocation> {
    let writable = candidates.iter().find(|c| files.can_write(c));
    let path = writable
        .or(candidates.first())
        .ok_or(io::ErrorKind::InvalidInput)?;
    let source = Some(path)
        .filter(|p| files.exists(p))
        .or_else(|| candidates.iter().find(|c| files.exists(c)));
    let (state, corrupt_backup) = match source {
        Some(source) => load_state(files, source, now_utc_ticks)?,
        None => (WatchState::default(), None),
    };
    Ok(StateLocation {
        path: path.clone(),
        writable: writable.is_some(),
        state,
        corrupt_backup,
    })
}

fn load_state(
    files: &impl StateFiles,
    path: &str,
    now_utc_ticks: i64,
) -> io::Result<(WatchState, Option<String>)> {
    if let Some(state) = WatchState::parse(&files.read(path)?) {
        return Ok((state, None));
    }
    let backup = format!(
        "{path}.bozuk-{}",
        Moment::new(now_utc_ticks, 0).compact_text()
    );
    let kept = match files.rename(path, &backup) {
        Ok(()) => backup,
        Err(_) => path.to_owned(),
    };
    Ok((WatchState::default(), Some(kept)))
}

pub fn is_candidate(path: &str) -> bool {
    let name = file_name(path);
    let kind = extension(name);
    !name.starts_with('.')
        && VIDEO_EXTENSIONS
            .iter()
            .any(|e| e.eq_ignore_ascii_case(kind))
}

pub trait WatchFiles {
    fn list(&self, folder: &str) -> Vec<String>;
    fn stat(&self, path: &str) -> Option<FileStamp>;
    fn is_locked(&self, path: &str) -> bool;
}

pub trait WatchHost: WatchFiles {
    fn now_utc_ticks(&self) -> i64;
    fn is_canceled(&self) -> bool;
    fn wait(&self, ticks: i64);
    fn save(&self, path: &str, text: &str) -> io::Result<()>;
    fn discard(&self, path: &str);
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WatchOutcome {
    pub exit_code: i32,
    pub success: bool,
    pub output: Option<String>,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WatchEventKind {
    Waiting,
    Processing,
    Done,
    Failed,
    Skipped,
    Changed,
    StateNotSaved,
    Stopped,
    Collided,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WatchEvent {
    pub kind: WatchEventKind,
    pub path: String,
    pub detail: Option<String>,
}

impl WatchEvent {
    fn new(kind: WatchEventKind, path: &str, detail: Option<String>) -> Self {
        Self {
            kind,
            path: path.to_owned(),
            detail,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WatchOptions {
    pub folder: String,
    pub state_path: String,
    pub interval_ticks: i64,
    pub stable_ticks: i64,
    pub once: bool,
    pub ignore_case: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WatchEnd {
    Finished,
    Canceled,
}

struct Observation {
    stamp: FileStamp,
    since: i64,
    confirmations: u32,
}

pub struct WatchFolder {
    options: WatchOptions,
    state: WatchState,
    pending: HashMap<String, Observation>,
    retryable: HashSet<String>,
    skip_logged: HashSet<String>,
    collision_logged: HashSet<String>,
    failed_count: usize,
}

impl WatchFolder {
    pub fn new(options: WatchOptions, state: WatchState) -> Self {
        let retryable = state
            .processed
            .iter()
            .filter(|e| e.failed && !e.retried)
            .map(|e| upper(&e.name))
            .collect();
        Self {
            options,
            state,
            pending: HashMap::new(),
            retryable,
            skip_logged: HashSet::new(),
            collision_logged: HashSet::new(),
            failed_count: 0,
        }
    }

    pub fn options(&self) -> &WatchOptions {
        &self.options
    }

    pub fn state(&self) -> &WatchState {
        &self.state
    }

    pub fn failed_count(&self) -> usize {
        self.failed_count
    }

    pub fn collided_count(&self) -> usize {
        self.collision_logged.len()
    }

    pub fn is_processed(&self, path: &str, length: i64) -> bool {
        let name = upper(file_name(path));
        self.state
            .processed
            .iter()
            .rev()
            .find(|e| upper(&e.name) == name)
            .is_some_and(|e| e.length == length && !(e.failed && self.retryable.contains(&name)))
    }

    pub fn is_own_output(&self, path: &str) -> bool {
        let name = file_name(path);
        let folded = upper(name);
        self.state
            .processed
            .iter()
            .filter_map(|e| e.output.as_deref())
            .any(|o| o == name || self.options.ignore_case && upper(o) == folded)
    }

    pub fn poll(
        &mut self,
        files: &impl WatchFiles,
        now_utc_ticks: i64,
        log: &mut dyn FnMut(WatchEvent),
    ) -> Vec<String> {
        let mut seen = HashSet::new();
        let mut ready = Vec::new();
        let mut taken: HashMap<String, String> = HashMap::new();
        let mut paths = files.list(&self.options.folder);
        paths.sort_by(|a, b| a.encode_utf16().cmp(b.encode_utf16()));
        for path in paths.iter().filter(|p| is_candidate(p)) {
            let name = upper(file_name(path));
            if let Some(winner) = taken.get(&name) {
                if self.collision_logged.insert(path.clone()) {
                    let winner = Some(file_name(winner).to_owned());
                    log(WatchEvent::new(WatchEventKind::Collided, path, winner));
                }
                continue;
            }
            taken.insert(name.clone(), path.clone());
            if self.is_own_output(path) {
                if self.skip_logged.insert(upper(path)) {
                    log(WatchEvent::new(WatchEventKind::Skipped, path, None));
                }
                continue;
            }
            let Some(stamp) = files.stat(path) else {
                continue;
            };
            if self.is_processed(path, stamp.length) {
                continue;
            }
            seen.insert(name.clone());
            match self.pending.get_mut(&name) {
                Some(known) if known.stamp == stamp => {
                    known.confirmations += 1;
                    let settled = stamp.length > 0
                        && known.confirmations >= STABLE_CONFIRMATIONS
                        && now_utc_ticks - known.since >= self.options.stable_ticks;
                    if settled && !files.is_locked(path) {
                        self.pending.remove(&name);
                        ready.push(path.clone());
                    }
                }
                known => {
                    if known.is_none() {
                        log(WatchEvent::new(WatchEventKind::Waiting, path, None));
                    }
                    self.observe(name, stamp, now_utc_ticks);
                }
            }
        }
        self.pending.retain(|name, _| seen.contains(name));
        ready
    }

    pub fn run(
        &mut self,
        host: &impl WatchHost,
        mut process: impl FnMut(&str) -> WatchOutcome,
        log: &mut dyn FnMut(WatchEvent),
    ) -> WatchEnd {
        while !host.is_canceled() {
            for path in self.poll(host, host.now_utc_ticks(), log) {
                if host.is_canceled() || !self.handle(host, &path, &mut process, log) {
                    return self.stop(log);
                }
            }
            if self.options.once && self.pending.is_empty() {
                return WatchEnd::Finished;
            }
            host.wait(self.options.interval_ticks);
        }
        self.stop(log)
    }

    fn stop(&self, log: &mut dyn FnMut(WatchEvent)) -> WatchEnd {
        let folder = &self.options.folder;
        log(WatchEvent::new(WatchEventKind::Stopped, folder, None));
        WatchEnd::Canceled
    }

    fn observe(&mut self, name: String, stamp: FileStamp, since: i64) {
        let observation = Observation {
            stamp,
            since,
            confirmations: 0,
        };
        self.pending.insert(name, observation);
    }

    fn handle(
        &mut self,
        host: &impl WatchHost,
        path: &str,
        process: &mut impl FnMut(&str) -> WatchOutcome,
        log: &mut dyn FnMut(WatchEvent),
    ) -> bool {
        let Some(before) = host.stat(path) else {
            return true;
        };
        log(WatchEvent::new(WatchEventKind::Processing, path, None));
        let outcome = process(path);
        if !outcome.success && host.is_canceled() {
            return false;
        }
        if host.stat(path) != Some(before) {
            if let Some(output) = &outcome.output {
                host.discard(output);
            }
            if let Some(changed) = host.stat(path) {
                self.observe(upper(file_name(path)), changed, host.now_utc_ticks());
            }
            log(WatchEvent::new(WatchEventKind::Changed, path, None));
            return true;
        }
        self.record(host, path, before, &outcome, log);
        log(if outcome.success {
            WatchEvent::new(WatchEventKind::Done, path, outcome.output)
        } else {
            WatchEvent::new(WatchEventKind::Failed, path, outcome.error)
        });
        true
    }

    fn record(
        &mut self,
        host: &impl WatchHost,
        path: &str,
        stamp: FileStamp,
        outcome: &WatchOutcome,
        log: &mut dyn FnMut(WatchEvent),
    ) {
        let name = file_name(path);
        let folded = upper(name);
        let retried = self.retryable.remove(&folded);
        let failed = !outcome.success;
        self.failed_count += usize::from(failed);
        self.state.processed.retain(|e| upper(&e.name) != folded);
        self.state.processed.push(WatchEntry {
            name: name.to_owned(),
            length: stamp.length,
            failed,
            retried: failed && retried,
            exit_code: outcome.exit_code,
            output: outcome.output.as_deref().map(|o| file_name(o).to_owned()),
            error: outcome.error.clone(),
            processed_utc_ticks: host.now_utc_ticks(),
        });
        let target = &self.options.state_path;
        if let Err(error) = host.save(target, &self.state.serialize()) {
            let detail = Some(error.to_string());
            log(WatchEvent::new(
                WatchEventKind::StateNotSaved,
                target,
                detail,
            ));
        }
    }
}
