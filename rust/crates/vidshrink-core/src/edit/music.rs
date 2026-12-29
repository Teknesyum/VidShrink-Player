use super::EditError;

#[derive(Debug, Clone, PartialEq)]
pub struct EditMusic {
    path: String,
    duration: i64,
    start: i64,
    level_db: f64,
    duck: bool,
    duck_db: f64,
    duck_release_ms: i32,
}

impl EditMusic {
    pub const MIN_LEVEL_DB: f64 = -30.0;
    pub const MAX_LEVEL_DB: f64 = 6.0;
    pub const MIN_DUCK_DB: f64 = 3.0;
    pub const MAX_DUCK_DB: f64 = 30.0;
    pub const DEFAULT_DUCK_DB: f64 = 12.0;
    pub const MIN_DUCK_RELEASE_MS: i32 = 50;
    pub const MAX_DUCK_RELEASE_MS: i32 = 3000;
    pub const DEFAULT_DUCK_RELEASE_MS: i32 = 400;

    pub fn new(path: &str, duration: i64, start: i64, level_db: f64) -> Result<Self, EditError> {
        if path.trim().is_empty() {
            return Err(EditError::Path);
        }
        if duration <= 0 {
            return Err(EditError::Duration);
        }
        if start < 0 {
            return Err(EditError::Start);
        }
        if !(Self::MIN_LEVEL_DB..=Self::MAX_LEVEL_DB).contains(&level_db) {
            return Err(EditError::Level);
        }
        Ok(Self {
            path: path.to_owned(),
            duration,
            start,
            level_db,
            duck: false,
            duck_db: Self::DEFAULT_DUCK_DB,
            duck_release_ms: Self::DEFAULT_DUCK_RELEASE_MS,
        })
    }

    pub fn with_duck(self, duck: bool, db: f64, release_ms: i32) -> Result<Self, EditError> {
        if !(Self::MIN_DUCK_DB..=Self::MAX_DUCK_DB).contains(&db) {
            return Err(EditError::DuckDepth);
        }
        if !(Self::MIN_DUCK_RELEASE_MS..=Self::MAX_DUCK_RELEASE_MS).contains(&release_ms) {
            return Err(EditError::DuckRelease);
        }
        Ok(Self {
            duck,
            duck_db: db,
            duck_release_ms: release_ms,
            ..self
        })
    }

    pub fn placed(&self, start: i64, level_db: f64) -> Result<Self, EditError> {
        Self::new(&self.path, self.duration, start, level_db)?.with_duck(
            self.duck,
            self.duck_db,
            self.duck_release_ms,
        )
    }

    pub fn path(&self) -> &str {
        &self.path
    }

    pub fn duration(&self) -> i64 {
        self.duration
    }

    pub fn start(&self) -> i64 {
        self.start
    }

    pub fn level_db(&self) -> f64 {
        self.level_db
    }

    pub fn duck(&self) -> bool {
        self.duck
    }

    pub fn duck_db(&self) -> f64 {
        self.duck_db
    }

    pub fn duck_release_ms(&self) -> i32 {
        self.duck_release_ms
    }

    pub fn has_duck_settings(&self) -> bool {
        self.duck
            || self.duck_db != Self::DEFAULT_DUCK_DB
            || self.duck_release_ms != Self::DEFAULT_DUCK_RELEASE_MS
    }

    pub fn clamp_level(level_db: f64) -> f64 {
        super::clamp_tenth(level_db, Self::MIN_LEVEL_DB, Self::MAX_LEVEL_DB, 0.0)
    }

    pub fn clamp_duck(duck_db: f64) -> f64 {
        super::clamp_tenth(
            duck_db,
            Self::MIN_DUCK_DB,
            Self::MAX_DUCK_DB,
            Self::DEFAULT_DUCK_DB,
        )
    }

    pub fn clamp_release(release_ms: i32) -> i32 {
        release_ms.clamp(Self::MIN_DUCK_RELEASE_MS, Self::MAX_DUCK_RELEASE_MS)
    }
}
