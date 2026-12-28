pub mod arguments;
pub mod calculator;
pub mod calibration;
pub mod codec;
pub mod complexity;
pub mod crop;
pub mod filters;
pub mod hdr;
pub mod hdr10plus;
pub mod layout;
pub mod options;
pub mod picking;
pub mod plan;
pub mod retry;
pub mod sampling;
pub mod scenes;
pub mod strategy;
pub mod streams;
pub mod trim;

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum PlanError {
    #[error("kodlayıcının kalite ölçeği yok: {0}")]
    NoQualityScale(String),
    #[error("süresi bilinmeyen kaynakta kesimin bitişi verilmeli")]
    OpenTrimWithoutDuration,
    #[error("bilinmeyen kilitli kodlayıcı: {0}")]
    UnknownLockedCodec(String),
    #[error("kalite kipinde CRF yok")]
    MissingCrf,
    #[error("argüman dizisinde girdi bayrağı yok")]
    MissingInput,
    #[error("kesim boş: {start}-{end}")]
    EmptyTrim { start: String, end: String },
}
