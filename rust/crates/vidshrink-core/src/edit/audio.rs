use super::{ClipEffects, EditError};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum EditAudioKind {
    #[default]
    Detached,
    Narration,
}

#[derive(Debug, Clone, PartialEq)]
pub struct EditAudioClip {
    path: String,
    duration: i64,
    source_start: i64,
    source_end: i64,
    start: i64,
    level_db: f64,
    kind: EditAudioKind,
}

impl EditAudioClip {
    pub fn new(
        path: &str,
        duration: i64,
        (source_start, source_end): (i64, i64),
        start: i64,
        level_db: f64,
        kind: EditAudioKind,
    ) -> Result<Self, EditError> {
        if path.trim().is_empty() {
            return Err(EditError::Path);
        }
        if duration <= 0 {
            return Err(EditError::Duration);
        }
        if source_start < 0 || source_end <= source_start || source_end > duration {
            return Err(EditError::SourceRange);
        }
        if start < 0 {
            return Err(EditError::Start);
        }
        if !(ClipEffects::MIN_VOLUME_DB..=ClipEffects::MAX_VOLUME_DB).contains(&level_db) {
            return Err(EditError::Level);
        }
        Ok(Self {
            path: path.to_owned(),
            duration,
            source_start,
            source_end,
            start,
            level_db,
            kind,
        })
    }

    pub fn path(&self) -> &str {
        &self.path
    }

    pub fn duration(&self) -> i64 {
        self.duration
    }

    pub fn source_start(&self) -> i64 {
        self.source_start
    }

    pub fn source_end(&self) -> i64 {
        self.source_end
    }

    pub fn start(&self) -> i64 {
        self.start
    }

    pub fn level_db(&self) -> f64 {
        self.level_db
    }

    pub fn kind(&self) -> EditAudioKind {
        self.kind
    }

    pub fn length(&self) -> i64 {
        self.source_end - self.source_start
    }

    pub fn end(&self) -> i64 {
        self.start + self.length()
    }

    pub fn moved_to(&self, start: i64) -> Result<Self, EditError> {
        if start < 0 {
            return Err(EditError::Start);
        }
        Ok(Self {
            start,
            ..self.clone()
        })
    }

    pub fn with_level(&self, level_db: f64) -> Self {
        Self {
            level_db: Self::clamp_level(level_db),
            ..self.clone()
        }
    }

    pub fn trimmed_to(&self, head: bool, edge: i64) -> Self {
        let distance = edge.saturating_sub(self.start);
        if head {
            let shift = distance.clamp(-self.source_start.min(self.start), self.length() - 1);
            Self {
                source_start: self.source_start + shift,
                start: self.start + shift,
                ..self.clone()
            }
        } else {
            let length = distance.clamp(1, self.duration - self.source_start);
            Self {
                source_end: self.source_start + length,
                ..self.clone()
            }
        }
    }

    pub fn clamp_level(level_db: f64) -> f64 {
        super::clamp_tenth(
            level_db,
            ClipEffects::MIN_VOLUME_DB,
            ClipEffects::MAX_VOLUME_DB,
            0.0,
        )
    }
}
