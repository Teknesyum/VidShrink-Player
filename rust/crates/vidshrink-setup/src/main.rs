#[cfg(windows)]
mod windows;

#[cfg(windows)]
fn main() {
    std::process::exit(windows::main());
}

#[cfg(not(windows))]
fn main() {
    eprintln!("Kurucu yalnız Windows'ta kullanılır.");
    std::process::exit(1);
}
