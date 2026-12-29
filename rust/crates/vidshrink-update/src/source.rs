use std::env;
use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom};
use std::path::PathBuf;
use std::time::Duration;

use ureq::Agent;
use ureq::tls::{RootCerts, TlsConfig, TlsProvider};
use vidshrink_core::update::names;

pub const BASE_URL_VARIABLE: &str = "VIDSHRINK_UPDATE_BASE_URL";
const TIMEOUT: Duration = Duration::from_secs(30);

#[derive(Debug, thiserror::Error)]
pub enum SourceError {
    #[error("sunucu {0} yanıtı verdi")]
    Status(u16),
    #[error("indirme düştü: {0}")]
    Http(#[from] ureq::Error),
    #[error(transparent)]
    Io(#[from] io::Error),
}

#[derive(Debug, Clone)]
pub enum Source {
    Web { agent: Agent, base: Option<String> },
    Folder(PathBuf),
}

pub(crate) struct Download {
    pub reader: Box<dyn Read>,
    pub start: u64,
    pub length: Option<u64>,
}

impl Source {
    pub fn web(base: Option<&str>) -> Self {
        let base = base
            .map(|b| b.trim().trim_end_matches('/').to_owned())
            .filter(|b| !b.is_empty());
        let tls = TlsConfig::builder()
            .provider(TlsProvider::NativeTls)
            .root_certs(RootCerts::PlatformVerifier)
            .build();
        let agent = Agent::config_builder()
            .user_agent("VidShrink-Launcher")
            .https_only(base.is_none())
            .http_status_as_error(false)
            .tls_config(tls)
            .timeout_resolve(Some(TIMEOUT))
            .timeout_connect(Some(TIMEOUT))
            .timeout_recv_response(Some(TIMEOUT))
            .timeout_per_read(Some(TIMEOUT))
            .build()
            .new_agent();
        Self::Web { agent, base }
    }

    pub fn from_environment() -> Self {
        Self::web(env::var(BASE_URL_VARIABLE).ok().as_deref())
    }

    pub(crate) fn text(&self, asset: &str) -> Result<Option<String>, SourceError> {
        let Some(mut download) = self.open(asset, 0)? else {
            return Ok(None);
        };
        let mut text = String::new();
        download.reader.read_to_string(&mut text)?;
        Ok(Some(match text.strip_prefix('\u{feff}') {
            Some(rest) => rest.to_owned(),
            None => text,
        }))
    }

    pub(crate) fn open(&self, asset: &str, from: u64) -> Result<Option<Download>, SourceError> {
        match self {
            Self::Folder(folder) => {
                let mut file = match File::open(folder.join(asset)) {
                    Ok(file) => file,
                    Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
                    Err(e) => return Err(e.into()),
                };
                let length = file.metadata()?.len();
                let start = if from <= length { from } else { 0 };
                file.seek(SeekFrom::Start(start))?;
                Ok(Some(Download {
                    reader: Box::new(file),
                    start,
                    length: Some(length),
                }))
            }
            Self::Web { agent, base } => {
                let url = match base {
                    Some(base) => format!("{base}/{asset}"),
                    None => names::latest_asset_url(asset),
                };
                let mut request = agent.get(&url);
                if from > 0 {
                    request = request.header("Range", format!("bytes={from}-"));
                }
                let response = request.call()?;
                let start = match response.status().as_u16() {
                    200 => 0,
                    206 if from > 0 => from,
                    404 => return Ok(None),
                    416 if from > 0 => return self.open(asset, 0),
                    status => return Err(SourceError::Status(status)),
                };
                let body = response.into_body();
                Ok(Some(Download {
                    length: body.content_length().map(|n| n + start),
                    reader: Box::new(body.into_reader()),
                    start,
                }))
            }
        }
    }
}
