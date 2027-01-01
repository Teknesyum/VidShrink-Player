use std::io::{self, Cursor, Write};
use std::path::Path;

use vidshrink_core::diagnostics::{LOG_BACKUP, LOG_FILE, reduce_paths};
use vidshrink_core::engine::codec::HostPlatform;
use vidshrink_core::support::{SYSTEM_FILE, SystemInfo, hide_home, system_info};
use vidshrink_core::update::names;
use zip::{CompressionMethod, ZipWriter, write::SimpleFileOptions};

pub fn current_system_info(version: &str, settings_file: &Path) -> String {
    use std::env::{self, consts};
    let platform = HostPlatform::current();
    let architecture = match consts::ARCH {
        "x86_64" => "x64",
        "aarch64" => "arm64",
        other => other,
    };
    let home = env::var(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).unwrap_or_default();
    let log = settings_file
        .with_file_name(vidshrink_core::diagnostics::LOG_FOLDER)
        .join(LOG_FILE);
    let culture = culture();
    system_info(&SystemInfo {
        version,
        os: &format!("{} ({})", consts::OS, consts::ARCH),
        rid: &names::rid(platform, architecture),
        runtime: "Rust",
        culture: &culture,
        log_path: &hide_home(&log.to_string_lossy(), &home, cfg!(windows)),
        health: &crate::store::load_health(
            &settings_file.with_file_name(vidshrink_core::update::health::FILE_NAME),
        ),
    })
}

#[cfg(windows)]
pub fn culture() -> String {
    use windows_sys::Win32::Globalization::GetUserDefaultLocaleName;
    let mut buffer = [0u16; 85];
    // SAFETY: tampon bildirilen boydadır.
    let length = unsafe { GetUserDefaultLocaleName(buffer.as_mut_ptr(), buffer.len() as i32) };
    String::from_utf16_lossy(&buffer[..(length.max(1) - 1) as usize])
}

#[cfg(not(windows))]
pub fn culture() -> String {
    ["LC_ALL", "LC_MESSAGES", "LANG"]
        .into_iter()
        .find_map(|key| std::env::var(key).ok().filter(|value| !value.is_empty()))
        .unwrap_or_default()
}

pub fn write_package(output: &Path, log_folder: &Path, summary: &str) -> io::Result<()> {
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    zip.start_file(SYSTEM_FILE, options)?;
    zip.write_all(redact_summary(summary).as_bytes())?;
    for name in [LOG_FILE, LOG_BACKUP] {
        let text = match crate::files::read_text(&log_folder.join(name)) {
            Ok(text) => text,
            Err(error) if error.kind() == io::ErrorKind::NotFound => continue,
            Err(error) => return Err(error),
        };
        zip.start_file(name, options)?;
        zip.write_all(reduce_paths(&text).as_bytes())?;
    }
    crate::files::write_bytes(output, &zip.finish()?.into_inner())
}

fn redact_summary(summary: &str) -> String {
    summary
        .split_inclusive('\n')
        .map(|line| {
            if line.starts_with("log: ~/") || line.starts_with("log: ~\\") {
                line.to_owned()
            } else {
                reduce_paths(line)
            }
        })
        .collect()
}
