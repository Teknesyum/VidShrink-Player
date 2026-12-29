use std::cell::RefCell;
use std::env;
use std::ffi::c_void;
use std::os::windows::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::ptr::{null, null_mut};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;
use std::time::Instant;

use vidshrink_core::setup::panel::{Button, Choice, Phase, choice};
use vidshrink_core::setup::{Texts, paths};
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, MAX_PATH, POINT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{
    BeginPaint, BitBlt, CLEARTYPE_QUALITY, CreateCompatibleBitmap, CreateCompatibleDC, CreateFontW,
    DEFAULT_CHARSET, DeleteDC, DeleteObject, EndPaint, FW_BOLD, FW_NORMAL, FW_SEMIBOLD, HDC, HFONT,
    InvalidateRect, SRCCOPY, ScreenToClient, SelectObject, UpdateWindow,
};
use windows_sys::Win32::Graphics::GdiPlus::{GdiplusShutdown, GdiplusStartup, GdiplusStartupInput};
use windows_sys::Win32::System::Com::{
    COINIT_APARTMENTTHREADED, CoInitializeEx, CoTaskMemFree, CoUninitialize,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::HiDpi::{
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, GetDpiForSystem, SetProcessDpiAwarenessContext,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    VK_ESCAPE, VK_LEFT, VK_RETURN, VK_RIGHT, VK_SPACE, VK_TAB,
};
use windows_sys::Win32::UI::Shell::{
    BIF_NEWDIALOGSTYLE, BIF_RETURNONLYFSDIRS, BROWSEINFOW, ILCreateFromPathW, ILFree,
    SHBrowseForFolderW, SHGetPathFromIDListW,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CS_HREDRAW, CS_VREDRAW, CreateWindowExW, DefWindowProcW, DestroyIcon, DestroyWindow,
    DispatchMessageW, GetClientRect, GetCursorPos, GetMessageW, HICON, HTCAPTION, HTCLIENT,
    IDC_ARROW, IDC_HAND, KillTimer, LoadCursorW, MSG, PostMessageW, PostQuitMessage,
    PrivateExtractIconsW, RegisterClassExW, SPI_GETCLIENTAREAANIMATION, SPI_GETWORKAREA, SW_SHOW,
    SWP_NOACTIVATE, SWP_NOZORDER, SetCursor, SetForegroundWindow, SetTimer, SetWindowPos,
    ShowWindow, SystemParametersInfoW, TranslateMessage, WM_APP, WM_CLOSE, WM_DESTROY,
    WM_DPICHANGED, WM_ERASEBKGND, WM_KEYDOWN, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_NCHITTEST, WM_PAINT,
    WM_PRINTCLIENT, WM_SETCURSOR, WM_TIMER, WNDCLASSEXW, WS_EX_APPWINDOW, WS_MINIMIZEBOX, WS_POPUP,
    WS_SYSMENU,
};

use super::paint::Canvas;
use super::{CreateHost, Snapshot, Work};
use crate::registry::wide;
use crate::{Options, system};

pub(super) const WIDTH: i32 = 720;
const HEIGHT: i32 = 540;
pub(super) const MARGIN: i32 = 28;
pub(super) const FOOTER_TOP: i32 = 492;
const BUTTON_WIDTH: i32 = 150;
pub(super) const BUTTON_HEIGHT: i32 = 34;
const BUTTON_GAP: i32 = 12;
pub(super) const CLOSE_SIZE: i32 = 28;
pub(super) const ICON_SIZE: i32 = 40;
const SHIMMER_STEP: f64 = 0.012;
const FRAME_MILLISECONDS: u32 = 16;
const TIMER: usize = 1;
const PICKED: u32 = WM_APP + 1;
const CLASS: &str = "VidShrinkSetupPanel";

thread_local! {
    static CURRENT: RefCell<Option<Panel>> = const { RefCell::new(None) };
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Target {
    Button(usize),
    Change,
    Close,
}

enum After {
    Handled(LRESULT),
    Default,
    Destroy,
    Open(PathBuf, String),
    OpenAndClose(PathBuf),
}

#[derive(Clone, Copy)]
pub(super) struct Fonts {
    pub title: HFONT,
    pub name: HFONT,
    pub text: HFONT,
    pub log: HFONT,
    pub circle: HFONT,
    pub button: HFONT,
    pub link: HFONT,
}

pub(super) struct Panel {
    pub options: Options,
    pub rehearsal: bool,
    pub texts: Texts,
    pub scale: f64,
    pub shimmer: f64,
    pub animate: bool,
    pub phase: Phase,
    pub snapshot: Snapshot,
    pub choice: Choice,
    pub focus: Option<usize>,
    pub picking: bool,
    pub change: Option<(i32, i32)>,
    pub fonts: Fonts,
    pub icon: HICON,
    log_path: PathBuf,
    create: Arc<CreateHost>,
    work: Work,
    window: HWND,
    last_tick: Instant,
    pressed: Option<Target>,
    picked: Arc<Mutex<Option<String>>>,
}

pub(super) type Area = (i32, i32, i32, i32);

pub(super) const CLOSE_AREA: Area = (WIDTH - 16 - CLOSE_SIZE, 16, CLOSE_SIZE, CLOSE_SIZE);

pub(super) fn button_area(index: usize, count: usize) -> Area {
    let left = (count - index) as i32;
    let x = WIDTH - MARGIN - left * BUTTON_WIDTH - (left - 1) * BUTTON_GAP;
    (x, FOOTER_TOP, BUTTON_WIDTH, BUTTON_HEIGHT)
}

fn scaled(scale: f64, value: i32) -> i32 {
    (f64::from(value) * scale).round_ties_even() as i32
}

impl Fonts {
    fn new(scale: f64) -> Self {
        let font = |pixels, weight: u32, underline, face| {
            // SAFETY: yazı tipi adı sıfırla biter ve çağrı boyunca canlıdır.
            unsafe {
                CreateFontW(
                    -scaled(scale, pixels),
                    0,
                    0,
                    0,
                    weight as i32,
                    0,
                    underline,
                    0,
                    DEFAULT_CHARSET.into(),
                    0,
                    0,
                    CLEARTYPE_QUALITY.into(),
                    0,
                    wide(face).as_ptr(),
                )
            }
        };
        Self {
            title: font(22, FW_BOLD, 0, "Segoe UI"),
            name: font(15, FW_SEMIBOLD, 0, "Segoe UI"),
            text: font(13, FW_NORMAL, 0, "Segoe UI"),
            log: font(13, FW_NORMAL, 0, "Consolas"),
            circle: font(13, FW_BOLD, 0, "Consolas"),
            button: font(14, FW_SEMIBOLD, 0, "Segoe UI"),
            link: font(13, FW_SEMIBOLD, 1, "Segoe UI"),
        }
    }

    fn release(self) {
        for font in [
            self.title,
            self.name,
            self.text,
            self.log,
            self.circle,
            self.button,
            self.link,
        ] {
            // SAFETY: yazı tipleri yalnız burada bırakılır ve sonra kullanılmaz.
            unsafe { DeleteObject(font) };
        }
    }
}

fn exe_icon(size: i32) -> HICON {
    let path: Vec<u16> = env::current_exe()
        .unwrap_or_default()
        .as_os_str()
        .encode_wide()
        .chain([0])
        .collect();
    let mut icon = null_mut();
    // SAFETY: yol sıfırla biter; tek simge istenir ve tek yer verilir.
    let found =
        unsafe { PrivateExtractIconsW(path.as_ptr(), 0, size, size, &mut icon, null_mut(), 1, 0) };
    if found == 1 { icon } else { null_mut() }
}

pub fn run(
    options: Options,
    rehearsal: bool,
    texts: Texts,
    log_path: &Path,
    create: Arc<CreateHost>,
) -> i32 {
    let input = GdiplusStartupInput {
        GdiplusVersion: 1,
        ..Default::default()
    };
    let mut token = 0;
    // SAFETY: giriş ve belirteç çağrı boyunca canlıdır; süreç DPI ayarı pencereden önce yapılır.
    let (scale, animate) = unsafe {
        GdiplusStartup(&mut token, &input, null_mut());
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let mut enabled = 0i32;
        let asked =
            SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, (&raw mut enabled).cast(), 0);
        (
            f64::from(GetDpiForSystem()) / 96.0,
            asked == 0 || enabled != 0,
        )
    };
    let work = Work::new(log_path);
    if rehearsal {
        work.log(&texts.with("setup.panel.rehearsal", &[&options.install_root]));
    }
    let title = format!("VidShrink {}", texts.get("setup.panel.title"));
    let mut panel = Panel {
        options,
        rehearsal,
        texts,
        scale,
        shimmer: 0.0,
        animate,
        phase: Phase::Ready,
        snapshot: work.advance(0.0),
        choice: choice(Phase::Ready, rehearsal, false),
        focus: None,
        picking: false,
        change: None,
        fonts: Fonts::new(scale),
        icon: exe_icon(scaled(scale, ICON_SIZE)),
        log_path: log_path.to_owned(),
        create,
        work,
        window: null_mut(),
        last_tick: Instant::now(),
        pressed: None,
        picked: Arc::default(),
    };
    panel.choose(Phase::Ready);
    let window = open(scale, &title);
    if window.is_null() {
        panel.release();
        return 1;
    }
    panel.window = window;
    CURRENT.set(Some(panel));
    // SAFETY: pencere bu iş parçacığınındır; ileti yapısı döngü boyunca canlıdır.
    unsafe {
        ShowWindow(window, SW_SHOW);
        SetForegroundWindow(window);
        UpdateWindow(window);
        SetTimer(window, TIMER, FRAME_MILLISECONDS, None);
        let mut message: MSG = std::mem::zeroed();
        while GetMessageW(&mut message, null_mut(), 0, 0) > 0 {
            TranslateMessage(&message);
            DispatchMessageW(&message);
        }
    }
    let phase = CURRENT.take().map(|panel| {
        panel.release();
        panel.phase
    });
    // SAFETY: belirteç başlatmadan gelir; bütün çizim nesneleri çizim sonunda bırakılmıştır.
    unsafe { GdiplusShutdown(token) };
    i32::from(phase != Some(Phase::Done))
}

fn open(scale: f64, title: &str) -> HWND {
    let class = wide(CLASS);
    // SAFETY: metinler sıfırla biter ve çağrılar boyunca canlıdır; yapılar sıfırdan geçerlidir.
    unsafe {
        let instance = GetModuleHandleW(null());
        RegisterClassExW(&WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            style: CS_HREDRAW | CS_VREDRAW,
            lpfnWndProc: Some(procedure),
            hInstance: instance,
            hIcon: exe_icon(32),
            hIconSm: exe_icon(16),
            hCursor: LoadCursorW(null_mut(), IDC_ARROW),
            lpszClassName: class.as_ptr(),
            ..std::mem::zeroed()
        });
        let mut area: RECT = std::mem::zeroed();
        SystemParametersInfoW(SPI_GETWORKAREA, 0, (&raw mut area).cast(), 0);
        let (width, height) = (scaled(scale, WIDTH), scaled(scale, HEIGHT));
        CreateWindowExW(
            WS_EX_APPWINDOW,
            class.as_ptr(),
            wide(title).as_ptr(),
            WS_POPUP | WS_MINIMIZEBOX | WS_SYSMENU,
            area.left + (area.right - area.left - width) / 2,
            area.top + (area.bottom - area.top - height) / 2,
            width,
            height,
            null_mut(),
            null_mut(),
            instance,
            null(),
        )
    }
}

fn point(value: LPARAM) -> POINT {
    POINT {
        x: i32::from(value as i16),
        y: i32::from((value >> 16) as i16),
    }
}

unsafe extern "system" fn procedure(
    window: HWND,
    message: u32,
    wide: WPARAM,
    long: LPARAM,
) -> LRESULT {
    match message {
        WM_ERASEBKGND => return 1,
        WM_DESTROY => {
            // SAFETY: pencere bu iş parçacığınındır.
            unsafe {
                KillTimer(window, TIMER);
                PostQuitMessage(0);
            }
            return 0;
        }
        _ => {}
    }
    let after = CURRENT.with(|current| match current.try_borrow_mut() {
        Ok(mut current) => match current.as_mut() {
            Some(panel) => panel.handle(message, wide, long),
            None => After::Default,
        },
        Err(_) if message == WM_CLOSE => After::Handled(0),
        Err(_) => After::Default,
    });
    let destroy = || {
        // SAFETY: pencere bu iş parçacığınındır; panel ödüncü bırakılmıştır.
        unsafe { DestroyWindow(window) };
        0
    };
    match after {
        After::Handled(result) => result,
        // SAFETY: işlenmeyen ileti sisteme olduğu gibi verilir.
        After::Default => unsafe { DefWindowProcW(window, message, wide, long) },
        After::Destroy => destroy(),
        After::Open(target, arguments) => {
            let _ = system::execute(&target, &arguments);
            0
        }
        After::OpenAndClose(target) => {
            let _ = system::execute(&target, "");
            destroy()
        }
    }
}

impl Panel {
    pub fn scaled(&self, value: i32) -> i32 {
        scaled(self.scale, value)
    }

    pub fn px(&self, value: f64) -> f32 {
        (value * self.scale) as f32
    }

    fn redraw(&self) {
        // SAFETY: pencere bu iş parçacığınındır; boş alan bütün pencere demektir.
        unsafe { InvalidateRect(self.window, null(), 0) };
    }

    fn release(&self) {
        self.fonts.release();
        if !self.icon.is_null() {
            // SAFETY: simge exe_icon'dan gelir ve bir kez bırakılır.
            unsafe { DestroyIcon(self.icon) };
        }
    }

    fn choose(&mut self, phase: Phase) {
        self.phase = phase;
        self.choice = choice(phase, self.rehearsal, self.work.launch_target().is_some());
        let focus = self.choice.focus;
        self.focus = focus.and_then(|wanted| self.choice.buttons.iter().position(|b| *b == wanted));
        if !self.window.is_null() {
            self.redraw();
        }
    }

    fn handle(&mut self, message: u32, wide: WPARAM, long: LPARAM) -> After {
        match message {
            WM_PAINT => {
                // SAFETY: yapı sıfırdan geçerlidir; başlama ve bitiş eşleşir.
                unsafe {
                    let mut paint = std::mem::zeroed();
                    let target = BeginPaint(self.window, &mut paint);
                    self.paint(target);
                    EndPaint(self.window, &paint);
                }
            }
            WM_PRINTCLIENT => self.paint(wide as HDC),
            WM_TIMER => self.tick(),
            WM_NCHITTEST => {
                let mut at = point(long);
                // SAFETY: nokta çağrı boyunca canlıdır.
                unsafe { ScreenToClient(self.window, &mut at) };
                let inside = self.hit(at).is_some();
                return After::Handled(if inside { HTCLIENT } else { HTCAPTION } as LRESULT);
            }
            WM_SETCURSOR => {
                let mut at = POINT { x: 0, y: 0 };
                // SAFETY: nokta çağrılar boyunca canlıdır.
                unsafe {
                    GetCursorPos(&mut at);
                    ScreenToClient(self.window, &mut at);
                }
                if self.hit(at).is_none() {
                    return After::Default;
                }
                // SAFETY: sistem imleci paylaşılır, bırakılmaz.
                unsafe { SetCursor(LoadCursorW(null_mut(), IDC_HAND)) };
                return After::Handled(1);
            }
            WM_LBUTTONDOWN => self.pressed = self.hit(point(long)),
            WM_LBUTTONUP => {
                let hit = self.hit(point(long));
                let pressed = self.pressed.take();
                if let Some(target) = hit.filter(|_| hit == pressed) {
                    return self.activate_target(target);
                }
            }
            WM_KEYDOWN => return self.key(wide as u16),
            PICKED => self.picked(),
            WM_CLOSE if self.phase.can_close() && !self.picking => return After::Destroy,
            WM_CLOSE => {}
            WM_DPICHANGED => {
                self.scale = f64::from(wide as u16) / 96.0;
                self.release();
                self.fonts = Fonts::new(self.scale);
                self.icon = exe_icon(self.scaled(ICON_SIZE));
                // SAFETY: bu iletide long, sistemin önerdiği dikdörtgeni gösterir.
                unsafe {
                    let to = *(long as *const RECT);
                    SetWindowPos(
                        self.window,
                        null_mut(),
                        to.left,
                        to.top,
                        to.right - to.left,
                        to.bottom - to.top,
                        SWP_NOZORDER | SWP_NOACTIVATE,
                    );
                }
                self.redraw();
            }
            _ => return After::Default,
        }
        After::Handled(0)
    }

    fn paint(&mut self, target: HDC) {
        // SAFETY: bellek yüzeyi ve bit eşlem burada yaratılır, önceki seçim geri verilip silinir.
        unsafe {
            let mut client: RECT = std::mem::zeroed();
            GetClientRect(self.window, &mut client);
            let (width, height) = (client.right, client.bottom);
            let memory = CreateCompatibleDC(target);
            let bitmap = CreateCompatibleBitmap(target, width, height);
            let previous = SelectObject(memory, bitmap);
            self.draw(Canvas(memory), width, height);
            BitBlt(target, 0, 0, width, height, memory, 0, 0, SRCCOPY);
            SelectObject(memory, previous);
            DeleteObject(bitmap);
            DeleteDC(memory);
        }
    }

    fn tick(&mut self) {
        let now = Instant::now();
        let elapsed = now.duration_since(self.last_tick).as_secs_f64() * 1000.0;
        self.last_tick = now;
        self.snapshot = self.work.advance(elapsed);
        if self.animate {
            self.shimmer += SHIMMER_STEP;
        }
        let reached = Phase::from(self.snapshot.state);
        if self.phase == Phase::Running && reached != Phase::Running {
            self.choose(reached);
        }
        self.redraw();
    }

    fn hit(&self, at: POINT) -> Option<Target> {
        let inside = |(x, y, width, height): Area| {
            (self.scaled(x)..self.scaled(x + width)).contains(&at.x)
                && (self.scaled(y)..self.scaled(y + height)).contains(&at.y)
        };
        let buttons = self.choice.buttons;
        let button = (0..buttons.len()).find(|&index| {
            buttons[index] != Button::Installing && inside(button_area(index, buttons.len()))
        });
        if let Some(index) = button {
            return Some(Target::Button(index));
        }
        if self.phase.can_close() && inside(CLOSE_AREA) {
            return Some(Target::Close);
        }
        let row = self.scaled(FOOTER_TOP)..self.scaled(FOOTER_TOP + BUTTON_HEIGHT);
        self.change
            .filter(|(left, width)| (*left..left + width).contains(&at.x) && row.contains(&at.y))
            .map(|_| Target::Change)
    }

    fn key(&mut self, key: u16) -> After {
        let buttons = self.choice.buttons;
        let enabled = buttons != [Button::Installing];
        match key {
            VK_TAB | VK_LEFT | VK_RIGHT if enabled => {
                let count = buttons.len();
                let step = if key == VK_LEFT { count - 1 } else { 1 };
                self.focus = Some(self.focus.map_or(0, |at| (at + step) % count));
                self.redraw();
            }
            VK_RETURN | VK_SPACE if enabled => {
                if let Some(at) = self.focus {
                    return self.activate(buttons[at]);
                }
            }
            VK_ESCAPE if self.phase.can_close() && !self.picking => return After::Destroy,
            _ => {}
        }
        After::Handled(0)
    }

    fn activate_target(&mut self, target: Target) -> After {
        match target {
            Target::Button(index) => self.activate(self.choice.buttons[index]),
            Target::Close if self.picking => After::Handled(0),
            Target::Close => After::Destroy,
            Target::Change => {
                self.pick();
                After::Handled(0)
            }
        }
    }

    fn activate(&mut self, button: Button) -> After {
        if self.picking {
            return After::Handled(0);
        }
        match button {
            Button::Install | Button::Retry => self.start(),
            Button::Installing => {}
            Button::OpenApp => {
                return self
                    .work
                    .launch_target()
                    .map_or(After::Handled(0), After::OpenAndClose);
            }
            Button::OpenLog => {
                let arguments = format!("\"{}\"", self.log_path.display());
                return After::Open("notepad.exe".into(), arguments);
            }
            Button::Close => return After::Destroy,
        }
        After::Handled(0)
    }

    fn start(&mut self) {
        if self.phase == Phase::Failed {
            self.work = Work::new(&self.log_path);
        }
        self.snapshot = self.work.advance(0.0);
        self.choose(Phase::Running);
        self.work
            .start(self.options.clone(), self.create.clone(), self.texts);
    }

    fn pick(&mut self) {
        if self.picking || !self.phase.can_change_location() {
            return;
        }
        self.picking = true;
        let owner = self.window as isize;
        let root = paths::programs(&self.options.local_app_data);
        let title = self.texts.get("setup.panel.pick-folder");
        let picked = self.picked.clone();
        thread::spawn(move || {
            let chosen = browse(owner as HWND, &root, &title);
            *picked.lock().unwrap_or_else(PoisonError::into_inner) = chosen;
            // SAFETY: seçim sürerken pencere kapanmaz; ileti işaretçi taşımaz.
            unsafe { PostMessageW(owner as HWND, PICKED, 0, 0) };
        });
    }

    fn picked(&mut self) {
        self.picking = false;
        let chosen = self
            .picked
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take();
        let Some(chosen) = chosen else {
            return self.redraw();
        };
        let local = &self.options.local_app_data;
        match paths::picked_root(&chosen, local) {
            Some(root) => self.options.install_root = root,
            None => self.work.log(
                &self
                    .texts
                    .with("setup.panel.location-invalid", &[&paths::programs(local)]),
            ),
        }
        self.redraw();
    }
}

fn browse(owner: HWND, root: &str, title: &str) -> Option<String> {
    let title = wide(title);
    let mut path = [0u16; MAX_PATH as usize];
    // SAFETY: COM bu iş parçacığında açılıp kapanır; metinler ve tamponlar çağrılar boyunca
    // canlıdır, iki liste de bir kez bırakılır.
    unsafe {
        let com = CoInitializeEx(null(), COINIT_APARTMENTTHREADED as u32) >= 0;
        let top = if Path::new(root).is_dir() {
            ILCreateFromPathW(wide(root).as_ptr())
        } else {
            null_mut()
        };
        let list = SHBrowseForFolderW(&BROWSEINFOW {
            hwndOwner: owner,
            pidlRoot: top,
            pszDisplayName: path.as_mut_ptr(),
            lpszTitle: title.as_ptr(),
            ulFlags: BIF_RETURNONLYFSDIRS | BIF_NEWDIALOGSTYLE,
            ..std::mem::zeroed()
        });
        let found = !list.is_null() && SHGetPathFromIDListW(list, path.as_mut_ptr()) != 0;
        CoTaskMemFree(list as *const c_void);
        if !top.is_null() {
            ILFree(top);
        }
        if com {
            CoUninitialize();
        }
        found.then(|| {
            let length = path.iter().position(|c| *c == 0).unwrap_or(path.len());
            String::from_utf16_lossy(&path[..length])
        })
    }
}
