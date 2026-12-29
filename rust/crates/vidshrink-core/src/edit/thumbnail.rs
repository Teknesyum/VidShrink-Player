use super::{EditError, number, seconds};

pub fn arguments(source: &str, source_tick: i64, height: i32) -> Result<Vec<String>, EditError> {
    if source.is_empty() {
        return Err(EditError::Path);
    }
    if height <= 0 {
        return Err(EditError::FrameSize);
    }
    let filter = format!("scale=-2:{height},format=rgb24");
    Ok([
        "-hide_banner",
        "-nostdin",
        "-v",
        "error",
        "-threads",
        "1",
        "-ss",
        &number(seconds(source_tick.max(0))),
        "-i",
        source,
        "-map",
        "0:v:0",
        "-an",
        "-sn",
        "-dn",
        "-frames:v",
        "1",
        "-vf",
        &filter,
        "-threads",
        "1",
        "-c:v",
        "png",
        "-f",
        "image2pipe",
        "pipe:1",
    ]
    .map(str::to_owned)
    .to_vec())
}
