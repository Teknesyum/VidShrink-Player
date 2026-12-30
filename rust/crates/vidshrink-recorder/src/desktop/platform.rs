use std::io;

use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::{
    FindWindowExW, FindWindowW, IsWindowVisible, SMTO_ABORTIFHUNG, SendMessageTimeoutW,
    SetWindowDisplayAffinity, WDA_EXCLUDEFROMCAPTURE, WM_COMMAND,
};
use windows_core::w;

pub(super) fn exclude(hwnd: isize) -> io::Result<()> {
    if hwnd == 0 {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    // SAFETY: HWND Win32 pencere tanıtıcısı olarak iletilir. API pencerenin bu sürece ait olmasını doğrular.
    unsafe { SetWindowDisplayAffinity(HWND(hwnd as *mut _), WDA_EXCLUDEFROMCAPTURE) }
        .map_err(io::Error::other)
}

pub(super) struct Icons;

impl super::Icons for Icons {
    fn visible(&self) -> io::Result<bool> {
        let view = shell_view()?;
        // SAFETY: Sınıf adı statik UTF-16 dizisidir, Win32 geçersiz pencereyi reddeder.
        let list = unsafe { FindWindowExW(Some(view), None, w!("SysListView32"), None) }
            .map_err(io::Error::other)?;
        // SAFETY: Liste HWND değeri Win32'den alınmıştır ve bellek işaretçisi olarak kullanılmaz.
        Ok(unsafe { IsWindowVisible(list) }.as_bool())
    }

    fn toggle(&self) -> io::Result<()> {
        let view = shell_view()?;
        // SAFETY: Explorer'a yalnız sayısal komut gönderilir ve gecikme iki saniyeyle sınırlıdır.
        let result = unsafe {
            SendMessageTimeoutW(
                view,
                WM_COMMAND,
                WPARAM(0x7402),
                LPARAM(0),
                SMTO_ABORTIFHUNG,
                2000,
                None,
            )
        };
        if result.0 == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(())
    }
}

fn shell_view() -> io::Result<HWND> {
    // SAFETY: Aranan sınıf adları statik UTF-16 dizileridir, tanıtıcılar yalnız Win32'ye geri verilir.
    unsafe {
        if let Ok(progman) = FindWindowW(w!("Progman"), None)
            && let Ok(view) = FindWindowExW(Some(progman), None, w!("SHELLDLL_DefView"), None)
        {
            return Ok(view);
        }
        let mut after = None;
        while let Ok(worker) = FindWindowExW(None, after, w!("WorkerW"), None) {
            if let Ok(view) = FindWindowExW(Some(worker), None, w!("SHELLDLL_DefView"), None) {
                return Ok(view);
            }
            after = Some(worker);
        }
    }
    Err(io::ErrorKind::NotFound.into())
}

#[cfg(test)]
#[test]
fn capture_affinity_round_trip() {
    use windows::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DestroyWindow, GetWindowDisplayAffinity, WINDOW_EX_STYLE, WS_OVERLAPPED,
    };

    if std::env::var("VIDSHRINK_RECORDER_DESKTOP").as_deref() != Ok("1")
        || !crate::desktop::capture_affinity_supported()
    {
        eprintln!(
            "SKIPPED: capture affinity requires an interactive Windows 10 build 19041 or later"
        );
        return;
    }
    // SAFETY: Ön tanımlı STATIC sınıfıyla bu iş parçacığına ait gizli, üst düzey bir test penceresi açılır.
    let hwnd = unsafe {
        CreateWindowExW(
            WINDOW_EX_STYLE(0),
            w!("STATIC"),
            w!(""),
            WS_OVERLAPPED,
            0,
            0,
            20,
            20,
            None,
            None,
            None,
            None,
        )
    }
    .unwrap();
    let result = crate::desktop::exclude_from_capture(hwnd.0 as isize);
    let mut affinity = 0;
    // SAFETY: HWND hâlâ açık ve çıktı değişkeni çağrı boyunca yazılabilir.
    let read = unsafe { GetWindowDisplayAffinity(hwnd, &mut affinity) };
    // SAFETY: Pencere bu iş parçacığında oluşturuldu ve burada yalnız bir kez kapatılır.
    unsafe { DestroyWindow(hwnd) }.unwrap();
    result.unwrap();
    read.unwrap();
    assert_eq!(affinity, WDA_EXCLUDEFROMCAPTURE.0);
}
