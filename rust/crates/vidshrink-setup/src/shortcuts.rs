use std::path::Path;
use std::thread;

use vidshrink_core::setup::Texts;
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
    CoUninitialize, IPersistFile, STGM_READ,
};
use windows::Win32::UI::Shell::{IShellLinkW, ShellLink};
use windows::core::{HSTRING, Interface, Result as ComResult};

use crate::host::Shortcuts;
use crate::{Result, SetupError};

const PATH_CHARS: usize = 32768;

pub struct ShellShortcuts {
    pub texts: Texts,
}

impl Shortcuts for ShellShortcuts {
    fn write(&self, link: &Path, target: &Path, folder: &Path, icon: &Path) -> Result<()> {
        apartment(|| {
            // SAFETY: COM bu iş parçacığında açık; metinler çağrı boyunca canlıdır.
            unsafe {
                let shell: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
                shell.SetPath(&HSTRING::from(target))?;
                shell.SetWorkingDirectory(&HSTRING::from(folder))?;
                shell.SetIconLocation(&HSTRING::from(icon), 0)?;
                shell
                    .cast::<IPersistFile>()?
                    .Save(&HSTRING::from(link), true)
            }
        })
        .map_err(|e| SetupError::Message(self.texts.with("setup.shortcut.failed", &[&e.message()])))
    }

    fn target(&self, link: &Path) -> Option<String> {
        apartment(|| {
            // SAFETY: COM bu iş parçacığında açık; tampon bildirilen boydadır.
            unsafe {
                let shell: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
                shell
                    .cast::<IPersistFile>()?
                    .Load(&HSTRING::from(link), STGM_READ)?;
                let mut buffer = vec![0u16; PATH_CHARS];
                shell.GetPath(&mut buffer, std::ptr::null_mut(), 0)?;
                let end = buffer.iter().position(|&c| c == 0).unwrap_or(buffer.len());
                Ok(String::from_utf16_lossy(&buffer[..end]))
            }
        })
        .ok()
        .filter(|target| !target.is_empty())
    }
}

fn apartment<T: Send>(work: impl FnOnce() -> ComResult<T> + Send) -> ComResult<T> {
    thread::scope(|scope| {
        let worker = scope.spawn(|| {
            // SAFETY: iş parçacığı yenidir; başarılı açılış aşağıda kapatılır.
            unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }.ok()?;
            let result = work();
            // SAFETY: yukarıdaki başarılı CoInitializeEx'in karşılığıdır.
            unsafe { CoUninitialize() };
            result
        });
        match worker.join() {
            Ok(result) => result,
            Err(panic) => std::panic::resume_unwind(panic),
        }
    })
}
