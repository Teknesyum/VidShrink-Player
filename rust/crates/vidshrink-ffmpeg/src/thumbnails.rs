use std::collections::{HashMap, HashSet, VecDeque};
use std::path::PathBuf;
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread;

use vidshrink_core::edit::thumbnail;
use vidshrink_core::engine::plan::EncodePriority;

use crate::edit_media::EditMediaError;
use crate::tools::{Cancel, read_all, run_with};

pub const DEFAULT_BYTE_LIMIT: usize = 16 * 1024 * 1024;

pub trait ThumbnailSource: Send + Sync {
    fn read(
        &self,
        source: &str,
        tick: i64,
        height: i32,
        cancel: &Cancel,
    ) -> Result<Option<Vec<u8>>, EditMediaError>;
}

pub struct FfmpegThumbnails(pub PathBuf);

impl ThumbnailSource for FfmpegThumbnails {
    fn read(
        &self,
        source: &str,
        tick: i64,
        height: i32,
        cancel: &Cancel,
    ) -> Result<Option<Vec<u8>>, EditMediaError> {
        let args = thumbnail::arguments(source, tick, height)?;
        let priority = EncodePriority::BelowNormal;
        let (code, image, _) = run_with(&self.0, &args, priority, None, cancel, read_all)?;
        Ok((code == 0 && !image.is_empty()).then_some(image))
    }
}

#[derive(Default)]
struct State {
    source: Option<String>,
    height: i32,
    generation: u64,
    cache: HashMap<i64, Arc<[u8]>>,
    order: VecDeque<i64>,
    bytes: usize,
    failed: HashSet<i64>,
    pending: VecDeque<i64>,
    flight: Option<(i64, Cancel)>,
    pumping: bool,
}

impl State {
    fn reset(&mut self) {
        self.generation += 1;
        self.pending.clear();
        self.cache.clear();
        self.order.clear();
        self.failed.clear();
        self.bytes = 0;
        if let Some((_, cancel)) = &self.flight {
            cancel.cancel();
        }
    }

    fn store(&mut self, tick: i64, data: Vec<u8>, limit: usize) {
        self.bytes += data.len();
        self.cache.insert(tick, data.into());
        self.order.push_back(tick);
        while self.bytes > limit && self.order.len() > 1 {
            let oldest = self.order.pop_front().and_then(|t| self.cache.remove(&t));
            self.bytes -= oldest.map_or(0, |d| d.len());
        }
    }
}

struct Shared {
    state: Mutex<State>,
    idle: Condvar,
    reader: Box<dyn ThumbnailSource>,
    ready: Box<dyn Fn(i64) + Send + Sync>,
    limit: usize,
}

impl Shared {
    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn pump(&self) {
        loop {
            let cancel = Cancel::default();
            let (source, height, generation, tick) = {
                let mut state = self.lock();
                let next = state.source.clone().zip(state.pending.pop_front());
                let Some((source, tick)) = next else {
                    state.pumping = false;
                    self.idle.notify_all();
                    return;
                };
                state.flight = Some((tick, cancel.clone()));
                (source, state.height, state.generation, tick)
            };
            let read = self.reader.read(&source, tick, height, &cancel);
            let mut state = self.lock();
            state.flight = None;
            if generation != state.generation || cancel.is_canceled() {
                continue;
            }
            match read {
                Ok(Some(data)) if !data.is_empty() => {
                    state.store(tick, data, self.limit);
                    drop(state);
                    (self.ready)(tick);
                }
                Err(error) if error.is_canceled() => {}
                _ => {
                    state.failed.insert(tick);
                }
            }
        }
    }
}

pub struct ThumbnailQueue(Arc<Shared>);

impl ThumbnailQueue {
    pub fn new(
        reader: impl ThumbnailSource + 'static,
        byte_limit: usize,
        ready: impl Fn(i64) + Send + Sync + 'static,
    ) -> Self {
        Self(Arc::new(Shared {
            state: Mutex::default(),
            idle: Condvar::new(),
            reader: Box::new(reader),
            ready: Box::new(ready),
            limit: byte_limit,
        }))
    }

    pub fn open(&self, source: Option<&str>, height: i32) {
        let mut state = self.0.lock();
        if state.source.as_deref() == source && state.height == height {
            return;
        }
        state.source = source.map(str::to_owned);
        state.height = height;
        state.reset();
    }

    pub fn request(&self, ticks: &[i64]) {
        let mut guard = self.0.lock();
        let state = &mut *guard;
        state.pending.clear();
        let flying = state.flight.as_ref().map(|(tick, _)| *tick);
        let mut wanted = false;
        if state.source.is_some() && state.height > 0 {
            let mut seen = HashSet::new();
            for &tick in ticks.iter().filter(|t| seen.insert(**t)) {
                if flying == Some(tick) {
                    wanted = true;
                } else if !state.cache.contains_key(&tick) && !state.failed.contains(&tick) {
                    state.pending.push_back(tick);
                }
            }
        }
        if let Some((_, cancel)) = state.flight.as_ref().filter(|_| !wanted) {
            cancel.cancel();
        }
        if state.pending.is_empty() || state.pumping {
            return;
        }
        state.pumping = true;
        let shared = self.0.clone();
        thread::spawn(move || shared.pump());
    }

    pub fn get(&self, tick: i64) -> Option<Arc<[u8]>> {
        let mut state = self.0.lock();
        let data = state.cache.get(&tick)?.clone();
        state.order.retain(|t| *t != tick);
        state.order.push_back(tick);
        Some(data)
    }

    pub fn wait_idle(&self) {
        let state = self.0.lock();
        let _state = self
            .0
            .idle
            .wait_while(state, |s| s.pumping)
            .unwrap_or_else(PoisonError::into_inner);
    }
}

impl Drop for ThumbnailQueue {
    fn drop(&mut self) {
        let mut state = self.0.lock();
        state.source = None;
        state.reset();
    }
}
