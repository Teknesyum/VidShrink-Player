#![cfg_attr(windows, windows_subsystem = "windows")]

#[cfg(windows)]
mod windows;

#[cfg(windows)]
fn main() {
    std::process::exit(windows::main());
}

#[cfg(not(windows))]
fn main() {
    eprintln!("Başlatıcı yalnız Windows'ta kullanılır.");
    std::process::exit(1);
}
