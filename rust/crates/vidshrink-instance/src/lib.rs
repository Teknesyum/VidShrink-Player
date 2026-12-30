pub mod channel;
pub mod control;
pub mod window;

#[cfg_attr(windows, path = "windows.rs")]
#[cfg_attr(unix, path = "unix.rs")]
mod platform;

use std::io;

pub use channel::SingleInstance;
pub use control::{ControlDispatcher, ControlHost};
pub use window::WindowSession;

const MAX_LINE: usize = 1 << 20;

fn line_text(mut line: Vec<u8>) -> io::Result<String> {
    let end = line
        .iter()
        .position(|b| *b == b'\n')
        .ok_or(io::ErrorKind::UnexpectedEof)?;
    line.truncate(end);
    if line.last() == Some(&b'\r') {
        line.pop();
    }
    String::from_utf8(line).map_err(|_| io::ErrorKind::InvalidData.into())
}
