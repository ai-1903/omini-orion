use thiserror::Error;

pub type Result<T> = std::result::Result<T, OrionError>;

#[derive(Debug, Error)]
pub enum OrionError {
    #[error("invalid input: {0}")]
    InvalidInput(String),
    #[error("not found: {0}")]
    NotFound(String),
    #[error("parse error: {0}")]
    Parse(String),
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
    #[error("{0}")]
    Other(String),
}

// Errors are sent to the UI and MCP clients as plain strings.
impl serde::Serialize for OrionError {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> std::result::Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.to_string())
    }
}
