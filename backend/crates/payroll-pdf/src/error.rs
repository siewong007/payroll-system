#[derive(Debug, thiserror::Error)]
pub enum PdfError {
    #[error("Font parse error: {0}")]
    FontParse(String),
    #[error("RNG error: {0}")]
    Rng(String),
    #[error("PDF encryption error: {0}")]
    Encryption(String),
    #[error("ZIP packaging error: {0}")]
    Zip(String),
    #[error("Arithmetic overflow: {0}")]
    Overflow(String),
    #[error("{0}")]
    Empty(String),
}
