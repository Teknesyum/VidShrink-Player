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

pub const MPV_RENDER_PARAM_INVALID: c_int = 0;
pub const MPV_RENDER_PARAM_API_TYPE: c_int = 1;
pub const MPV_RENDER_PARAM_SW_SIZE: c_int = 17;
pub const MPV_RENDER_PARAM_SW_FORMAT: c_int = 18;
pub const MPV_RENDER_PARAM_SW_STRIDE: c_int = 19;
pub const MPV_RENDER_PARAM_SW_POINTER: c_int = 20;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct mpv_render_param {
    pub r#type: c_int,
    pub data: *mut c_void,
}

#[repr(C)]
pub struct mpv_event {
    pub event_id: c_int,
    pub error: c_int,
    pub reply_userdata: u64,
    pub data: *mut c_void,
}

pub type MpvCreateFn = unsafe extern "C" fn() -> *mut mpv_handle;
pub type MpvSetOptionStringFn =
    unsafe extern "C" fn(*mut mpv_handle, *const c_char, *const c_char) -> c_int;
pub type MpvInitializeFn = unsafe extern "C" fn(*mut mpv_handle) -> c_int;
pub type MpvCommandFn = unsafe extern "C" fn(*mut mpv_handle, *mut *const c_char) -> c_int;
pub type MpvSetPropertyFn =
    unsafe extern "C" fn(*mut mpv_handle, *const c_char, c_int, *mut c_void) -> c_int;
pub type MpvGetPropertyFn =
    unsafe extern "C" fn(*mut mpv_handle, *const c_char, c_int, *mut c_void) -> c_int;
pub type MpvObservePropertyFn =
    unsafe extern "C" fn(*mut mpv_handle, u64, *const c_char, c_int) -> c_int;
pub type MpvWaitEventFn = unsafe extern "C" fn(*mut mpv_handle, c_double) -> *mut mpv_event;
pub type MpvTerminateDestroyFn = unsafe extern "C" fn(*mut mpv_handle);

pub type MpvRenderContextCreateFn = unsafe extern "C" fn(
    *mut *mut mpv_render_context,
    *mut mpv_handle,
    *mut mpv_render_param,
) -> c_int;
pub type MpvRenderContextRenderFn =
    unsafe extern "C" fn(*mut mpv_render_context, *mut mpv_render_param) -> c_int;
pub type MpvRenderContextFreeFn = unsafe extern "C" fn(*mut mpv_render_context);

pub struct LibMpv {
    _lib: Library,
    pub mpv_create: MpvCreateFn,
    pub mpv_set_option_string: MpvSetOptionStringFn,
    pub mpv_initialize: MpvInitializeFn,
    pub mpv_command: MpvCommandFn,
    pub mpv_set_property: MpvSetPropertyFn,
    pub mpv_get_property: MpvGetPropertyFn,
    pub mpv_observe_property: MpvObservePropertyFn,
    pub mpv_wait_event: MpvWaitEventFn,
    pub mpv_terminate_destroy: MpvTerminateDestroyFn,
    pub mpv_render_context_create: MpvRenderContextCreateFn,
    pub mpv_render_context_render: MpvRenderContextRenderFn,
    pub mpv_render_context_free: MpvRenderContextFreeFn,
}

impl LibMpv {
    /// # Safety
    ///
    /// `path` must name a trusted libmpv library whose exports match the declared signatures.
    pub unsafe fn load(path: &Path) -> Result<Self, libloading::Error> {
        #[cfg(target_os = "windows")]
        if let Some(dir) = path.parent() {
            add_dll_search_dir(dir);
        }

        let lib = unsafe { Library::new(path)? };
        unsafe {
            let mpv_create = *lib.get::<MpvCreateFn>(b"mpv_create\0")?;
            let mpv_set_option_string =
                *lib.get::<MpvSetOptionStringFn>(b"mpv_set_option_string\0")?;
            let mpv_initialize = *lib.get::<MpvInitializeFn>(b"mpv_initialize\0")?;
            let mpv_command = *lib.get::<MpvCommandFn>(b"mpv_command\0")?;
            let mpv_set_property = *lib.get::<MpvSetPropertyFn>(b"mpv_set_property\0")?;
            let mpv_get_property = *lib.get::<MpvGetPropertyFn>(b"mpv_get_property\0")?;
            let mpv_observe_property =
                *lib.get::<MpvObservePropertyFn>(b"mpv_observe_property\0")?;
            let mpv_wait_event = *lib.get::<MpvWaitEventFn>(b"mpv_wait_event\0")?;
            let mpv_terminate_destroy =
                *lib.get::<MpvTerminateDestroyFn>(b"mpv_terminate_destroy\0")?;
            let mpv_render_context_create =
                *lib.get::<MpvRenderContextCreateFn>(b"mpv_render_context_create\0")?;
            let mpv_render_context_render =
                *lib.get::<MpvRenderContextRenderFn>(b"mpv_render_context_render\0")?;
            let mpv_render_context_free =
                *lib.get::<MpvRenderContextFreeFn>(b"mpv_render_context_free\0")?;

            Ok(Self {
                _lib: lib,
                mpv_create,
                mpv_set_option_string,
                mpv_initialize,
                mpv_command,
                mpv_set_property,
                mpv_get_property,
                mpv_observe_property,
                mpv_wait_event,
                mpv_terminate_destroy,
                mpv_render_context_create,
                mpv_render_context_render,
                mpv_render_context_free,
            })
        }
    }
}

#[cfg(target_os = "windows")]
fn add_dll_search_dir(dir: &Path) {
    use std::os::windows::ffi::OsStrExt;
    unsafe extern "system" {
        fn SetDllDirectoryW(lpPathName: *const u16) -> i32;
    }
    let wide: Vec<u16> = dir.as_os_str().encode_wide().chain(Some(0)).collect();
    unsafe {
        let _ = SetDllDirectoryW(wide.as_ptr());
    }
}
