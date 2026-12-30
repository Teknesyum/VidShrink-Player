use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::thread;
use std::time::Duration;

use crate::{
    RecorderRequest, arguments,
    session::{
        Cancel, RecordingBackend,
        files::{Stage, check_cancel, invalid, publish, run, text, vacant},
    },
};

const PNG_START: &[u8] = b"\x89PNG\r\n\x1a\n";
const PNG_END: &[u8] = b"\0\0\0\0IEND\xaeB\x60\x82";

pub fn capture(
    backend: &mut impl RecordingBackend,
    request: &RecorderRequest,
    output: &Path,
    cancel: &Cancel,
) -> io::Result<PathBuf> {
    let target = std::path::absolute(output)?;
    vacant(&target)?;
    check_cancel(cancel)?;
    let extension = target
        .extension()
        .and_then(|extension| extension.to_str())
        .filter(|extension| {
            ["png", "jpg", "jpeg"]
                .iter()
                .any(|value| extension.eq_ignore_ascii_case(value))
        })
        .ok_or_else(|| invalid("snapshot must be PNG or JPEG"))?;
    let mut stage = Stage::new(&target)?;
    let temporary = stage.path.join("snapshot").with_extension(extension);
    let result = (|| {
        let command = arguments::build_snapshot(request, text(&temporary)?)
            .map_err(|error| invalid(error.to_string()))?;
        run(backend, &command, &temporary, cancel)?;
        publish(&temporary, &target, cancel)
    })();
    let cleanup = stage.remove();
    result.and(cleanup)?;
    Ok(target)
}

pub fn copy_device_frame(source: &Path, output: &Path, cancel: &Cancel) -> io::Result<PathBuf> {
    let target = std::path::absolute(output)?;
    if !target
        .extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| extension.eq_ignore_ascii_case("png"))
    {
        return Err(invalid("saved camera frame must be PNG"));
    }
    vacant(&target)?;
    for attempt in 0..6 {
        check_cancel(cancel)?;
        if let Ok(data) = fs::read(source)
            && data.starts_with(PNG_START)
            && data.ends_with(PNG_END)
        {
            let mut stage = Stage::new(&target)?;
            let staged = stage.path.join("frame.png");
            let result = fs::write(&staged, data).and_then(|()| publish(&staged, &target, cancel));
            let cleanup = stage.remove();
            result.and(cleanup)?;
            return Ok(target);
        }
        if attempt < 5 {
            thread::sleep(Duration::from_millis(120));
        }
    }
    Err(io::Error::new(
        io::ErrorKind::WouldBlock,
        "no complete camera frame yet",
    ))
}
