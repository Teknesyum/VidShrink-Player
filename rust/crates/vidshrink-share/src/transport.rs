use std::io::Read;
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};
use std::time::Duration;

use curl::easy::{Easy2, Handler, List, ReadError, WriteError};
use curl::multi::Multi;
use url::{Host, Url};

use crate::{ErrorKind, UploadProgress};

const RESPONSE_LIMIT: usize = 1024 * 1024;
const CANCEL_POLL: Duration = Duration::from_millis(50);

#[derive(Clone, Default)]
pub struct Cancel(Arc<AtomicBool>);

impl Cancel {
    pub fn cancel(&self) {
        self.0.store(true, Ordering::Release);
    }
    pub fn is_cancelled(&self) -> bool {
        self.0.load(Ordering::Acquire)
    }
}

#[derive(Clone, Copy)]
pub enum Method {
    Post,
    Put,
    Delete,
    Head,
}

impl Method {
    fn as_str(self) -> &'static str {
        match self {
            Self::Post => "POST",
            Self::Put => "PUT",
            Self::Delete => "DELETE",
            Self::Head => "HEAD",
        }
    }
}

pub struct Body<'a> {
    pub reader: &'a mut dyn Read,
    pub length: u64,
}

pub struct Progress<'a> {
    pub prefix: u64,
    pub file_bytes: u64,
    pub notify: &'a mut dyn FnMut(UploadProgress),
}

pub struct Request<'a> {
    pub method: Method,
    pub url: &'a str,
    pub headers: Vec<(&'static str, String)>,
    pub body: Option<Body<'a>>,
    pub progress: Option<Progress<'a>>,
}

pub struct Response {
    pub status: u16,
    pub retry_after: Option<String>,
    pub body: Vec<u8>,
}

pub trait Transport: Send + Sync {
    fn send(&self, request: Request<'_>, cancel: &Cancel) -> Result<Response, ErrorKind>;
}

pub struct HttpTransport {
    connect_timeout: Duration,
    timeout: Duration,
    loopback: bool,
}

impl Default for HttpTransport {
    fn default() -> Self {
        Self {
            connect_timeout: Duration::from_secs(30),
            timeout: Duration::from_secs(600),
            loopback: false,
        }
    }
}

impl HttpTransport {
    pub fn loopback(timeout: Duration) -> Self {
        Self {
            connect_timeout: timeout,
            timeout,
            loopback: true,
        }
    }

    fn allowed(&self, raw: &str) -> bool {
        let Ok(url) = Url::parse(raw) else {
            return false;
        };
        if !url.username().is_empty() || url.password().is_some() || url.fragment().is_some() {
            return false;
        }
        if self.loopback {
            return matches!(url.scheme(), "http" | "https")
                && match url.host() {
                    Some(Host::Ipv4(ip)) => ip.is_loopback(),
                    Some(Host::Ipv6(ip)) => ip.is_loopback(),
                    _ => false,
                };
        }
        url.scheme() == "https" && url.host().is_some()
    }

    fn prepare<'a>(
        &self,
        request: Request<'a>,
        cancel: &Cancel,
    ) -> Result<Easy2<Exchange<'a>>, ErrorKind> {
        let Request {
            method,
            url,
            headers,
            body,
            progress,
        } = request;
        let size = body.as_ref().map(|b| b.length);
        let exchange = Exchange {
            cancel: cancel.clone(),
            reader: body.map(|b| b.reader),
            progress,
            last_progress: None,
            retry_after: None,
            response: Vec::new(),
        };
        let mut easy = Easy2::new(exchange);
        easy.url(url).map_err(curl_error)?;
        easy.verbose(false).map_err(curl_error)?;
        easy.follow_location(false).map_err(curl_error)?;
        easy.path_as_is(true).map_err(curl_error)?;
        easy.connect_timeout(self.connect_timeout)
            .map_err(curl_error)?;
        easy.timeout(self.timeout).map_err(curl_error)?;
        easy.progress(true).map_err(curl_error)?;
        if self.loopback {
            easy.proxy("").map_err(curl_error)?;
        }
        if let Some(size) = size {
            easy.upload(true).map_err(curl_error)?;
            easy.in_filesize(size).map_err(curl_error)?;
        }
        if matches!(method, Method::Head) {
            easy.nobody(true).map_err(curl_error)?;
        }
        easy.custom_request(method.as_str()).map_err(curl_error)?;
        let mut list = List::new();
        for (key, value) in headers {
            if value.contains(['\r', '\n', '\0']) {
                return Err(ErrorKind::Unexpected);
            }
            list.append(&format!("{key}: {value}"))
                .map_err(curl_error)?;
        }
        list.append("Expect:").map_err(curl_error)?;
        easy.http_headers(list).map_err(curl_error)?;
        Ok(easy)
    }
}

impl Transport for HttpTransport {
    fn send(&self, request: Request<'_>, cancel: &Cancel) -> Result<Response, ErrorKind> {
        if cancel.is_cancelled() {
            return Err(ErrorKind::Cancelled);
        }
        if !self.allowed(request.url) {
            return Err(ErrorKind::Unreachable);
        }
        let mut easy = self.prepare(request, cancel)?;
        easy.get_mut().report(0);
        let multi = Multi::new();
        let handle = multi.add2(easy).map_err(|_| ErrorKind::Unreachable)?;
        loop {
            if cancel.is_cancelled() {
                return Err(ErrorKind::Cancelled);
            }
            let active = multi.perform().map_err(|_| ErrorKind::Unreachable)?;
            if active == 0 {
                break;
            }
            let started = std::time::Instant::now();
            multi
                .wait(&mut [], CANCEL_POLL)
                .map_err(|_| ErrorKind::Unreachable)?;
            if started.elapsed() < Duration::from_millis(1) {
                std::thread::sleep(Duration::from_millis(5));
            }
        }
        if cancel.is_cancelled() {
            return Err(ErrorKind::Cancelled);
        }
        let mut result = None;
        multi.messages(|message| {
            if let Some(done) = message.result_for2(&handle) {
                result = Some(done);
            }
        });
        result.ok_or(ErrorKind::Dropped)?.map_err(curl_error)?;
        let mut easy = multi.remove2(handle).map_err(|_| ErrorKind::Unreachable)?;
        let status = easy.response_code().map_err(curl_error)? as u16;
        let exchange = easy.get_mut();
        Ok(Response {
            status,
            retry_after: exchange.retry_after.take(),
            body: std::mem::take(&mut exchange.response),
        })
    }
}

struct Exchange<'a> {
    cancel: Cancel,
    reader: Option<&'a mut dyn Read>,
    progress: Option<Progress<'a>>,
    last_progress: Option<u64>,
    retry_after: Option<String>,
    response: Vec<u8>,
}

impl Exchange<'_> {
    fn report(&mut self, wire_bytes: u64) {
        if let Some(progress) = &mut self.progress {
            let sent = wire_bytes
                .saturating_sub(progress.prefix)
                .min(progress.file_bytes);
            if self.last_progress != Some(sent) {
                self.last_progress = Some(sent);
                (progress.notify)(UploadProgress {
                    bytes_sent: sent,
                    total_bytes: progress.file_bytes,
                });
            }
        }
    }
}

impl Handler for Exchange<'_> {
    fn read(&mut self, data: &mut [u8]) -> Result<usize, ReadError> {
        if self.cancel.is_cancelled() {
            return Err(ReadError::Abort);
        }
        self.reader.as_mut().map_or(Ok(0), |reader| {
            reader.read(data).map_err(|_| ReadError::Abort)
        })
    }

    fn write(&mut self, data: &[u8]) -> Result<usize, WriteError> {
        if self.cancel.is_cancelled() || self.response.len() + data.len() > RESPONSE_LIMIT {
            return Ok(0);
        }
        self.response.extend_from_slice(data);
        Ok(data.len())
    }

    fn header(&mut self, line: &[u8]) -> bool {
        if line.starts_with(b"HTTP/") {
            self.retry_after = None;
        }
        if let Ok(line) = std::str::from_utf8(line)
            && let Some((name, value)) = line.split_once(':')
            && name.eq_ignore_ascii_case("Retry-After")
        {
            self.retry_after = Some(value.trim().into());
        }
        !self.cancel.is_cancelled()
    }

    fn progress(
        &mut self,
        _download_total: f64,
        _download: f64,
        _upload_total: f64,
        upload: f64,
    ) -> bool {
        self.report(upload as u64);
        !self.cancel.is_cancelled()
    }
}

fn curl_error(error: curl::Error) -> ErrorKind {
    if error.is_operation_timedout() {
        ErrorKind::Timeout
    } else if error.is_couldnt_resolve_host() || error.is_couldnt_resolve_proxy() {
        ErrorKind::Dns
    } else if error.is_couldnt_connect() {
        ErrorKind::Connect
    } else if error.is_send_error()
        || error.is_recv_error()
        || error.is_partial_file()
        || error.is_got_nothing()
        || error.is_read_error()
        || error.is_aborted_by_callback()
    {
        ErrorKind::Dropped
    } else {
        ErrorKind::Unreachable
    }
}
