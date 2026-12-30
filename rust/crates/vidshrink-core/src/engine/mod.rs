pub mod ai_plan;
pub mod arguments;
pub mod calculator;
pub mod calibration;
pub mod ceiling_guard;
pub mod chapters;
pub mod codec;
pub mod complexity;
pub mod conversion;
pub mod conversion_support;
pub mod crop;
pub mod custom_arguments;
pub mod filters;
pub mod gif;
pub mod hardware_verdict;
pub mod hdr;
pub mod hdr10plus;
pub mod intermediate;
pub mod layout;
pub mod options;
pub mod performance;
pub mod picking;
pub mod plan;
pub mod presets;
pub mod preview;
pub mod quality_search;
pub mod queue;
pub mod retry;
pub mod sampling;
pub mod scenes;
pub mod strategy;
pub mod streams;
pub mod ticks;
pub mod trim;
pub mod watch;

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
