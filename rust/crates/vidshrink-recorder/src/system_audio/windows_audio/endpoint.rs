use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};

use windows::Win32::{
    Foundation::{E_FAIL, HANDLE},
    System::Threading::CreateEventW,
};
use windows::Win32::{
    Media::Audio::{
        AUDCLNT_BUFFERFLAGS_SILENT, AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM,
        AUDCLNT_STREAMFLAGS_EVENTCALLBACK, AUDCLNT_STREAMFLAGS_LOOPBACK,
        AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY, IAudioCaptureClient, IAudioClient, IMMDevice,
        IMMDeviceEnumerator, MMDeviceEnumerator, WAVEFORMATEX, eConsole, eRender,
    },
    System::Com::{
        CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree,
        CoUninitialize,
    },
};
use windows::core::{Error, PCWSTR, Result};

use super::FRAME_BYTES;
use crate::audio::{LOOPBACK_CHANNELS, LOOPBACK_SAMPLE_RATE};

pub(super) struct Apartment(IMMDeviceEnumerator, ComGuard);

struct ComGuard;

impl Drop for ComGuard {
    fn drop(&mut self) {
        // SAFETY: Başarılı CoInitializeEx bu iş parçacığında bir kez dengelenir.
        unsafe { CoUninitialize() };
    }
}

impl Apartment {
    pub(super) fn open() -> Result<Self> {
        // SAFETY: COM bu iş parçacığında başlatılır. Koruyucu COM nesnelerinden sonra bırakılır.
        unsafe {
            CoInitializeEx(None, COINIT_MULTITHREADED).ok()?;
            let guard = ComGuard;
            let enumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
            Ok(Self(enumerator, guard))
        }
    }

    pub(super) fn sessions(&self) -> Vec<crate::app_audio::AppAudioSession> {
        super::process::list_sessions(&self.0)
    }

    pub(super) fn is_current(&self, app: Option<&str>, open: &str) -> bool {
        if let Some(app) = app {
            return open
                .parse()
                .is_ok_and(|pid| super::process::is_running(app, pid));
        }
        // SAFETY: Numaralandırıcı başlatıldığı COM iş parçacığında kullanılır.
        unsafe { self.0.GetDefaultAudioEndpoint(eRender, eConsole) }
            .and_then(|device| id(&device))
            .is_ok_and(|current| current == open)
    }

    fn process_id(&self, app: &str) -> Result<u32> {
        super::process::resolve(&self.0, app).ok_or_else(|| Error::from_hresult(E_FAIL))
    }

    pub(super) fn endpoint(&self, app: Option<&str>) -> Result<Endpoint> {
        if let Some(app) = app {
            let pid = self.process_id(app)?;
            return Endpoint::start(pid.to_string(), super::process::activate(pid)?, true);
        }
        // SAFETY: Numaralandırıcı başlatıldığı COM iş parçacığında kullanılır.
        let device = unsafe { self.0.GetDefaultAudioEndpoint(eRender, eConsole)? };
        let id = id(&device)?;
        // SAFETY: Aygıt geçerli bir IMMDevice nesnesidir ve istenen arayüz IAudioClient türündedir.
        let client: IAudioClient = unsafe { device.Activate(CLSCTX_ALL, None)? };
        Endpoint::start(id, client, false)
    }
}

fn id(device: &IMMDevice) -> Result<String> {
    // SAFETY: GetId geçerli bir COM dizgesi döndürür. Kopyalandıktan sonra CoTaskMemFree ile bırakılır.
    unsafe {
        let pointer = device.GetId()?;
        let id = pointer.to_string();
        CoTaskMemFree(Some(pointer.0.cast()));
        id.map_err(windows::core::Error::from)
    }
}

pub(super) struct Endpoint {
    pub id: String,
    capture: IAudioCaptureClient,
    client: IAudioClient,
    _event: Option<OwnedHandle>,
}

impl Endpoint {
    fn start(id: String, client: IAudioClient, process: bool) -> Result<Self> {
        let mut flags = AUDCLNT_STREAMFLAGS_LOOPBACK
            | AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM
            | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY;
        let event = if process {
            flags |= AUDCLNT_STREAMFLAGS_EVENTCALLBACK;
            // SAFETY: Adı olmayan olayın güvenlik öznitelikleri varsayılandır ve dönen handle sahiplenilir.
            let handle = unsafe { CreateEventW(None, false, false, PCWSTR::null())? };
            // SAFETY: CreateEventW başarılı oldu ve handle henüz başka bir nesneye verilmedi.
            let owned = unsafe { OwnedHandle::from_raw_handle(handle.0) };
            Some(owned)
        } else {
            None
        };
        let format = WAVEFORMATEX {
            wFormatTag: 1,
            nChannels: LOOPBACK_CHANNELS as u16,
            nSamplesPerSec: LOOPBACK_SAMPLE_RATE as u32,
            nAvgBytesPerSec: LOOPBACK_SAMPLE_RATE as u32 * FRAME_BYTES as u32,
            nBlockAlign: FRAME_BYTES as u16,
            wBitsPerSample: 16,
            cbSize: 0,
        };
        // SAFETY: PCM biçimi çağrı boyunca geçerlidir. Olay handle’ı istemci durana kadar tutulur.
        let capture = unsafe {
            client.Initialize(AUDCLNT_SHAREMODE_SHARED, flags, 2_000_000, 0, &format, None)?;
            if let Some(event) = &event {
                client.SetEventHandle(HANDLE(event.as_raw_handle()))?;
            }
            let capture = client.GetService()?;
            client.Start()?;
            capture
        };
        Ok(Self {
            id,
            capture,
            client,
            _event: event,
        })
    }

    pub(super) fn read(&self, output: &mut Vec<u8>) -> Result<()> {
        // SAFETY: WASAPI tamponu ReleaseBuffer çağrısına kadar okunabilir. Dilim, bildirilen PCM kareleriyle sınırlanır.
        unsafe {
            for _ in 0..64 {
                if self.capture.GetNextPacketSize()? == 0 {
                    break;
                }
                let (mut data, mut frames, mut flags) = (std::ptr::null_mut(), 0, 0);
                self.capture
                    .GetBuffer(&mut data, &mut frames, &mut flags, None, None)?;
                let bytes = frames as usize * FRAME_BYTES;
                if data.is_null() || flags & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32 != 0 {
                    output.resize(output.len() + bytes, 0);
                } else {
                    output.extend_from_slice(std::slice::from_raw_parts(data, bytes));
                }
                self.capture.ReleaseBuffer(frames)?;
            }
        }
        Ok(())
    }
}

impl Drop for Endpoint {
    fn drop(&mut self) {
        // SAFETY: İstemci açıldığı COM iş parçacığında ve arayüzleri bırakılmadan önce durdurulur.
        let _ = unsafe { self.client.Stop() };
    }
}
