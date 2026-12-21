use serde::Serialize;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum AppError {
    #[error("Network error: {0}")]
    Network(#[from] reqwest::Error),

    #[error("Apple Music API error ({status}): {message}")]
    Api { status: u16, message: String },

    #[error("Authentication required: {0}")]
    Unauthorized(String),

    #[error("Developer token extraction failed: {0}")]
    JwtExtraction(String),

    #[error("Credential vault error: {0}")]
    Vault(String),

    #[error("Database error: {0}")]
    Database(#[from] rusqlite::Error),

    #[error("Serialization error: {0}")]
    Json(#[from] serde_json::Error),

    #[error("XML/TTML parsing error: {0}")]
    Xml(String),

    #[error("Image decoding error: {0}")]
    Image(String),

    #[error("IO error: {0}")]
    Io(#[from] std::io::Error),

    #[error("{0}")]
    Internal(String),
}

impl Serialize for AppError {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        serializer.serialize_str(&self.to_string())
    }
}

pub type AppResult<T> = Result<T, AppError>;
