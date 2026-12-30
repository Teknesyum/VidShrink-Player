use std::io;
use std::path::{Path, PathBuf};
use vidshrink_core::playlist::{self as core_playlist, PathStyle, PlaylistEntry};

const MEDIA_EXTENSIONS: [&str; 19] = [
    "mp4", "mkv", "webm", "mov", "avi", "m4v", "ts", "mts", "m2ts", "flv", "wmv", "mpg", "mpeg",
    "mp3", "flac", "wav", "m4a", "ogg", "opus",
];

pub fn is_media_file(path: &Path) -> bool {
    path.is_file()
        && path
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|ext| MEDIA_EXTENSIONS.iter().any(|m| ext.eq_ignore_ascii_case(m)))
}

pub fn collect_media_paths(inputs: &[PathBuf]) -> Vec<PathBuf> {
    let mut out = Vec::new();
    for path in inputs {
        if path.is_dir() {
            let mut entries: Vec<PathBuf> = std::fs::read_dir(path)
                .ok()
                .into_iter()
                .flat_map(|rd| rd.flatten())
                .map(|e| e.path())
                .filter(|p| is_media_file(p))
                .collect();
            entries.sort_by_key(|p| {
                p.file_name()
                    .map(|n| n.to_string_lossy().to_ascii_lowercase())
                    .unwrap_or_default()
            });
            out.extend(entries);
        } else if is_media_file(path) {
            out.push(path.clone());
        }
    }
    out
}

pub fn find_folder_neighbor(current: &Path, backward: bool) -> Option<PathBuf> {
    let dir = current.parent()?;
    let mut siblings: Vec<PathBuf> = std::fs::read_dir(dir)
        .ok()?
        .flatten()
        .map(|e| e.path())
        .filter(|p| is_media_file(p))
        .collect();
    siblings.sort_by_key(|p| {
        p.file_name()
            .map(|n| n.to_string_lossy().to_ascii_lowercase())
            .unwrap_or_default()
    });
    let current_canon = current.canonicalize().ok();
    let idx = siblings.iter().position(|p| {
        if let Some(ref c) = current_canon {
            p.canonicalize().ok().as_ref() == Some(c)
        } else {
            p == current
        }
    })?;
    if backward {
        idx.checked_sub(1).and_then(|i| siblings.get(i).cloned())
    } else {
        siblings.get(idx + 1).cloned()
    }
}

pub fn parse_playlist_bytes(bytes: &[u8], extension: &str, base_dir: &Path) -> Vec<PathBuf> {
    let text = core_playlist::decode(bytes, 1254);
    parse_playlist_text(&text, extension, base_dir)
}

pub fn parse_playlist_text(text: &str, extension: &str, base_dir: &Path) -> Vec<PathBuf> {
    let folder = base_dir.to_string_lossy();
    core_playlist::parse(text, extension, &folder, PathStyle::NATIVE)
        .into_iter()
        .map(PathBuf::from)
        .collect()
}

pub fn read_playlist_file(path: &Path) -> io::Result<Vec<PathBuf>> {
    let bytes = std::fs::read(path)?;
    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("m3u8");
    let base = path.parent().unwrap_or_else(|| Path::new("."));
    Ok(parse_playlist_bytes(&bytes, ext, base))
}

pub fn format_m3u8(items: &[PathBuf], base_dir: Option<&Path>) -> String {
    let entries: Vec<PlaylistEntry> = items
        .iter()
        .map(|p| PlaylistEntry::new(p.to_string_lossy().into_owned()))
        .collect();
    let folder = base_dir
        .map(|d| d.to_string_lossy().into_owned())
        .unwrap_or_default();
    core_playlist::format(&entries, &folder, PathStyle::NATIVE)
}

pub fn write_m3u8_file(path: &Path, items: &[PathBuf]) -> io::Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let content = format_m3u8(items, path.parent());
    std::fs::write(path, content)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn playlist_roundtrip_uses_core_parser_and_formatter() {
        let dir = std::env::temp_dir().join(format!("vidshrink-pl-rt-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("mkdir");
        let a = dir.join("one.mp4");
        let b = dir.join("sub").join("two.mkv");
        let m3u_path = dir.join("list.m3u8");
        write_m3u8_file(&m3u_path, &[a.clone(), b.clone()]).expect("write m3u8");
        let reloaded = read_playlist_file(&m3u_path).expect("read m3u8");
        assert_eq!(reloaded, vec![a.clone(), b.clone()]);

        let pls = "[playlist]\nFile1=one.mp4\nTitle1=Clip\nFile2=sub/two.mkv\nNumberOfEntries=2\n";
        let from_pls = parse_playlist_text(pls, "pls", &dir);
        assert_eq!(from_pls, vec![a, b]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn finds_sorted_previous_and_next_media_files() {
        let dir = std::env::temp_dir().join(format!("vidshrink-playlist-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("mkdir");
        let a = dir.join("a_first.mp4");
        let b = dir.join("B_second.mkv");
        let c = dir.join("c_third.webm");
        let txt = dir.join("notes.txt");
        for f in [&a, &b, &c, &txt] {
            std::fs::write(f, b"x").expect("write");
        }
        assert_eq!(find_folder_neighbor(&a, true), None);
        assert_eq!(
            find_folder_neighbor(&a, false).as_deref(),
            Some(b.as_path())
        );
        assert_eq!(find_folder_neighbor(&b, true).as_deref(), Some(a.as_path()));
        assert_eq!(
            find_folder_neighbor(&b, false).as_deref(),
            Some(c.as_path())
        );
        assert_eq!(find_folder_neighbor(&c, false), None);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
