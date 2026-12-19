//! The structured error every command returns to the frontend: a stable code plus a readable message.

use serde::Serialize;
use studio_formats::FormatError;

/// The code of a refusal of the chosen format alone: the file fits in another one.
pub const MISFIT: &str = "misfit";

#[derive(Debug, Clone, Serialize, thiserror::Error)]
#[error("{message}")]
#[serde(rename_all = "camelCase")]
pub struct CommandError {
    /// Stable machine-readable code (`key_required`, `authentication`, `io`, ...).
    pub code: &'static str,
    pub message: String,
    /// Says yes to the question `message` asks, when the call is made again with it ([`crate::folder::write`]).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub token: Option<String>,
}

impl CommandError {
    pub fn new(code: &'static str, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
            token: None,
        }
    }

    pub fn not_found(what: impl Into<String>) -> Self {
        Self::new("not_found", what)
    }
}

impl From<FormatError> for CommandError {
    fn from(error: FormatError) -> Self {
        let code = match &error {
            FormatError::Npc { code, why, token } => {
                return Self {
                    token: (!token.is_empty()).then(|| token.clone()),
                    ..Self::new(code, why.clone())
                };
            }
            FormatError::Truncated { .. } | FormatError::Invalid(_) => "invalid_data",
            FormatError::Misfit(_) => MISFIT,
            FormatError::Unsupported(_) => "unsupported",
            FormatError::Integrity(_) => "integrity",
            FormatError::Key(_) => "key",
            FormatError::Io { source, .. } if studio_formats::error::in_use(source) => {
                crate::file_io::IN_USE
            }
            FormatError::Io { .. } => "io",
        };
        Self::new(code, error.to_string())
    }
}

impl From<std::io::Error> for CommandError {
    fn from(error: std::io::Error) -> Self {
        Self::new("io", error.to_string())
    }
}

impl From<serde_json::Error> for CommandError {
    fn from(error: serde_json::Error) -> Self {
        Self::new("invalid_data", error.to_string())
    }
}

pub type CommandResult<T> = Result<T, CommandError>;

#[cfg(test)]
mod tests {
    use super::*;

    /// Another program's hold is its own code on Windows, so the window can tell it from other filesystem errors.
    #[test]
    fn a_held_file_is_code_in_use() {
        let held = FormatError::io(r"C:\a.SData", std::io::Error::from_raw_os_error(32));
        let code = if cfg!(windows) { "in_use" } else { "io" };
        assert_eq!(CommandError::from(held).code, code);
        let gone = FormatError::io(
            r"C:\a.SData",
            std::io::Error::from(std::io::ErrorKind::NotFound),
        );
        assert_eq!(CommandError::from(gone).code, "io");
    }
}
