use std::collections::HashSet;
use std::sync::{Mutex, MutexGuard, PoisonError};

use crate::metin::upper;

#[derive(Debug, Default)]
pub struct OutputReservations(Mutex<HashSet<String>>);

static SHARED: std::sync::LazyLock<OutputReservations> =
    std::sync::LazyLock::new(OutputReservations::default);

#[derive(Debug)]
pub struct Reservation<'a> {
    owner: &'a OutputReservations,
    path: String,
}

impl OutputReservations {
    pub fn shared() -> &'static Self {
        &SHARED
    }

    fn held(&self) -> MutexGuard<'_, HashSet<String>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn reserve(&self, pick: impl FnOnce(&dyn Fn(&str) -> bool) -> String) -> Reservation<'_> {
        let mut held = self.held();
        let path = pick(&|candidate| held.contains(&upper(candidate)));
        held.insert(upper(&path));
        Reservation { owner: self, path }
    }

    pub fn is_held(&self, path: &str) -> bool {
        self.held().contains(&upper(path))
    }
}

impl Reservation<'_> {
    pub fn path(&self) -> &str {
        &self.path
    }
}

impl Drop for Reservation<'_> {
    fn drop(&mut self) {
        self.owner.held().remove(&upper(&self.path));
    }
}
