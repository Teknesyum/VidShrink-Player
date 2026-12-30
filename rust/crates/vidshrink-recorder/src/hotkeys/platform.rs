use std::cell::RefCell;
use std::collections::BTreeSet;
use std::io;
use std::sync::mpsc::channel;
use std::time::{Duration, Instant};

use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, HOT_KEY_MODIFIERS, MOD_NOREPEAT, RegisterHotKey, UnregisterHotKey,
};
use windows::Win32::UI::WindowsAndMessaging::WM_HOTKEY;

use super::{Binding, Event, GlobalHotkeys};
use crate::message_worker::{self, Worker};

pub(super) fn register(bindings: &[Binding]) -> io::Result<(GlobalHotkeys, Vec<Binding>)> {
    let bindings: Vec<_> = bindings
        .iter()
        .copied()
        .filter(|b| b.virtual_key().is_some())
        .collect();
    let (send, events) = channel();
    let (worker, failed) = Worker::start(move |ready, stop| {
        let mut registered = Vec::new();
        let mut failed = Vec::new();
        for (index, binding) in bindings.iter().enumerate() {
            let id = index as i32 + 1;
            let flags = MOD_NOREPEAT | HOT_KEY_MODIFIERS(u32::from(binding.modifiers()));
            // SAFETY: Win32 kaydı pencere yerine bu iş parçacığına bağlanır ve aynı yerde kaldırılır.
            if unsafe { RegisterHotKey(None, id, flags, u32::from(binding.key)) }.is_ok() {
                registered.push(id);
            } else {
                failed.push(*binding);
            }
        }
        if ready.send(Ok(failed)).is_ok() {
            let held = RefCell::new(BTreeSet::new());
            let mut last_check = Instant::now();
            message_worker::pump(
                &stop,
                Duration::from_millis(10),
                |msg| {
                    if msg.message == WM_HOTKEY
                        && let Some(index) = msg.wParam.0.checked_sub(1)
                        && let Some(binding) = bindings.get(index)
                        && held.borrow_mut().insert(index)
                    {
                        let _ = send.send(Event::Pressed(binding.action()));
                    }
                },
                || {
                    if last_check.elapsed() < Duration::from_millis(30) {
                        return;
                    }
                    last_check = Instant::now();
                    held.borrow_mut().retain(|&index| {
                        let binding = bindings[index];
                        // SAFETY: Bağ doğrulanmış Win32 sanal tuş kodu taşır, işaretçi kullanılmaz.
                        let down = unsafe { GetAsyncKeyState(i32::from(binding.key)) } < 0;
                        if !down {
                            let _ = send.send(Event::Released(binding.action()));
                        }
                        down
                    });
                },
            );
        }
        for id in registered {
            // SAFETY: Kayıt bu iş parçacığında ve aynı kimlikle açıldı.
            let _ = unsafe { UnregisterHotKey(None, id) };
        }
    })?;
    Ok((
        GlobalHotkeys {
            events,
            _worker: worker,
        },
        failed,
    ))
}
