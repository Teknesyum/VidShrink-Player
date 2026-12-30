use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom};
use std::path::Path;

pub const CHUNK_BYTES: usize = 64 * 1024;
pub const MINIMUM_BYTES: u64 = 2 * CHUNK_BYTES as u64;

pub fn of_file(path: &Path) -> Option<String> {
    let mut file = File::open(path).ok()?;
    let length = file.metadata().ok()?.len();
    compute(&mut file, length).ok()?
}

pub fn compute(source: &mut (impl Read + Seek), length: u64) -> io::Result<Option<String>> {
    if length < MINIMUM_BYTES {
        return Ok(None);
    }
    let mut sum = length;
    let mut block = vec![0; CHUNK_BYTES];
    for start in [0, length - CHUNK_BYTES as u64] {
        source.seek(SeekFrom::Start(start))?;
        match source.read_exact(&mut block) {
            Err(error) if error.kind() == io::ErrorKind::UnexpectedEof => return Ok(None),
            read => read?,
        }
        sum = block
            .as_chunks::<8>()
            .0
            .iter()
            .fold(sum, |sum, word| sum.wrapping_add(u64::from_le_bytes(*word)));
    }
    Ok(Some(format!("{sum:016x}")))
}
