//! Effects: `.EFT` effects, `.3DE` effect meshes and `.Seff` emitter tables. Each is decoded into a file model with
//! the fields of the game's own reader, the same required parts and the same refusals, floats bit for bit.
//!
//! On top of the decode, [`summarize`] gives what an inspector shows: per record the client-defined meaning of its
//! enums and flags (motion, base axis, blend factors, draw kind, emission), the texture and mesh names with the pack
//! entries the game would look up for them ([`lookup`]), the sequences, and warnings for what the decoders
//! accept but the runtime treats specially (bad indices, a single colour key, reversed ranges, undrawable blends).
//! Fields whose meaning the client does not define (`unknown44`, the EF3 words beyond the two known tests, the Seff
//! `trailing` word, the 3DE `unused` word and texture) are shown raw. [`effect_mesh`] gives a 3DE as preview buffers.
//!
//! An EFT's values can be changed ([`edit`]); the 3DE and the Seff are only read.

pub mod edit;
pub mod eft;
pub mod seff;
pub mod three_de;

pub mod lookup;

pub use eft::{EftFile, EftSummary};
pub use lookup::EntryLookup;
pub use seff::{SeffFile, SeffSummary};
pub use three_de::{EffectMesh, ThreeDeFile, ThreeDeSummary};

use crate::file_name::decode_ansi;

/// A name the game keeps as raw bytes (`[ubyte]`, read with no validation).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RawText {
    /// For display: Windows-1252 (the crate's code-page assumption, `resource_id.rs`).
    pub text: String,
    /// The bytes as stored.
    pub bytes: Vec<u8>,
}

impl RawText {
    pub fn new(bytes: &[u8]) -> Self {
        Self {
            text: decode_ansi(bytes),
            bytes: bytes.to_vec(),
        }
    }
}

pub(crate) fn lossy(bytes: &[u8]) -> String {
    decode_ansi(bytes)
}

/// Something the decoder accepts but the runtime treats specially, with the reason.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Warning {
    pub code: &'static str,
    pub message: String,
}

/// What [`summarize`] gives for each schema.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum EffectSummary {
    Effect(EftSummary),
    ThreeDe(ThreeDeSummary),
    Seff(SeffSummary),
}
