use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::fs::{self, File, Metadata};
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use sha2::{Digest, Sha256};
use vidshrink_core::json::Json;
use vidshrink_core::metin::upper;
use vidshrink_core::update::ManifestFile;
use vidshrink_core::update::moment::UNIX_EPOCH_TICKS;

use crate::files::{read_text, write_text};

fn hex(bytes: &[u8]) -> String {
    bytes.iter().fold(String::new(), |mut out, byte| {
        let _ = write!(out, "{byte:02x}");
        out
    })
}

pub fn hash_bytes(bytes: &[u8]) -> String {
    hex(&Sha256::digest(bytes))
}

pub fn hash_file(path: &Path) -> io::Result<String> {
    let mut file = File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buffer = vec![0; 64 * 1024];
    loop {
        match file.read(&mut buffer)? {
            0 => return Ok(hex(&hasher.finalize())),
            read => hasher.update(&buffer[..read]),
        }
    }
}

pub fn local_path(folder: &Path, manifest_path: &str) -> PathBuf {
    manifest_path
        .split('/')
        .fold(folder.to_owned(), |path, part| path.join(part))
}

pub fn changed_files(
    folder: &Path,
    files: &[ManifestFile],
    cache: &mut HashCache,
) -> io::Result<Vec<ManifestFile>> {
    let mut changed = Vec::new();
    for file in files {
        let local = local_path(folder, &file.path);
        let same = match fs::metadata(&local) {
            Ok(info) if info.is_file() && i64::try_from(info.len()) == Ok(file.size) => {
                cache.hash(&local)?.eq_ignore_ascii_case(&file.sha256)
            }
            Ok(_) => false,
            Err(e) if e.kind() == io::ErrorKind::NotFound => false,
            Err(e) => return Err(e),
        };
        if !same {
            changed.push(file.clone());
        }
    }
    Ok(changed)
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Entry {
    path: String,
    size: u64,
    ticks: i64,
    sha256: String,
}

#[derive(Debug, Default)]
pub struct HashCache {
    path: Option<PathBuf>,
    entries: BTreeMap<String, Entry>,
    dirty: bool,
    pub hits: usize,
    pub misses: usize,
}

impl HashCache {
    pub fn open(path: &Path) -> Self {
        let entries = read_text(path)
            .ok()
            .and_then(|text| Json::parse(&text).ok())
            .and_then(|root| read_entries(&root))
            .unwrap_or_default();
        Self {
            path: Some(path.to_owned()),
            entries,
            ..Self::default()
        }
    }

    pub fn hash(&mut self, path: &Path) -> io::Result<String> {
        let info = fs::metadata(path)?;
        let (size, ticks) = (info.len(), modified_ticks(&info)?);
        let name = path.to_string_lossy();
        let key = upper(&name);
        if let Some(entry) = self.entries.get(&key)
            && (entry.size, entry.ticks) == (size, ticks)
        {
            self.hits += 1;
            return Ok(entry.sha256.clone());
        }
        self.misses += 1;
        let sha256 = hash_file(path)?;
        let entry = Entry {
            path: name.into_owned(),
            size,
            ticks,
            sha256: sha256.clone(),
        };
        self.entries.insert(key, entry);
        self.dirty = true;
        Ok(sha256)
    }

    pub fn save(&mut self) -> io::Result<()> {
        let Some(path) = self.path.as_deref().filter(|_| self.dirty) else {
            return Ok(());
        };
        let members = self
            .entries
            .values()
            .map(|e| {
                let entry = Json::Obj(vec![
                    ("size".to_owned(), Json::Num(e.size.to_string())),
                    ("ticks".to_owned(), e.ticks.into()),
                    ("sha256".to_owned(), e.sha256.as_str().into()),
                ]);
                (e.path.clone(), entry)
            })
            .collect();
        write_text(path, &Json::Obj(members).to_indented())?;
        self.dirty = false;
        Ok(())
    }
}

fn read_entries(root: &Json) -> Option<BTreeMap<String, Entry>> {
    root.members()?
        .iter()
        .map(|(path, value)| {
            let entry = Entry {
                path: path.clone(),
                size: whole(value.get("size")?)?,
                ticks: whole(value.get("ticks")?)?,
                sha256: value.get("sha256")?.as_str()?.to_owned(),
            };
            Some((upper(path), entry))
        })
        .collect()
}

fn whole<T: std::str::FromStr>(value: &Json) -> Option<T> {
    match value {
        Json::Num(raw) => raw.parse().ok(),
        _ => None,
    }
}

fn modified_ticks(info: &Metadata) -> io::Result<i64> {
    let ticks = match info.modified()?.duration_since(UNIX_EPOCH) {
        Ok(after) => (after.as_nanos() / 100) as i64,
        Err(before) => -(before.duration().as_nanos().div_ceil(100) as i64),
    };
    Ok(UNIX_EPOCH_TICKS + ticks)
}
