use parking_lot::Mutex;
use std::collections::HashMap;
use std::sync::Arc;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SurfaceId {
    Player,
    Editor,
    Comparison,
    AudioPreview,
}

impl SurfaceId {
    pub fn label(self) -> &'static str {
        match self {
            Self::Player => "Oynatıcı",
            Self::Editor => "Düzenleyici",
            Self::Comparison => "Karşılaştırma",
            Self::AudioPreview => "Ses Önizleme",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FocusClaim {
    pub surface: SurfaceId,
    pub generation: u64,
    pub paused_previous: Option<SurfaceId>,
}

type PauseCallback = Arc<dyn Fn() + Send + Sync>;

struct Inner {
    owner: Option<SurfaceId>,
    generation: u64,
    callbacks: HashMap<SurfaceId, PauseCallback>,
}

#[derive(Clone)]
pub struct PlaybackFocus {
    inner: Arc<Mutex<Inner>>,
}

impl Default for PlaybackFocus {
    fn default() -> Self {
        Self::new()
    }
}

impl PlaybackFocus {
    pub fn new() -> Self {
        Self {
            inner: Arc::new(Mutex::new(Inner {
                owner: None,
                generation: 0,
                callbacks: HashMap::new(),
            })),
        }
    }

    pub fn register_pause<F>(&self, surface: SurfaceId, on_pause: F)
    where
        F: Fn() + Send + Sync + 'static,
    {
        self.inner
            .lock()
            .callbacks
            .insert(surface, Arc::new(on_pause));
    }

    pub fn owner(&self) -> Option<SurfaceId> {
        self.inner.lock().owner
    }

    pub fn generation(&self) -> u64 {
        self.inner.lock().generation
    }

    pub fn is_current(&self, surface: SurfaceId, generation: u64) -> bool {
        let guard = self.inner.lock();
        guard.owner == Some(surface) && guard.generation == generation
    }

    pub fn claim(&self, surface: SurfaceId) -> FocusClaim {
        let (claim, to_pause) = {
            let mut guard = self.inner.lock();
            guard.generation += 1;
            let generation = guard.generation;
            let prev = guard.owner.filter(|id| *id != surface);
            guard.owner = Some(surface);

            let callbacks: Vec<PauseCallback> = guard
                .callbacks
                .iter()
                .filter(|(id, _)| **id != surface)
                .map(|(_, cb)| Arc::clone(cb))
                .collect();

            (
                FocusClaim {
                    surface,
                    generation,
                    paused_previous: prev,
                },
                callbacks,
            )
        };

        // Callbacks run outside the lock to prevent re-entrant deadlocks.
        for cb in to_pause {
            cb();
        }
        claim
    }

    pub fn release(&self, surface: SurfaceId) {
        let mut guard = self.inner.lock();
        if guard.owner == Some(surface) {
            guard.owner = None;
            guard.generation += 1;
        }
    }

    pub fn pause_all(&self) {
        let callbacks: Vec<PauseCallback> = {
            let mut guard = self.inner.lock();
            guard.owner = None;
            guard.generation += 1;
            guard.callbacks.values().cloned().collect()
        };
        for cb in callbacks {
            cb();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicBool, Ordering};

    #[test]
    fn claiming_new_surface_pauses_previous() {
        let focus = PlaybackFocus::new();
        let player_paused = Arc::new(AtomicBool::new(false));
        let editor_paused = Arc::new(AtomicBool::new(false));

        let p_flag = Arc::clone(&player_paused);
        focus.register_pause(SurfaceId::Player, move || {
            p_flag.store(true, Ordering::SeqCst)
        });
        let e_flag = Arc::clone(&editor_paused);
        focus.register_pause(SurfaceId::Editor, move || {
            e_flag.store(true, Ordering::SeqCst)
        });

        let c1 = focus.claim(SurfaceId::Player);
        assert_eq!(c1.paused_previous, None);
        assert!(focus.is_current(SurfaceId::Player, c1.generation));

        let c2 = focus.claim(SurfaceId::Editor);
        assert_eq!(c2.paused_previous, Some(SurfaceId::Player));
        assert!(player_paused.load(Ordering::SeqCst));
        assert!(!focus.is_current(SurfaceId::Player, c1.generation));
        assert!(focus.is_current(SurfaceId::Editor, c2.generation));
    }

    #[test]
    fn stale_generation_cannot_resume_after_release() {
        let focus = PlaybackFocus::new();
        let c1 = focus.claim(SurfaceId::Comparison);
        focus.release(SurfaceId::Comparison);
        assert!(!focus.is_current(SurfaceId::Comparison, c1.generation));
        assert_eq!(focus.owner(), None);
    }

    #[test]
    fn pause_all_stops_every_surface() {
        let focus = PlaybackFocus::new();
        let hits = Arc::new(parking_lot::Mutex::new(Vec::new()));
        for id in [
            SurfaceId::Player,
            SurfaceId::Editor,
            SurfaceId::AudioPreview,
        ] {
            let h = Arc::clone(&hits);
            focus.register_pause(id, move || h.lock().push(id));
        }
        focus.claim(SurfaceId::Player);
        hits.lock().clear();
        focus.pause_all();
        assert_eq!(hits.lock().len(), 3);
        assert_eq!(focus.owner(), None);
    }
}
