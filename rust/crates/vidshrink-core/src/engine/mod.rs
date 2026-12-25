pub mod codec;
pub mod complexity;
pub mod filters;
pub mod plan;
pub mod strategy;
pub mod streams;
pub mod trim;

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum PlanError {
    #[error("kodlayıcının kalite ölçeği yok: {0}")]
    NoQualityScale(String),
    #[error("süresi bilinmeyen kaynakta kesimin bitişi verilmeli")]
    OpenTrimWithoutDuration,
    #[error("kesim boş: {start}-{end}")]
    EmptyTrim { start: String, end: String },
}
