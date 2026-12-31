use std::path::Path;

use vidshrink_core::update::{Moment, manifest, names, version};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    Current,
    NewVersion,
    Failed,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResultNotice {
    pub status: Status,
    pub version: Option<String>,
    pub time: Moment,
    pub reason: Option<String>,
}

#[derive(Debug)]
pub enum FetchError {
    Canceled,
    Failed(String),
}

pub fn manifest_url(rid: &str) -> String {
    names::latest_asset_url(&names::manifest(rid))
}

pub fn check(
    fetch: impl FnOnce() -> Result<Option<String>, FetchError>,
    current: &str,
    health_file: Option<&Path>,
    time: Moment,
) -> Result<ResultNotice, FetchError> {
    let update = match fetch() {
        Ok(None) => Err("manifest-yok".into()),
        Ok(Some(text)) => manifest::parse(&text).map_err(|error| match error {
            manifest::ManifestError::Malformed => {
                "InvalidDataException: Manifest çözümlenemedi.".into()
            }
            error => format!("InvalidDataException: {error}."),
        }),
        Err(FetchError::Failed(reason)) => Err(reason),
        Err(FetchError::Canceled) => return Err(FetchError::Canceled),
    };
    match update {
        Err(reason) => {
            if let Some(path) = health_file {
                let _ = crate::store::record_failure(path, time, &format!("elle-denetim {reason}"));
            }
            Ok(ResultNotice {
                status: Status::Failed,
                version: None,
                time,
                reason: Some(reason),
            })
        }
        Ok(manifest) => {
            let status = if version::is_newer(&manifest.version, current) {
                Status::NewVersion
            } else {
                if let Some(path) = health_file {
                    let _ = crate::store::record_success(path, time);
                }
                Status::Current
            };
            Ok(ResultNotice {
                status,
                version: Some(manifest.version),
                time,
                reason: None,
            })
        }
    }
}
