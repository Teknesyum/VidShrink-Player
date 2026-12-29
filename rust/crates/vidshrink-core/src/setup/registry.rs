use std::io;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Value {
    Text(String),
    Expand(String),
    Number(u32),
    Empty,
}

impl Value {
    pub fn text(value: impl Into<String>) -> Self {
        Self::Text(value.into())
    }

    pub fn as_text(&self) -> Option<&str> {
        match self {
            Self::Text(text) | Self::Expand(text) => Some(text),
            _ => None,
        }
    }
}

pub trait Registry {
    fn exists(&self, key: &str) -> bool;
    fn subkeys(&self, key: &str) -> Vec<String>;
    fn names(&self, key: &str) -> Vec<String>;
    fn get(&self, key: &str, name: &str) -> Option<Value>;
    fn set(&self, key: &str, name: &str, value: &Value) -> io::Result<()>;
    fn delete_value(&self, key: &str, name: &str) -> io::Result<()>;
    fn delete_tree(&self, key: &str) -> io::Result<()>;

    fn delete_if_empty(&self, key: &str) -> io::Result<bool> {
        if !self.exists(key) || !self.subkeys(key).is_empty() || !self.names(key).is_empty() {
            return Ok(false);
        }
        self.delete_tree(key).map(|()| true)
    }
}
