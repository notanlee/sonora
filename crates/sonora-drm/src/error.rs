use thiserror::Error;

#[derive(Debug, Error)]
pub enum DrmError {
    #[error("Proxy server error: {0}")]
    Proxy(String),

    #[error("WebView2 error: {0}")]
    WebView2(String),

    #[error("Win32 error: {0}")]
    Windows(String),

    #[error("JSON serialization error: {0}")]
    Json(#[from] serde_json::Error),

    #[error("Core error: {0}")]
    Core(#[from] sonora_core::AppError),

    #[error("DRM worker channel closed")]
    ChannelClosed,

    #[error("Operation cancelled")]
    Cancelled,

    #[error("Operation timed out: {0}")]
    Timeout(String),
}

impl From<windows_core::Error> for DrmError {
    fn from(err: windows_core::Error) -> Self {
        Self::Windows(err.to_string())
    }
}

impl From<webview2_com::Error> for DrmError {
    fn from(err: webview2_com::Error) -> Self {
        Self::WebView2(err.to_string())
    }
}

pub type DrmResult<T> = Result<T, DrmError>;
