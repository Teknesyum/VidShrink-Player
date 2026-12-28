use std::fs;
use std::path::{Path, PathBuf};

fn rust_files(dir: &Path, found: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(dir).expect("klasör okunur").flatten() {
        let path = entry.path();
        if path.is_dir() {
            rust_files(&path, found);
        } else if path.extension().is_some_and(|e| e == "rs") {
            found.push(path);
        }
    }
}

fn double_encoded(text: &str) -> bool {
    let chars: Vec<char> = text.chars().collect();
    chars.windows(2).any(|pair| {
        matches!(pair[0], '\u{c3}' | '\u{c4}' | '\u{c5}' | '\u{c2}' | '\u{e2}')
            && matches!(pair[1] as u32, 0x80..=0xbf | 0x152..=0x178 | 0x192 | 0x2c6 | 0x2dc | 0x2013..=0x2122)
    })
}

#[test]
fn kaynaklarda_cift_kodlanmis_harf_yok() {
    assert!(double_encoded("Oynat\u{c4}\u{b1}c\u{c4}\u{b1}"));
    assert!(!double_encoded("Oynatıcı Düzenleyici Küçült Â şey"));
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("crates klasörü");
    let mut files = Vec::new();
    rust_files(root, &mut files);
    assert!(files.len() > 30, "yalnız {} kaynak bulundu", files.len());
    let broken: Vec<_> = files
        .iter()
        .filter(|f| double_encoded(&fs::read_to_string(f).expect("UTF-8 kaynak")))
        .collect();
    assert!(broken.is_empty(), "Türkçe harfleri bozuk: {broken:?}");
}
