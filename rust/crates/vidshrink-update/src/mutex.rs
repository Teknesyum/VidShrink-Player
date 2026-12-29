use std::io;
use std::ptr::null;
use std::time::Duration;

use windows_sys::Win32::Foundation::{
    CloseHandle, HANDLE, WAIT_ABANDONED, WAIT_OBJECT_0, WAIT_TIMEOUT,
};
use windows_sys::Win32::System::Threading::{
    CreateMutexW, INFINITE, ReleaseMutex, WaitForSingleObject,
};

#[derive(Debug)]
pub(crate) struct NamedMutex(HANDLE);

impl NamedMutex {
    pub fn take(name: &str, wait: Duration) -> io::Result<Option<Self>> {
        let name = wide(name);
        // SAFETY: ad sıfırla biter ve çağrı boyunca canlıdır.
        let handle = unsafe { CreateMutexW(null(), 0, name.as_ptr()) };
        if handle.is_null() {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: tutamaç yukarıda açıldı.
        let result = match unsafe { WaitForSingleObject(handle, milliseconds(wait)) } {
            WAIT_OBJECT_0 | WAIT_ABANDONED => return Ok(Some(Self(handle))),
            WAIT_TIMEOUT => Ok(None),
            _ => Err(io::Error::last_os_error()),
        };
        // SAFETY: tutamaç alınmadı, bir kez kapatılıyor.
        unsafe { CloseHandle(handle) };
        result
    }
}

impl Drop for NamedMutex {
    fn drop(&mut self) {
        // SAFETY: ham tutamaç yüzünden tür başka iş parçacığına geçemez; bırakan, alanın kendisidir.
        unsafe {
            ReleaseMutex(self.0);
            CloseHandle(self.0);
        }
    }
}

pub(crate) fn milliseconds(wait: Duration) -> u32 {
    u32::try_from(wait.as_millis()).map_or(INFINITE - 1, |ms| ms.min(INFINITE - 1))
}

pub(crate) fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}
