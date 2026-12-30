use std::path::Path;

#[cfg(not(windows))]
use crate::session::MemorySessionStore;
use crate::session::{Session, SessionStore};

pub const SESSION_FILE_NAME: &str = "opensubtitles-session.dat";

#[derive(Debug)]
pub struct FileSessionStore {
    #[cfg(windows)]
    file: std::path::PathBuf,
    #[cfg(not(windows))]
    memory: MemorySessionStore,
}

#[cfg(not(windows))]
impl FileSessionStore {
    pub const PERSISTS: bool = false;

    pub fn beside(_settings_file: &Path) -> Self {
        Self {
            memory: MemorySessionStore::default(),
        }
    }
}

#[cfg(not(windows))]
impl SessionStore for FileSessionStore {
    fn read(&self) -> Option<Session> {
        self.memory.read()
    }

    fn write(&self, session: &Session) {
        self.memory.write(session);
    }

    fn clear(&self) {
        self.memory.clear();
    }
}

#[cfg(windows)]
impl FileSessionStore {
    pub const PERSISTS: bool = true;

    pub fn beside(settings_file: &Path) -> Self {
        Self {
            file: settings_file.with_file_name(SESSION_FILE_NAME),
        }
    }
}

#[cfg(windows)]
mod windows_store {
    use std::{fs, ptr, slice};

    use base64::Engine;
    use base64::engine::general_purpose::STANDARD;
    use serde_json::{Value, json};
    use windows_sys::Win32::Foundation::LocalFree;
    use windows_sys::Win32::Security::Cryptography::{
        CRYPT_INTEGER_BLOB, CryptProtectData, CryptUnprotectData,
    };

    use super::{FileSessionStore, Session, SessionStore};
    use crate::session::in_range;

    impl SessionStore for FileSessionStore {
        fn read(&self) -> Option<Session> {
            let text = fs::read_to_string(&self.file).ok()?;
            let mut plain = unprotect(&STANDARD.decode(text.trim()).ok()?)?;
            let root = serde_json::from_slice::<Value>(&plain);
            plain.fill(0);
            let root = root.ok()?;
            Some(Session {
                token: root.get("token")?.as_str()?.to_owned(),
                host: root
                    .get("host")
                    .and_then(Value::as_str)
                    .unwrap_or(Session::DEFAULT_HOST)
                    .to_owned(),
                expires: root
                    .get("expires")?
                    .as_i64()
                    .filter(|seconds| in_range(*seconds))?,
            })
        }

        fn write(&self, session: &Session) {
            let mut plain = json!({
                "token": session.token,
                "host": session.host,
                "expires": session.expires,
            })
            .to_string()
            .into_bytes();
            let sealed = protect(&plain);
            plain.fill(0);
            let Some(sealed) = sealed else {
                return;
            };
            if let Some(folder) = self.file.parent() {
                let _ = fs::create_dir_all(folder);
            }
            let _ = fs::write(&self.file, STANDARD.encode(sealed));
        }

        fn clear(&self) {
            let _ = fs::remove_file(&self.file);
        }
    }

    fn protect(plain: &[u8]) -> Option<Vec<u8>> {
        transform(plain, |input, output| {
            // SAFETY: `input` çağrı boyunca yaşayan dilimi, `output` yazılabilir yapıyı gösterir; ötekiler isteğe bağlıdır.
            unsafe {
                CryptProtectData(
                    input,
                    ptr::null(),
                    ptr::null(),
                    ptr::null(),
                    ptr::null(),
                    0,
                    output,
                )
            }
        })
    }

    fn unprotect(sealed: &[u8]) -> Option<Vec<u8>> {
        transform(sealed, |input, output| {
            // SAFETY: `input` çağrı boyunca yaşayan dilimi, `output` yazılabilir yapıyı gösterir; ötekiler isteğe bağlıdır.
            unsafe {
                CryptUnprotectData(
                    input,
                    ptr::null_mut(),
                    ptr::null(),
                    ptr::null(),
                    ptr::null(),
                    0,
                    output,
                )
            }
        })
    }

    fn transform(
        data: &[u8],
        call: impl FnOnce(*const CRYPT_INTEGER_BLOB, *mut CRYPT_INTEGER_BLOB) -> i32,
    ) -> Option<Vec<u8>> {
        let input = CRYPT_INTEGER_BLOB {
            cbData: u32::try_from(data.len()).ok()?,
            pbData: data.as_ptr().cast_mut(),
        };
        let mut output = CRYPT_INTEGER_BLOB {
            cbData: 0,
            pbData: ptr::null_mut(),
        };
        if call(&input, &mut output) == 0 || output.pbData.is_null() {
            return None;
        }
        // SAFETY: başarılı çağrı `cbData` baytlık, yalnız bize ait bir alan döndürdü; alan bir kez bırakılıyor.
        unsafe {
            let bytes = slice::from_raw_parts_mut(output.pbData, output.cbData as usize);
            let copy = bytes.to_vec();
            bytes.fill(0);
            LocalFree(output.pbData.cast());
            Some(copy)
        }
    }
}
