use super::EditError;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EditMarker {
    time: i64,
    name: Option<String>,
}

impl EditMarker {
    pub fn new(time: i64, name: Option<&str>) -> Result<Self, EditError> {
        if time < 0 {
            return Err(EditError::Time);
        }
        Ok(Self {
            time,
            name: super::clip::normalize_label(name),
        })
    }

    pub fn time(&self) -> i64 {
        self.time
    }

    pub fn name(&self) -> Option<&str> {
        self.name.as_deref()
    }
}
