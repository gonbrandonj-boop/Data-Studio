//! What a replacement sound is, as the sound editor shows it.

use super::WaveInfo;

/// How an imported sound was taken.
#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportReport {
    /// What the file was, in words.
    pub source: String,
    /// The payload as the game reads it.
    pub sound: WaveInfo,
    pub notes: Vec<String>,
}
