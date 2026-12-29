use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::Duration;

use vidshrink_core::engine::queue::{HARDWARE_SLOTS, drained, needs_hardware_slot, start_count};

use crate::tools::Cancel;

const CANCEL_POLL: Duration = Duration::from_millis(50);

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum JobEnd {
    Done,
    Canceled,
    Failed(String),
}

#[derive(Debug)]
pub enum PumpEvent<T> {
    Changed,
    Failed(Arc<T>, String),
    Drained,
}

type Run<T> = dyn Fn(&T, &Cancel) -> JobEnd + Send + Sync;
type Notify<T> = dyn Fn(PumpEvent<T>) + Send + Sync;

struct State<T> {
    pending: Vec<Arc<T>>,
    running: Vec<(u64, Arc<T>, Cancel)>,
    limit: usize,
    paused: bool,
    finished: usize,
    next_slot: u64,
}

struct Shared<T> {
    state: Mutex<State<T>>,
    run: Box<Run<T>>,
    notify: Box<Notify<T>>,
}

pub struct JobPump<T: Send + Sync + 'static> {
    shared: Arc<Shared<T>>,
}

fn locked<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl<T: Send + Sync + 'static> JobPump<T> {
    pub fn new(
        limit: usize,
        run: impl Fn(&T, &Cancel) -> JobEnd + Send + Sync + 'static,
        notify: impl Fn(PumpEvent<T>) + Send + Sync + 'static,
    ) -> Self {
        Self {
            shared: Arc::new(Shared {
                state: Mutex::new(State {
                    pending: Vec::new(),
                    running: Vec::new(),
                    limit,
                    paused: false,
                    finished: 0,
                    next_slot: 0,
                }),
                run: Box::new(run),
                notify: Box::new(notify),
            }),
        }
    }

    pub fn pending(&self) -> Vec<Arc<T>> {
        locked(&self.shared.state).pending.clone()
    }

    pub fn running(&self) -> Vec<Arc<T>> {
        locked(&self.shared.state)
            .running
            .iter()
            .map(|(_, job, _)| job.clone())
            .collect()
    }

    pub fn paused(&self) -> bool {
        locked(&self.shared.state).paused
    }

    pub fn set_paused(&self, paused: bool) {
        locked(&self.shared.state).paused = paused;
        Shared::pump(&self.shared);
    }

    pub fn set_limit(&self, limit: usize) {
        locked(&self.shared.state).limit = limit;
        Shared::pump(&self.shared);
    }

    pub fn enqueue(&self, job: Arc<T>) {
        locked(&self.shared.state).pending.push(job);
        (self.shared.notify)(PumpEvent::Changed);
        Shared::pump(&self.shared);
    }

    fn edit(&self, change: impl FnOnce(&mut Vec<Arc<T>>) -> bool) -> bool {
        let changed = change(&mut locked(&self.shared.state).pending);
        if changed {
            (self.shared.notify)(PumpEvent::Changed);
        }
        changed
    }

    pub fn remove_pending(&self, job: &Arc<T>) -> bool {
        self.edit(|pending| {
            let at = pending.iter().position(|p| Arc::ptr_eq(p, job));
            at.map(|i| pending.remove(i)).is_some()
        })
    }

    pub fn move_pending(&self, job: &Arc<T>, delta: isize) -> bool {
        self.edit(|pending| {
            let Some(from) = pending.iter().position(|p| Arc::ptr_eq(p, job)) else {
                return false;
            };
            match from.checked_add_signed(delta) {
                Some(to) if to < pending.len() => {
                    pending.swap(from, to);
                    true
                }
                _ => false,
            }
        })
    }

    pub fn replace_pending(&self, current: &Arc<T>, replacement: Arc<T>) -> bool {
        self.edit(|pending| {
            let slot = pending.iter_mut().find(|p| Arc::ptr_eq(p, current));
            slot.map(|slot| *slot = replacement).is_some()
        })
    }

    pub fn cancel(&self, job: &Arc<T>) -> bool {
        let state = locked(&self.shared.state);
        let mut found = false;
        for (_, running, cancel) in &state.running {
            if Arc::ptr_eq(running, job) {
                cancel.cancel();
                found = true;
            }
        }
        found
    }

    pub fn cancel_all(&self) {
        self.stop_everything();
        (self.shared.notify)(PumpEvent::Changed);
    }

    fn stop_everything(&self) {
        let mut state = locked(&self.shared.state);
        state.pending.clear();
        for (_, _, cancel) in &state.running {
            cancel.cancel();
        }
    }
}

impl<T: Send + Sync + 'static> Drop for JobPump<T> {
    fn drop(&mut self) {
        self.stop_everything();
    }
}

impl<T: Send + Sync + 'static> Shared<T> {
    fn pump(this: &Arc<Self>) {
        let mut started = Vec::new();
        let empty = {
            let mut state = locked(&this.state);
            let count = start_count(
                state.pending.len(),
                state.running.len(),
                state.limit,
                state.paused,
            );
            for job in state.pending.drain(..count).collect::<Vec<_>>() {
                let slot = (state.next_slot, job, Cancel::default());
                state.next_slot += 1;
                state.running.push(slot.clone());
                started.push(slot);
            }
            let empty = drained(
                state.pending.len(),
                state.running.len(),
                state.paused,
                state.finished,
            );
            if empty {
                state.finished = 0;
            }
            empty
        };
        for (id, job, cancel) in started {
            let shared = this.clone();
            thread::spawn(move || {
                let end = catch_unwind(AssertUnwindSafe(|| (shared.run)(&job, &cancel)))
                    .unwrap_or_else(|_| JobEnd::Failed("iş beklenmedik biçimde durdu".to_owned()));
                {
                    let mut state = locked(&shared.state);
                    state.running.retain(|(slot, _, _)| *slot != id);
                    state.finished += 1;
                }
                if let JobEnd::Failed(message) = end {
                    (shared.notify)(PumpEvent::Failed(job, message));
                }
                (shared.notify)(PumpEvent::Changed);
                Self::pump(&shared);
            });
        }
        if empty {
            (this.notify)(PumpEvent::Drained);
        }
    }
}

pub struct EncoderSlots {
    used: Mutex<usize>,
    freed: Condvar,
}

pub struct EncoderSlot<'a>(Option<&'a EncoderSlots>);

static SLOTS: EncoderSlots = EncoderSlots::new();

impl EncoderSlots {
    pub const fn new() -> Self {
        Self {
            used: Mutex::new(0),
            freed: Condvar::new(),
        }
    }

    pub fn shared() -> &'static Self {
        &SLOTS
    }

    pub fn enter(&self, encoder: &str, cancel: &Cancel) -> Option<EncoderSlot<'_>> {
        if !needs_hardware_slot(encoder) {
            return Some(EncoderSlot(None));
        }
        let mut used = locked(&self.used);
        loop {
            if cancel.is_canceled() {
                return None;
            }
            if *used < HARDWARE_SLOTS {
                *used += 1;
                return Some(EncoderSlot(Some(self)));
            }
            used = self
                .freed
                .wait_timeout(used, CANCEL_POLL)
                .unwrap_or_else(PoisonError::into_inner)
                .0;
        }
    }
}

impl Default for EncoderSlots {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for EncoderSlot<'_> {
    fn drop(&mut self) {
        if let Some(slots) = self.0 {
            *locked(&slots.used) -= 1;
            slots.freed.notify_one();
        }
    }
}
