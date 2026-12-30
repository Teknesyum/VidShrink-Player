use std::process::Child;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

const PAUSE_POLL: Duration = Duration::from_millis(25);

#[derive(Debug, Clone, Default)]
pub struct Cancel(Arc<Shared>);

#[derive(Debug, Default)]
struct Shared {
    canceled: AtomicBool,
    hold: Mutex<Hold>,
}

#[derive(Debug, Default)]
struct Hold {
    pauses: Vec<(Instant, Option<Instant>)>,
    children: Vec<usize>,
}

impl Hold {
    fn is_paused(&self) -> bool {
        self.pauses.last().is_some_and(|(_, end)| end.is_none())
    }
}

impl Cancel {
    pub fn cancel(&self) {
        self.0.canceled.store(true, Ordering::SeqCst);
    }

    pub fn is_canceled(&self) -> bool {
        self.0.canceled.load(Ordering::SeqCst)
    }

    pub fn pause(&self) {
        let mut hold = self.hold();
        if hold.is_paused() {
            return;
        }
        hold.pauses.push((Instant::now(), None));
        for child in &hold.children {
            process::suspend(*child);
        }
    }

    pub fn resume(&self) {
        let mut hold = self.hold();
        if !hold.is_paused() {
            return;
        }
        for child in &hold.children {
            process::resume(*child);
        }
        if let Some((_, end)) = hold.pauses.last_mut() {
            *end = Some(Instant::now());
        }
    }

    pub fn is_paused(&self) -> bool {
        self.hold().is_paused()
    }

    pub fn active_since(&self, started: Instant) -> Duration {
        let hold = self.hold();
        let now = Instant::now();
        let paused: Duration = hold
            .pauses
            .iter()
            .map(|(from, to)| {
                to.unwrap_or(now)
                    .saturating_duration_since((*from).max(started))
            })
            .sum();
        now.saturating_duration_since(started)
            .saturating_sub(paused)
    }

    pub(crate) fn wait_while_paused(&self) {
        while !self.is_canceled() && self.is_paused() {
            thread::sleep(PAUSE_POLL);
        }
    }

    pub(crate) fn track(&self, child: &Child) -> Tracked {
        let id = process::id_of(child);
        let mut hold = self.hold();
        hold.children.push(id);
        if hold.is_paused() {
            process::suspend(id);
        }
        Tracked {
            owner: self.clone(),
            id,
        }
    }

    fn hold(&self) -> MutexGuard<'_, Hold> {
        self.0.hold.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

pub(crate) struct Tracked {
    owner: Cancel,
    id: usize,
}

impl Drop for Tracked {
    fn drop(&mut self) {
        self.owner.hold().children.retain(|id| *id != self.id);
    }
}

#[cfg(windows)]
mod process {
    use std::os::windows::io::AsRawHandle;
    use std::process::Child;

    use windows_sys::Win32::Foundation::HANDLE;

    #[link(name = "ntdll")]
    unsafe extern "system" {
        fn NtSuspendProcess(process: HANDLE) -> i32;
        fn NtResumeProcess(process: HANDLE) -> i32;
    }

    pub fn id_of(child: &Child) -> usize {
        child.as_raw_handle() as usize
    }

    pub fn suspend(id: usize) {
        // SAFETY: tutamaç, çocuk düşürülmeden önce listeden çıkar; burada canlıdır.
        unsafe { NtSuspendProcess(id as HANDLE) };
    }

    pub fn resume(id: usize) {
        // SAFETY: tutamaç, çocuk düşürülmeden önce listeden çıkar; burada canlıdır.
        unsafe { NtResumeProcess(id as HANDLE) };
    }
}

#[cfg(not(windows))]
mod process {
    use std::process::Child;

    const STOP: i32 = if cfg!(target_os = "macos") { 17 } else { 19 };
    const CONTINUE: i32 = if cfg!(target_os = "macos") { 19 } else { 18 };

    unsafe extern "C" {
        fn kill(process: i32, signal: i32) -> i32;
    }

    pub fn id_of(child: &Child) -> usize {
        child.id() as usize
    }

    pub fn suspend(id: usize) {
        send(id, STOP);
    }

    pub fn resume(id: usize) {
        send(id, CONTINUE);
    }

    fn send(id: usize, signal: i32) {
        // SAFETY: yalnız kendi çocuğumuzun kimliğine sinyal gönderilir; bellek paylaşılmaz.
        unsafe { kill(id as i32, signal) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn duraktaki_sure_sayilmaz() {
        let cancel = Cancel::default();
        let started = Instant::now();
        cancel.pause();
        let held = cancel.active_since(started);
        thread::sleep(Duration::from_millis(60));
        assert!(cancel.active_since(started) - held < Duration::from_millis(30));
        cancel.resume();
        assert!(!cancel.is_paused());
        thread::sleep(Duration::from_millis(60));
        let active = cancel.active_since(started);
        assert!(active >= held + Duration::from_millis(60));
        assert!(started.elapsed() - active >= Duration::from_millis(55));
        let later = Instant::now();
        assert!(cancel.active_since(later) <= later.elapsed());
    }

    #[test]
    fn durakta_bekleyen_surdurunce_ya_da_iptalde_gecer() {
        for release in [Cancel::resume as fn(&Cancel), Cancel::cancel] {
            let cancel = Cancel::default();
            cancel.pause();
            let waiting = thread::spawn({
                let cancel = cancel.clone();
                move || cancel.wait_while_paused()
            });
            thread::sleep(Duration::from_millis(60));
            assert!(!waiting.is_finished());
            release(&cancel);
            waiting.join().unwrap();
        }
    }
}
