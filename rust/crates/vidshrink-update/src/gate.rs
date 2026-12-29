use std::ffi::OsString;
use std::io;
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::path::{Path, PathBuf, absolute};
use std::time::{Duration, Instant};

use windows_sys::Win32::Foundation::{CloseHandle, HANDLE, INVALID_HANDLE_VALUE};
use windows_sys::Win32::Storage::FileSystem::GetLongPathNameW;
use windows_sys::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS,
};
use windows_sys::Win32::System::Threading::{
    OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SYNCHRONIZE,
    QueryFullProcessImageNameW, WaitForSingleObject,
};

use crate::hashing::hash_bytes;
use crate::launch::APP_EXECUTABLE;
use crate::mutex::{NamedMutex, milliseconds};

const GATE_PREFIX: &str = r"Local\Teknesyum.VidShrink.UygulamaKlasoru.";
const SLOT_PREFIX: &str = r"Local\Teknesyum.VidShrink.KurulumBekleyeni.";
const PATH_CHARS: usize = 32_768;

#[derive(Debug)]
pub struct FolderGate(#[expect(dead_code)] NamedMutex);

impl FolderGate {
    pub fn take(app: &Path, wait: Duration) -> io::Result<Option<Self>> {
        let name = format!("{GATE_PREFIX}{}", folder_key(app)?);
        Ok(NamedMutex::take(&name, wait)?.map(Self))
    }

    pub fn is_held(app: &Path) -> io::Result<bool> {
        Ok(Self::take(app, Duration::ZERO)?.is_none())
    }

    pub fn take_vacant(app: &Path, wait: Duration) -> io::Result<Option<Self>> {
        let deadline = Instant::now() + wait;
        loop {
            let left = deadline.saturating_duration_since(Instant::now());
            let Some(gate) = Self::take(app, left)? else {
                return Ok(None);
            };
            let running = running_from(app)?;
            if running.is_empty() {
                return Ok(Some(gate));
            }
            drop(gate);
            for process in running {
                process.wait(deadline.saturating_duration_since(Instant::now()));
            }
            if Instant::now() >= deadline {
                return Ok(None);
            }
        }
    }
}

#[derive(Debug)]
pub(crate) struct InstallSlot(#[expect(dead_code)] NamedMutex);

impl InstallSlot {
    pub fn take(app: &Path, wait: Duration) -> io::Result<Option<Self>> {
        let name = format!("{SLOT_PREFIX}{}", folder_key(app)?);
        Ok(NamedMutex::take(&name, wait)?.map(Self))
    }
}

pub fn wait_for_exit(process_id: u32, wait: Duration) {
    if let Some(process) = Process::open(process_id, PROCESS_SYNCHRONIZE) {
        process.wait(wait);
    }
}

#[derive(Debug)]
struct Process(HANDLE);

impl Process {
    fn open(process_id: u32, access: u32) -> Option<Self> {
        // SAFETY: çağrı işaretçi almaz; dönen tutamaç Drop'ta kapanır.
        let handle = unsafe { OpenProcess(access, 0, process_id) };
        (!handle.is_null()).then_some(Self(handle))
    }

    fn wait(&self, wait: Duration) {
        // SAFETY: tutamaç SYNCHRONIZE hakkıyla açıldı ve canlıdır.
        unsafe { WaitForSingleObject(self.0, milliseconds(wait)) };
    }

    fn image(&self) -> Option<PathBuf> {
        let mut buffer = vec![0u16; PATH_CHARS];
        let mut length = buffer.len() as u32;
        // SAFETY: tampon bildirilen boydadır, tutamaç canlıdır.
        let found =
            unsafe { QueryFullProcessImageNameW(self.0, 0, buffer.as_mut_ptr(), &mut length) };
        (found != 0).then(|| OsString::from_wide(&buffer[..length as usize]).into())
    }
}

impl Drop for Process {
    fn drop(&mut self) {
        // SAFETY: tutamaç bu yapınındır ve bir kez kapatılır.
        unsafe { CloseHandle(self.0) };
    }
}

fn running_from(app: &Path) -> io::Result<Vec<Process>> {
    let folder = folder_text(app)?;
    // SAFETY: çağrı işaretçi almaz.
    let snapshot = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) };
    if snapshot == INVALID_HANDLE_VALUE {
        return Err(io::Error::last_os_error());
    }
    let snapshot = Process(snapshot);
    // SAFETY: yapı sıfırdan geçerlidir.
    let mut entry: PROCESSENTRY32W = unsafe { std::mem::zeroed() };
    entry.dwSize = size_of::<PROCESSENTRY32W>() as u32;
    let mut found = Vec::new();
    // SAFETY: yapının boyu verildi, görüntü tutamacı canlıdır.
    let mut more = unsafe { Process32FirstW(snapshot.0, &mut entry) } != 0;
    while more {
        let name = entry.szExeFile.split(|&c| c == 0).next().unwrap_or(&[]);
        if entry.th32ProcessID != std::process::id()
            && String::from_utf16_lossy(name).eq_ignore_ascii_case(APP_EXECUTABLE)
            && let Some(process) = Process::open(
                entry.th32ProcessID,
                PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SYNCHRONIZE,
            )
            && let Some(image) = process.image()
            && let Some(parent) = image.parent()
            && folder_text(parent).is_ok_and(|parent| parent == folder)
        {
            found.push(process);
        }
        // SAFETY: yukarıdakiyle aynı.
        more = unsafe { Process32NextW(snapshot.0, &mut entry) } != 0;
    }
    Ok(found)
}

fn folder_key(app: &Path) -> io::Result<String> {
    Ok(hash_bytes(folder_text(app)?.as_bytes())[..16].to_ascii_uppercase())
}

fn folder_text(folder: &Path) -> io::Result<String> {
    let full = long_path(absolute(folder)?);
    Ok(full
        .to_string_lossy()
        .trim_end_matches(['\\', '/'])
        .chars()
        .map(upper)
        .collect())
}

fn long_path(path: PathBuf) -> PathBuf {
    if !path.as_os_str().encode_wide().any(|c| c == u16::from(b'~')) {
        return path;
    }
    let short: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
    let mut buffer = vec![0u16; PATH_CHARS];
    // SAFETY: yol sıfırla biter, tampon bildirilen boydadır.
    let length = unsafe {
        GetLongPathNameW(short.as_ptr(), buffer.as_mut_ptr(), buffer.len() as u32) as usize
    };
    match buffer.get(..length) {
        Some(long) if length > 0 => OsString::from_wide(long).into(),
        _ => path,
    }
}

fn upper(letter: char) -> char {
    let shifted = |by: u32| char::from_u32(letter as u32 + by).unwrap_or(letter);
    match letter {
        'ı' => letter,
        '\u{1F80}'..='\u{1F87}' | '\u{1F90}'..='\u{1F97}' | '\u{1FA0}'..='\u{1FA7}' => shifted(8),
        '\u{1FB3}' | '\u{1FC3}' | '\u{1FF3}' => shifted(9),
        _ => {
            let mut upper = letter.to_uppercase();
            match (upper.next(), upper.next()) {
                (Some(single), None) => single,
                _ => letter,
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kapinin_adi_csharp_ile_ayni() {
        for (yol, ad) in [
            (r"C:\Kurulu\VidShrink Player\app", "C5347309998E4531"),
            (r"C:\Users\Işıl ıİiß\VidShrink\app\", "94B6B4898CF2140D"),
            (r"D:\Straße\ǆ\ᾳ\app", "297389EA830744E9"),
        ] {
            assert_eq!(folder_key(Path::new(yol)).unwrap(), ad, "{yol}");
        }
    }

    #[test]
    fn kapi_tek_kisiliktir_ve_birakilinca_acilir() {
        let app = std::env::temp_dir().join("vidshrink-kapi-tek");
        let baska = |app: PathBuf| {
            std::thread::spawn(move || FolderGate::is_held(&app).unwrap())
                .join()
                .unwrap()
        };
        let kapi = FolderGate::take(&app, Duration::ZERO).unwrap();
        assert!(kapi.is_some());
        assert!(baska(app.clone()));
        drop(kapi);
        assert!(!baska(app));
    }

    #[test]
    fn sahibi_olen_kapi_alinabilir() {
        let app = std::env::temp_dir().join("vidshrink-kapi-olen");
        let yol = app.clone();
        std::thread::spawn(move || std::mem::forget(FolderGate::take(&yol, Duration::ZERO)))
            .join()
            .unwrap();
        assert!(FolderGate::take(&app, Duration::ZERO).unwrap().is_some());
    }
}
