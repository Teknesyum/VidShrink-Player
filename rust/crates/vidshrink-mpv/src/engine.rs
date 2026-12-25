use crate::ffi::{
    LibMpv, MPV_FORMAT_DOUBLE, MPV_FORMAT_FLAG, MPV_RENDER_PARAM_API_TYPE,
    MPV_RENDER_PARAM_INVALID, MPV_RENDER_PARAM_SW_FORMAT, MPV_RENDER_PARAM_SW_POINTER,
    MPV_RENDER_PARAM_SW_SIZE, MPV_RENDER_PARAM_SW_STRIDE, mpv_handle, mpv_render_context,
    mpv_render_param,
};
use crate::locator::{MpvLocateError, locate_libmpv};
use parking_lot::Mutex;
use std::ffi::{CString, c_int, c_void};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use thiserror::Error;

#[derive(Debug, Clone)]
pub struct VideoFrame {
    pub width: u32,
    pub height: u32,
    pub bgra: Vec<u8>,
}

pub trait VideoSurface: Send {
    fn latest_frame(&mut self) -> Option<VideoFrame>;
}

#[derive(Debug, Error)]
pub enum MpvError {
    #[error(transparent)]
    Locate(#[from] MpvLocateError),
    #[error("failed to load libmpv from {path}: {source}")]
    Load {
        path: PathBuf,
        source: libloading::Error,
    },
    #[error("mpv_create returned null")]
    CreateFailed,
    #[error("mpv call '{op}' failed with code {code}")]
    Api { op: &'static str, code: c_int },
    #[error("string contains interior null byte")]
    NullByte,
}

struct MpvHandle {
    api: Arc<LibMpv>,
    handle: *mut mpv_handle,
    render: *mut mpv_render_context,
    sw_size: (u32, u32),
    sw_buf: Vec<u8>,
}

// libmpv calls are serialized behind Mutex<MpvHandle>.
unsafe impl Send for MpvHandle {}

impl Drop for MpvHandle {
    fn drop(&mut self) {
        unsafe {
            if !self.render.is_null() {
                (self.api.mpv_render_context_free)(self.render);
                self.render = std::ptr::null_mut();
            }
            if !self.handle.is_null() {
                (self.api.mpv_terminate_destroy)(self.handle);
                self.handle = std::ptr::null_mut();
            }
        }
    }
}

#[derive(Clone)]
pub struct MpvEngine {
    inner: Arc<Mutex<MpvHandle>>,
    lib_path: PathBuf,
}

impl MpvEngine {
    pub fn new() -> Result<Self, MpvError> {
        let path = locate_libmpv()?;
        Self::from_path(&path)
    }

    pub fn from_path(path: &Path) -> Result<Self, MpvError> {
        let api = Arc::new(
            unsafe { LibMpv::load(path) }.map_err(|source| MpvError::Load {
                path: path.to_path_buf(),
                source,
            })?,
        );

        let handle = unsafe { (api.mpv_create)() };
        if handle.is_null() {
            return Err(MpvError::CreateFailed);
        }

        let mut inner = MpvHandle {
            api: Arc::clone(&api),
            handle,
            render: std::ptr::null_mut(),
            sw_size: (640, 360),
            sw_buf: vec![0u8; 640 * 360 * 4],
        };

        for (k, v) in [
            ("vo", "libmpv"),
            ("hwdec", "no"),
            ("keep-open", "always"),
            ("idle", "yes"),
            ("ytdl", "no"),
            ("audio-fallback-to-null", "yes"),
            ("pause", "yes"),
        ] {
            set_option_str(&inner, k, v)?;
        }

        let rc = unsafe { (inner.api.mpv_initialize)(inner.handle) };
        if rc < 0 {
            return Err(MpvError::Api {
                op: "mpv_initialize",
                code: rc,
            });
        }

        let sw_type = c"sw";
        let mut params = [
            mpv_render_param {
                r#type: MPV_RENDER_PARAM_API_TYPE,
                data: sw_type.as_ptr() as *mut c_void,
            },
            mpv_render_param {
                r#type: MPV_RENDER_PARAM_INVALID,
                data: std::ptr::null_mut(),
            },
        ];
        let mut render: *mut mpv_render_context = std::ptr::null_mut();
        let rc = unsafe {
            (inner.api.mpv_render_context_create)(&mut render, inner.handle, params.as_mut_ptr())
        };
        if rc < 0 {
            return Err(MpvError::Api {
                op: "mpv_render_context_create",
                code: rc,
            });
        }
        inner.render = render;

        Ok(Self {
            inner: Arc::new(Mutex::new(inner)),
            lib_path: path.to_path_buf(),
        })
    }

    pub fn lib_path(&self) -> &Path {
        &self.lib_path
    }

    pub fn open(&self, path: &str) -> Result<(), MpvError> {
        let guard = self.inner.lock();
        let cmd = CString::new("loadfile").map_err(|_| MpvError::NullByte)?;
        let target = CString::new(path).map_err(|_| MpvError::NullByte)?;
        let mut args = [cmd.as_ptr(), target.as_ptr(), std::ptr::null()];
        let rc = unsafe { (guard.api.mpv_command)(guard.handle, args.as_mut_ptr()) };
        if rc < 0 {
            return Err(MpvError::Api {
                op: "loadfile",
                code: rc,
            });
        }
        Ok(())
    }

    pub fn play(&self) -> Result<(), MpvError> {
        self.set_flag("pause", false)
    }

    pub fn pause(&self) -> Result<(), MpvError> {
        self.set_flag("pause", true)
    }

    pub fn is_paused(&self) -> bool {
        let guard = self.inner.lock();
        let Ok(name) = CString::new("pause") else {
            return true;
        };
        let mut val: c_int = 1;
        let rc = unsafe {
            (guard.api.mpv_get_property)(
                guard.handle,
                name.as_ptr(),
                MPV_FORMAT_FLAG,
                (&mut val as *mut c_int).cast(),
            )
        };
        if rc < 0 { true } else { val != 0 }
    }

    pub fn seek(&self, seconds: f64) -> Result<(), MpvError> {
        let guard = self.inner.lock();
        let cmd = CString::new("seek").map_err(|_| MpvError::NullByte)?;
        let pos =
            CString::new(format!("{:.3}", seconds.max(0.0))).map_err(|_| MpvError::NullByte)?;
        let mode = CString::new("absolute").map_err(|_| MpvError::NullByte)?;
        let mut args = [cmd.as_ptr(), pos.as_ptr(), mode.as_ptr(), std::ptr::null()];
        let rc = unsafe { (guard.api.mpv_command)(guard.handle, args.as_mut_ptr()) };
        if rc < 0 {
            return Err(MpvError::Api {
                op: "seek",
                code: rc,
            });
        }
        Ok(())
    }

    pub fn set_volume(&self, volume_0_100: f64) -> Result<(), MpvError> {
        let mut val = volume_0_100.clamp(0.0, 100.0);
        let guard = self.inner.lock();
        let name = CString::new("volume").map_err(|_| MpvError::NullByte)?;
        let rc = unsafe {
            (guard.api.mpv_set_property)(
                guard.handle,
                name.as_ptr(),
                MPV_FORMAT_DOUBLE,
                (&mut val as *mut f64).cast(),
            )
        };
        if rc < 0 {
            return Err(MpvError::Api {
                op: "set volume",
                code: rc,
            });
        }
        Ok(())
    }

    pub fn position(&self) -> f64 {
        self.get_double("time-pos").unwrap_or(0.0)
    }

    pub fn duration(&self) -> f64 {
        self.get_double("duration").unwrap_or(0.0)
    }

    pub fn set_render_size(&self, width: u32, height: u32) {
        let w = width.clamp(64, 1920);
        let h = height.clamp(64, 1080);
        let mut guard = self.inner.lock();
        if guard.sw_size != (w, h) {
            guard.sw_size = (w, h);
            guard.sw_buf.resize((w * h * 4) as usize, 0);
        }
    }

    pub fn render_frame(&self) -> Option<VideoFrame> {
        let mut guard = self.inner.lock();
        if guard.render.is_null() {
            return None;
        }
        let (w, h) = guard.sw_size;
        let mut size: [c_int; 2] = [w as c_int, h as c_int];
        let mut stride: usize = (w * 4) as usize;
        let fmt = c"bgra";
        let ptr = guard.sw_buf.as_mut_ptr() as *mut c_void;
        let mut params = [
            mpv_render_param {
                r#type: MPV_RENDER_PARAM_SW_SIZE,
                data: size.as_mut_ptr().cast(),
            },
            mpv_render_param {
                r#type: MPV_RENDER_PARAM_SW_FORMAT,
                data: fmt.as_ptr() as *mut c_void,
            },
            mpv_render_param {
                r#type: MPV_RENDER_PARAM_SW_STRIDE,
                data: (&mut stride as *mut usize).cast(),
            },
            mpv_render_param {
                r#type: MPV_RENDER_PARAM_SW_POINTER,
                data: ptr,
            },
            mpv_render_param {
                r#type: MPV_RENDER_PARAM_INVALID,
                data: std::ptr::null_mut(),
            },
        ];
        let rc =
            unsafe { (guard.api.mpv_render_context_render)(guard.render, params.as_mut_ptr()) };
        if rc < 0 {
            return None;
        }
        Some(VideoFrame {
            width: w,
            height: h,
            bgra: guard.sw_buf.clone(),
        })
    }

    fn set_flag(&self, name: &str, value: bool) -> Result<(), MpvError> {
        let guard = self.inner.lock();
        let cname = CString::new(name).map_err(|_| MpvError::NullByte)?;
        let mut flag: c_int = if value { 1 } else { 0 };
        let rc = unsafe {
            (guard.api.mpv_set_property)(
                guard.handle,
                cname.as_ptr(),
                MPV_FORMAT_FLAG,
                (&mut flag as *mut c_int).cast(),
            )
        };
        if rc < 0 {
            return Err(MpvError::Api {
                op: "set flag",
                code: rc,
            });
        }
        Ok(())
    }

    fn get_double(&self, name: &str) -> Option<f64> {
        let guard = self.inner.lock();
        let cname = CString::new(name).ok()?;
        let mut val: f64 = 0.0;
        let rc = unsafe {
            (guard.api.mpv_get_property)(
                guard.handle,
                cname.as_ptr(),
                MPV_FORMAT_DOUBLE,
                (&mut val as *mut f64).cast(),
            )
        };
        if rc < 0 || !val.is_finite() {
            None
        } else {
            Some(val)
        }
    }
}

impl VideoSurface for MpvEngine {
    fn latest_frame(&mut self) -> Option<VideoFrame> {
        self.render_frame()
    }
}

fn set_option_str(inner: &MpvHandle, key: &str, val: &str) -> Result<(), MpvError> {
    let ck = CString::new(key).map_err(|_| MpvError::NullByte)?;
    let cv = CString::new(val).map_err(|_| MpvError::NullByte)?;
    let rc = unsafe { (inner.api.mpv_set_option_string)(inner.handle, ck.as_ptr(), cv.as_ptr()) };
    if rc < 0 {
        return Err(MpvError::Api {
            op: "set_option_string",
            code: rc,
        });
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loads_local_libmpv_and_drops_cleanly() {
        let Ok(path) = locate_libmpv() else {
            eprintln!("libmpv not found on this machine, skipping smoke test");
            return;
        };
        let engine = MpvEngine::from_path(&path).expect("MpvEngine should initialize");
        assert!(engine.is_paused());
        engine.set_volume(75.0).expect("set_volume should succeed");
        drop(engine);
    }
}
