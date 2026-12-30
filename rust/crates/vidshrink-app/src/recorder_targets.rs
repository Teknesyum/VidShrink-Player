pub use vidshrink_recorder::displays::enumerate_dda_outputs;
use vidshrink_recorder::{RecorderRegion, ScreenBounds};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WindowEntry {
    pub title: String,
    pub visible: bool,
    pub cloaked: bool,
    pub tool_window: bool,
    pub process_id: u32,
    pub minimized: bool,
    pub frame: Option<RecorderRegion>,
}

pub fn pick_window_titles(windows: &[WindowEntry], own_process_id: u32) -> Vec<String> {
    let mut seen = Vec::new();
    for w in windows {
        if !w.visible || w.cloaked || w.tool_window || w.minimized || w.process_id == own_process_id
        {
            continue;
        }
        let title = w.title.trim();
        if title.is_empty() {
            continue;
        }
        if !seen.iter().any(|existing: &String| existing == title) {
            seen.push(title.to_string());
        }
    }
    seen
}

pub fn pick_window_frames(windows: &[WindowEntry], own_process_id: u32) -> Vec<RecorderRegion> {
    let mut shown: Vec<RecorderRegion> = Vec::new();
    for w in windows {
        if !w.visible || w.cloaked || w.tool_window || w.minimized || w.process_id == own_process_id
        {
            continue;
        }
        if w.title.trim().is_empty() {
            continue;
        }
        let Some(frame) = w.frame else {
            continue;
        };
        if frame.width <= 0 || frame.height <= 0 {
            continue;
        }
        let covered = shown.iter().any(|above| {
            frame.x >= above.x
                && frame.y >= above.y
                && frame.x + frame.width <= above.x + above.width
                && frame.y + frame.height <= above.y + above.height
        });
        if !covered {
            shown.push(frame);
        }
    }
    shown
}

pub fn enumerate_window_frames() -> Vec<RecorderRegion> {
    let entries = enumerate_windows();
    pick_window_frames(&entries, std::process::id())
}

pub fn capture_screen_bgra(region: RecorderRegion) -> Option<image::RgbaImage> {
    if region.width <= 0 || region.height <= 0 {
        return None;
    }
    #[cfg(windows)]
    {
        win::capture_screen_bgra(region)
    }
    #[cfg(not(windows))]
    {
        let _ = region;
        None
    }
}

pub fn magnifier_source_rect(
    cursor: (i32, i32),
    lens: i32,
    zoom: f64,
    screen: RecorderRegion,
) -> RecorderRegion {
    let side = ((f64::from(lens) / zoom.max(1.0)).round() as i32).max(1);
    let max_x = screen.x.max(screen.x + screen.width - side);
    let max_y = screen.y.max(screen.y + screen.height - side);
    let x = (cursor.0 - side / 2).clamp(screen.x, max_x);
    let y = (cursor.1 - side / 2).clamp(screen.y, max_y);
    RecorderRegion {
        x,
        y,
        width: side,
        height: side,
    }
}

pub fn magnifier_window_pos(
    source: RecorderRegion,
    lens: i32,
    gap: i32,
    screen: RecorderRegion,
) -> (i32, i32) {
    let x = if source.x + source.width + gap + lens <= screen.x + screen.width {
        source.x + source.width + gap
    } else {
        source.x - gap - lens
    };
    let y = if source.y + source.height + gap + lens <= screen.y + screen.height {
        source.y + source.height + gap
    } else {
        source.y - gap - lens
    };
    (x, y)
}

pub fn enumerate_window_titles() -> Vec<String> {
    let entries = enumerate_windows();
    pick_window_titles(&entries, std::process::id())
}

pub fn enumerate_windows() -> Vec<WindowEntry> {
    #[cfg(windows)]
    {
        win::enumerate_windows()
    }
    #[cfg(not(windows))]
    {
        Vec::new()
    }
}

pub fn enumerate_screens() -> Vec<ScreenBounds> {
    #[cfg(windows)]
    {
        win::enumerate_screens()
    }
    #[cfg(not(windows))]
    {
        Vec::new()
    }
}

#[cfg(test)]
pub fn region_within(screen: ScreenBounds, start: (i32, i32), end: (i32, i32)) -> RecorderRegion {
    let axis = |a: i32, b: i32, low: i32, length: i32| {
        let high = low + length;
        let first = a.min(b).clamp(low, high);
        let size = ((a.max(b).clamp(low, high) - first).max(16) / 2) * 2;
        (first.min(high - size).max(low), size)
    };
    let (x, width) = axis(start.0, end.0, screen.x, screen.width);
    let (y, height) = axis(start.1, end.1, screen.y, screen.height);
    RecorderRegion {
        x,
        y,
        width,
        height,
    }
}

pub fn cursor_position() -> Option<(i32, i32)> {
    #[cfg(windows)]
    {
        win::cursor_position()
    }
    #[cfg(not(windows))]
    {
        None
    }
}

pub fn display_handle(screen: ScreenBounds) -> Option<u64> {
    #[cfg(windows)]
    {
        win::display_handle(screen.x + screen.width / 2, screen.y + screen.height / 2)
    }
    #[cfg(not(windows))]
    {
        let _ = screen;
        None
    }
}

#[cfg(windows)]
mod win {
    use super::*;
    use std::ffi::c_void;

    const GWL_EXSTYLE: i32 = -20;
    const WS_EX_TOOLWINDOW: isize = 0x80;
    const DWMWA_CLOAKED: u32 = 14;
    const DWMWA_EXTENDED_FRAME_BOUNDS: u32 = 9;
    const MONITORINFOF_PRIMARY: u32 = 1;

    #[repr(C)]
    #[derive(Default, Clone, Copy)]
    struct Rect {
        left: i32,
        top: i32,
        right: i32,
        bottom: i32,
    }

    #[repr(C)]
    struct MonitorInfo {
        cb_size: u32,
        rc_monitor: Rect,
        rc_work: Rect,
        dw_flags: u32,
    }

    #[repr(C)]
    #[derive(Default, Clone, Copy)]
    struct Point {
        x: i32,
        y: i32,
    }

    type EnumWindowsProc = unsafe extern "system" fn(isize, isize) -> i32;
    type MonitorEnumProc = unsafe extern "system" fn(isize, isize, *mut Rect, isize) -> i32;

    #[link(name = "user32")]
    unsafe extern "system" {
        fn EnumWindows(lp_enum_func: EnumWindowsProc, l_param: isize) -> i32;
        fn IsWindowVisible(hwnd: isize) -> i32;
        fn IsIconic(hwnd: isize) -> i32;
        fn GetWindowTextLengthW(hwnd: isize) -> i32;
        fn GetWindowTextW(hwnd: isize, lp_string: *mut u16, n_max_count: i32) -> i32;
        fn GetWindowThreadProcessId(hwnd: isize, lpdw_process_id: *mut u32) -> u32;
        fn GetWindowLongPtrW(hwnd: isize, n_index: i32) -> isize;
        fn EnumDisplayMonitors(
            hdc: isize,
            lprc_clip: *const Rect,
            lpfn_enum: MonitorEnumProc,
            dw_data: isize,
        ) -> i32;
        fn GetMonitorInfoW(h_monitor: isize, lpmi: *mut MonitorInfo) -> i32;
        fn GetCursorPos(point: *mut Point) -> i32;
        fn MonitorFromPoint(point: Point, flags: u32) -> isize;
    }

    #[link(name = "dwmapi")]
    unsafe extern "system" {
        fn DwmGetWindowAttribute(
            hwnd: isize,
            dw_attribute: u32,
            pv_attribute: *mut c_void,
            cb_attribute: u32,
        ) -> i32;
    }

    unsafe extern "system" fn enum_window_cb(hwnd: isize, l_param: isize) -> i32 {
        let out = unsafe { &mut *(l_param as *mut Vec<WindowEntry>) };
        let visible = unsafe { IsWindowVisible(hwnd) != 0 };
        if !visible {
            return 1;
        }
        let len = unsafe { GetWindowTextLengthW(hwnd) };
        let title = if len > 0 {
            let mut buf = vec![0u16; (len as usize) + 1];
            let copied = unsafe { GetWindowTextW(hwnd, buf.as_mut_ptr(), buf.len() as i32) };
            if copied > 0 {
                String::from_utf16_lossy(&buf[..copied as usize])
            } else {
                String::new()
            }
        } else {
            String::new()
        };
        let mut pid: u32 = 0;
        unsafe { GetWindowThreadProcessId(hwnd, &mut pid) };
        let mut cloaked_val: u32 = 0;
        let cloaked = unsafe {
            DwmGetWindowAttribute(
                hwnd,
                DWMWA_CLOAKED,
                (&raw mut cloaked_val).cast::<c_void>(),
                std::mem::size_of::<u32>() as u32,
            ) == 0
                && cloaked_val != 0
        };
        let tool_window = unsafe { (GetWindowLongPtrW(hwnd, GWL_EXSTYLE) & WS_EX_TOOLWINDOW) != 0 };
        let minimized = unsafe { IsIconic(hwnd) != 0 };
        let mut rect = Rect::default();
        let frame = unsafe {
            if DwmGetWindowAttribute(
                hwnd,
                DWMWA_EXTENDED_FRAME_BOUNDS,
                (&raw mut rect).cast::<c_void>(),
                std::mem::size_of::<Rect>() as u32,
            ) == 0
            {
                let w = rect.right - rect.left;
                let h = rect.bottom - rect.top;
                (w > 0 && h > 0).then_some(RecorderRegion {
                    x: rect.left,
                    y: rect.top,
                    width: w,
                    height: h,
                })
            } else {
                None
            }
        };
        out.push(WindowEntry {
            title,
            visible,
            cloaked,
            tool_window,
            process_id: pid,
            minimized,
            frame,
        });
        1
    }

    unsafe extern "system" fn enum_monitor_cb(
        h_monitor: isize,
        _hdc: isize,
        _rect: *mut Rect,
        l_param: isize,
    ) -> i32 {
        let out = unsafe { &mut *(l_param as *mut Vec<(bool, Rect)>) };
        let mut info = MonitorInfo {
            cb_size: std::mem::size_of::<MonitorInfo>() as u32,
            rc_monitor: Rect::default(),
            rc_work: Rect::default(),
            dw_flags: 0,
        };
        if unsafe { GetMonitorInfoW(h_monitor, &mut info) != 0 } {
            let w = info.rc_monitor.right - info.rc_monitor.left;
            let h = info.rc_monitor.bottom - info.rc_monitor.top;
            if w > 0 && h > 0 {
                let primary = (info.dw_flags & MONITORINFOF_PRIMARY) != 0;
                out.push((primary, info.rc_monitor));
            }
        }
        1
    }

    pub fn cursor_position() -> Option<(i32, i32)> {
        let mut point = Point::default();
        // SAFETY: gösterici çağrı boyunca yaşayan yerel yapıya bakar.
        (unsafe { GetCursorPos(&mut point) } != 0).then_some((point.x, point.y))
    }

    pub fn display_handle(x: i32, y: i32) -> Option<u64> {
        // SAFETY: nokta değerle geçer; sıfır bayrağı ekran dışında boş tutamaç döndürür.
        let monitor = unsafe { MonitorFromPoint(Point { x, y }, 0) };
        (monitor != 0).then_some(monitor as u64)
    }

    pub fn enumerate_windows() -> Vec<WindowEntry> {
        let mut out = Vec::new();
        unsafe {
            EnumWindows(enum_window_cb, (&raw mut out) as isize);
        }
        out
    }

    pub fn enumerate_screens() -> Vec<ScreenBounds> {
        let mut raw: Vec<(bool, Rect)> = Vec::new();
        unsafe {
            EnumDisplayMonitors(
                0,
                std::ptr::null(),
                enum_monitor_cb,
                (&raw mut raw) as isize,
            );
        }
        raw.sort_by_key(|(primary, _)| !*primary);
        raw.into_iter()
            .enumerate()
            .map(|(idx, (_, r))| ScreenBounds {
                index: idx as i32,
                x: r.left,
                y: r.top,
                width: r.right - r.left,
                height: r.bottom - r.top,
            })
            .collect()
    }

    pub fn capture_screen_bgra(region: RecorderRegion) -> Option<image::RgbaImage> {
        const SRCCOPY: u32 = 0x00CC_0020;

        #[repr(C)]
        struct BitmapInfoHeader {
            bi_size: u32,
            bi_width: i32,
            bi_height: i32,
            bi_planes: u16,
            bi_bit_count: u16,
            bi_compression: u32,
            bi_size_image: u32,
            bi_x_pels_per_meter: i32,
            bi_y_pels_per_meter: i32,
            bi_clr_used: u32,
            bi_clr_important: u32,
        }

        #[link(name = "user32")]
        unsafe extern "system" {
            fn GetDC(hwnd: isize) -> isize;
            fn ReleaseDC(hwnd: isize, hdc: isize) -> i32;
        }

        #[link(name = "gdi32")]
        unsafe extern "system" {
            fn CreateCompatibleDC(hdc: isize) -> isize;
            fn DeleteDC(hdc: isize) -> i32;
            fn CreateDIBSection(
                hdc: isize,
                pbmi: *const BitmapInfoHeader,
                usage: u32,
                ppv_bits: *mut *mut u8,
                h_section: isize,
                offset: u32,
            ) -> isize;
            fn SelectObject(hdc: isize, h: isize) -> isize;
            fn BitBlt(
                hdc: isize,
                x: i32,
                y: i32,
                cx: i32,
                cy: i32,
                hdc_src: isize,
                x1: i32,
                y1: i32,
                rop: u32,
            ) -> i32;
            fn DeleteObject(ho: isize) -> i32;
        }

        let w = region.width.max(1) as u32;
        let h = region.height.max(1) as u32;
        let screen = unsafe { GetDC(0) };
        if screen == 0 {
            return None;
        }
        let memory = unsafe { CreateCompatibleDC(screen) };
        let header = BitmapInfoHeader {
            bi_size: std::mem::size_of::<BitmapInfoHeader>() as u32,
            bi_width: region.width,
            bi_height: -region.height,
            bi_planes: 1,
            bi_bit_count: 32,
            bi_compression: 0,
            bi_size_image: 0,
            bi_x_pels_per_meter: 0,
            bi_y_pels_per_meter: 0,
            bi_clr_used: 0,
            bi_clr_important: 0,
        };
        let mut bits: *mut u8 = std::ptr::null_mut();
        let section =
            unsafe { CreateDIBSection(screen, &raw const header, 0, &raw mut bits, 0, 0) };
        let mut out = None;
        if memory != 0 && section != 0 && !bits.is_null() {
            let old = unsafe { SelectObject(memory, section) };
            let ok = unsafe {
                BitBlt(
                    memory,
                    0,
                    0,
                    region.width,
                    region.height,
                    screen,
                    region.x,
                    region.y,
                    SRCCOPY,
                )
            };
            unsafe {
                SelectObject(memory, old);
            }
            if ok != 0 {
                let len = (w as usize) * (h as usize) * 4;
                let mut buf = vec![0u8; len];
                unsafe {
                    std::ptr::copy_nonoverlapping(bits, buf.as_mut_ptr(), len);
                }
                for px in buf.as_chunks_mut::<4>().0 {
                    px[3] = 255;
                }
                out = image::RgbaImage::from_raw(w, h, buf);
            }
        }
        unsafe {
            if section != 0 {
                DeleteObject(section);
            }
            if memory != 0 {
                DeleteDC(memory);
            }
            ReleaseDC(0, screen);
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pick_window_titles_filters_like_csharp() {
        let list = vec![
            WindowEntry {
                title: "  Notepad  ".into(),
                visible: true,
                cloaked: false,
                tool_window: false,
                process_id: 100,
                minimized: false,
                frame: None,
            },
            WindowEntry {
                title: "Own".into(),
                visible: true,
                cloaked: false,
                tool_window: false,
                process_id: 42,
                minimized: false,
                frame: None,
            },
            WindowEntry {
                title: "Cloaked".into(),
                visible: true,
                cloaked: true,
                tool_window: false,
                process_id: 101,
                minimized: false,
                frame: None,
            },
            WindowEntry {
                title: "Tool".into(),
                visible: true,
                cloaked: false,
                tool_window: true,
                process_id: 102,
                minimized: false,
                frame: None,
            },
            WindowEntry {
                title: "Minimized".into(),
                visible: true,
                cloaked: false,
                tool_window: false,
                process_id: 103,
                minimized: true,
                frame: None,
            },
            WindowEntry {
                title: "Notepad".into(),
                visible: true,
                cloaked: false,
                tool_window: false,
                process_id: 104,
                minimized: false,
                frame: None,
            },
        ];
        assert_eq!(pick_window_titles(&list, 42), vec!["Notepad".to_string()]);
    }

    #[test]
    fn region_stays_on_its_screen_with_even_sides() {
        let screen = ScreenBounds {
            index: 1,
            x: -1920,
            y: 100,
            width: 1920,
            height: 1080,
        };
        let r = region_within(screen, (-100, 1300), (-701, 301));
        assert_eq!((r.x, r.y, r.width, r.height), (-701, 301, 600, 878));
        let edge = region_within(screen, (-3, 1175), (50, 2000));
        assert_eq!(
            (edge.x, edge.y, edge.width, edge.height),
            (-16, 1164, 16, 16)
        );
    }

    #[test]
    fn magnifier_placement_matches_csharp() {
        let screen = RecorderRegion {
            x: 0,
            y: 0,
            width: 1920,
            height: 1080,
        };
        let src = magnifier_source_rect((100, 100), 200, 2.0, screen);
        assert_eq!(
            src,
            RecorderRegion {
                x: 50,
                y: 50,
                width: 100,
                height: 100
            }
        );
        let pos = magnifier_window_pos(src, 200, 16, screen);
        assert_eq!(pos, (166, 166));
        let edge_src = magnifier_source_rect((1900, 1060), 200, 2.0, screen);
        let edge_pos = magnifier_window_pos(edge_src, 200, 16, screen);
        assert!(edge_pos.0 < edge_src.x && edge_pos.1 < edge_src.y);
    }

    #[test]
    fn screens_and_windows_non_empty_on_interactive_desktop() {
        if std::env::var_os("CI").is_some() {
            eprintln!("SKIPPED: CI ortaminda ekran/pencere listesi atlandi");
            return;
        }
        #[cfg(windows)]
        {
            let screens = enumerate_screens();
            assert!(!screens.is_empty(), "en az bir ekran bekleniyor");
            assert!(screens[0].width > 0 && screens[0].height > 0);
            let windows = enumerate_window_titles();
            assert!(
                !windows.is_empty(),
                "etkilesimli masaustunde en az bir pencere bekleniyor"
            );
        }
    }
}
