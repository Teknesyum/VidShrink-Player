use std::path::{Path, PathBuf};
use std::{env, fs};

const VERSION_VARIABLE: &str = "VIDSHRINK_RELEASE_VERSION";
const COMMIT_VARIABLE: &str = "VIDSHRINK_RELEASE_COMMIT";

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Manifest {
    Embedded,
    FromDependency,
}

pub fn embed(file: &str, title: &str, manifest: Manifest) {
    println!("cargo:rerun-if-env-changed={VERSION_VARIABLE}");
    println!("cargo:rerun-if-env-changed={COMMIT_VARIABLE}");
    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let own = Path::new(env!("CARGO_MANIFEST_DIR"));
    let icon = own.join("../../../src/VidShrink.App/Assets/VidShrink.ico");
    let xml = own.join("src/app.manifest");
    println!("cargo:rerun-if-changed={}", icon.display());
    println!("cargo:rerun-if-changed={}", xml.display());
    let version = set(VERSION_VARIABLE)
        .unwrap_or_else(|| env::var("CARGO_PKG_VERSION").expect("CARGO_PKG_VERSION"));
    let script = script(
        file,
        title,
        &version,
        set(COMMIT_VARIABLE).as_deref(),
        &icon,
        (manifest == Manifest::Embedded).then_some(xml.as_path()),
    );
    let target = PathBuf::from(env::var_os("OUT_DIR").expect("OUT_DIR")).join("kimlik.rc");
    fs::write(&target, script).expect("kimlik.rc yazılamadı");
    embed_resource::compile(&target, embed_resource::NONE)
        .manifest_required()
        .unwrap();
}

fn set(name: &str) -> Option<String> {
    env::var(name).ok().filter(|value| !value.trim().is_empty())
}

fn numbers(version: &str) -> [u16; 4] {
    let mut parts = [0; 4];
    let core = version.split(['-', '+']).next().unwrap_or("");
    for (slot, part) in parts.iter_mut().zip(core.split('.')) {
        *slot = part
            .parse()
            .unwrap_or_else(|_| panic!("sürüm sayı değil: {version}"));
    }
    parts
}

fn script(
    file: &str,
    title: &str,
    version: &str,
    commit: Option<&str>,
    icon: &Path,
    manifest: Option<&Path>,
) -> String {
    let path = |value: &Path| value.display().to_string().replace('\\', "/");
    let [a, b, c, d] = numbers(version);
    let product = match commit {
        Some(commit) => format!("{version}+{commit}"),
        None => version.to_owned(),
    };
    let mut text = format!("#pragma code_page(65001)\n1 ICON \"{}\"\n", path(icon));
    if let Some(manifest) = manifest {
        text += &format!("1 24 \"{}\"\n", path(manifest));
    }
    text += &format!(
        "1 VERSIONINFO\nFILEVERSION {a},{b},{c},{d}\nPRODUCTVERSION {a},{b},{c},{d}\n\
         FILEOS 0x40004\nFILETYPE 0x1\nBEGIN\nBLOCK \"StringFileInfo\"\nBEGIN\nBLOCK \"000004b0\"\nBEGIN\n"
    );
    for (name, value) in [
        ("CompanyName", "Teknesyum"),
        ("FileDescription", title),
        ("FileVersion", &format!("{a}.{b}.{c}.{d}")),
        ("InternalName", file),
        ("LegalCopyright", "Copyright (c) Teknesyum"),
        ("OriginalFilename", file),
        ("ProductName", "VidShrink"),
        ("ProductVersion", &product),
    ] {
        text += &format!("VALUE \"{name}\", \"{value}\"\n");
    }
    text + "END\nEND\nBLOCK \"VarFileInfo\"\nBEGIN\nVALUE \"Translation\", 0, 1200\nEND\nEND\n"
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn surum_dort_sayiya_acilir() {
        assert_eq!(numbers("0.0.4"), [0, 0, 4, 0]);
        assert_eq!(numbers("1.2.3-deneme.1"), [1, 2, 3, 0]);
    }

    #[test]
    fn bildirim_yalniz_istenince_yazilir() {
        let icon = Path::new(r"C:\a\b.ico");
        let xml = Path::new(r"C:\a\c.xml");
        let with = script("x.exe", "X", "0.0.4", Some("abc1234"), icon, Some(xml));
        assert!(with.contains("1 ICON \"C:/a/b.ico\"\n1 24 \"C:/a/c.xml\"\n"));
        assert!(with.contains("\"ProductVersion\", \"0.0.4+abc1234\""));
        assert!(!script("x.exe", "X", "0.0.4", None, icon, None).contains("1 24"));
    }
}
