use thiserror::Error;

#[derive(Debug, Error)]
pub enum Error {
    #[error("yt-dlp is not installed")]
    YtDlpMissing,

    #[error("invalid URL: {0}")]
    InvalidUrl(String),

    #[error("process error: {0}")]
    Process(String),

    #[error("parse error: {0}")]
    Parse(String),

    #[error("io error: {0}")]
    Io(#[from] std::io::Error),

    #[error("serialization error: {0}")]
    Json(#[from] serde_json::Error),

    #[error("download canceled")]
    Canceled,

    #[error("checksum mismatch: expected {expected}, got {actual}")]
    ChecksumMismatch { expected: String, actual: String },

    #[error("{0}")]
    Other(String),
}

pub type Result<T> = std::result::Result<T, Error>;
