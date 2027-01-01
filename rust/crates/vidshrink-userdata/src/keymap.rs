use std::collections::BTreeMap;
use std::path::Path;
use std::sync::OnceLock;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::{Error, disk};

pub const FILE_NAME: &str = "shortcut-bindings.json";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Map {
    Player,
    Editor,
    Shell,
}

#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Binding {
    pub map: Map,
    pub id: String,
    pub command: String,
    pub amount: Option<f64>,
    pub step: Option<String>,
    pub label_key: Option<String>,
}

impl Binding {
    pub fn rebindable(&self) -> bool {
        !self.id.starts_with("Wheel/")
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Input(Gesture);

#[derive(Debug, Clone, PartialEq, Eq)]
enum Gesture {
    Key {
        key: &'static str,
        modifiers: i32,
        symbol: Option<String>,
    },
    Wheel(i32),
    Press(&'static str),
}

#[derive(Deserialize)]
struct EnumValue {
    kind: String,
    name: String,
    number: i32,
    canon: String,
}

fn enum_values() -> &'static [EnumValue] {
    static VALUES: OnceLock<Vec<EnumValue>> = OnceLock::new();
    VALUES.get_or_init(|| {
        serde_json::from_str(include_str!("input-enums.json")).expect("valid input enum table")
    })
}

fn parse_enum(kind: &str, text: &str) -> Option<&'static str> {
    let names = || enum_values().iter().filter(|entry| entry.kind == kind);
    let text = text.trim();
    let number = match text.parse() {
        Ok(number) => number,
        Err(_) => text.split(',').try_fold(0, |value, name| {
            names()
                .find(|entry| entry.name == name.trim())
                .map(|entry| value | entry.number)
        })?,
    };
    names()
        .find(|entry| entry.number == number)
        .map(|entry| entry.canon.as_str())
}

impl Input {
    pub fn parse(text: &str) -> Option<Self> {
        let modifiers = |text: &str| {
            text.bytes()
                .all(|byte| byte.is_ascii_digit())
                .then(|| text.parse().ok())
                .flatten()
        };
        let mut parts = text.splitn(4, '/');
        let kind = parts.next()?;
        let value = parts.next()?;
        let gesture = match kind {
            "Press" if parts.next().is_none() => Gesture::Press(parse_enum("button", value)?),
            "Wheel" if parts.next().is_none() => Gesture::Wheel(modifiers(value)?),
            "Key" => {
                let key = parse_enum("key", value).filter(|key| *key != "None")?;
                let modifiers = modifiers(parts.next()?)?;
                let symbol = parts
                    .next()
                    .filter(|symbol| !symbol.is_empty())
                    .map(str::to_owned);
                Gesture::Key {
                    key,
                    modifiers,
                    symbol,
                }
            }
            _ => return None,
        };
        Some(Self(gesture))
    }

    pub fn canonical(&self) -> String {
        match &self.0 {
            Gesture::Key {
                key,
                modifiers,
                symbol,
            } => {
                let mut value = format!("Key/{key}/{modifiers}");
                if let Some(symbol) = symbol {
                    value.push('/');
                    value.push_str(symbol);
                }
                value
            }
            Gesture::Press(button) => format!("Press/{button}"),
            Gesture::Wheel(modifiers) => format!("Wheel/{modifiers}"),
        }
    }

    pub fn conflicts_with(&self, other: &Self) -> bool {
        match (&self.0, &other.0) {
            (
                Gesture::Key {
                    key: a,
                    modifiers: x,
                    ..
                },
                Gesture::Key {
                    key: b,
                    modifiers: y,
                    ..
                },
            ) => a == b && x == y,
            _ => self == other,
        }
    }

    fn has_symbol(&self) -> bool {
        matches!(
            &self.0,
            Gesture::Key {
                symbol: Some(_),
                ..
            }
        )
    }
}

pub fn defaults(map: Map) -> impl Iterator<Item = &'static Binding> {
    static DEFAULTS: OnceLock<Vec<Binding>> = OnceLock::new();
    DEFAULTS
        .get_or_init(|| {
            serde_json::from_str(include_str!("defaults.json")).expect("valid default bindings")
        })
        .iter()
        .filter(move |binding| binding.map == map)
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Keymap {
    player: BTreeMap<String, String>,
    editor: BTreeMap<String, String>,
    shell: BTreeMap<String, String>,
}

impl Keymap {
    pub fn load(folder: &Path) -> Result<Self, Error> {
        let Some(bytes) = disk::read(&folder.join(FILE_NAME))? else {
            return Ok(Self::default());
        };
        let value: Value =
            serde_json::from_slice(disk::json(&bytes)).map_err(|_| Error::InvalidData)?;
        let map = |name: &str| {
            value
                .get(name)
                .and_then(Value::as_object)
                .into_iter()
                .flatten()
                .filter_map(|(id, value)| {
                    let text = value.as_str()?;
                    (text.is_empty() || Input::parse(text).is_some())
                        .then(|| (id.clone(), text.to_owned()))
                })
                .collect()
        };
        Ok(Self {
            player: map("player"),
            editor: map("editor"),
            shell: map("shell"),
        })
    }

    pub fn save(&self, folder: &Path) -> Result<(), Error> {
        if folder.as_os_str().is_empty() {
            return Err(Error::UnsafePath);
        }
        let _lock = disk::lock(&folder.join(".userdata.lock"))?;
        let json = serde_json::to_vec_pretty(self).map_err(|_| Error::InvalidData)?;
        disk::replace(&folder.join(FILE_NAME), &json)
    }

    pub fn slots(&self, map: Map) -> impl Iterator<Item = (&'static Binding, Option<Input>)> {
        defaults(map).map(move |binding| {
            let input = self
                .overrides(map)
                .get(&binding.id)
                .map_or(binding.id.as_str(), String::as_str);
            (binding, Input::parse(input))
        })
    }

    pub fn conflicts(&self, map: Map, id: &str, input: &Input) -> Vec<&'static Binding> {
        self.slots(map)
            .filter_map(|(binding, current)| {
                (binding.id != id && current.is_some_and(|current| current.conflicts_with(input)))
                    .then_some(binding)
            })
            .collect()
    }

    pub fn assign(
        &mut self,
        map: Map,
        id: &str,
        input: Input,
    ) -> Result<Vec<&'static Binding>, Error> {
        let binding = defaults(map)
            .find(|binding| binding.id == id)
            .ok_or(Error::InvalidData)?;
        let default = Input::parse(&binding.id).expect("valid default input");
        let conflicts = self.conflicts(map, id, &input);
        let overrides = self.overrides_mut(map);
        for conflict in &conflicts {
            overrides.insert(conflict.id.clone(), String::new());
        }
        if default.conflicts_with(&input) && default.has_symbol() == input.has_symbol() {
            overrides.remove(id);
        } else {
            overrides.insert(id.into(), input.canonical());
        }
        Ok(conflicts)
    }

    pub fn unbind(&mut self, map: Map, id: &str) -> Result<(), Error> {
        if !defaults(map).any(|binding| binding.id == id) {
            return Err(Error::InvalidData);
        }
        self.overrides_mut(map).insert(id.into(), String::new());
        Ok(())
    }

    pub fn reset(&mut self, map: Map) {
        self.overrides_mut(map).clear();
    }

    fn overrides(&self, map: Map) -> &BTreeMap<String, String> {
        match map {
            Map::Player => &self.player,
            Map::Editor => &self.editor,
            Map::Shell => &self.shell,
        }
    }

    fn overrides_mut(&mut self, map: Map) -> &mut BTreeMap<String, String> {
        match map {
            Map::Player => &mut self.player,
            Map::Editor => &mut self.editor,
            Map::Shell => &mut self.shell,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn csharp_enum_aliases_are_supported() {
        let rows = include_str!("../tests/veri/kullanici-verisi.jsonl")
            .lines()
            .map(|line| serde_json::from_str::<Value>(line).unwrap());
        for row in rows.filter(|row| row["tur"] == "input-enum") {
            let name = row["name"].as_str().unwrap();
            let canon = row["canon"].as_str().unwrap();
            let number = row["number"].to_string();
            let kind = row["kind"].as_str().unwrap();
            for text in [name, &number] {
                assert_eq!(parse_enum(kind, text), Some(canon), "{kind}: {text}");
            }
        }
    }
}
