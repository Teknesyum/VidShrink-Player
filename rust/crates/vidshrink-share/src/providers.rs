use std::fmt;
use std::fs::File;
use std::io::{self, Cursor, Read};
use std::path::Path;

use jiff::Timestamp;
use serde_json::{Value, json};
use url::Url;
use vidshrink_core::share_targets::{ShareTarget, ShareTargetTable};

use crate::transport::{Body, Cancel, Method, Progress, Request, Response, Transport};
use crate::{
    Diagnosis, ErrorKind, Failure, Step, check_size, classify_error, classify_response, confirm,
    delete_unsupported, first_url, fixed_expiry, health_status, id_from_url, media_type,
    retention_days, retry_after,
};

pub struct ShareLink {
    pub target_id: String,
    pub file_id: String,
    pub url: String,
    pub file_name: String,
    pub shared_at: Timestamp,
    pub expires_at: Option<Timestamp>,
    pub owner_token: Option<String>,
}

impl ShareLink {
    pub fn can_delete(&self) -> bool {
        self.owner_token
            .as_ref()
            .is_some_and(|token| !token.is_empty())
    }
}

impl fmt::Debug for ShareLink {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("ShareLink")
            .field("shared_at", &self.shared_at)
            .field("expires_at", &self.expires_at)
            .finish_non_exhaustive()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UploadProgress {
    pub bytes_sent: u64,
    pub total_bytes: u64,
}

impl UploadProgress {
    pub fn fraction(self) -> f64 {
        if self.total_bytes == 0 {
            0.0
        } else {
            (self.bytes_sent as f64 / self.total_bytes as f64).min(1.0)
        }
    }
}

#[derive(Clone, Copy)]
enum Protocol {
    Presigned,
    Multipart,
}

pub struct Provider<'a> {
    protocol: Protocol,
    target: &'a ShareTarget,
    table: Option<&'a ShareTargetTable>,
    transport: &'a dyn Transport,
    visitor: String,
    user_agent: String,
}

impl<'a> Provider<'a> {
    pub fn presigned(
        target: &'a ShareTarget,
        table: Option<&'a ShareTargetTable>,
        transport: &'a dyn Transport,
        version: &str,
        visitor: Option<&str>,
    ) -> Result<Self, ErrorKind> {
        let visitor = match visitor {
            Some(token) => token.to_owned(),
            None => random_hex()?,
        };
        Ok(Self {
            protocol: Protocol::Presigned,
            target,
            table,
            transport,
            visitor,
            user_agent: user_agent(version),
        })
    }

    pub fn multipart(
        target: &'a ShareTarget,
        table: Option<&'a ShareTargetTable>,
        transport: &'a dyn Transport,
        version: &str,
    ) -> Self {
        Self {
            protocol: Protocol::Multipart,
            target,
            table,
            transport,
            visitor: String::new(),
            user_agent: user_agent(version),
        }
    }

    pub fn can_delete(&self) -> bool {
        matches!(self.protocol, Protocol::Presigned)
            && self.target.can_delete
            && self.target.endpoint("delete").is_some()
    }

    pub fn upload(
        &self,
        path: &Path,
        days: Option<i32>,
        notify: Option<&mut dyn FnMut(UploadProgress)>,
        cancel: &Cancel,
    ) -> Result<ShareLink, Diagnosis> {
        let step = match self.protocol {
            Protocol::Presigned => Step::Prepare,
            Protocol::Multipart => Step::Upload,
        };
        if cancel.is_cancelled() {
            return Err(self.error(ErrorKind::Cancelled, step));
        }
        let file = File::open(path).map_err(|error| self.error(file_error(error), step))?;
        let info = file
            .metadata()
            .map_err(|error| self.error(file_error(error), step))?;
        if !info.is_file() {
            return Err(self.error(ErrorKind::FileMissing, step));
        }
        let len = info.len();
        if let Some(over) = check_size(
            self.target,
            i64::try_from(len).unwrap_or(i64::MAX),
            self.table,
        ) {
            return Err(over);
        }
        let name = path
            .file_name()
            .ok_or_else(|| self.error(ErrorKind::FileMissing, step))?
            .to_string_lossy();
        let upload = Upload {
            reader: file.take(len),
            name: &name,
            mime: media_type(path),
            len,
        };
        match self.protocol {
            Protocol::Presigned => self.upload_presigned(upload, days, notify, cancel),
            Protocol::Multipart => self.upload_multipart(upload, notify, cancel),
        }
    }

    fn upload_presigned(
        &self,
        upload: Upload<'_>,
        days: Option<i32>,
        notify: Option<&mut dyn FnMut(UploadProgress)>,
        cancel: &Cancel,
    ) -> Result<ShareLink, Diagnosis> {
        let Upload {
            mut reader,
            name,
            mime,
            len,
        } = upload;
        let days = retention_days(self.target, days);
        let mut info = json!({"filename":name,"size":len,"content_type":mime,"expiry_days":days});
        let init_url = self.endpoint("init", Step::Init)?;
        let confirm_url = self.endpoint("confirm", Step::Confirm)?;
        let response = self.send_json(init_url, &info, Step::Init, cancel)?;
        let init: Value =
            serde_json::from_slice(&response.body).map_err(|_| self.invalid_json(Step::Init))?;
        let put_url = init
            .get("upload_url")
            .and_then(Value::as_str)
            .ok_or_else(|| self.response_error(&response, Step::Init))?;
        let key = init
            .get("r2_key")
            .and_then(Value::as_str)
            .ok_or_else(|| self.response_error(&response, Step::Init))?;

        let mut request = self.request(Method::Put, put_url);
        request.headers.push(("Content-Type", mime.into()));
        request.body = Some(Body {
            reader: &mut reader,
            length: len,
        });
        request.progress = notify.map(|notify| Progress {
            prefix: 0,
            file_bytes: len,
            notify,
        });
        self.send(request, Step::Upload, cancel)?;

        info["r2_key"] = json!(key);
        let response = self.send_json(confirm_url, &info, Step::Confirm, cancel)?;
        let json: Value =
            serde_json::from_slice(&response.body).map_err(|_| self.invalid_json(Step::Confirm))?;
        let link = confirm(&json)
            .filter(|link| public_url(link.url) && !same_url_resource(link.url, put_url))
            .ok_or_else(|| self.response_error(&response, Step::Confirm))?;
        Ok(ShareLink {
            target_id: self.target.id.clone(),
            file_id: link.id,
            url: link.url.into(),
            file_name: name.into(),
            shared_at: Timestamp::now(),
            expires_at: link.expires_at,
            owner_token: link.owner_token.map(str::to_owned),
        })
    }

    fn upload_multipart(
        &self,
        upload: Upload<'_>,
        notify: Option<&mut dyn FnMut(UploadProgress)>,
        cancel: &Cancel,
    ) -> Result<ShareLink, Diagnosis> {
        let step = Step::Upload;
        let Upload {
            reader,
            name,
            mime,
            len,
        } = upload;
        let url = self.endpoint("upload", step)?;
        let boundary = format!(
            "vidshrink-{}",
            random_hex().map_err(|error| self.error(error, step))?
        );
        let quoted: String = name
            .chars()
            .map(|c| {
                if c.is_ascii() && !c.is_control() && c != '"' && c != '\\' {
                    c
                } else {
                    '_'
                }
            })
            .collect();
        let prefix = format!(
            "--{boundary}\r\nContent-Disposition: form-data; name=\"files[]\"; filename=\"{quoted}\"; filename*=UTF-8''{}\r\nContent-Type: {mime}\r\n\r\n",
            escape_component(name)
        );
        let end = format!("\r\n--{boundary}--\r\n");
        let prefix_len = prefix.len() as u64;
        let length = len
            .checked_add(prefix_len + end.len() as u64)
            .ok_or_else(|| self.error(ErrorKind::Unexpected, step))?;
        let mut stream = Cursor::new(prefix.into_bytes())
            .chain(reader)
            .chain(Cursor::new(end.into_bytes()));
        let mut request = self.request(Method::Post, url);
        request.headers.extend([
            (
                "Content-Type",
                format!("multipart/form-data; boundary={boundary}"),
            ),
            ("Accept", "text/plain".into()),
        ]);
        request.body = Some(Body {
            reader: &mut stream,
            length,
        });
        request.progress = notify.map(|notify| Progress {
            prefix: prefix_len,
            file_bytes: len,
            notify,
        });
        let response = self.send(request, step, cancel)?;
        let text = String::from_utf8_lossy(&response.body);
        let public = first_url(&text)
            .filter(|url| public_url(url))
            .ok_or_else(|| self.response_error(&response, step))?;
        let now = Timestamp::now();
        Ok(ShareLink {
            target_id: self.target.id.clone(),
            file_id: id_from_url(public),
            url: public.into(),
            file_name: name.into(),
            shared_at: now,
            expires_at: fixed_expiry(self.target, now),
            owner_token: None,
        })
    }

    pub fn delete(&self, link: &ShareLink, cancel: &Cancel) -> Result<(), Diagnosis> {
        let step = Step::Delete;
        if !self.can_delete() {
            return Err(delete_unsupported(self.target));
        }
        let token = link
            .owner_token
            .as_deref()
            .filter(|s| !s.is_empty())
            .ok_or_else(|| {
                Diagnosis::new(
                    Failure::TokenExpired,
                    "share.error.token-lost",
                    vec![json!(self.target.display_name)],
                    step,
                )
            })?;
        let url = self
            .endpoint("delete", step)?
            .replace("{id}", &escape_component(&link.file_id));
        let mut request = self.request(Method::Delete, &url);
        request.headers.extend([
            ("Authorization", format!("Owner {token}")),
            self.visitor_header(),
        ]);
        self.send(request, step, cancel).map(|_| ())
    }

    pub fn check_health(&self, cancel: &Cancel) -> Result<(), Diagnosis> {
        let step = Step::Probe;
        let name = match self.protocol {
            Protocol::Presigned => "init",
            Protocol::Multipart => "upload",
        };
        let request = self.request(Method::Head, self.endpoint(name, step)?);
        let response = self
            .transport
            .send(request, cancel)
            .map_err(|e| self.error(e, step))?;
        if health_status(response.status) {
            Ok(())
        } else {
            Err(self.response_error(&response, step))
        }
    }

    fn endpoint(&self, name: &str, step: Step) -> Result<&str, Diagnosis> {
        self.target
            .endpoint(name)
            .ok_or_else(|| self.error(ErrorKind::Unreachable, step))
    }

    fn request<'r>(&self, method: Method, url: &'r str) -> Request<'r> {
        Request {
            method,
            url,
            headers: vec![("User-Agent", self.user_agent.clone())],
            body: None,
            progress: None,
        }
    }

    fn visitor_header(&self) -> (&'static str, String) {
        ("X-Visitor-Token", self.visitor.clone())
    }

    fn send_json(
        &self,
        url: &str,
        body: &Value,
        step: Step,
        cancel: &Cancel,
    ) -> Result<Response, Diagnosis> {
        let json = body.to_string().into_bytes();
        let length = json.len() as u64;
        let mut reader = Cursor::new(json);
        let mut request = self.request(Method::Post, url);
        request.headers.extend([
            ("Content-Type", "application/json; charset=utf-8".into()),
            ("Accept", "application/json".into()),
            self.visitor_header(),
        ]);
        request.body = Some(Body {
            reader: &mut reader,
            length,
        });
        self.send(request, step, cancel)
    }

    fn send(
        &self,
        request: Request<'_>,
        step: Step,
        cancel: &Cancel,
    ) -> Result<Response, Diagnosis> {
        let response = self
            .transport
            .send(request, cancel)
            .map_err(|error| self.error(error, step))?;
        if (200..300).contains(&response.status) {
            Ok(response)
        } else {
            Err(self.response_error(&response, step))
        }
    }

    fn response_error(&self, response: &Response, step: Step) -> Diagnosis {
        let wait = response
            .retry_after
            .as_deref()
            .and_then(|header| retry_after(header, Timestamp::now()));
        classify_response(self.target, response.status, "", wait, step)
    }

    fn invalid_json(&self, step: Step) -> Diagnosis {
        classify_error(self.target, ErrorKind::Unexpected, step, "invalid JSON")
    }

    fn error(&self, error: ErrorKind, step: Step) -> Diagnosis {
        classify_error(self.target, error, step, "")
    }
}

struct Upload<'a> {
    reader: io::Take<File>,
    name: &'a str,
    mime: &'static str,
    len: u64,
}

fn user_agent(version: &str) -> String {
    format!("VidShrink/{version} (+https://github.com/Teknesyum/VidShrink-Player)")
}

fn public_url(value: &str) -> bool {
    Url::parse(value).is_ok_and(|url| {
        matches!(url.scheme(), "http" | "https")
            && url.host().is_some()
            && url.username().is_empty()
            && url.password().is_none()
    })
}

fn same_url_resource(left: &str, right: &str) -> bool {
    match (Url::parse(left), Url::parse(right)) {
        (Ok(left), Ok(right)) => left.origin() == right.origin() && left.path() == right.path(),
        _ => false,
    }
}

fn file_error(error: io::Error) -> ErrorKind {
    match error.kind() {
        io::ErrorKind::NotFound | io::ErrorKind::NotADirectory => ErrorKind::FileMissing,
        io::ErrorKind::PermissionDenied => ErrorKind::FileLocked,
        io::ErrorKind::StorageFull => ErrorKind::DiskFull,
        _ if cfg!(windows) && matches!(error.raw_os_error(), Some(32 | 33)) => {
            ErrorKind::FileLocked
        }
        _ => ErrorKind::Dropped,
    }
}

fn escape_component(value: &str) -> String {
    use fmt::Write;
    let mut escaped = String::new();
    for b in value.bytes() {
        if b.is_ascii_alphanumeric() || b"-._~".contains(&b) {
            escaped.push(char::from(b));
        } else {
            let _ = write!(escaped, "%{b:02X}");
        }
    }
    escaped
}

fn random_hex() -> Result<String, ErrorKind> {
    use fmt::Write;
    let mut bytes = [0u8; 16];
    getrandom::fill(&mut bytes).map_err(|_| ErrorKind::Unexpected)?;
    let mut token = String::with_capacity(32);
    for b in bytes {
        let _ = write!(token, "{b:02x}");
    }
    Ok(token)
}
