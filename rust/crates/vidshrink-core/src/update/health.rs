use super::moment::Moment;
use crate::json::Json;

pub const FILE_NAME: &str = "update-health.json";
pub const FAILURE_LIMIT: i32 = 3;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Health {
    pub last_success: Option<Moment>,
    pub failing_since: Option<Moment>,
    pub failures: i32,
    pub last_error: String,
}

impl Health {
    pub fn read(text: &str) -> Self {
        let Ok(root) = Json::parse(text) else {
            return Self::default();
        };
        let time = |name| {
            root.get(name)
                .and_then(Json::as_str)
                .and_then(Moment::parse)
        };
        Self {
            last_success: time("lastSuccess"),
            failing_since: time("failingSince"),
            failures: root
                .get("failures")
                .and_then(Json::as_i32)
                .unwrap_or(0)
                .max(0),
            last_error: root
                .get("lastError")
                .and_then(Json::as_str)
                .unwrap_or_default()
                .to_owned(),
        }
    }

    pub fn succeeded(now: Moment) -> Self {
        Self {
            last_success: Some(now),
            ..Self::default()
        }
    }

    pub fn failed(mut self, now: Moment, reason: &str) -> Self {
        self.failures = self.failures.saturating_add(1);
        self.failing_since.get_or_insert(now);
        self.last_error = reason.to_owned();
        self
    }

    pub fn is_stuck(&self) -> bool {
        self.failures >= FAILURE_LIMIT
    }

    pub fn to_json(&self) -> String {
        let mut members = Vec::new();
        let mut add = |name: &str, value: Json| members.push((name.to_owned(), value));
        if let Some(time) = self.last_success {
            add("lastSuccess", Json::Str(time.to_string()));
        }
        if let Some(time) = self.failing_since {
            add("failingSince", Json::Str(time.to_string()));
        }
        add("failures", self.failures.into());
        if !self.last_error.is_empty() {
            add("lastError", self.last_error.as_str().into());
        }
        Json::Obj(members).to_indented()
    }
}
