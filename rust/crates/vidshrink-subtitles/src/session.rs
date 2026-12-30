use std::fmt;

use base64::Engine;
use base64::alphabet;
use base64::engine::{DecodePaddingMode, GeneralPurpose, GeneralPurposeConfig};
use parking_lot::Mutex;
use serde_json::Value;

const LAST_SECOND: i64 = 253_402_300_799;
const LENIENT: GeneralPurpose = GeneralPurpose::new(
    &alphabet::STANDARD,
    GeneralPurposeConfig::new()
        .with_decode_allow_trailing_bits(true)
        .with_decode_padding_mode(DecodePaddingMode::RequireCanonical),
);

#[derive(Clone, PartialEq, Eq)]
pub struct Session {
    pub token: String,
    pub host: String,
    pub expires: i64,
}

impl Session {
    pub const DEFAULT_HOST: &'static str = "api.opensubtitles.com";

    pub fn valid(&self, now: i64) -> bool {
        !self.token.is_empty() && now < self.expires
    }

    pub fn vip(&self) -> bool {
        self.host
            .get(..3)
            .is_some_and(|start| start.eq_ignore_ascii_case("vip"))
    }

    pub fn base_url(&self) -> String {
        let host = match self.host.as_str() {
            "" => Self::DEFAULT_HOST,
            host => host,
        };
        format!("https://{host}/api/v1")
    }
}

impl fmt::Debug for Session {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Session")
            .field("host", &self.host)
            .field("expires", &self.expires)
            .finish_non_exhaustive()
    }
}

pub trait SessionStore: Send + Sync {
    fn read(&self) -> Option<Session>;
    fn write(&self, session: &Session);
    fn clear(&self);
}

#[derive(Debug, Default)]
pub struct MemorySessionStore(Mutex<Option<Session>>);

impl SessionStore for MemorySessionStore {
    fn read(&self) -> Option<Session> {
        self.0.lock().clone()
    }

    fn write(&self, session: &Session) {
        *self.0.lock() = Some(session.clone());
    }

    fn clear(&self) {
        *self.0.lock() = None;
    }
}

pub(crate) fn in_range(seconds: i64) -> bool {
    seconds <= LAST_SECOND
}

pub fn token_expiry(token: &str) -> Option<i64> {
    let mut parts = token.split('.');
    let (_, claims, _) = (parts.next()?, parts.next()?, parts.next()?);
    if parts.next().is_some() {
        return None;
    }
    let padding = claims.len().next_multiple_of(4) - claims.len();
    let claims: String = claims
        .chars()
        .chain("=".repeat(padding).chars())
        .filter(|c| !matches!(c, ' ' | '\t' | '\r' | '\n'))
        .map(|c| match c {
            '-' => '+',
            '_' => '/',
            other => other,
        })
        .collect();
    let claims: Value = serde_json::from_slice(&LENIENT.decode(claims).ok()?).ok()?;
    claims
        .get("exp")?
        .as_i64()
        .filter(|seconds| *seconds > 0 && in_range(*seconds))
}
