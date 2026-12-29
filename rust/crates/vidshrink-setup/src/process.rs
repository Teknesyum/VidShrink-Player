use std::ffi::OsString;
use std::io;
use std::os::windows::ffi::OsStringExt;
use std::time::Duration;

use vidshrink_core::setup::identity::{APP, LAUNCHER, legacy};
use vidshrink_core::setup::paths::{same_text, starts_with};
use windows_sys::Win32::Foundation::{CloseHandle, HANDLE, INVALID_HANDLE_VALUE, WAIT_OBJECT_0};
use windows_sys::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS,
};
use windows_sys::Win32::System::Threading::{
    OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SYNCHRONIZE, PROCESS_TERMINATE,
    QueryFullProcessImageNameW, TerminateProcess, WaitForSingleObject,
};

use crate::host::Holder;

const NAMES: [&str; 4] = [APP, LAUNCHER, legacy::APP, legacy::LAUNCHER];
const PATH_CHARS: usize = 32768;

struct Handle(HANDLE);

impl Drop for Handle {
    fn drop(&mut self) {
        // SAFETY: tutamaç bu yapınındır ve bir kez kapatılır.
        unsafe { CloseHandle(self.0) };
    }
}

struct Process {
    handle: Handle,
    name: String,
    id: u32,
}

impl Holder for Process {
    fn name(&self) -> &str {
        &self.name
    }

    fn id(&self) -> u32 {
        self.id
    }

    fn kill(&self) -> io::Result<()> {
        // SAFETY: tutamaç PROCESS_TERMINATE hakkıyla açıldı ve canlıdır.
        if unsafe { TerminateProcess(self.handle.0, 1) } == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(())
    }

    fn wait(&self, wait: Duration) -> bool {
        let wait = u32::try_from(wait.as_millis()).unwrap_or(u32::MAX - 1);
        // SAFETY: tutamaç SYNCHRONIZE hakkıyla açıldı ve canlıdır.
        unsafe { WaitForSingleObject(self.handle.0, wait) == WAIT_OBJECT_0 }
    }
}

fn each(mut visit: impl FnMut(&str, u32)) {
    // SAFETY: çağrı işaretçi almaz.
    let snapshot = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) };
    if snapshot == INVALID_HANDLE_VALUE {
        return;
    }
    let snapshot = Handle(snapshot);
    // SAFETY: yapı sıfırdan geçerlidir.
    let mut entry: PROCESSENTRY32W = unsafe { std::mem::zeroed() };
    entry.dwSize = size_of::<PROCESSENTRY32W>() as u32;
    // SAFETY: yapının boyu verildi, görüntü tutamacı canlıdır.
    let mut more = unsafe { Process32FirstW(snapshot.0, &mut entry) } != 0;
    while more {
        let name = entry.szExeFile.split(|&c| c == 0).next().unwrap_or(&[]);
        visit(&String::from_utf16_lossy(name), entry.th32ProcessID);
        // SAFETY: yukarıdakiyle aynı.
        more = unsafe { Process32NextW(snapshot.0, &mut entry) } != 0;
    }
}

pub fn running(names: &[&str]) -> bool {
    let mut found = false;
    each(|name, _| found |= names.iter().any(|n| same_text(n, name)));
    found
}

pub fn holders(root: &str) -> Vec<Box<dyn Holder>> {
    let inside = format!("{}\\", root.trim_end_matches('\\'));
    let mut found: Vec<Box<dyn Holder>> = Vec::new();
    each(|name, id| {
        if NAMES.iter().any(|n| same_text(n, name))
            && let Some(handle) = open(id)
            && image(&handle).is_some_and(|image| starts_with(&image, &inside))
        {
            found.push(Box::new(Process {
                handle,
                name: name[..name.len() - ".exe".len()].to_owned(),
                id,
            }));
        }
    });
    found
}

fn open(id: u32) -> Option<Handle> {
    let access = PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SYNCHRONIZE | PROCESS_TERMINATE;
    // SAFETY: çağrı işaretçi almaz; dönen tutamaç Drop'ta kapanır.
    let handle = unsafe { OpenProcess(access, 0, id) };
    (!handle.is_null()).then_some(Handle(handle))
}

fn image(process: &Handle) -> Option<String> {
    let mut buffer = vec![0u16; PATH_CHARS];
    let mut length = buffer.len() as u32;
    // SAFETY: tampon bildirilen boydadır, tutamaç canlıdır.
    let found =
        unsafe { QueryFullProcessImageNameW(process.0, 0, buffer.as_mut_ptr(), &mut length) };
    (found != 0).then(|| {
        OsString::from_wide(&buffer[..length as usize])
            .to_string_lossy()
            .into_owned()
    })
}
