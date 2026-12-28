/// Everything that can go wrong talking to the backend. Clone-able and
/// string-based so it can travel inside UI messages.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ApiError {
    /// Network failure, TLS failure or timeout. The request can be retried.
    #[error("server unavailable: {0}")]
    Unreachable(String),
    /// Missing or expired session token (HTTP 401).
    #[error("authentication required")]
    Unauthorized,
    /// HTTP 403, e.g. locked account or admin-only action.
    #[error("{0}")]
    Forbidden(String),
    /// HTTP 404.
    #[error("{0}")]
    NotFound(String),
    /// Any other 4xx/5xx; `detail` is the server's message.
    #[error("{detail}")]
    Rejected { status: u16, detail: String },
    /// The server answered with something we could not decode or that
    /// violates our domain rules (e.g. a NaN price).
    #[error("bad response from server: {0}")]
    InvalidResponse(String),
    /// Client misconfiguration (bad URL, bad fingerprint, TLS setup).
    #[error("configuration error: {0}")]
    Config(String),
}

impl ApiError {
    /// Whether retrying the same request later might succeed.
    pub const fn is_retryable(&self) -> bool {
        matches!(self, Self::Unreachable(_))
    }
}

/// Render an error with its full `source()` chain; reqwest hides the useful
/// part (e.g. "certificate fingerprint mismatch") several levels down.
pub(crate) fn chain(err: &dyn std::error::Error) -> String {
    let mut out = err.to_string();
    let mut source = err.source();
    while let Some(inner) = source {
        let text = inner.to_string();
        if !out.contains(&text) {
            out.push_str(": ");
            out.push_str(&text);
        }
        source = inner.source();
    }
    out
}
