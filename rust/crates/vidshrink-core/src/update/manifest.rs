use super::moment::Moment;
use crate::json::Json;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ManifestFile {
    pub path: String,
    pub sha256: String,
    pub size: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Manifest {
    pub version: String,
    pub commit: String,
    pub built: Option<Moment>,
    pub rid: String,
    pub files: Vec<ManifestFile>,
    pub launcher: Vec<ManifestFile>,
    pub shell: Vec<ManifestFile>,
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ManifestError {
    #[error("manifest çözümlenemedi")]
    Malformed,
    #[error("manifestte sürüm yok")]
    MissingVersion,
    #[error("manifestte dosya yolu ya da özeti boş")]
    BlankFile,
    #[error("manifestteki yol kurulum klasörünün dışına çıkıyor: {0}")]
    UnsafePath(String),
}

pub fn parse(text: &str) -> Result<Manifest, ManifestError> {
    let root = Json::parse(text).map_err(|_| ManifestError::Malformed)?;
    if root.members().is_none() {
        return Err(ManifestError::Malformed);
    }
    let built = match root.get("built") {
        Some(Json::Str(text)) => Some(Moment::parse(text).ok_or(ManifestError::Malformed)?),
        _ => None,
    };
    Ok(Manifest {
        version: text_of(root.get("version"))?.ok_or(ManifestError::MissingVersion)?,
        commit: text_of(root.get("commit"))?.unwrap_or_default(),
        built,
        rid: text_of(root.get("rid"))?.unwrap_or_default(),
        files: file_list(&root, "files")?,
        launcher: file_list(&root, "launcher")?,
        shell: file_list(&root, "shell")?,
    })
}

fn text_of(value: Option<&Json>) -> Result<Option<String>, ManifestError> {
    match value {
        None | Some(Json::Null) => Ok(None),
        Some(Json::Str(text)) => Ok(Some(text.clone())),
        Some(_) => Err(ManifestError::Malformed),
    }
}

pub fn file_list(root: &Json, name: &str) -> Result<Vec<ManifestFile>, ManifestError> {
    root.get(name)
        .and_then(Json::items)
        .unwrap_or_default()
        .iter()
        .map(file)
        .collect()
}

fn file(entry: &Json) -> Result<ManifestFile, ManifestError> {
    let required = |name| entry.get(name).ok_or(ManifestError::Malformed);
    let path = text_of(Some(required("path")?))?.unwrap_or_default();
    let sha256 = text_of(Some(required("sha256")?))?.unwrap_or_default();
    let size = match required("size")? {
        Json::Num(raw) => raw.parse().map_err(|_| ManifestError::Malformed)?,
        _ => return Err(ManifestError::Malformed),
    };
    if path.trim().is_empty() || sha256.trim().is_empty() {
        return Err(ManifestError::BlankFile);
    }
    let path = path.replace('\\', "/");
    if !stays_inside(&path) {
        return Err(ManifestError::UnsafePath(path));
    }
    Ok(ManifestFile {
        path,
        sha256: sha256.to_ascii_lowercase(),
        size,
    })
}

pub fn stays_inside(path: &str) -> bool {
    !path.contains(':') && path.split('/').all(|p| !matches!(p, "" | "." | ".."))
}
