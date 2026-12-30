use std::io;
use std::time::Duration;

use ureq::Agent;
use ureq::http;
use ureq::tls::{RootCerts, TlsConfig, TlsProvider};

const CONNECT_TIMEOUT: Duration = Duration::from_secs(30);
const TOTAL_TIMEOUT: Duration = Duration::from_secs(600);
const MAX_BODY: u64 = 64 << 20;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Method {
    Get,
    Post,
}

pub struct Request {
    pub method: Method,
    pub url: String,
    pub headers: Vec<(&'static str, String)>,
    pub json: Option<String>,
}

pub struct Response {
    pub status: u16,
    pub retry_after: Option<String>,
    pub body: Vec<u8>,
}

#[derive(Debug, thiserror::Error)]
#[error("ağ isteği tamamlanamadı: {0}")]
pub struct NetworkError(pub String);

pub trait Transport: Send + Sync {
    fn send(&self, request: Request) -> Result<Response, NetworkError>;
}

#[derive(Debug, Clone)]
pub struct WebTransport {
    agent: Agent,
}

impl WebTransport {
    pub fn new() -> Self {
        Self::build(true)
    }

    pub fn allowing_http() -> Self {
        Self::build(false)
    }

    fn build(https_only: bool) -> Self {
        let tls = TlsConfig::builder()
            .provider(TlsProvider::NativeTls)
            .root_certs(RootCerts::PlatformVerifier)
            .build();
        let agent = Agent::config_builder()
            .https_only(https_only)
            .http_status_as_error(false)
            .tls_config(tls)
            .timeout_resolve(Some(CONNECT_TIMEOUT))
            .timeout_connect(Some(CONNECT_TIMEOUT))
            .timeout_global(Some(TOTAL_TIMEOUT))
            .build()
            .new_agent();
        Self { agent }
    }
}

impl Default for WebTransport {
    fn default() -> Self {
        Self::new()
    }
}

impl Transport for WebTransport {
    fn send(&self, request: Request) -> Result<Response, NetworkError> {
        let mut builder = http::Request::builder()
            .method(match request.method {
                Method::Get => http::Method::GET,
                Method::Post => http::Method::POST,
            })
            .uri(&request.url);
        for (name, value) in &request.headers {
            builder = builder.header(*name, value);
        }
        let sent = match request.json {
            Some(json) => builder
                .header("Content-Type", "application/json; charset=utf-8")
                .body(json)
                .map_err(ureq::Error::from)
                .and_then(|request| self.agent.run(request)),
            None => builder
                .body(())
                .map_err(ureq::Error::from)
                .and_then(|request| self.agent.run(request)),
        };
        let mut response = sent.map_err(failed)?;
        Ok(Response {
            status: response.status().as_u16(),
            retry_after: response
                .headers()
                .get("Retry-After")
                .and_then(|value| value.to_str().ok())
                .map(str::to_owned),
            body: response
                .body_mut()
                .with_config()
                .limit(MAX_BODY)
                .read_to_vec()
                .map_err(failed)?,
        })
    }
}

fn failed(error: ureq::Error) -> NetworkError {
    NetworkError(match error {
        ureq::Error::Io(e) => io::Error::to_string(&e),
        other => other.to_string(),
    })
}
