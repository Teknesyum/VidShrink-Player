use std::io;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{SyncSender, sync_channel};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use windows::Win32::UI::WindowsAndMessaging::{
    MSG, MWMO_INPUTAVAILABLE, MsgWaitForMultipleObjectsEx, PM_REMOVE, PeekMessageW, QS_ALLINPUT,
    WM_QUIT,
};

pub(crate) struct Worker {
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl Worker {
    pub(crate) fn start<T: Send + 'static>(
        run: impl FnOnce(SyncSender<io::Result<T>>, Arc<AtomicBool>) + Send + 'static,
    ) -> io::Result<(Self, T)> {
        let (ready, wait) = sync_channel(1);
        let stop = Arc::new(AtomicBool::new(false));
        let worker_stop = stop.clone();
        let thread = thread::spawn(move || run(ready, worker_stop));
        let worker = Self {
            stop,
            thread: Some(thread),
        };
        let result = wait.recv().map_err(io::Error::other)??;
        Ok((worker, result))
    }
}

impl Drop for Worker {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

pub(crate) fn pump(
    stop: &AtomicBool,
    interval: Duration,
    mut message: impl FnMut(MSG),
    mut idle: impl FnMut(),
) {
    let mut msg = MSG::default();
    while !stop.load(Ordering::Relaxed) {
        // SAFETY: MSG yazılabilir yerel bellektir, HWND filtresi olmadan yalnız bu iş parçacığı yoklanır.
        while unsafe { PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE) }.as_bool() {
            if msg.message == WM_QUIT || stop.load(Ordering::Relaxed) {
                return;
            }
            message(msg);
        }
        idle();
        // SAFETY: Tutamaç dizisi verilmez; çağrı ileti ya da kanca gelince hemen, yoksa sürede döner.
        unsafe {
            MsgWaitForMultipleObjectsEx(
                None,
                interval.as_millis() as u32,
                QS_ALLINPUT,
                MWMO_INPUTAVAILABLE,
            )
        };
    }
}
