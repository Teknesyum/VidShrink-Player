use std::path::{MAIN_SEPARATOR, Path};

use super::RecorderError;
use crate::{RecorderContainer, RecorderRequest, args};

const CAPTURE_MARK: &str = ".yakalama";

pub fn extension(container: RecorderContainer) -> &'static str {
    match container {
        RecorderContainer::Mp4 => "mp4",
        RecorderContainer::Mkv => "mkv",
        RecorderContainer::Mov => "mov",
        RecorderContainer::Gif => "gif",
    }
}

fn name_start(path: &str) -> usize {
    let drive_end = if cfg!(windows) && path.as_bytes().get(1) == Some(&b':') {
        2
    } else {
        0
    };
    path.rfind(std::path::is_separator)
        .map_or(drive_end, |index| index + 1)
}

fn file_name(path: &str) -> &str {
    &path[name_start(path)..]
}

fn stem(path: &str) -> &str {
    let name = file_name(path);
    name.rsplit_once('.').map_or(name, |(stem, _)| stem)
}

pub(super) fn path_extension(path: &str) -> &str {
    let name = file_name(path);
    name.rfind('.')
        .filter(|&i| i + 1 < name.len())
        .map_or("", |i| &name[i..])
}

pub fn container_of(path: &str) -> Option<RecorderContainer> {
    let value = if path.contains('.') {
        path_extension(path)
    } else {
        path
    };
    match value.trim_start_matches('.').to_ascii_lowercase().as_str() {
        "mp4" => Some(RecorderContainer::Mp4),
        "mkv" => Some(RecorderContainer::Mkv),
        "mov" => Some(RecorderContainer::Mov),
        "gif" => Some(RecorderContainer::Gif),
        _ => None,
    }
}

fn sibling_path(path: &str, file_name: &str) -> String {
    let start = name_start(path);
    if Path::new(file_name).has_root() {
        return file_name.to_owned();
    }
    let folder = &path[..start];
    let folder = folder.trim_end_matches(std::path::is_separator);
    if folder.is_empty() && start == 0 {
        file_name.to_owned()
    } else if folder.is_empty() {
        format!("{MAIN_SEPARATOR}{file_name}")
    } else if cfg!(windows) && start == 2 && folder.ends_with(':') {
        format!("{folder}{file_name}")
    } else {
        format!("{folder}{MAIN_SEPARATOR}{file_name}")
    }
}

pub fn capture_container(container: RecorderContainer) -> RecorderContainer {
    if container == RecorderContainer::Gif {
        RecorderContainer::Mkv
    } else {
        container
    }
}

pub fn capture_path(path: &str, container: RecorderContainer) -> String {
    if container != RecorderContainer::Gif || path.trim().is_empty() {
        return path.to_owned();
    }
    sibling_path(path, &format!("{}.gif-kayit.mkv", stem(path)))
}

pub fn captures_in_matroska(request: &RecorderRequest) -> bool {
    matches!(
        request.container,
        RecorderContainer::Mp4 | RecorderContainer::Mov
    )
}

pub fn matroska_capture_path(path: &str) -> String {
    sibling_path(path, &format!("{}{CAPTURE_MARK}.mkv", stem(path)))
}

pub fn matroska_delivery_path(path: &str, extension: &str) -> String {
    let mut stem = stem(path).to_owned();
    if let Some(index) = stem.rfind(CAPTURE_MARK) {
        stem.replace_range(index..index + CAPTURE_MARK.len(), "");
    }
    sibling_path(path, &format!("{stem}{extension}"))
}

pub fn is_matroska_capture(path: &str) -> bool {
    file_name(path)
        .to_ascii_lowercase()
        .ends_with(".yakalama.mkv")
}

pub fn sibling_target(path: &str, extension: &str, mut exists: impl FnMut(&str) -> bool) -> String {
    let stem = stem(path);
    let first = sibling_path(path, &format!("{stem}{extension}"));
    disambiguate(path, stem, extension, first, &mut exists)
}

fn disambiguate(
    path: &str,
    stem: &str,
    extension: &str,
    mut candidate: String,
    exists: &mut impl FnMut(&str) -> bool,
) -> String {
    let mut index = 2;
    while exists(&candidate) {
        candidate = sibling_path(path, &format!("{stem}_{index}{extension}"));
        index += 1;
    }
    candidate
}

pub fn remux_target(path: &str, exists: impl FnMut(&str) -> bool) -> String {
    sibling_target(path, ".mp4", exists)
}

pub fn recovery_target(
    path: &str,
    container: RecorderContainer,
    mut exists: impl FnMut(&str) -> bool,
) -> String {
    let extension = if container == RecorderContainer::Mov {
        ".mov"
    } else {
        ".mp4"
    };
    let first = matroska_delivery_path(path, extension);
    disambiguate(&first, stem(&first), extension, first.clone(), &mut exists)
}

pub fn build_matroska_delivery(source: &str, target: &str) -> Vec<String> {
    args([
        "-hide_banner",
        "-y",
        "-nostdin",
        "-i",
        source,
        "-map",
        "0",
        "-c",
        "copy",
        "-movflags",
        "+faststart",
        target,
    ])
}

pub fn build_remux_to_mp4(source: &str, target: &str) -> Result<Vec<String>, RecorderError> {
    if source.trim().is_empty() {
        return Err(RecorderError::MissingPath(
            "Source path is required. (Parameter 'source')",
        ));
    }
    if container_of(target) != Some(RecorderContainer::Mp4) {
        return Err(RecorderError::InvalidRemuxTarget);
    }
    Ok(build_matroska_delivery(source, target))
}

pub fn survives_kill(container: RecorderContainer) -> bool {
    container == RecorderContainer::Mkv
}
