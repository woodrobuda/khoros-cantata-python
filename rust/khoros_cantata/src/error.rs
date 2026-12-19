use thiserror::Error;

#[derive(Debug, Error)]
pub enum CantataError {
    #[error("{0}")]
    Message(String),
    #[error("data unavailable on {0}")]
    DataUnavailable(String),
    #[error("input already connected: {0}")]
    AlreadyConnected(String),
    #[error("workspace stalled; unresolved nodes: {0:?}")]
    Stalled(Vec<String>),
    #[error("no native operator for {0}:{1}")]
    MissingOperator(String, String),
    #[error("NameError: {0}")]
    Name(String),
    #[error("SyntaxError: {0}")]
    Syntax(String),
    #[error("KDBM format error: {0}")]
    Kdbm(String),
    #[error("VIFF format error: {0}")]
    Viff(String),
    #[error("UIS parse error: {0}")]
    Uis(String),
    #[error(transparent)]
    Io(#[from] std::io::Error),
    #[error(transparent)]
    Json(#[from] serde_json::Error),
    #[error(transparent)]
    Sqlite(#[from] rusqlite::Error),
}

pub type Result<T> = std::result::Result<T, CantataError>;

impl CantataError {
    pub fn msg(s: impl Into<String>) -> Self {
        Self::Message(s.into())
    }
}
