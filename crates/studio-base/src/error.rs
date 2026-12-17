//! Error type shared by every format module.

use std::path::PathBuf;

/// Every failure a format operation can report. Messages name the file region involved where one is known.
#[derive(Debug, thiserror::Error)]
pub enum FormatError {
    /// The input ended before a field could be read.
    #[error("{context}: truncated at offset {offset} (needed {needed} bytes, {available} left)")]
    Truncated {
        context: &'static str,
        offset: u64,
        needed: u64,
        available: u64,
    },

    /// The input violates a rule of its format.
    #[error("{0}")]
    Invalid(String),

    /// An edit that the NPC numbers refuse, and what the window asks about then: `npc_gap` with `row:key`, the NPC and the
    /// number it was given (and `:last` when no later NPC of its type is behind it; empty when there is nothing to ask), or
    /// `npc_numbers` and `npc_twins` with the type to repair first.
    #[error("{why}")]
    Npc {
        code: &'static str,
        why: String,
        token: String,
    },

    /// The input is sound, but the format chosen for it cannot hold it.
    #[error("{0}")]
    Misfit(String),

    /// A feature the input uses that this build does not support.
    #[error("unsupported: {0}")]
    Unsupported(String),

    /// A digest did not match the value the container recorded.
    #[error("integrity check failed: {0}")]
    Integrity(String),

    /// A key file is missing, malformed, or not the one the input needs.
    #[error("key: {0}")]
    Key(String),

    /// A filesystem operation failed.
    #[error("{path}: {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
}

impl FormatError {
    pub fn invalid(message: impl Into<String>) -> Self {
        Self::Invalid(message.into())
    }

    pub fn io(path: impl Into<PathBuf>, source: std::io::Error) -> Self {
        Self::Io {
            path: path.into(),
            source,
        }
    }
}

pub type Result<T> = std::result::Result<T, FormatError>;
