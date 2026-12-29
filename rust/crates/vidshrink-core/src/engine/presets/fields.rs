use super::{PresetError, PresetFileError, SCHEMA_VERSION};
use crate::json::Json;

pub trait Named: Copy + 'static {
    const ALL: &'static [(&'static str, Self)];

    fn text(self) -> &'static str;

    fn json(self) -> Json {
        Json::Str(self.text().to_owned())
    }

    fn read(text: &str) -> Option<Self> {
        let text = text.trim();
        let by_number = || Self::ALL.get(text.parse::<usize>().ok()?);
        Self::ALL
            .iter()
            .find(|(name, _)| name.eq_ignore_ascii_case(text))
            .or_else(by_number)
            .map(|(_, value)| *value)
    }
}

macro_rules! named {
    ($type:ident { $($name:ident),+ }) => {
        impl Named for $type {
            const ALL: &'static [(&'static str, Self)] =
                &[$((stringify!($name), $type::$name)),+];

            fn text(self) -> &'static str {
                match self { $($type::$name => stringify!($name)),+ }
            }
        }
    };
}
pub(super) use named;

pub struct Field<'a> {
    key: String,
    path: String,
    value: &'a Json,
}

impl<'a> Field<'a> {
    fn new(parent: &str, key: &str, value: &'a Json) -> Self {
        Self {
            key: key.to_ascii_lowercase(),
            path: format!("{parent}.{key}"),
            value,
        }
    }

    pub fn name(&self) -> &str {
        &self.key
    }

    pub fn required<T>(&self, read: impl Fn(&Json) -> Option<T>) -> Result<T, String> {
        read(self.value).ok_or_else(|| self.path.clone())
    }

    pub fn optional<T>(&self, read: impl Fn(&Json) -> Option<T>) -> Result<Option<T>, String> {
        match self.value {
            Json::Null => Ok(None),
            _ => self.required(read).map(Some),
        }
    }

    pub fn text(&self) -> Result<Option<String>, String> {
        self.optional(|v| v.as_str().map(str::to_owned))
    }

    pub fn named<T: Named>(&self) -> Result<T, String> {
        self.required(|v| T::read(v.as_str()?))
    }

    pub fn optional_named<T: Named>(&self) -> Result<Option<T>, String> {
        self.optional(|v| T::read(v.as_str()?))
    }

    pub fn children(&self) -> Result<Vec<Field<'a>>, String> {
        let members = self.value.members().ok_or_else(|| self.path.clone())?;
        Ok(members
            .iter()
            .map(|(k, v)| Field::new(&self.path, k, v))
            .collect())
    }
}

pub fn document(text: &str) -> Result<Json, PresetError> {
    Json::parse_lenient(text)
        .map_err(|e| PresetError::new(PresetFileError::NotJson, format!("line {}", e.line)))
}

pub fn root_items(root: &Json) -> Result<&[Json], PresetError> {
    if root.has_duplicate_key() {
        return Err(PresetError::new(PresetFileError::NotJson, "duplicate key"));
    }
    root.get("presets")
        .and_then(Json::items)
        .ok_or_else(|| PresetError::new(PresetFileError::NotPresetFile, "presets"))
}

pub fn check_schema(root: &Json) -> Result<(), PresetError> {
    match root.get("schema").and_then(Json::as_i32) {
        None => Err(PresetError::new(PresetFileError::SchemaMissing, "schema")),
        Some(n) if n > SCHEMA_VERSION => Err(PresetError::new(
            PresetFileError::SchemaTooNew,
            n.to_string(),
        )),
        Some(_) => Ok(()),
    }
}

pub fn read_item(
    item: &Json,
    index: usize,
    mut set: impl FnMut(&Field) -> Result<(), String>,
) -> Result<(), PresetError> {
    let members = item
        .members()
        .ok_or_else(|| PresetError::invalid(index, ""))?;
    for (key, value) in members {
        set(&Field::new("", key, value)).map_err(|path| PresetError::invalid(index, &path))?;
    }
    Ok(())
}
