use thiserror::Error;

#[derive(Error, Debug)]
pub enum GlassPulseError {
    #[error("Database error: {0}")]
    Db(#[from] rusqlite::Error),

    #[error("IO error: {0}")]
    Io(#[from] std::io::Error),

    #[error("Serialization error: {0}")]
    Json(#[from] serde_json::Error),

    #[error("Excel error: {0}")]
    Excel(String),

    #[error("PDF error: {0}")]
    Pdf(String),

    #[error("Optimizer error: {0}")]
    Optimizer(String),

    #[error("File is currently locked by another program (for example, Excel): {0}")]
    FileLocked(String),

    #[error("Validation error: {0}")]
    Validation(String),

    #[error("Not found: {0}")]
    NotFound(String),

    #[error("Authentication failed: {0}")]
    Auth(String),

    #[error("Archive/XML error: {0}")]
    Archive(String),
}

pub type Result<T> = std::result::Result<T, GlassPulseError>;
