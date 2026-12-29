use std::path::{Path, PathBuf, absolute};
use std::time::{SystemTime, UNIX_EPOCH};
use std::{env, fs, io};

use sha2::{Digest, Sha256};
use vidshrink_core::edit::lut::LutCube;
use vidshrink_core::edit::project::SourceStamp;
use vidshrink_core::edit::text_fonts;

use crate::preset_files::{read_text, write_text};

pub(crate) const APP_FOLDER: &str = "VidShrink Player";
const UNIX_TICKS: i128 = 621_355_968_000_000_000;

pub fn utc_ticks(time: SystemTime) -> i64 {
    let since = match time.duration_since(UNIX_EPOCH) {
        Ok(after) => (after.as_nanos() / 100) as i128,
        Err(before) => -(before.duration().as_nanos().div_ceil(100) as i128),
    };
    (UNIX_TICKS + since) as i64
}

fn stamp(path: &str) -> io::Result<SourceStamp> {
    let full = absolute(path)?;
    let file = fs::metadata(&full)?;
    if !file.is_file() {
        return Err(io::ErrorKind::NotFound.into());
    }
    Ok(SourceStamp {
        path: full.to_string_lossy().into_owned(),
        size: file.len() as i64,
        modified_utc_ticks: utc_ticks(file.modified()?),
    })
}

pub fn source_stamp(path: &str) -> Option<SourceStamp> {
    stamp(path).ok()
}

pub fn lut_folder() -> PathBuf {
    env::temp_dir().join(APP_FOLDER).join("lut")
}

pub fn lut_for_mix(folder: &Path, path: &str, mix: i32) -> Option<String> {
    if mix >= 100 {
        return Some(path.to_owned());
    }
    let source = source_stamp(path)?;
    let key = format!(
        "{}|{}|{}|{mix}",
        source.path, source.size, source.modified_utc_ticks
    );
    let name: String = Sha256::digest(key)[..12]
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    let target = folder.join(name + ".cube");
    if !target.is_file() {
        let cube = LutCube::parse(&read_text(Path::new(path)).ok()?)?;
        write_text(&target, &cube.blended(mix).to_text()).ok()?;
    }
    target.to_str().map(str::to_owned)
}

pub fn prepare_fonts(root: &Path, families: &[String]) -> io::Result<Option<PathBuf>> {
    let Some(system) = system::fonts_folder() else {
        return Ok(None);
    };
    let installed = system::installed_fonts();
    let families: Vec<_> = families.iter().map(String::as_str).collect();
    let files: Vec<_> = text_fonts::files_for(
        &families,
        installed.iter().map(|(n, f)| (n.as_str(), f.as_str())),
    )
    .into_iter()
    .map(|file| system.join(file))
    .filter(|file| file.is_file())
    .collect();
    if files.is_empty() {
        return Ok(None);
    }
    let folder = root.join(text_fonts::FOLDER_NAME);
    fs::create_dir_all(&folder)?;
    for file in files {
        let Some(name) = file.file_name() else {
            continue;
        };
        let target = folder.join(name);
        let size = fs::metadata(&file)?.len();
        if !fs::metadata(&target).is_ok_and(|t| t.is_file() && t.len() == size) {
            fs::copy(&file, &target)?;
        }
    }
    Ok(Some(folder))
}

pub fn memory_budget_bytes() -> i64 {
    let total = system::total_memory().unwrap_or_default();
    i64::try_from(total / 2).unwrap_or(i64::MAX).max(1)
}

#[cfg(windows)]
mod system {
    use std::env;
    use std::path::PathBuf;
    use std::ptr::{null, null_mut};

    use windows_sys::Win32::Foundation::{ERROR_MORE_DATA, ERROR_SUCCESS};
    use windows_sys::Win32::System::Registry::{
        HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ, REG_EXPAND_SZ, REG_SZ, RegCloseKey,
        RegEnumValueW, RegOpenKeyExW,
    };
    use windows_sys::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};

    const FONTS_KEY: &str = "SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion\\Fonts\0";
    const NAME_CHARS: usize = 16_384;
    const DATA_CHARS: usize = 32_768;

    pub fn total_memory() -> Option<u64> {
        // SAFETY: yapı sıfırdan geçerlidir, boyu doğru verilir ve çağrı boyunca canlıdır.
        unsafe {
            let mut status: MEMORYSTATUSEX = std::mem::zeroed();
            status.dwLength = size_of::<MEMORYSTATUSEX>() as u32;
            (GlobalMemoryStatusEx(&mut status) != 0).then_some(status.ullTotalPhys)
        }
    }

    pub fn fonts_folder() -> Option<PathBuf> {
        let folder = PathBuf::from(env::var_os("SystemRoot")?).join("Fonts");
        folder.is_dir().then_some(folder)
    }

    pub fn installed_fonts() -> Vec<(String, String)> {
        [HKEY_LOCAL_MACHINE, HKEY_CURRENT_USER]
            .into_iter()
            .flat_map(values)
            .filter(|(_, file)| !file.trim().is_empty())
            .collect()
    }

    fn values(hive: HKEY) -> Vec<(String, String)> {
        let path: Vec<u16> = FONTS_KEY.encode_utf16().collect();
        let mut key: HKEY = null_mut();
        // SAFETY: yol sıfırla biter, çıkış işaretçisi canlıdır.
        if unsafe { RegOpenKeyExW(hive, path.as_ptr(), 0, KEY_READ, &mut key) } != ERROR_SUCCESS {
            return Vec::new();
        }
        let mut found = Vec::new();
        let mut name = vec![0u16; NAME_CHARS];
        let mut data = vec![0u16; DATA_CHARS];
        for index in 0.. {
            let mut name_len = name.len() as u32;
            let mut data_bytes = (data.len() * 2) as u32;
            let mut kind = 0;
            // SAFETY: iki tampon da bildirilen boydadır, anahtar açıktır.
            let status = unsafe {
                RegEnumValueW(
                    key,
                    index,
                    name.as_mut_ptr(),
                    &mut name_len,
                    null(),
                    &mut kind,
                    data.as_mut_ptr().cast(),
                    &mut data_bytes,
                )
            };
            match status {
                ERROR_SUCCESS if kind == REG_SZ || kind == REG_EXPAND_SZ => {
                    let file = String::from_utf16_lossy(&data[..data_bytes as usize / 2]);
                    found.push((
                        String::from_utf16_lossy(&name[..name_len as usize]),
                        file.trim_end_matches('\0').to_owned(),
                    ));
                }
                ERROR_SUCCESS | ERROR_MORE_DATA => {}
                _ => break,
            }
        }
        // SAFETY: anahtar yukarıda açıldı ve bir kez kapatılıyor.
        unsafe { RegCloseKey(key) };
        found
    }
}

#[cfg(not(windows))]
mod system {
    use std::path::PathBuf;

    #[cfg(target_os = "macos")]
    pub fn total_memory() -> Option<u64> {
        let output = std::process::Command::new("/usr/sbin/sysctl")
            .args(["-n", "hw.memsize"])
            .output()
            .ok()?;
        String::from_utf8(output.stdout).ok()?.trim().parse().ok()
    }

    #[cfg(not(target_os = "macos"))]
    pub fn total_memory() -> Option<u64> {
        let text = std::fs::read_to_string("/proc/meminfo").ok()?;
        let line = text.lines().find_map(|l| l.strip_prefix("MemTotal:"))?;
        let kib: u64 = line.trim().trim_end_matches("kB").trim().parse().ok()?;
        Some(kib * 1024)
    }

    pub fn fonts_folder() -> Option<PathBuf> {
        None
    }

    pub fn installed_fonts() -> Vec<(String, String)> {
        Vec::new()
    }
}
