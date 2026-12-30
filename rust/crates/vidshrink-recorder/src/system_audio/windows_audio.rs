use std::io;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::sync::atomic::{AtomicBool, AtomicI64, AtomicU8, AtomicU64, Ordering};
use std::sync::{Arc, mpsc};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant, SystemTime};

use windows::Win32::{
    Foundation::{
        ERROR_NO_DATA, ERROR_PIPE_BUSY, ERROR_PIPE_CONNECTED, ERROR_PIPE_LISTENING, HANDLE, HLOCAL,
        LocalFree,
    },
    Security::{
        Authorization::ConvertStringSecurityDescriptorToSecurityDescriptorW, PSECURITY_DESCRIPTOR,
        SECURITY_ATTRIBUTES,
    },
    Storage::FileSystem::{FILE_FLAG_FIRST_PIPE_INSTANCE, PIPE_ACCESS_OUTBOUND, WriteFile},
    System::Pipes::{ConnectNamedPipe, CreateNamedPipeW, PIPE_NOWAIT, PIPE_REJECT_REMOTE_CLIENTS},
};
use windows::core::{HRESULT, PCWSTR, w};

use super::timeline_step;
use crate::audio::{LOOPBACK_PIPE, LOOPBACK_SAMPLE_RATE};

mod endpoint;
mod process;
use endpoint::Apartment;

const FRAME_BYTES: usize = 4;
const TICK: Duration = Duration::from_millis(10);
static SERIAL: AtomicU64 = AtomicU64::new(0);

pub(super) struct Worker {
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl Worker {
    pub(super) fn start(
        state: Arc<AtomicU8>,
        anchor: Arc<AtomicI64>,
        app: Option<String>,
    ) -> io::Result<(String, Self)> {
        let id = SERIAL.fetch_add(1, Ordering::Relaxed);
        let path = format!("{LOOPBACK_PIPE}-{}-{id}", std::process::id());
        let name = path.clone();
        let stop = Arc::new(AtomicBool::new(false));
        let flag = stop.clone();
        let (send, receive) = mpsc::sync_channel(1);
        let thread = thread::Builder::new()
            .name("vidshrink-wasapi".into())
            .spawn(move || match Pipe::new(&name) {
                Ok(pipe) => {
                    if send.send(Ok(())).is_ok() {
                        let _ = pump(&pipe, &flag, &state, &anchor, app.as_deref());
                        state.store(0, Ordering::Relaxed);
                    }
                }
                Err(e) => {
                    let _ = send.send(Err(e));
                }
            })?;
        let worker = Self {
            stop,
            thread: Some(thread),
        };
        receive.recv_timeout(Duration::from_secs(2)).map_err(|_| {
            io::Error::new(io::ErrorKind::TimedOut, "could not open the loopback pipe")
        })??;
        Ok((path, worker))
    }
}

impl Drop for Worker {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        let Some(thread) = self.thread.take() else {
            return;
        };
        let limit = Instant::now() + Duration::from_millis(200);
        while !thread.is_finished() && Instant::now() < limit {
            thread::sleep(TICK);
        }
        if thread.is_finished() {
            let _ = thread.join();
        }
    }
}

struct Pipe(OwnedHandle);

impl Pipe {
    fn new(path: &str) -> io::Result<Self> {
        let name: Vec<u16> = path.encode_utf16().chain([0]).collect();
        let mut descriptor = PSECURITY_DESCRIPTOR::default();
        // SAFETY: UTF-16 ad ve güvenlik öznitelikleri çağrı sonuna kadar yaşar. Handle sahipliği bir kez alınır.
        unsafe {
            ConvertStringSecurityDescriptorToSecurityDescriptorW(
                w!("D:P(A;;GA;;;OW)"),
                1,
                &mut descriptor,
                None,
            )
            .map_err(io::Error::other)?;
            let attributes = SECURITY_ATTRIBUTES {
                nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
                lpSecurityDescriptor: descriptor.0,
                bInheritHandle: false.into(),
            };
            let pipe = CreateNamedPipeW(
                PCWSTR(name.as_ptr()),
                PIPE_ACCESS_OUTBOUND | FILE_FLAG_FIRST_PIPE_INSTANCE,
                PIPE_NOWAIT | PIPE_REJECT_REMOTE_CLIENTS,
                1,
                65_536,
                0,
                0,
                Some(&attributes),
            );
            let error = pipe.is_invalid().then(io::Error::last_os_error);
            LocalFree(Some(HLOCAL(descriptor.0)));
            match error {
                Some(error) => Err(error),
                None => Ok(Self(OwnedHandle::from_raw_handle(pipe.0))),
            }
        }
    }

    fn handle(&self) -> HANDLE {
        HANDLE(self.0.as_raw_handle())
    }

    fn connected(&self) -> io::Result<bool> {
        // SAFETY: Boru handle’ı self tarafından tutulur. PIPE_NOWAIT kipinde OVERLAPPED gerekmez.
        let result = unsafe { ConnectNamedPipe(self.handle(), None) };
        match result {
            Ok(()) => Ok(true),
            Err(error) if error.code() == HRESULT::from_win32(ERROR_PIPE_CONNECTED.0) => Ok(true),
            Err(error) if error.code() == HRESULT::from_win32(ERROR_PIPE_LISTENING.0) => Ok(false),
            Err(error) => Err(io::Error::other(error)),
        }
    }

    fn write(&self, data: &[u8]) -> io::Result<usize> {
        let mut wrote = 0;
        // SAFETY: Handle ve dilim geçerlidir. Eşzamanlı çağrı dilimi veya yazım sayacı işaretçisini saklamaz.
        let result = unsafe { WriteFile(self.handle(), Some(data), Some(&mut wrote), None) };
        match result {
            Ok(()) => Ok(wrote as usize),
            Err(error) if error.code() == HRESULT::from_win32(ERROR_PIPE_BUSY.0) => Ok(0),
            Err(error) if error.code() == HRESULT::from_win32(ERROR_NO_DATA.0) => {
                Err(io::ErrorKind::BrokenPipe.into())
            }
            Err(error) => Err(io::Error::other(error)),
        }
    }
}

fn clock_frames(connected: Instant, unix: i64, anchor: &AtomicI64) -> u64 {
    let start = anchor.load(Ordering::Relaxed);
    let lead = unix.saturating_sub(start);
    let lead = if (1..=3_000_000).contains(&lead) {
        lead as u128
    } else {
        0
    };
    let micros = connected.elapsed().as_micros() + lead;
    (micros * LOOPBACK_SAMPLE_RATE as u128 / 1_000_000).min(u64::MAX as u128) as u64
}

fn pump(
    pipe: &Pipe,
    stop: &AtomicBool,
    state: &AtomicU8,
    anchor: &AtomicI64,
    app: Option<&str>,
) -> io::Result<()> {
    let apartment = Apartment::open().ok();
    let mut endpoint = apartment.as_ref().and_then(|com| com.endpoint(app).ok());
    let mut first = endpoint.as_ref().map(|endpoint| endpoint.id.clone());
    state.store(u8::from(endpoint.is_some()), Ordering::Relaxed);
    while !stop.load(Ordering::Acquire) {
        if pipe.connected()? {
            break;
        }
        thread::sleep(TICK);
    }
    let mut samples = Vec::new();
    if let Some(open) = &endpoint
        && open.read(&mut samples).is_err()
    {
        endpoint = None;
        state.store(0, Ordering::Relaxed);
    }
    let connected = Instant::now();
    let unix = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .map_or(0, |time| time.as_micros().min(i64::MAX as u128) as i64);
    let mut checked = Instant::now();
    let mut pending = Vec::new();
    let mut offset = 0;
    let mut written = 0;
    while !stop.load(Ordering::Acquire) {
        if checked.elapsed() >= Duration::from_secs(1)
            && let Some(apartment) = &apartment
        {
            checked = Instant::now();
            if endpoint
                .as_ref()
                .is_none_or(|open| !apartment.is_current(app, &open.id))
            {
                endpoint = apartment.endpoint(app).ok();
                let status = endpoint.as_ref().map_or(0, |end| {
                    let initial = first.get_or_insert_with(|| end.id.clone());
                    if app.is_some() || *initial == end.id {
                        1
                    } else {
                        2
                    }
                });
                state.store(status, Ordering::Relaxed);
            }
        }
        if offset == pending.len() {
            samples.clear();
            if let Some(open) = &endpoint
                && open.read(&mut samples).is_err()
            {
                endpoint = None;
                state.store(0, Ordering::Relaxed);
            }
            let captured = samples.len() / FRAME_BYTES;
            let due = clock_frames(connected, unix, anchor);
            let (silence, skip) = timeline_step(due, written, captured);
            pending.clear();
            pending.resize(silence * FRAME_BYTES, 0);
            pending.extend_from_slice(&samples[skip * FRAME_BYTES..]);
            offset = 0;
            written = written.saturating_add((silence + captured - skip) as u64);
        }
        if offset < pending.len() {
            offset += pipe.write(&pending[offset..])?;
        }
        thread::sleep(TICK);
    }
    Ok(())
}

pub(crate) fn list_sessions() -> Vec<crate::app_audio::AppAudioSession> {
    endpoint::Apartment::open()
        .map(|apartment| apartment.sessions())
        .unwrap_or_default()
}
