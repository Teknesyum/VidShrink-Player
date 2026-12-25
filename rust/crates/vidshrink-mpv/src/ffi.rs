#![allow(non_camel_case_types, non_snake_case, dead_code)]

use libloading::Library;
use std::ffi::{c_char, c_double, c_int, c_void};
use std::path::Path;

pub type mpv_handle = c_void;
pub type mpv_render_context = c_void;

pub const MPV_FORMAT_NONE: c_int = 0;
pub const MPV_FORMAT_STRING: c_int = 1;
pub const MPV_FORMAT_FLAG: c_int = 3;
pub const MPV_FORMAT_INT64: c_int = 4;
pub const MPV_FORMAT_DOUBLE: c_int = 5;

pub const MPV_EVENT_NONE: c_int = 0;
pub const MPV_EVENT_SHUTDOWN: c_int = 1;
pub const MPV_EVENT_LOG_MESSAGE: c_int = 2;
pub const MPV_EVENT_END_FILE: c_int = 7;
pub const MPV_EVENT_FILE_LOADED: c_int = 8;
pub const MPV_EVENT_COMMAND_REPLY: c_int = 5;
pub const MPV_EVENT_VIDEO_RECONFIG: c_int = 17;
pub const MPV_EVENT_SEEK: c_int = 20;
pub const MPV_EVENT_PLAYBACK_RESTART: c_int = 21;
pub const MPV_EVENT_PROPERTY_CHANGE: c_int = 22;

pub const MPV_END_FILE_REASON_EOF: c_int = 0;
pub const MPV_END_FILE_REASON_STOP: c_int = 2;
pub const MPV_END_FILE_REASON_QUIT: c_int = 3;
pub const MPV_END_FILE_REASON_ERROR: c_int = 4;

pub const MPV_RENDER_PARAM_INVALID: c_int = 0;
pub const MPV_RENDER_PARAM_API_TYPE: c_int = 1;
pub const MPV_RENDER_PARAM_NEXT_FRAME_INFO: c_int = 15;
pub const MPV_RENDER_PARAM_BLOCK_FOR_TARGET_TIME: c_int = 16;
pub const MPV_RENDER_PARAM_SW_SIZE: c_int = 17;
pub const MPV_RENDER_PARAM_SW_FORMAT: c_int = 18;
pub const MPV_RENDER_PARAM_SW_STRIDE: c_int = 19;
pub const MPV_RENDER_PARAM_SW_POINTER: c_int = 20;

pub const MPV_RENDER_UPDATE_FRAME: u64 = 1;
pub const MPV_RENDER_FRAME_INFO_PRESENT: u64 = 1;
pub const MPV_RENDER_FRAME_INFO_REDRAW: u64 = 2;

pub const MPV_ERROR_OPTION_NOT_FOUND: c_int = -5;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct mpv_render_param {
    pub r#type: c_int,
    pub data: *mut c_void,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct mpv_render_frame_info {
    pub flags: u64,
    pub target_time: i64,
}

#[repr(C)]
pub struct mpv_event {
    pub event_id: c_int,
    pub error: c_int,
    pub reply_userdata: u64,
    pub data: *mut c_void,
}

#[repr(C)]
pub struct mpv_event_property {
    pub name: *const c_char,
    pub format: c_int,
    pub data: *mut c_void,
}

#[repr(C)]
pub struct mpv_event_end_file {
    pub reason: c_int,
    pub error: c_int,
    pub playlist_entry_id: i64,
    pub playlist_insert_id: i64,
    pub playlist_insert_num_entries: c_int,
}

#[repr(C)]
pub struct mpv_event_log_message {
    pub prefix: *const c_char,
    pub level: *const c_char,
    pub text: *const c_char,
    pub log_level: c_int,
}

pub type MpvRenderUpdateFn = Option<unsafe extern "C" fn(ctx: *mut c_void)>;

pub type MpvClientApiVersionFn = unsafe extern "C" fn() -> u64;
pub type MpvErrorStringFn = unsafe extern "C" fn(c_int) -> *const c_char;
pub type MpvFreeFn = unsafe extern "C" fn(*mut c_void);
pub type MpvCreateFn = unsafe extern "C" fn() -> *mut mpv_handle;
pub type MpvSetOptionStringFn =
    unsafe extern "C" fn(*mut mpv_handle, *const c_char, *const c_char) -> c_int;
pub type MpvInitializeFn = unsafe extern "C" fn(*mut mpv_handle) -> c_int;
pub type MpvCommandFn = unsafe extern "C" fn(*mut mpv_handle, *mut *const c_char) -> c_int;
pub type MpvCommandAsyncFn =
    unsafe extern "C" fn(*mut mpv_handle, u64, *mut *const c_char) -> c_int;
pub type MpvSetPropertyFn =
    unsafe extern "C" fn(*mut mpv_handle, *const c_char, c_int, *mut c_void) -> c_int;
pub type MpvSetPropertyStringFn =
    unsafe extern "C" fn(*mut mpv_handle, *const c_char, *const c_char) -> c_int;
pub type MpvGetPropertyFn =
    unsafe extern "C" fn(*mut mpv_handle, *const c_char, c_int, *mut c_void) -> c_int;
pub type MpvGetPropertyStringFn =
    unsafe extern "C" fn(*mut mpv_handle, *const c_char) -> *mut c_char;
pub type MpvObservePropertyFn =
    unsafe extern "C" fn(*mut mpv_handle, u64, *const c_char, c_int) -> c_int;
pub type MpvRequestLogMessagesFn = unsafe extern "C" fn(*mut mpv_handle, *const c_char) -> c_int;
pub type MpvWaitEventFn = unsafe extern "C" fn(*mut mpv_handle, c_double) -> *mut mpv_event;
pub type MpvWakeupFn = unsafe extern "C" fn(*mut mpv_handle);
pub type MpvTerminateDestroyFn = unsafe extern "C" fn(*mut mpv_handle);

pub type MpvRenderContextCreateFn = unsafe extern "C" fn(
    *mut *mut mpv_render_context,
    *mut mpv_handle,
    *mut mpv_render_param,
) -> c_int;
pub type MpvRenderContextSetUpdateCallbackFn =
    unsafe extern "C" fn(*mut mpv_render_context, MpvRenderUpdateFn, *mut c_void);
pub type MpvRenderContextUpdateFn = unsafe extern "C" fn(*mut mpv_render_context) -> u64;
pub type MpvRenderContextGetInfoFn =
    unsafe extern "C" fn(*mut mpv_render_context, mpv_render_param) -> c_int;
pub type MpvRenderContextRenderFn =
    unsafe extern "C" fn(*mut mpv_render_context, *mut mpv_render_param) -> c_int;
pub type MpvRenderContextFreeFn = unsafe extern "C" fn(*mut mpv_render_context);

pub struct LibMpv {
    _lib: Library,
    pub mpv_client_api_version: MpvClientApiVersionFn,
    pub mpv_error_string: MpvErrorStringFn,
    pub mpv_free: MpvFreeFn,
    pub mpv_create: MpvCreateFn,
    pub mpv_set_option_string: MpvSetOptionStringFn,
    pub mpv_initialize: MpvInitializeFn,
    pub mpv_command: MpvCommandFn,
    pub mpv_command_async: MpvCommandAsyncFn,
    pub mpv_set_property: MpvSetPropertyFn,
    pub mpv_set_property_string: MpvSetPropertyStringFn,
    pub mpv_get_property: MpvGetPropertyFn,
    pub mpv_get_property_string: MpvGetPropertyStringFn,
    pub mpv_observe_property: MpvObservePropertyFn,
    pub mpv_request_log_messages: MpvRequestLogMessagesFn,
    pub mpv_wait_event: MpvWaitEventFn,
    pub mpv_wakeup: MpvWakeupFn,
    pub mpv_terminate_destroy: MpvTerminateDestroyFn,
    pub mpv_render_context_create: MpvRenderContextCreateFn,
    pub mpv_render_context_set_update_callback: MpvRenderContextSetUpdateCallbackFn,
    pub mpv_render_context_update: MpvRenderContextUpdateFn,
    pub mpv_render_context_get_info: MpvRenderContextGetInfoFn,
    pub mpv_render_context_render: MpvRenderContextRenderFn,
    pub mpv_render_context_free: MpvRenderContextFreeFn,
}

impl LibMpv {
    /// # Safety
    ///
    /// `path` must name a trusted libmpv library whose exports match the declared signatures.
    pub unsafe fn load(path: &Path) -> Result<Self, libloading::Error> {
        let lib = unsafe { load_library_safely(path)? };
        unsafe {
            let mpv_client_api_version =
                *lib.get::<MpvClientApiVersionFn>(b"mpv_client_api_version\0")?;
            let mpv_error_string = *lib.get::<MpvErrorStringFn>(b"mpv_error_string\0")?;
            let mpv_free = *lib.get::<MpvFreeFn>(b"mpv_free\0")?;
            let mpv_create = *lib.get::<MpvCreateFn>(b"mpv_create\0")?;
            let mpv_set_option_string =
                *lib.get::<MpvSetOptionStringFn>(b"mpv_set_option_string\0")?;
            let mpv_initialize = *lib.get::<MpvInitializeFn>(b"mpv_initialize\0")?;
            let mpv_command = *lib.get::<MpvCommandFn>(b"mpv_command\0")?;
            let mpv_command_async = *lib.get::<MpvCommandAsyncFn>(b"mpv_command_async\0")?;
            let mpv_set_property = *lib.get::<MpvSetPropertyFn>(b"mpv_set_property\0")?;
            let mpv_set_property_string =
                *lib.get::<MpvSetPropertyStringFn>(b"mpv_set_property_string\0")?;
            let mpv_get_property = *lib.get::<MpvGetPropertyFn>(b"mpv_get_property\0")?;
            let mpv_get_property_string =
                *lib.get::<MpvGetPropertyStringFn>(b"mpv_get_property_string\0")?;
            let mpv_observe_property =
                *lib.get::<MpvObservePropertyFn>(b"mpv_observe_property\0")?;
            let mpv_request_log_messages =
                *lib.get::<MpvRequestLogMessagesFn>(b"mpv_request_log_messages\0")?;
            let mpv_wait_event = *lib.get::<MpvWaitEventFn>(b"mpv_wait_event\0")?;
            let mpv_wakeup = *lib.get::<MpvWakeupFn>(b"mpv_wakeup\0")?;
            let mpv_terminate_destroy =
                *lib.get::<MpvTerminateDestroyFn>(b"mpv_terminate_destroy\0")?;
            let mpv_render_context_create =
                *lib.get::<MpvRenderContextCreateFn>(b"mpv_render_context_create\0")?;
            let mpv_render_context_set_update_callback = *lib
                .get::<MpvRenderContextSetUpdateCallbackFn>(
                    b"mpv_render_context_set_update_callback\0",
                )?;
            let mpv_render_context_update =
                *lib.get::<MpvRenderContextUpdateFn>(b"mpv_render_context_update\0")?;
            let mpv_render_context_get_info =
                *lib.get::<MpvRenderContextGetInfoFn>(b"mpv_render_context_get_info\0")?;
            let mpv_render_context_render =
                *lib.get::<MpvRenderContextRenderFn>(b"mpv_render_context_render\0")?;
            let mpv_render_context_free =
                *lib.get::<MpvRenderContextFreeFn>(b"mpv_render_context_free\0")?;

            Ok(Self {
                _lib: lib,
                mpv_client_api_version,
                mpv_error_string,
                mpv_free,
                mpv_create,
                mpv_set_option_string,
                mpv_initialize,
                mpv_command,
                mpv_command_async,
                mpv_set_property,
                mpv_set_property_string,
                mpv_get_property,
                mpv_get_property_string,
                mpv_observe_property,
                mpv_request_log_messages,
                mpv_wait_event,
                mpv_wakeup,
                mpv_terminate_destroy,
                mpv_render_context_create,
                mpv_render_context_set_update_callback,
                mpv_render_context_update,
                mpv_render_context_get_info,
                mpv_render_context_render,
                mpv_render_context_free,
            })
        }
    }
}

#[cfg(target_os = "windows")]
pub(crate) struct ThreadErrorModeGuard {
    previous: u32,
}

#[cfg(target_os = "windows")]
impl ThreadErrorModeGuard {
    pub(crate) fn suppress_critical_errors() -> Self {
        const SEM_FAILCRITICALERRORS: u32 = 0x0001;
        unsafe extern "system" {
            fn SetThreadErrorMode(dwNewMode: u32, lpOldMode: *mut u32) -> i32;
        }
        let mut previous = 0u32;
        unsafe {
            let _ = SetThreadErrorMode(SEM_FAILCRITICALERRORS, &mut previous);
        }
        Self { previous }
    }
}

#[cfg(target_os = "windows")]
impl Drop for ThreadErrorModeGuard {
    fn drop(&mut self) {
        unsafe extern "system" {
            fn SetThreadErrorMode(dwNewMode: u32, lpOldMode: *mut u32) -> i32;
        }
        let mut ignored = 0u32;
        unsafe {
            let _ = SetThreadErrorMode(self.previous, &mut ignored);
        }
    }
}

#[cfg(target_os = "windows")]
unsafe fn load_library_safely(path: &Path) -> Result<Library, libloading::Error> {
    const LOAD_WITH_ALTERED_SEARCH_PATH: u32 = 0x0000_0008;
    let _guard = ThreadErrorModeGuard::suppress_critical_errors();
    let lib = unsafe {
        libloading::os::windows::Library::load_with_flags(path, LOAD_WITH_ALTERED_SEARCH_PATH)?
    };
    Ok(lib.into())
}

#[cfg(not(target_os = "windows"))]
unsafe fn load_library_safely(path: &Path) -> Result<Library, libloading::Error> {
    unsafe { Library::new(path) }
}
