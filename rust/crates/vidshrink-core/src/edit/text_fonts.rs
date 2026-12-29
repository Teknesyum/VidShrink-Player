use crate::metin::upper;

pub const FOLDER_NAME: &str = "fonts";

const STYLES: [&str; 7] = [
    "Bold",
    "Italic",
    "Bold Italic",
    "Regular",
    "Kalın",
    "İtalik",
    "Kalın İtalik",
];

fn matches(face: &str, family: &str) -> bool {
    match face.strip_prefix(family) {
        Some("") => true,
        Some(rest) => rest
            .strip_prefix(' ')
            .is_some_and(|style| STYLES.iter().any(|s| upper(s) == style)),
        None => false,
    }
}

pub fn files_for<'a>(
    families: &[&str],
    installed: impl IntoIterator<Item = (&'a str, &'a str)>,
) -> Vec<&'a str> {
    let wanted: Vec<String> = families
        .iter()
        .map(|f| upper(f.trim()))
        .filter(|f| !f.is_empty())
        .collect();
    let mut files: Vec<&str> = Vec::new();
    for (name, file) in installed {
        let bare = match name.rfind(" (") {
            Some(at) if at > 0 && name.ends_with(')') => &name[..at],
            _ => name,
        };
        let bare = upper(bare);
        let hit = bare
            .split(" & ")
            .map(str::trim)
            .filter(|face| !face.is_empty())
            .any(|face| wanted.iter().any(|family| matches(face, family)));
        if hit && !files.iter().any(|f| upper(f) == upper(file)) {
            files.push(file);
        }
    }
    files
}
