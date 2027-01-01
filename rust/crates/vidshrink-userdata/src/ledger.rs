use std::path::{Path, PathBuf};

use jiff::Timestamp;
use serde::{Deserialize, Serialize};
use vidshrink_share::ShareLink;

use crate::{Error, disk};

pub const FILE_NAME: &str = "paylasimlar.json";
pub const BROKEN_PREFIX: &str = "paylasimlar.json.bozuk";

pub struct Ledger {
    root: PathBuf,
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "PascalCase")]
struct Row {
    target_id: String,
    file_id: String,
    url: String,
    file_name: String,
    shared_at: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    expires_at: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    owner_token: Option<String>,
}

impl<'a> From<&'a ShareLink> for Row {
    fn from(link: &'a ShareLink) -> Self {
        Self {
            target_id: link.target_id.clone(),
            file_id: link.file_id.clone(),
            url: link.url.clone(),
            file_name: link.file_name.clone(),
            shared_at: link.shared_at.to_string(),
            expires_at: link.expires_at.map(|t| t.to_string()),
            owner_token: link.owner_token.clone(),
        }
    }
}

impl TryFrom<Row> for ShareLink {
    type Error = Error;

    fn try_from(row: Row) -> Result<Self, Error> {
        let timestamp = |value: &str| value.parse().map_err(|_| Error::InvalidData);
        Ok(Self {
            target_id: row.target_id,
            file_id: row.file_id,
            url: row.url,
            file_name: row.file_name,
            shared_at: timestamp(&row.shared_at)?,
            expires_at: row.expires_at.as_deref().map(timestamp).transpose()?,
            owner_token: row.owner_token,
        })
    }
}

impl Ledger {
    pub fn new(folder: impl AsRef<Path>) -> Self {
        Self {
            root: folder.as_ref().to_owned(),
        }
    }

    pub fn list(&self) -> Result<Vec<ShareLink>, Error> {
        let Some(bytes) = disk::read(&self.root.join(FILE_NAME))? else {
            return Ok(Vec::new());
        };
        let rows: Option<Vec<Row>> =
            serde_json::from_slice(disk::json(&bytes)).map_err(|_| Error::InvalidData)?;
        rows.unwrap_or_default()
            .into_iter()
            .map(ShareLink::try_from)
            .collect()
    }

    pub fn add(&self, link: &ShareLink) -> Result<(), Error> {
        let _lock = disk::lock(&self.root.join(".userdata.lock"))?;
        let mut links = self.list()?;
        links.retain(|row| row.file_id != link.file_id);
        self.write(links.iter().chain([link]))
    }

    pub fn remove(&self, id: &str) -> Result<usize, Error> {
        self.retain(|link| link.file_id != id)
    }

    pub fn prune_expired(&self, now: Timestamp) -> Result<usize, Error> {
        self.retain(|link| link.expires_at.is_none_or(|expires| expires > now))
    }

    pub fn quarantine(&self) -> Result<Option<PathBuf>, Error> {
        let _lock = disk::lock(&self.root.join(".userdata.lock"))?;
        match self.list() {
            Err(Error::InvalidData) => {}
            Err(error) => return Err(error),
            Ok(_) => return Ok(None),
        }
        let bytes = disk::read(&self.root.join(FILE_NAME))?.ok_or(Error::InvalidData)?;
        let mut file = tempfile::Builder::new()
            .prefix("paylasimlar.json.bozuk-")
            .tempfile_in(&self.root)?;
        use std::io::Write;
        file.write_all(&bytes)?;
        file.as_file().sync_all()?;
        let (_, path) = file.keep().map_err(|error| error.error)?;
        std::fs::remove_file(self.root.join(FILE_NAME))?;
        Ok(Some(path))
    }

    fn retain(&self, keep: impl FnMut(&ShareLink) -> bool) -> Result<usize, Error> {
        let _lock = disk::lock(&self.root.join(".userdata.lock"))?;
        let mut links = self.list()?;
        let before = links.len();
        links.retain(keep);
        let removed = before - links.len();
        if removed > 0 {
            self.write(&links)?;
        }
        Ok(removed)
    }

    fn write<'a>(&self, links: impl IntoIterator<Item = &'a ShareLink>) -> Result<(), Error> {
        let rows: Vec<_> = links.into_iter().map(Row::from).collect();
        let text = serde_json::to_vec_pretty(&rows).map_err(|_| Error::InvalidData)?;
        disk::replace(&self.root.join(FILE_NAME), &text)
    }
}
