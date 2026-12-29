use super::EditError;

#[derive(Debug, Clone, PartialEq)]
pub struct VideoLayer {
    path: String,
    duration: i64,
    pub start: i64,
    pub source_start: i64,
    pub source_end: i64,
    pub scale: f64,
    pub x: f64,
    pub y: f64,
    pub chroma_key: bool,
}

impl VideoLayer {
    pub const MIN_SCALE: f64 = 0.05;
    pub const MAX_SCALE: f64 = 1.0;
    pub const DEFAULT_SCALE: f64 = 0.33;
    pub const DEFAULT_X: f64 = 0.95;
    pub const DEFAULT_Y: f64 = 0.95;

    pub fn new(path: &str, duration: i64, start: i64) -> Result<Self, EditError> {
        if path.trim().is_empty() {
            return Err(EditError::Path);
        }
        if duration <= 0 {
            return Err(EditError::Duration);
        }
        if start < 0 {
            return Err(EditError::Start);
        }
        Ok(Self {
            path: path.to_owned(),
            duration,
            start,
            source_start: 0,
            source_end: duration,
            scale: Self::DEFAULT_SCALE,
            x: Self::DEFAULT_X,
            y: Self::DEFAULT_Y,
            chroma_key: false,
        })
    }

    pub fn path(&self) -> &str {
        &self.path
    }

    pub fn duration(&self) -> i64 {
        self.duration
    }

    pub fn length(&self) -> i64 {
        self.source_end - self.source_start
    }

    pub fn end(&self) -> i64 {
        self.start + self.length()
    }

    pub fn validate(&self) -> Result<(), EditError> {
        if self.start < 0 {
            return Err(EditError::Start);
        }
        if self.source_start < 0
            || self.source_end <= self.source_start
            || self.source_end > self.duration
        {
            return Err(EditError::SourceRange);
        }
        if !(Self::MIN_SCALE..=Self::MAX_SCALE).contains(&self.scale) {
            return Err(EditError::LayerScale);
        }
        if !(0.0..=1.0).contains(&self.x) || !(0.0..=1.0).contains(&self.y) {
            return Err(EditError::LayerPlace);
        }
        Ok(())
    }
}
