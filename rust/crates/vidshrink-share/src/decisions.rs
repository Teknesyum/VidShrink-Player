use std::path::Path;
use std::time::Duration;

use jiff::{SignedDuration, Timestamp};
use serde_json::{Value, json};
use url::Url;
use vidshrink_core::share_targets::{ShareTarget, ShareTargetTable};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Failure {
    NotAuthorized,
    TokenExpired,
    QuotaExceeded,
    FileTooLarge,
    RateLimited,
    NetworkFailure,
    LocalDiskFull,
    FileUnreadable,
    Cancelled,
    ServiceError,
    Unknown,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Step {
    #[default]
    Prepare,
    Init,
    Upload,
    Confirm,
    Probe,
    Delete,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Diagnosis {
    pub failure: Failure,
    pub key: &'static str,
    pub args: Vec<Value>,
    pub retry_after: Option<Duration>,
    pub suggested_target_id: Option<String>,
    pub step: Step,
}

impl Diagnosis {
    pub fn retryable(&self) -> bool {
        retryable(self.failure, self.step)
    }

    pub(crate) fn new(failure: Failure, key: &'static str, args: Vec<Value>, step: Step) -> Self {
        Self {
            failure,
            key,
            args,
            retry_after: None,
            suggested_target_id: None,
            step,
        }
    }
}

pub fn retryable(failure: Failure, step: Step) -> bool {
    match failure {
        Failure::RateLimited => true,
        Failure::NetworkFailure | Failure::ServiceError => {
            matches!(step, Step::Prepare | Step::Init)
        }
        _ => false,
    }
}

pub fn check_size(
    target: &ShareTarget,
    bytes: i64,
    table: Option<&ShareTargetTable>,
) -> Option<Diagnosis> {
    if target.accepts(bytes) {
        return None;
    }
    let alternative = table.and_then(|t| t.smallest_accepting(bytes, Some(&target.id)));
    let mut args = vec![
        json!(bytes),
        json!(target.display_name),
        json!(target.max_bytes),
    ];
    let key = if let Some(alternative) = alternative {
        args.extend([
            json!(alternative.display_name),
            json!(alternative.max_bytes),
        ]);
        "share.error.too-large-try"
    } else {
        "share.error.too-large-no-target"
    };
    let mut result = Diagnosis::new(Failure::FileTooLarge, key, args, Step::Prepare);
    result.suggested_target_id = alternative.map(|t| t.id.clone());
    Some(result)
}

pub fn retry_after(header: &str, now: Timestamp) -> Option<Duration> {
    let header = header.trim();
    if let Ok(delta) = header.parse() {
        return Some(Duration::from_secs(delta));
    }
    let date = jiff::fmt::rfc2822::parse(header).ok()?;
    let delta = date
        .timestamp()
        .duration_since(now)
        .max(SignedDuration::ZERO);
    Duration::try_from(delta).ok()
}

pub fn classify_response(
    target: &ShareTarget,
    status: u16,
    safe_detail: &str,
    after: Option<Duration>,
    step: Step,
) -> Diagnosis {
    use Failure::*;
    let name = || json!(target.display_name);
    let step_arg = || json!(format!("{step:?}"));
    let wait_args = || {
        let mut args = vec![name()];
        if let Some(wait) = after {
            args.push(json!(wait.as_secs_f64()));
        }
        args
    };
    let (kind, key, args, retry_after) = match status {
        413 => (
            FileTooLarge,
            "share.error.server-too-large",
            vec![name(), json!(target.max_bytes)],
            None,
        ),
        429 => (
            RateLimited,
            if after.is_some() {
                "share.error.rate-limited-wait"
            } else {
                "share.error.rate-limited"
            },
            wait_args(),
            after,
        ),
        403 => (NotAuthorized, "share.error.forbidden", vec![name()], after),
        401 => (
            NotAuthorized,
            "share.error.unauthorized",
            vec![name()],
            None,
        ),
        404 | 410 => (TokenExpired, "share.error.gone", vec![name()], None),
        408 => (NetworkFailure, "share.error.timeout", vec![name()], after),
        502..=504 => (
            ServiceError,
            if after.is_some() {
                "share.error.unavailable-wait"
            } else {
                "share.error.unavailable"
            },
            wait_args(),
            after,
        ),
        507 => (
            QuotaExceeded,
            "share.error.storage-full",
            vec![name()],
            after,
        ),
        500.. => (
            ServiceError,
            "share.error.server-fault",
            vec![name(), step_arg(), json!(status)],
            after,
        ),
        400 | 422 => (
            ServiceError,
            "share.error.bad-request",
            vec![name(), json!(status)],
            None,
        ),
        _ => {
            let detail = safe_detail.replace(['\r', '\n'], " ");
            let detail = detail.trim();
            let mut args = vec![name(), step_arg(), json!(status)];
            let key = if detail.is_empty() {
                "share.error.unexpected"
            } else {
                let mut utf16 = detail.encode_utf16();
                let prefix: Vec<_> = utf16.by_ref().take(300).collect();
                let mut shown = String::from_utf16_lossy(&prefix);
                if utf16.next().is_some() {
                    shown.push('…');
                }
                args.push(json!(shown));
                "share.error.unexpected-detail"
            };
            (Unknown, key, args, after)
        }
    };
    Diagnosis {
        failure: kind,
        key,
        args,
        retry_after,
        suggested_target_id: None,
        step,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ErrorKind {
    Cancelled,
    Timeout,
    Dns,
    Connect,
    Unreachable,
    FileMissing,
    FileLocked,
    DiskFull,
    Dropped,
    Unexpected,
}

pub fn classify_error(
    target: &ShareTarget,
    error: ErrorKind,
    step: Step,
    safe_detail: &str,
) -> Diagnosis {
    use Failure::*;
    let name = || json!(target.display_name);
    let step_arg = || json!(format!("{step:?}"));
    let (kind, key, args) = match error {
        ErrorKind::Cancelled => (Cancelled, "share.error.cancelled", vec![]),
        ErrorKind::Timeout => (NetworkFailure, "share.error.timeout", vec![name()]),
        ErrorKind::Dns => (NetworkFailure, "share.error.host-not-found", vec![name()]),
        ErrorKind::Connect => (NetworkFailure, "share.error.connect-failed", vec![name()]),
        ErrorKind::Unreachable => (NetworkFailure, "share.error.unreachable", vec![name()]),
        ErrorKind::FileMissing => (FileUnreadable, "share.error.file-missing", vec![]),
        ErrorKind::FileLocked => (FileUnreadable, "share.error.file-locked", vec![]),
        ErrorKind::DiskFull => (LocalDiskFull, "share.error.disk-full", vec![]),
        ErrorKind::Dropped => (
            NetworkFailure,
            "share.error.connection-dropped",
            vec![name(), step_arg()],
        ),
        ErrorKind::Unexpected => (
            Unknown,
            "share.error.unexpected-exception",
            vec![step_arg(), json!(safe_detail)],
        ),
    };
    Diagnosis::new(kind, key, args, step)
}

pub fn delete_unsupported(target: &ShareTarget) -> Diagnosis {
    let mut args = vec![json!(target.display_name)];
    let key = if let Some(hours) = target.fixed_retention_hours {
        args.push(json!(hours));
        "share.error.no-delete-token-hours"
    } else {
        "share.error.no-delete-token"
    };
    Diagnosis::new(Failure::NotAuthorized, key, args, Step::Delete)
}

pub fn media_type(path: &Path) -> &'static str {
    match path
        .extension()
        .and_then(|ext| ext.to_str())
        .map(str::to_ascii_lowercase)
        .as_deref()
    {
        Some("mp4" | "m4v") => "video/mp4",
        Some("mkv") => "video/x-matroska",
        Some("mov") => "video/quicktime",
        Some("webm") => "video/webm",
        Some("avi") => "video/x-msvideo",
        Some("gif") => "image/gif",
        Some("webp") => "image/webp",
        Some("avif") => "image/avif",
        _ => "application/octet-stream",
    }
}

pub fn retention_days(target: &ShareTarget, requested: Option<i32>) -> i32 {
    requested
        .filter(|days| target.retention_days.is_empty() || target.retention_days.contains(days))
        .or(target.default_retention_days)
        .or_else(|| target.retention_days.first().copied())
        .unwrap_or(1)
}

pub fn fixed_expiry(target: &ShareTarget, now: Timestamp) -> Option<Timestamp> {
    now.checked_add(SignedDuration::from_hours(i64::from(
        target.fixed_retention_hours?,
    )))
    .ok()
}

pub fn first_url(body: &str) -> Option<&str> {
    body.lines().map(str::trim).find(|line| {
        line.get(..4)
            .is_some_and(|prefix| prefix.eq_ignore_ascii_case("http"))
    })
}

pub fn id_from_url(url: &str) -> String {
    let parsed = Url::parse(url).ok();
    let path = parsed.as_ref().map_or(url, Url::path);
    path.trim_matches('/')
        .rsplit('/')
        .next()
        .unwrap_or("")
        .into()
}

pub struct Confirm<'a> {
    pub url: &'a str,
    pub id: String,
    pub owner_token: Option<&'a str>,
    pub expires_at: Option<Timestamp>,
}

pub fn confirm(root: &Value) -> Option<Confirm<'_>> {
    let file = root.get("file").unwrap_or(root);
    let url = file.get("url")?.as_str()?;
    Some(Confirm {
        url,
        id: file
            .get("id")
            .and_then(Value::as_str)
            .map_or_else(|| id_from_url(url), str::to_owned),
        owner_token: root
            .get("owner_token")
            .and_then(Value::as_str)
            .or_else(|| file.get("owner_token").and_then(Value::as_str)),
        expires_at: file
            .get("expires_at")
            .and_then(Value::as_str)
            .and_then(|s| s.parse().ok()),
    })
}

pub fn health_status(status: u16) -> bool {
    (200..300).contains(&status) || matches!(status, 400 | 401 | 403 | 404 | 405 | 410)
}
