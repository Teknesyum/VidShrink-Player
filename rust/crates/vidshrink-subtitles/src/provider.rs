use std::cmp::Reverse;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::{Value, json};

use crate::secrets::mask;
use crate::session::{Session, SessionStore, token_expiry};
use crate::sidecar;
use crate::transport::{Method, NetworkError, Request, Response, Transport};

pub const KEY_PAGE_URL: &str = "https://www.opensubtitles.com/consumers";
const DEFAULT_LIFETIME: i64 = 12 * 60 * 60;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SubtitleOutcome {
    Ok,
    NoKey,
    BadKey,
    BadLogin,
    NeedAccount,
    NoResult,
    QuotaExceeded,
    RateLimited,
    NetworkError,
    LinkExpired,
    WriteError,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoginResult {
    pub outcome: SubtitleOutcome,
    pub session: Option<Session>,
    pub detail: String,
}

impl LoginResult {
    fn failed(outcome: SubtitleOutcome, detail: String) -> Self {
        Self {
            outcome,
            session: None,
            detail,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SubtitleQuery {
    pub movie_hash: Option<String>,
    pub name: String,
    pub languages: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SubtitleCandidate {
    pub file_id: i64,
    pub language: String,
    pub release: String,
    pub file_name: String,
    pub download_count: i32,
    pub hash_match: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SubtitleSearch {
    pub outcome: SubtitleOutcome,
    pub candidates: Vec<SubtitleCandidate>,
}

impl SubtitleSearch {
    fn failed(outcome: SubtitleOutcome) -> Self {
        Self {
            outcome,
            candidates: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SubtitleDownload {
    pub outcome: SubtitleOutcome,
    pub path: Option<PathBuf>,
    pub remaining: Option<i32>,
    pub retry_after_seconds: i32,
}

impl SubtitleDownload {
    fn failed(outcome: SubtitleOutcome, remaining: Option<i32>) -> Self {
        Self {
            outcome,
            path: None,
            remaining,
            retry_after_seconds: 0,
        }
    }
}

pub struct OpenSubtitles {
    transport: Box<dyn Transport>,
    sessions: Box<dyn SessionStore>,
    api_key: String,
    base: Option<String>,
    user_agent: String,
    clock: fn() -> i64,
}

impl OpenSubtitles {
    pub fn new(
        transport: Box<dyn Transport>,
        sessions: Box<dyn SessionStore>,
        api_key: &str,
        version: &str,
    ) -> Self {
        Self {
            transport,
            sessions,
            api_key: api_key.trim().to_owned(),
            base: None,
            user_agent: format!("VidShrink v{version}"),
            clock: unix_now,
        }
    }

    pub fn with_base(mut self, base: &str) -> Self {
        self.base = Some(base.trim().trim_end_matches('/').to_owned()).filter(|b| !b.is_empty());
        self
    }

    pub fn with_clock(mut self, clock: fn() -> i64) -> Self {
        self.clock = clock;
        self
    }

    pub fn is_configured(&self) -> bool {
        !self.api_key.is_empty()
    }

    pub fn has_session(&self) -> bool {
        self.live().is_some()
    }

    pub fn sign_out(&self) {
        self.sessions.clear();
    }

    pub fn login(&self, username: &str, password: &str, cancel: &AtomicBool) -> LoginResult {
        if !self.is_configured() {
            return LoginResult::failed(SubtitleOutcome::NoKey, String::new());
        }
        if username.trim().is_empty() || password.is_empty() {
            return LoginResult::failed(SubtitleOutcome::BadLogin, String::new());
        }
        let body = json!({"username": username.trim(), "password": password}).to_string();
        let request = self.request(Method::Post, "/login", Some(body), None);
        let Ok(response) = self.send(request, cancel) else {
            return LoginResult::failed(SubtitleOutcome::NetworkError, String::new());
        };
        let body = String::from_utf8_lossy(&response.body);
        if let Some(trouble) = trouble(response.status) {
            let outcome = match trouble {
                SubtitleOutcome::BadKey => SubtitleOutcome::BadLogin,
                other => other,
            };
            return LoginResult::failed(outcome, mask(&body, &[password, username]));
        }
        let Some(root) = parse_object(&body) else {
            return LoginResult::failed(SubtitleOutcome::NetworkError, String::new());
        };
        let token = text(&root, "token");
        if token.is_empty() {
            return LoginResult::failed(
                SubtitleOutcome::BadLogin,
                mask(&body, &[password, username]),
            );
        }
        let host = text(&root, "base_url");
        let session = Session {
            expires: token_expiry(&token).unwrap_or_else(|| (self.clock)() + DEFAULT_LIFETIME),
            token,
            host: if host.is_empty() {
                Session::DEFAULT_HOST.to_owned()
            } else {
                host
            },
        };
        self.sessions.write(&session);
        LoginResult {
            outcome: SubtitleOutcome::Ok,
            session: Some(session),
            detail: String::new(),
        }
    }

    pub fn search(&self, query: &SubtitleQuery, cancel: &AtomicBool) -> SubtitleSearch {
        if !self.is_configured() {
            return SubtitleSearch::failed(SubtitleOutcome::NoKey);
        }
        let languages = language_parameter(&query.languages);
        if let Some(hash) = query.movie_hash.as_deref().filter(|hash| !hash.is_empty()) {
            let parameters = format!("{languages}moviehash={}", lower(hash));
            let by_hash = self.ask(&parameters, &query.languages, cancel);
            if by_hash.outcome != SubtitleOutcome::NoResult {
                return by_hash;
            }
        }
        if query.name.trim().is_empty() {
            return SubtitleSearch::failed(SubtitleOutcome::NoResult);
        }
        let parameters = format!("{languages}query={}", escape(&lower(query.name.trim())));
        self.ask(&parameters, &query.languages, cancel)
    }

    pub fn download(
        &self,
        candidate: &SubtitleCandidate,
        media: &Path,
        cancel: &AtomicBool,
    ) -> SubtitleDownload {
        if !self.is_configured() {
            return SubtitleDownload::failed(SubtitleOutcome::NoKey, None);
        }
        let body = json!({"file_id": candidate.file_id, "sub_format": "srt"}).to_string();
        let request = self.request(
            Method::Post,
            "/download",
            Some(body),
            self.live().map(|session| session.token),
        );
        let Ok(response) = self.send(request, cancel) else {
            return SubtitleDownload::failed(SubtitleOutcome::NetworkError, None);
        };
        let body = String::from_utf8_lossy(&response.body);
        let root = parse_object(&body);
        let remaining = root.as_ref().and_then(|root| number(root, "remaining"));
        if let Some(trouble) = trouble(response.status) {
            let outcome = sharpen(trouble, &body);
            if outcome == SubtitleOutcome::NeedAccount {
                self.sessions.clear();
            }
            return SubtitleDownload {
                retry_after_seconds: self.wait(&response),
                ..SubtitleDownload::failed(outcome, remaining)
            };
        }
        let link = root.map(|root| text(&root, "link")).unwrap_or_default();
        if link.is_empty() {
            return SubtitleDownload::failed(SubtitleOutcome::NetworkError, remaining);
        }

        let request = Request {
            method: Method::Get,
            url: link,
            headers: vec![("User-Agent", self.user_agent.clone())],
            json: None,
        };
        let Ok(response) = self.send(request, cancel) else {
            return SubtitleDownload::failed(SubtitleOutcome::NetworkError, remaining);
        };
        if let Some(trouble) = trouble(response.status) {
            return SubtitleDownload {
                retry_after_seconds: self.wait(&response),
                ..SubtitleDownload::failed(trouble, remaining)
            };
        }
        if !(200..300).contains(&response.status)
            || response.body.is_empty()
            || cancel.load(Ordering::Relaxed)
        {
            return SubtitleDownload::failed(SubtitleOutcome::NetworkError, remaining);
        }
        match sidecar::write(media, &candidate.language, &response.body) {
            Ok(path) => SubtitleDownload {
                path: Some(path),
                ..SubtitleDownload::failed(SubtitleOutcome::Ok, remaining)
            },
            Err(_) => SubtitleDownload::failed(SubtitleOutcome::WriteError, remaining),
        }
    }

    fn live(&self) -> Option<Session> {
        let session = self.sessions.read()?;
        if session.valid((self.clock)()) {
            return Some(session);
        }
        self.sessions.clear();
        None
    }

    fn ask(&self, parameters: &str, preferred: &[String], cancel: &AtomicBool) -> SubtitleSearch {
        let token = self
            .live()
            .filter(Session::vip)
            .map(|session| session.token);
        let request = self.request(
            Method::Get,
            &format!("/subtitles?{parameters}"),
            None,
            token,
        );
        let Ok(response) = self.send(request, cancel) else {
            return SubtitleSearch::failed(SubtitleOutcome::NetworkError);
        };
        if let Some(trouble) = trouble(response.status) {
            return SubtitleSearch::failed(trouble);
        }
        let Some(mut candidates) = parse_candidates(&String::from_utf8_lossy(&response.body))
        else {
            return SubtitleSearch::failed(SubtitleOutcome::NetworkError);
        };
        if candidates.is_empty() {
            return SubtitleSearch::failed(SubtitleOutcome::NoResult);
        }
        let preferred: Vec<String> = preferred.iter().map(|code| lower(code.trim())).collect();
        candidates.sort_by_cached_key(|candidate| {
            let language = lower(&candidate.language);
            let place = preferred
                .iter()
                .position(|code| !code.is_empty() && *code == language);
            (
                !candidate.hash_match,
                place.unwrap_or(usize::MAX),
                Reverse(candidate.download_count),
                candidate.file_id,
            )
        });
        SubtitleSearch {
            outcome: SubtitleOutcome::Ok,
            candidates,
        }
    }

    fn request(
        &self,
        method: Method,
        path: &str,
        json: Option<String>,
        token: Option<String>,
    ) -> Request {
        let base = self
            .base
            .clone()
            .or_else(|| self.live().map(|session| session.base_url()))
            .unwrap_or_else(|| format!("https://{}/api/v1", Session::DEFAULT_HOST));
        let mut headers = vec![
            ("Api-Key", self.api_key.clone()),
            ("Accept", "*/*".to_owned()),
            ("User-Agent", self.user_agent.clone()),
        ];
        if let Some(token) = token {
            headers.push(("Authorization", format!("Bearer {token}")));
        }
        Request {
            method,
            url: format!("{base}{path}"),
            headers,
            json,
        }
    }

    fn send(&self, request: Request, cancel: &AtomicBool) -> Result<Response, NetworkError> {
        if cancel.load(Ordering::Relaxed) {
            return Err(NetworkError("iptal edildi".to_owned()));
        }
        self.transport.send(request)
    }

    fn wait(&self, response: &Response) -> i32 {
        let Some(after) = response.retry_after.as_deref().map(str::trim) else {
            return 0;
        };
        let seconds = if !after.is_empty() && after.bytes().all(|b| b.is_ascii_digit()) {
            after.parse().unwrap_or(i64::MAX)
        } else {
            http_date(after).map_or(0, |date| date - (self.clock)())
        };
        i32::try_from(seconds.max(0)).unwrap_or(i32::MAX)
    }
}

fn unix_now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_secs().cast_signed())
}

fn trouble(status: u16) -> Option<SubtitleOutcome> {
    Some(match status {
        401 | 403 => SubtitleOutcome::BadKey,
        406 => SubtitleOutcome::QuotaExceeded,
        410 => SubtitleOutcome::LinkExpired,
        429 => SubtitleOutcome::RateLimited,
        400.. => SubtitleOutcome::NetworkError,
        _ => return None,
    })
}

fn sharpen(trouble: SubtitleOutcome, body: &str) -> SubtitleOutcome {
    if trouble != SubtitleOutcome::BadKey {
        return trouble;
    }
    let body = body.to_ascii_lowercase();
    if body.contains("reset_time") || body.contains("\"remaining\"") {
        SubtitleOutcome::QuotaExceeded
    } else {
        SubtitleOutcome::NeedAccount
    }
}

fn parse_object(body: &str) -> Option<Value> {
    serde_json::from_str(body).ok().filter(Value::is_object)
}

fn text(parent: &Value, name: &str) -> String {
    parent
        .get(name)
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned()
}

fn number(parent: &Value, name: &str) -> Option<i32> {
    parent
        .get(name)?
        .as_i64()
        .and_then(|n| i32::try_from(n).ok())
}

fn parse_candidates(body: &str) -> Option<Vec<SubtitleCandidate>> {
    let root = parse_object(body)?;
    let mut found = Vec::new();
    for item in root.get("data")?.as_array()? {
        let Some(attributes) = item.get("attributes") else {
            continue;
        };
        let files = attributes.get("files").and_then(Value::as_array);
        for file in files.into_iter().flatten() {
            let Some(file_id) = file.get("file_id").and_then(Value::as_i64) else {
                continue;
            };
            found.push(SubtitleCandidate {
                file_id,
                language: text(attributes, "language"),
                release: text(attributes, "release"),
                file_name: text(file, "file_name"),
                download_count: number(attributes, "download_count").unwrap_or(0),
                hash_match: attributes.get("moviehash_match") == Some(&Value::Bool(true)),
            });
        }
    }
    Some(found)
}

fn language_parameter(preferred: &[String]) -> String {
    let mut codes: Vec<String> = preferred
        .iter()
        .map(|code| lower(code.trim()))
        .filter(|code| !code.is_empty())
        .collect();
    codes.sort();
    codes.dedup();
    if codes.is_empty() {
        return String::new();
    }
    format!("languages={}&", codes.join(","))
}

fn lower(text: &str) -> String {
    text.chars()
        .map(|c| {
            let mut lowered = c.to_lowercase();
            match (lowered.next(), lowered.next()) {
                (Some(single), None) => single,
                _ => c,
            }
        })
        .collect()
}

fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for byte in text.bytes() {
        match byte {
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(byte.into());
            }
            b' ' => out.push('+'),
            _ => out.push_str(&format!("%{byte:02X}")),
        }
    }
    out
}

fn http_date(text: &str) -> Option<i64> {
    const MONTHS: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    let (_, rest) = text.split_once(", ")?;
    let parts: Vec<&str> = rest.split(' ').collect();
    let [day, month, year, time, "GMT"] = parts.as_slice() else {
        return None;
    };
    let day: i64 = day.parse().ok().filter(|day| (1..=31).contains(day))?;
    let month = MONTHS.iter().position(|name| name == month)?;
    let year: i64 = year
        .parse()
        .ok()
        .filter(|year| (1970..=9999).contains(year))?;
    let clock: Vec<i64> = time
        .split(':')
        .map(|part| part.parse().ok().filter(|n| (0..60).contains(n)))
        .collect::<Option<_>>()?;
    let [hour, minute, second] = clock.as_slice() else {
        return None;
    };
    let (shifted_year, shifted_month) = if month < 2 {
        (year - 1, month + 10)
    } else {
        (year, month - 2)
    };
    let leap_days = shifted_year / 4 - shifted_year / 100 + shifted_year / 400;
    let month_days = (153 * i64::try_from(shifted_month).ok()? + 2) / 5;
    let days = shifted_year * 365 + leap_days + month_days + day - 1 - 719_468;
    Some(days * 86_400 + hour * 3600 + minute * 60 + second)
}
