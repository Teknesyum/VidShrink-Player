use std::collections::HashMap;
use std::fmt::Write;
use std::path::{Path, PathBuf};
use std::{env, fs};

fn sorted(folder: &Path) -> Vec<PathBuf> {
    let mut entries: Vec<PathBuf> = fs::read_dir(folder)
        .unwrap_or_else(|e| panic!("{}: {e}", folder.display()))
        .map(|entry| entry.expect("dil klasörü okunmalı").path())
        .collect();
    entries.sort_by_key(|path| path.file_name().map(|n| n.to_string_lossy().to_lowercase()));
    entries
}

fn main() {
    let here = PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").expect("cargo verir"));
    let root = here.join("../../../src/VidShrink.App/Locales");
    let own = here.join("metinler");
    println!("cargo:rerun-if-changed={}", root.display());
    println!("cargo:rerun-if-changed={}", own.display());
    let mut out = String::from("static LANGUAGES: &[Source] = &[\n");
    for folder in sorted(&root).iter().filter(|p| p.is_dir()) {
        let code = folder.file_name().unwrap_or_default().to_string_lossy();
        let mut files = String::new();
        let mut texts: HashMap<String, String> = HashMap::new();
        let extra = own.join(format!("{code}.json"));
        for file in sorted(folder).into_iter().chain([extra]) {
            if file.extension().is_none_or(|e| e != "json") || !file.is_file() {
                continue;
            }
            let text = fs::read_to_string(&file).expect("dil dosyası UTF-8 olmalı");
            let body = text.trim_start_matches('\u{feff}');
            let read: HashMap<String, String> =
                serde_json::from_str(body).unwrap_or_else(|e| panic!("{}: {e}", file.display()));
            texts.extend(read);
            let path = file.canonicalize().expect("dil dosyası yolu çözülmeli");
            write!(files, "include_str!({path:?}), ").expect("yazı belleğe sığar");
        }
        let text = |key: &str| {
            texts
                .get(key)
                .unwrap_or_else(|| panic!("{code}: {key} yok"))
        };
        let name = text("main.language.name");
        let unreviewed = text("main.language.unreviewed");
        writeln!(
            out,
            "Source {{ code: {code:?}, name: {name:?}, unreviewed: {unreviewed:?}, files: &[{files}] }},"
        )
        .expect("yazı belleğe sığar");
    }
    out.push_str("];\n");
    let target = PathBuf::from(env::var_os("OUT_DIR").expect("cargo verir"));
    fs::write(target.join("languages.rs"), out).expect("üretilen dosya yazılmalı");
}
