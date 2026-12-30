use std::cell::RefCell;
use std::io;
use std::sync::{
    Arc, Mutex,
    mpsc::{SyncSender, sync_channel},
};
use std::time::Duration;

use windows::Win32::Foundation::{HINSTANCE, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, HC_ACTION, HHOOK, KBDLLHOOKSTRUCT, MSLLHOOKSTRUCT, SetWindowsHookExW,
    UnhookWindowsHookEx, WH_KEYBOARD_LL, WH_MOUSE_LL, WM_KEYDOWN, WM_KEYUP, WM_LBUTTONDOWN,
    WM_MBUTTONDOWN, WM_MOUSEMOVE, WM_RBUTTONDOWN, WM_SYSKEYDOWN, WM_SYSKEYUP,
};

use super::{Button, Event, InputHooks, KeyTracker, Keys, Options, Point};
use crate::message_worker::{self, Worker};

struct State {
    options: Options,
    keys: KeyTracker,
    events: SyncSender<Event>,
    latest_move: Arc<Mutex<Option<Point>>>,
}

thread_local! {
    static STATE: RefCell<Option<State>> = const { RefCell::new(None) };
}

struct Hook(HHOOK);

impl Drop for Hook {
    fn drop(&mut self) {
        // SAFETY: Kanca sahibi, onu kuran iş parçacığında bırakılır.
        let _ = unsafe { UnhookWindowsHookEx(self.0) };
    }
}

pub(super) fn start(options: Options) -> io::Result<InputHooks> {
    if !options.clicks && !options.moves && options.keys == Keys::Off {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    let (send, events) = sync_channel(256);
    let latest_move = Arc::new(Mutex::new(None));
    let worker_move = latest_move.clone();
    let (worker, ()) = Worker::start(move |ready, stop| {
        let hooks = match install(options) {
            Ok(hooks) => hooks,
            Err(error) => {
                let _ = ready.send(Err(error));
                return;
            }
        };
        STATE.set(Some(State {
            options,
            keys: KeyTracker::new(options.keys),
            events: send,
            latest_move: worker_move,
        }));
        if ready.send(Ok(())).is_ok() {
            message_worker::pump(&stop, Duration::from_millis(10), |_| {}, || {});
        }
        drop(hooks);
        STATE.set(None);
    })?;
    Ok(InputHooks {
        events,
        latest_move,
        _worker: worker,
    })
}

fn install(options: Options) -> io::Result<(Option<Hook>, Option<Hook>)> {
    // SAFETY: Null ad çağıran exe modülünü verir ve işlem boyunca geçerlidir.
    let module = unsafe { GetModuleHandleW(None) }.map_err(io::Error::other)?;
    let module = Some(HINSTANCE(module.0));
    let mouse = if options.clicks || options.moves {
        // SAFETY: Statik düşük seviye geri çağırımın ömrü kancayı kapsar, mesajlar bu iş parçacığında işlenir.
        let hook = unsafe { SetWindowsHookExW(WH_MOUSE_LL, Some(mouse), module, 0) }
            .map_err(io::Error::other)?;
        Some(Hook(hook))
    } else {
        None
    };
    let keyboard = if options.keys != Keys::Off {
        // SAFETY: Statik düşük seviye geri çağırımın ömrü kancayı kapsar, mesajlar bu iş parçacığında işlenir.
        let hook = unsafe { SetWindowsHookExW(WH_KEYBOARD_LL, Some(keyboard), module, 0) }
            .map_err(io::Error::other)?;
        Some(Hook(hook))
    } else {
        None
    };
    Ok((mouse, keyboard))
}

unsafe extern "system" fn mouse(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 {
        // SAFETY: HC_ACTION ile WH_MOUSE_LL, çağrı süresince bir MSLLHOOKSTRUCT verir.
        let point = unsafe { (*(lparam.0 as *const MSLLHOOKSTRUCT)).pt };
        let point = Point {
            x: point.x,
            y: point.y,
        };
        STATE.with_borrow(|state| {
            let Some(state) = state else {
                return;
            };
            if state.options.moves && wparam.0 as u32 == WM_MOUSEMOVE {
                if let Ok(mut latest) = state.latest_move.try_lock() {
                    *latest = Some(point);
                }
            } else if state.options.clicks {
                let button = match wparam.0 as u32 {
                    WM_LBUTTONDOWN => Button::Left,
                    WM_RBUTTONDOWN => Button::Right,
                    WM_MBUTTONDOWN => Button::Middle,
                    _ => return,
                };
                let _ = state.events.try_send(Event::Click(point, button));
            }
        });
    }
    // SAFETY: Hook zincirine Windows'un verdiği argümanlar değişmeden iletilir.
    unsafe { CallNextHookEx(None, code, wparam, lparam) }
}

unsafe extern "system" fn keyboard(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let message = wparam.0 as u32;
    if code == HC_ACTION as i32
        && matches!(message, WM_KEYDOWN | WM_KEYUP | WM_SYSKEYDOWN | WM_SYSKEYUP)
    {
        // SAFETY: HC_ACTION ile WH_KEYBOARD_LL, çağrı süresince bir KBDLLHOOKSTRUCT verir.
        let key = unsafe { (*(lparam.0 as *const KBDLLHOOKSTRUCT)).vkCode };
        STATE.with_borrow_mut(|state| {
            if let Some(state) = state
                && let Some(caption) = state
                    .keys
                    .feed(key, matches!(message, WM_KEYDOWN | WM_SYSKEYDOWN))
            {
                let _ = state.events.try_send(Event::Key(caption));
            }
        });
    }
    // SAFETY: Hook zincirine Windows'un verdiği argümanlar değişmeden iletilir.
    unsafe { CallNextHookEx(None, code, wparam, lparam) }
}
