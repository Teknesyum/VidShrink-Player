use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use vidshrink_core::diagnostics::{
    self, LOG_BACKUP, LOG_FILE, LOG_FOLDER, RECORDER_LOG, ROTATE_AT,
};

pub fn folder(settings_path: &Path) -> PathBuf {
    settings_path.with_file_name(LOG_FOLDER)
}

pub fn append(folder: &Path, block: &str) -> io::Result<()> {
    fs::create_dir_all(folder)?;
    let guard = OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(false)
        .open(folder.join(".vidshrink-log.lock"))?;
    guard.lock()?;
    let file = folder.join(LOG_FILE);
    match fs::metadata(&file) {
        Ok(metadata) if metadata.len() >= ROTATE_AT => {
            fs::copy(&file, folder.join(LOG_BACKUP))?;
            fs::remove_file(&file)?;
        }
        Ok(_) => {}
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(error) => return Err(error),
    }
    let mut output = OpenOptions::new().create(true).append(true).open(file)?;
    output.write_all(diagnostics::reduce_paths(block).as_bytes())
}

pub fn read(folder: &Path) -> String {
    fs::read_to_string(folder.join(LOG_FILE))
        .map(|text| diagnostics::reduce_paths(&text))
        .unwrap_or_default()
}

pub fn write_recording(folder: &Path, text: &str) -> io::Result<PathBuf> {
    if folder.as_os_str().is_empty() {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    fs::create_dir_all(folder)?;
    let file = folder.join(RECORDER_LOG);
    fs::write(&file, native_lines(&diagnostics::reduce_paths(text)))?;
    Ok(file)
}

fn native_lines(text: &str) -> String {
    if cfg!(windows) {
        text.replace("\r\n", "\n").replace('\n', "\r\n")
    } else {
        text.to_owned()
    }
}

pub(crate) fn encode_pass(
    folder: &Path,
    args: &[String],
    version: &str,
    code: i32,
    seconds: f64,
    stderr: &[String],
) {
    let time = jiff::Zoned::now()
        .strftime("%Y-%m-%d %H:%M:%S %:z")
        .to_string();
    let command = diagnostics::command_line("ffmpeg", args);
    let block = diagnostics::block(
        &time,
        &command,
        option_env!("VIDSHRINK_RELEASE_VERSION").unwrap_or(env!("CARGO_PKG_VERSION")),
        version,
        code,
        seconds,
        stderr,
    );
    let _ = append(folder, &native_lines(&block));
}
