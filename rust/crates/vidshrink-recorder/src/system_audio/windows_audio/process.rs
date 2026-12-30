use std::os::windows::io::{FromRawHandle, OwnedHandle};
use std::path::Path;
use std::sync::mpsc;
use std::time::Duration;

use windows::Win32::{
    Foundation::E_FAIL,
    Media::Audio::{
        AUDIOCLIENT_ACTIVATION_PARAMS, AUDIOCLIENT_ACTIVATION_PARAMS_0,
        AUDIOCLIENT_ACTIVATION_TYPE_PROCESS_LOOPBACK, AUDIOCLIENT_PROCESS_LOOPBACK_PARAMS,
        ActivateAudioInterfaceAsync, AudioSessionStateActive, AudioSessionStateExpired,
        DEVICE_STATE_ACTIVE, IActivateAudioInterfaceAsyncOperation,
        IActivateAudioInterfaceCompletionHandler, IActivateAudioInterfaceCompletionHandler_Impl,
        IAudioClient, IAudioSessionControl2, IAudioSessionManager2, IMMDeviceEnumerator,
        PROCESS_LOOPBACK_MODE_INCLUDE_TARGET_PROCESS_TREE, eRender,
    },
    System::{
        Com::{
            BLOB, CLSCTX_ALL, IAgileObject, IAgileObject_Impl,
            StructuredStorage::{PROPVARIANT, PROPVARIANT_0, PROPVARIANT_0_0, PROPVARIANT_0_0_0},
        },
        Diagnostics::ToolHelp::{
            CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW,
            TH32CS_SNAPPROCESS,
        },
        Variant::VT_BLOB,
    },
};
use windows_core::{Error, HRESULT, Interface, Ref, Result, implement, w};

#[implement(IActivateAudioInterfaceCompletionHandler, IAgileObject)]
struct Completion(mpsc::SyncSender<()>);

impl IAgileObject_Impl for Completion_Impl {}

impl IActivateAudioInterfaceCompletionHandler_Impl for Completion_Impl {
    fn ActivateCompleted(&self, _: Ref<'_, IActivateAudioInterfaceAsyncOperation>) -> Result<()> {
        let _ = self.0.try_send(());
        Ok(())
    }
}

pub(super) fn activate(pid: u32) -> Result<IAudioClient> {
    let mut params = AUDIOCLIENT_ACTIVATION_PARAMS {
        ActivationType: AUDIOCLIENT_ACTIVATION_TYPE_PROCESS_LOOPBACK,
        Anonymous: AUDIOCLIENT_ACTIVATION_PARAMS_0 {
            ProcessLoopbackParams: AUDIOCLIENT_PROCESS_LOOPBACK_PARAMS {
                TargetProcessId: pid,
                ProcessLoopbackMode: PROCESS_LOOPBACK_MODE_INCLUDE_TARGET_PROCESS_TREE,
            },
        },
    };
    let variant = std::mem::ManuallyDrop::new(PROPVARIANT {
        Anonymous: PROPVARIANT_0 {
            Anonymous: std::mem::ManuallyDrop::new(PROPVARIANT_0_0 {
                vt: VT_BLOB,
                Anonymous: PROPVARIANT_0_0_0 {
                    blob: BLOB {
                        cbSize: size_of::<AUDIOCLIENT_ACTIVATION_PARAMS>() as u32,
                        pBlobData: (&raw mut params).cast(),
                    },
                },
                ..PROPVARIANT_0_0::default()
            }),
        },
    });
    let (send, receive) = mpsc::sync_channel(1);
    let callback: IActivateAudioInterfaceCompletionHandler = Completion(send).into();
    // SAFETY: PROPVARIANT, çağrı boyunca yaşayan PCM süreç parametrelerini ödünç alır. Blob sahibi Windows değildir.
    let operation = unsafe {
        ActivateAudioInterfaceAsync(
            w!("VAD\\Process_Loopback"),
            &IAudioClient::IID,
            Some(&*variant),
            &callback,
        )?
    };
    receive
        .recv_timeout(Duration::from_secs(2))
        .map_err(|_| Error::from_hresult(E_FAIL))?;
    let mut code = HRESULT(0);
    let mut client = None;
    // SAFETY: Tamamlanma bildirimi alındı ve çıkış işaretçileri geçerli yerel değişkenleri gösterir.
    unsafe {
        operation.GetActivateResult(&mut code, &mut client)?;
    }
    code.ok()?;
    client.ok_or_else(|| Error::from_hresult(E_FAIL))?.cast()
}

pub(super) fn resolve(enumerator: &IMMDeviceEnumerator, name: &str) -> Option<u32> {
    let candidates = matching_processes(name).ok()?;
    if candidates.is_empty() {
        return None;
    }
    active_pid(enumerator, &candidates).or_else(|| candidates.first().copied())
}

pub(super) fn is_running(name: &str, pid: u32) -> bool {
    matching_processes(name).is_ok_and(|candidates| candidates.contains(&pid))
}

fn matching_processes(name: &str) -> Result<Vec<u32>> {
    Ok(processes()?
        .into_iter()
        .filter(|(_, executable)| crate::audio::ordinal_ignore_case(executable, name))
        .map(|(pid, _)| pid)
        .collect())
}

fn processes() -> Result<Vec<(u32, String)>> {
    let mut candidates = Vec::new();
    // SAFETY: Snapshot ve doğru boyutlu PROCESSENTRY32W yapısı bu döngü boyunca geçerlidir.
    unsafe {
        let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0)?;
        let _handle = OwnedHandle::from_raw_handle(snapshot.0);
        let mut entry = PROCESSENTRY32W {
            dwSize: size_of::<PROCESSENTRY32W>() as u32,
            ..PROCESSENTRY32W::default()
        };
        Process32FirstW(snapshot, &mut entry)?;
        loop {
            let end = entry
                .szExeFile
                .iter()
                .position(|unit| *unit == 0)
                .unwrap_or(entry.szExeFile.len());
            let executable = String::from_utf16_lossy(&entry.szExeFile[..end]);
            if entry.th32ProcessID != 0
                && let Some(stem) = Path::new(&executable)
                    .file_stem()
                    .and_then(|stem| stem.to_str())
            {
                candidates.push((entry.th32ProcessID, stem.to_owned()));
            }
            if Process32NextW(snapshot, &mut entry).is_err() {
                return Ok(candidates);
            }
        }
    }
}

fn active_pid(enumerator: &IMMDeviceEnumerator, candidates: &[u32]) -> Option<u32> {
    sessions(enumerator).into_iter().find_map(|(pid, state)| {
        (state == AudioSessionStateActive && candidates.contains(&pid)).then_some(pid)
    })
}

pub(super) fn list_sessions(
    enumerator: &IMMDeviceEnumerator,
) -> Vec<crate::app_audio::AppAudioSession> {
    use crate::app_audio::AppAudioSession;
    let names: std::collections::HashMap<_, _> =
        processes().unwrap_or_default().into_iter().collect();
    sessions(enumerator)
        .into_iter()
        .filter_map(|(pid, state)| {
            Some(AppAudioSession {
                process_id: i32::try_from(pid).ok()?,
                process_name: names.get(&pid)?.clone(),
                active: state == AudioSessionStateActive,
            })
        })
        .collect()
}

fn sessions(
    enumerator: &IMMDeviceEnumerator,
) -> Vec<(u32, windows::Win32::Media::Audio::AudioSessionState)> {
    let mut found = Vec::new();
    // SAFETY: COM numaralandırıcısı kendi iş parçacığında kullanılır. Dönen arayüzler kapsama bağlıdır.
    unsafe {
        let Ok(endpoints) = enumerator.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE) else {
            return found;
        };
        for index in 0..endpoints.GetCount().unwrap_or_default() {
            let Ok(endpoint) = endpoints.Item(index) else {
                continue;
            };
            let Ok(manager) = endpoint.Activate::<IAudioSessionManager2>(CLSCTX_ALL, None) else {
                continue;
            };
            let Ok(sessions) = manager.GetSessionEnumerator() else {
                continue;
            };
            let Ok(count) = sessions.GetCount() else {
                continue;
            };
            for j in 0..count {
                let Some(session) = sessions
                    .GetSession(j)
                    .ok()
                    .and_then(|control| control.cast::<IAudioSessionControl2>().ok())
                else {
                    continue;
                };
                if let Ok(state) = session.GetState()
                    && state != AudioSessionStateExpired
                    && session.IsSystemSoundsSession().0 != 0
                    && let Ok(pid) = session.GetProcessId()
                    && pid != 0
                {
                    found.push((pid, state));
                }
            }
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn silent_process_stays_selected_until_it_exits() {
        let executable = std::env::current_exe().unwrap();
        let name = executable.file_stem().unwrap().to_str().unwrap();
        assert!(is_running(name, std::process::id()));
        assert!(!is_running("vidshrink-no-such-process", std::process::id()));
        assert!(!is_running(name, u32::MAX));
    }
}
