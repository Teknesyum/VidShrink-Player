use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::json::Json;

pub const FILE_NAME: &str = "paylasim-hedefleri.json";
pub const UGUU_MAX_BYTES: i64 = 134_217_728;
pub const STORAGE_TO_MAX_BYTES: i64 = 26_843_545_600;

#[derive(Debug, Default, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(default, rename_all = "camelCase")]
pub struct ShareTarget {
    pub id: String,
    pub display_name: String,
    pub max_bytes: i64,
    pub retention_days: Vec<i32>,
    pub default_retention_days: Option<i32>,
    pub fixed_retention_hours: Option<i32>,
    pub can_delete: bool,
    pub plays_in_browser: bool,
    pub endpoints: BTreeMap<String, String>,
}

impl ShareTarget {
    pub fn has_fixed_retention(&self) -> bool {
        self.retention_days.is_empty() && self.fixed_retention_hours.is_some()
    }

    pub fn accepts(&self, bytes: i64) -> bool {
        self.max_bytes <= 0 || bytes <= self.max_bytes
    }

    pub fn endpoint(&self, name: &str) -> Option<&str> {
        self.endpoints
            .get(name)
            .map(String::as_str)
            .filter(|url| !url.trim().is_empty())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(default)]
pub struct ShareTargetTable {
    pub version: i32,
    pub default: String,
    pub targets: Vec<ShareTarget>,
}

impl Default for ShareTargetTable {
    fn default() -> Self {
        Self {
            version: 1,
            default: String::new(),
            targets: Vec::new(),
        }
    }
}

impl ShareTargetTable {
    pub fn fallback() -> Self {
        Self {
            default: "storage.to".into(),
            targets: vec![
                ShareTarget {
                    id: "storage.to".into(),
                    display_name: "storage.to".into(),
                    max_bytes: STORAGE_TO_MAX_BYTES,
                    retention_days: (1..=7).collect(),
                    default_retention_days: Some(1),
                    can_delete: true,
                    plays_in_browser: true,
                    ..ShareTarget::default()
                },
                ShareTarget {
                    id: "uguu.se".into(),
                    display_name: "uguu.se".into(),
                    max_bytes: UGUU_MAX_BYTES,
                    fixed_retention_hours: Some(3),
                    plays_in_browser: true,
                    ..ShareTarget::default()
                },
            ],
            ..Self::default()
        }
    }

    pub fn find(&self, id: &str) -> Option<&ShareTarget> {
        self.targets
            .iter()
            .find(|target| target.id.eq_ignore_ascii_case(id))
    }

    pub fn default_target(&self) -> Option<&ShareTarget> {
        self.find(&self.default).or_else(|| self.targets.first())
    }

    pub fn accepting(&self, bytes: i64) -> impl Iterator<Item = &ShareTarget> {
        self.targets
            .iter()
            .filter(move |target| target.accepts(bytes))
    }

    pub fn smallest_accepting(&self, bytes: i64, exclude_id: Option<&str>) -> Option<&ShareTarget> {
        self.accepting(bytes)
            .filter(|target| exclude_id.is_none_or(|id| !target.id.eq_ignore_ascii_case(id)))
            .min_by_key(|target| {
                if target.max_bytes <= 0 {
                    i64::MAX
                } else {
                    target.max_bytes
                }
            })
    }

    pub fn parse(text: &str) -> Option<Self> {
        let mut root = Json::parse_lenient(text).ok()?;
        if root == Json::Null {
            return Some(Self::default());
        }
        const TARGET_FIELDS: &[&str] = &[
            "id",
            "displayName",
            "maxBytes",
            "retentionDays",
            "defaultRetentionDays",
            "fixedRetentionHours",
            "canDelete",
            "playsInBrowser",
            "endpoints",
        ];
        let Json::Obj(members) = &mut root else {
            return None;
        };
        for (key, value) in members {
            canonicalize(key, &["version", "default", "targets"]);
            if key == "targets"
                && let Json::Arr(targets) = value
            {
                for target in targets {
                    if let Json::Obj(fields) = target {
                        for (key, _) in fields {
                            canonicalize(key, TARGET_FIELDS);
                        }
                    }
                }
            }
        }
        serde_json::from_value(serde_json::from_str::<serde_json::Value>(&root.to_indented()).ok()?)
            .ok()
    }

    pub fn parse_or_fallback(text: Option<&str>) -> Self {
        text.and_then(Self::parse)
            .filter(|table| !table.targets.is_empty())
            .unwrap_or_else(Self::fallback)
    }
}

fn canonicalize(key: &mut String, names: &[&str]) {
    if let Some(name) = names.iter().find(|name| key.eq_ignore_ascii_case(name)) {
        *key = (*name).to_owned();
    }
}
