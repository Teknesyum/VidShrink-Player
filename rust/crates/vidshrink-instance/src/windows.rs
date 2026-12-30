use std::ffi::c_void;
use std::io;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::ptr::{null, null_mut};
use std::thread;
use std::time::{Duration, Instant};

use windows_sys::Win32::Foundation::{
    ERROR_ALREADY_EXISTS, ERROR_IO_PENDING, ERROR_PIPE_CONNECTED, GENERIC_READ, GENERIC_WRITE,
    GetLastError, HANDLE, INVALID_HANDLE_VALUE, LocalFree, WAIT_TIMEOUT,
};
use windows_sys::Win32::Security::Authorization::{
    ConvertSidToStringSidW, ConvertStringSecurityDescriptorToSecurityDescriptorW, GetSecurityInfo,
    SDDL_REVISION_1, SE_KERNEL_OBJECT,
};
use windows_sys::Win32::Security::{
    EqualSid, GetTokenInformation, OWNER_SECURITY_INFORMATION, SECURITY_ATTRIBUTES, TOKEN_QUERY,
    TOKEN_USER, TokenUser,
};
use windows_sys::Win32::Storage::FileSystem::{
    CreateFileW, FILE_FLAG_OVERLAPPED, FlushFileBuffers, OPEN_EXISTING, PIPE_ACCESS_DUPLEX,
    ReadFile, SECURITY_IDENTIFICATION, SECURITY_SQOS_PRESENT, WriteFile,
};
use windows_sys::Win32::System::IO::{
    CancelIoEx, GetOverlappedResult, GetOverlappedResultEx, OVERLAPPED,
};
use windows_sys::Win32::System::Pipes::{
    ConnectNamedPipe, CreateNamedPipeW, PIPE_REJECT_REMOTE_CLIENTS, PIPE_TYPE_BYTE,
    PIPE_UNLIMITED_INSTANCES,
};
use windows_sys::Win32::System::Threading::{
    CreateEventW, CreateMutexW, GetCurrentProcess, INFINITE, OpenProcessToken,
};

use crate::MAX_LINE;

const BUFFER: u32 = 4096;

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

fn path(name: &str) -> Vec<u16> {
    wide(&format!(r"\\.\pipe\{name}"))
}

fn owned(handle: HANDLE) -> io::Result<OwnedHandle> {
    if handle.is_null() || handle == INVALID_HANDLE_VALUE {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: tutamaç yeni açıldı, başka sahibi yok.
    Ok(unsafe { OwnedHandle::from_raw_handle(handle) })
}

fn checked(result: i32) -> io::Result<()> {
    if result == 0 {
        Err(io::Error::last_os_error())
    } else {
        Ok(())
    }
}

struct User(Vec<u64>);

impl User {
    fn current() -> io::Result<Self> {
        let mut token = null_mut();
        // SAFETY: sözde süreç tutamacı hep geçerlidir, çıktı yerel değişkendir.
        checked(unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) })?;
        let token = owned(token)?;
        let mut buffer = vec![0u64; 32];
        let mut length = 0;
        // SAFETY: tampon 8 baytlık hizada ve bildirilen boyuttadır.
        checked(unsafe {
            GetTokenInformation(
                token.as_raw_handle(),
                TokenUser,
                buffer.as_mut_ptr().cast(),
                size_of_val(buffer.as_slice()) as u32,
                &mut length,
            )
        })?;
        Ok(Self(buffer))
    }

    fn sid(&self) -> *mut c_void {
        // SAFETY: tamponu TokenUser sorgusu doldurdu.
        unsafe { (*self.0.as_ptr().cast::<TOKEN_USER>()).User.Sid }
    }
}

struct Local(*mut c_void);

impl Drop for Local {
    fn drop(&mut self) {
        // SAFETY: bellek LocalAlloc ile ayrıldı, bir kez bırakılıyor.
        unsafe { LocalFree(self.0) };
    }
}

fn only_current_user() -> io::Result<Local> {
    let user = User::current()?;
    let mut text = null_mut();
    // SAFETY: SID, user yaşadıkça geçerlidir.
    checked(unsafe { ConvertSidToStringSidW(user.sid(), &mut text) })?;
    let text = Local(text.cast());
    let start: *const u16 = text.0.cast();
    // SAFETY: metin sıfırla biter; uzunluk sıfıra kadar sayılır.
    let sid = unsafe {
        let length = (0..).take_while(|i| *start.add(*i) != 0).count();
        String::from_utf16_lossy(std::slice::from_raw_parts(start, length))
    };
    let rule = wide(&format!("O:{sid}D:P(A;;GA;;;{sid})"));
    let mut descriptor = null_mut();
    // SAFETY: kural sıfırla biter, çıktı yerel değişkendir.
    checked(unsafe {
        ConvertStringSecurityDescriptorToSecurityDescriptorW(
            rule.as_ptr(),
            SDDL_REVISION_1,
            &mut descriptor,
            null_mut(),
        )
    })?;
    Ok(Local(descriptor))
}

#[derive(Debug)]
pub struct Lock(#[allow(dead_code)] OwnedHandle);

impl Lock {
    pub fn take(channel: &str) -> Option<Self> {
        let name = wide(&format!("VidShrinkTekOrnekKilidi-{channel}"));
        // SAFETY: ad sıfırla biter; son hata çağrının hemen ardından okunur.
        let (handle, error) = unsafe { (CreateMutexW(null(), 0, name.as_ptr()), GetLastError()) };
        let handle = owned(handle).ok()?;
        (error != ERROR_ALREADY_EXISTS).then_some(Self(handle))
    }
}

#[derive(Debug)]
pub struct Server(OwnedHandle);

impl Server {
    pub fn open(name: &str) -> io::Result<Self> {
        let descriptor = only_current_user()?;
        let attributes = SECURITY_ATTRIBUTES {
            nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
            lpSecurityDescriptor: descriptor.0,
            bInheritHandle: 0,
        };
        // SAFETY: ad sıfırla biter, güvenlik tanımı çağrı boyunca canlıdır.
        owned(unsafe {
            CreateNamedPipeW(
                path(name).as_ptr(),
                PIPE_ACCESS_DUPLEX | FILE_FLAG_OVERLAPPED,
                PIPE_TYPE_BYTE | PIPE_REJECT_REMOTE_CLIENTS,
                PIPE_UNLIMITED_INSTANCES,
                BUFFER,
                BUFFER,
                0,
                &attributes,
            )
        })
        .map(Self)
    }

    pub fn accept(self, name: &str) -> io::Result<(Stream, Option<Self>)> {
        let connected = overlapped(&self.0, None, |handle, state| {
            // SAFETY: tutamaç ve durum overlapped içinde canlı tutulur.
            unsafe { ConnectNamedPipe(handle, state) }
        });
        match connected {
            Err(e) if e.raw_os_error() != Some(ERROR_PIPE_CONNECTED as i32) => Err(e),
            _ => Ok((Stream(self.0), Self::open(name).ok())),
        }
    }
}

#[derive(Debug)]
pub struct Stream(OwnedHandle);

impl Stream {
    pub fn connect(name: &str, deadline: Instant) -> io::Result<Self> {
        let path = path(name);
        loop {
            // SAFETY: ad sıfırla biter ve çağrı boyunca canlıdır.
            let opened = owned(unsafe {
                CreateFileW(
                    path.as_ptr(),
                    GENERIC_READ | GENERIC_WRITE,
                    0,
                    null(),
                    OPEN_EXISTING,
                    FILE_FLAG_OVERLAPPED | SECURITY_SQOS_PRESENT | SECURITY_IDENTIFICATION,
                    null_mut(),
                )
            });
            match opened {
                Ok(handle) if belongs_to_current_user(&handle)? => return Ok(Self(handle)),
                Ok(_) => return Err(io::ErrorKind::PermissionDenied.into()),
                Err(e) if Instant::now() >= deadline => return Err(e),
                Err(_) => thread::sleep(Duration::from_millis(10)),
            }
        }
    }

    pub fn read_line(&mut self, deadline: Instant) -> io::Result<String> {
        let mut line = Vec::new();
        let mut buffer = [0u8; BUFFER as usize];
        while !line.contains(&b'\n') && line.len() < MAX_LINE {
            let read = overlapped(&self.0, Some(deadline), |handle, state| {
                // SAFETY: tampon ve durum işlem bitene kadar canlıdır.
                unsafe { ReadFile(handle, buffer.as_mut_ptr(), BUFFER, null_mut(), state) }
            })?;
            if read == 0 {
                break;
            }
            line.extend_from_slice(&buffer[..read as usize]);
        }
        crate::line_text(line)
    }

    pub fn write_line(&mut self, line: &str, deadline: Instant) -> io::Result<()> {
        let bytes = format!("{line}\n").into_bytes();
        let mut rest = bytes.as_slice();
        while !rest.is_empty() {
            let length = u32::try_from(rest.len()).unwrap_or(u32::MAX);
            let written = overlapped(&self.0, Some(deadline), |handle, state| {
                // SAFETY: dilim ve durum işlem bitene kadar canlıdır.
                unsafe { WriteFile(handle, rest.as_ptr(), length, null_mut(), state) }
            })?;
            rest = &rest[written as usize..];
        }
        Ok(())
    }

    pub fn finish(self) {
        // SAFETY: tutamaç self ile canlıdır.
        unsafe { FlushFileBuffers(self.0.as_raw_handle()) };
    }
}

fn belongs_to_current_user(handle: &OwnedHandle) -> io::Result<bool> {
    let user = User::current()?;
    let mut owner = null_mut();
    let mut descriptor = null_mut();
    // SAFETY: tutamaç canlı, çıktılar yerel değişkendir.
    let error = unsafe {
        GetSecurityInfo(
            handle.as_raw_handle(),
            SE_KERNEL_OBJECT,
            OWNER_SECURITY_INFORMATION,
            &mut owner,
            null_mut(),
            null_mut(),
            null_mut(),
            &mut descriptor,
        )
    };
    if error != 0 {
        return Err(io::Error::from_raw_os_error(error as i32));
    }
    let _descriptor = Local(descriptor);
    // SAFETY: iki SID de bu işlev bitene kadar canlıdır.
    Ok(unsafe { EqualSid(owner, user.sid()) } != 0)
}

fn overlapped(
    handle: &OwnedHandle,
    deadline: Option<Instant>,
    start: impl FnOnce(HANDLE, *mut OVERLAPPED) -> i32,
) -> io::Result<u32> {
    // SAFETY: adsız olay, varsayılan güvenlikle açılır.
    let event = owned(unsafe { CreateEventW(null(), 1, 0, null()) })?;
    let mut state = OVERLAPPED {
        hEvent: event.as_raw_handle(),
        ..Default::default()
    };
    let handle = handle.as_raw_handle();
    if start(handle, &mut state) == 0 {
        let error = io::Error::last_os_error();
        if error.raw_os_error() != Some(ERROR_IO_PENDING as i32) {
            return Err(error);
        }
    }
    let wait = deadline.map_or(INFINITE, |d| {
        let left = d.saturating_duration_since(Instant::now()).as_millis();
        u32::try_from(left).unwrap_or(INFINITE - 1)
    });
    let mut moved = 0;
    // SAFETY: durum ve tutamaç bu işlev bitene kadar canlıdır.
    let waited = checked(unsafe { GetOverlappedResultEx(handle, &state, &mut moved, wait, 0) });
    if let Err(error) = waited {
        // SAFETY: durum yığından düşmeden işlem iptal edilip bitmesi beklenir.
        unsafe {
            CancelIoEx(handle, &state);
            GetOverlappedResult(handle, &state, &mut moved, 1);
        }
        return Err(error);
    }
    Ok(moved)
}

pub fn is_timeout(error: &io::Error) -> bool {
    error.kind() == io::ErrorKind::TimedOut || error.raw_os_error() == Some(WAIT_TIMEOUT as i32)
}
