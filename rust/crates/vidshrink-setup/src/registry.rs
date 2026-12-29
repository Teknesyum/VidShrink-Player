use std::io;
use std::ptr::{null, null_mut};

use vidshrink_core::setup::{Registry, Value};
use windows_sys::Win32::Foundation::{
    ERROR_FILE_NOT_FOUND, ERROR_MORE_DATA, ERROR_PATH_NOT_FOUND, ERROR_SUCCESS,
};
use windows_sys::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, KEY_READ, KEY_WRITE, REG_DWORD, REG_EXPAND_SZ, REG_NONE,
    REG_OPTION_NON_VOLATILE, REG_SZ, RegCloseKey, RegCreateKeyExW, RegDeleteTreeW, RegDeleteValueW,
    RegEnumKeyExW, RegEnumValueW, RegOpenKeyExW, RegQueryValueExW, RegSetValueExW,
};

const NAME_CHARS: usize = 16384;

pub struct UserRegistry;

struct Key(HKEY);

impl Drop for Key {
    fn drop(&mut self) {
        // SAFETY: anahtar bu yapınındır ve bir kez kapatılır.
        unsafe { RegCloseKey(self.0) };
    }
}

pub(crate) fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

fn check(code: u32) -> io::Result<()> {
    match code {
        ERROR_SUCCESS => Ok(()),
        code => Err(io::Error::from_raw_os_error(code as i32)),
    }
}

fn missing(code: u32) -> bool {
    matches!(code, ERROR_FILE_NOT_FOUND | ERROR_PATH_NOT_FOUND)
}

fn open(key: &str, access: u32) -> std::result::Result<Key, u32> {
    let mut handle = null_mut();
    // SAFETY: yol sıfırla biter; başarıda dönen anahtar Drop'ta kapanır.
    let code = unsafe {
        RegOpenKeyExW(
            HKEY_CURRENT_USER,
            wide(key).as_ptr(),
            0,
            access,
            &mut handle,
        )
    };
    if code == ERROR_SUCCESS {
        Ok(Key(handle))
    } else {
        Err(code)
    }
}

fn enumerate(key: &str, next: impl Fn(HKEY, u32, *mut u16, &mut u32) -> u32) -> Vec<String> {
    let Ok(key) = open(key, KEY_READ) else {
        return Vec::new();
    };
    let mut buffer = vec![0u16; NAME_CHARS];
    let mut found = Vec::new();
    for index in 0.. {
        let mut length = buffer.len() as u32;
        if next(key.0, index, buffer.as_mut_ptr(), &mut length) != ERROR_SUCCESS {
            break;
        }
        found.push(String::from_utf16_lossy(&buffer[..length as usize]));
    }
    found
}

impl Registry for UserRegistry {
    fn exists(&self, key: &str) -> bool {
        open(key, KEY_READ).is_ok()
    }

    fn subkeys(&self, key: &str) -> Vec<String> {
        // SAFETY: tampon bildirilen boydadır, istenmeyen çıktılar boş geçilir.
        enumerate(key, |key, index, buffer, length| unsafe {
            RegEnumKeyExW(
                key,
                index,
                buffer,
                length,
                null(),
                null_mut(),
                null_mut(),
                null_mut(),
            )
        })
    }

    fn names(&self, key: &str) -> Vec<String> {
        // SAFETY: tampon bildirilen boydadır, istenmeyen çıktılar boş geçilir.
        enumerate(key, |key, index, buffer, length| unsafe {
            RegEnumValueW(
                key,
                index,
                buffer,
                length,
                null(),
                null_mut(),
                null_mut(),
                null_mut(),
            )
        })
    }

    fn get(&self, key: &str, name: &str) -> Option<Value> {
        let key = open(key, KEY_READ).ok()?;
        let name = wide(name);
        let mut data = vec![0u8; 1024];
        loop {
            let mut kind = 0;
            let mut length = data.len() as u32;
            // SAFETY: ad sıfırla biter, tampon bildirilen boydadır.
            let code = unsafe {
                RegQueryValueExW(
                    key.0,
                    name.as_ptr(),
                    null(),
                    &mut kind,
                    data.as_mut_ptr(),
                    &mut length,
                )
            };
            match code {
                ERROR_MORE_DATA => data.resize((length as usize).max(data.len() * 2), 0),
                ERROR_SUCCESS => return Some(decode(kind, &data[..length as usize])),
                _ => return None,
            }
        }
    }

    fn set(&self, key: &str, name: &str, value: &Value) -> io::Result<()> {
        let mut handle = null_mut();
        // SAFETY: yol sıfırla biter; başarıda dönen anahtar Drop'ta kapanır.
        check(unsafe {
            RegCreateKeyExW(
                HKEY_CURRENT_USER,
                wide(key).as_ptr(),
                0,
                null(),
                REG_OPTION_NON_VOLATILE,
                KEY_WRITE,
                null(),
                &mut handle,
                null_mut(),
            )
        })?;
        let key = Key(handle);
        let text = |text: &str| wide(text).into_iter().flat_map(u16::to_le_bytes).collect();
        let (kind, data): (u32, Vec<u8>) = match value {
            Value::Text(value) => (REG_SZ, text(value)),
            Value::Expand(value) => (REG_EXPAND_SZ, text(value)),
            Value::Number(value) => (REG_DWORD, value.to_le_bytes().to_vec()),
            Value::Empty => (REG_NONE, Vec::new()),
        };
        // SAFETY: ad sıfırla biter, veri bildirilen boydadır.
        check(unsafe {
            RegSetValueExW(
                key.0,
                wide(name).as_ptr(),
                0,
                kind,
                data.as_ptr(),
                data.len() as u32,
            )
        })
    }

    fn delete_value(&self, key: &str, name: &str) -> io::Result<()> {
        let key = match open(key, KEY_WRITE) {
            Ok(key) => key,
            Err(code) if missing(code) => return Ok(()),
            Err(code) => return check(code),
        };
        // SAFETY: ad sıfırla biter, anahtar canlıdır.
        match unsafe { RegDeleteValueW(key.0, wide(name).as_ptr()) } {
            code if missing(code) => Ok(()),
            code => check(code),
        }
    }

    fn delete_tree(&self, key: &str) -> io::Result<()> {
        if key.trim_matches('\\').is_empty() {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        // SAFETY: yol sıfırla biter ve boş değildir.
        match unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, wide(key).as_ptr()) } {
            code if missing(code) => Ok(()),
            code => check(code),
        }
    }
}

fn decode(kind: u32, data: &[u8]) -> Value {
    let text = || {
        let units: Vec<u16> = data
            .as_chunks::<2>()
            .0
            .iter()
            .map(|pair| u16::from_le_bytes(*pair))
            .collect();
        let end = units.iter().position(|&c| c == 0).unwrap_or(units.len());
        String::from_utf16_lossy(&units[..end])
    };
    match (kind, data) {
        (REG_SZ, _) => Value::Text(text()),
        (REG_EXPAND_SZ, _) => Value::Expand(text()),
        (REG_DWORD, &[a, b, c, d]) => Value::Number(u32::from_le_bytes([a, b, c, d])),
        _ => Value::Empty,
    }
}
