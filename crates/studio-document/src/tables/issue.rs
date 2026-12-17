//! What a check says about a table.

use serde::Serialize;

use super::path::Path;

/// A problem found before saving.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Issue {
    /// `error` blocks saving; `warning` does not.
    pub severity: &'static str,
    pub message: String,
    pub path: Path,
}
