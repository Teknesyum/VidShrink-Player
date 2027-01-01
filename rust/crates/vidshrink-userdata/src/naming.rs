use serde_json::{Map, Value};
use vidshrink_core::naming::SHRINK;
pub use vidshrink_core::naming::{NameDate, NameInfo, PatternError};

use crate::Error;

pub const KEY: &str = "outputNamePattern";

pub fn read(settings: &Value) -> &str {
    settings
        .get(KEY)
        .and_then(Value::as_str)
        .filter(|value| !value.trim().is_empty())
        .unwrap_or(SHRINK.default)
}

pub fn write(settings: &mut Map<String, Value>, pattern: &str) -> Result<(), PatternError> {
    SHRINK.check(pattern)?;
    settings.insert(KEY.into(), pattern.into());
    Ok(())
}

pub fn stem(settings: &Value, info: &NameInfo<'_>) -> String {
    SHRINK.apply(read(settings), info)
}

pub fn parse(text: &str) -> Result<Value, Error> {
    serde_json::from_str::<Value>(text.trim_start_matches('\u{feff}'))
        .ok()
        .filter(Value::is_object)
        .ok_or(Error::InvalidData)
}
