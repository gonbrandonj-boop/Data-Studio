//! How an index in chunks lies: each chunk's size, nonce and tag, and the numbers that say them.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::*;

/// How each chunk's IV or nonce follows from the file's (the chunk's number, from the chunk's `first`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub enum Step {
    /// The chunk's number xor the IV's last 8 bytes, big-endian.
    XorBe,
    /// The chunk's number xor the IV's first 8 bytes, little-endian.
    XorLe,
    /// The IV as a big-endian number (all its bytes), plus the chunk's number.
    AddBe,
    /// Each chunk starts with its own IV or nonce.
    Stored,
}

/// Any other per-chunk nonce: the chunk's number xored into or added to the `width` bytes (1 to 16) at byte `at` of
/// the file's nonce, as a little- or big-endian number (an addition carries within those bytes only).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NonceRule {
    pub op: NonceOp,
    #[serde(default)]
    pub big_endian: bool,
    pub at: usize,
    pub width: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub enum NonceOp {
    Xor,
    Add,
}

/// An integer field: `width` bytes (1, 2, 4 or 8), little-endian unless `bigEndian`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Int {
    pub width: usize,
    #[serde(default)]
    pub big_endian: bool,
}

impl Int {
    pub const fn le(width: usize) -> Self {
        Self {
            width,
            big_endian: false,
        }
    }

    pub(crate) fn ok(self) -> bool {
        matches!(self.width, 1 | 2 | 4 | 8)
    }

    /// The number in `bytes` (exactly [`Self::width`] of them).
    pub(crate) fn read(self, bytes: &[u8]) -> Option<u64> {
        if bytes.len() != self.width || self.width > 8 {
            return None;
        }
        let mut wide = [0u8; 8];
        match self.big_endian {
            false => wide[..self.width].copy_from_slice(bytes),
            true => wide[8 - self.width..].copy_from_slice(bytes),
        }
        Some(match self.big_endian {
            false => u64::from_le_bytes(wide),
            true => u64::from_be_bytes(wide),
        })
    }

    /// `n` in [`Self::width`] bytes; `None` when it does not fit.
    pub(crate) fn write(self, n: u64) -> Option<Vec<u8>> {
        if self.width > 8 || (self.width < 8 && n >> (8 * self.width) != 0) {
            return None;
        }
        Some(match self.big_endian {
            false => n.to_le_bytes()[..self.width].to_vec(),
            true => n.to_be_bytes()[8 - self.width..].to_vec(),
        })
    }
}

/// A table of the chunks' sizes in the header: at `pos` (from the start) their count, then each chunk's stored data
/// length (its nonce and tag left out), one after another.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SizeTable {
    pub pos: Pos,
    pub count: Int,
    pub entry: Int,
}

impl Chunk {
    /// Chunks of `size` numbered from 0, GCM's tags after each.
    pub const fn new(size: usize, nonce: Step) -> Self {
        Self {
            size,
            size_at: None,
            nonce,
            first: 0,
            tags: Tags::AfterChunk,
            counts_tag: false,
            table: None,
            prefix: None,
            rule: None,
        }
    }

    /// The plain bytes of each chunk but the last, given a tag of `tag` bytes.
    pub(crate) fn plain_size(&self, tag: usize) -> usize {
        match self.counts_tag {
            true => self.size.saturating_sub(tag),
            false => self.size,
        }
    }
}

/// Where the tags lie when the data is in chunks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub enum Tags {
    /// Right after each chunk.
    #[default]
    AfterChunk,
    /// Before each chunk's data: right after its own nonce when it stores one (`stored`), else first.
    #[serde(alias = "beforeChunk")]
    AfterNonce,
    /// All of them, in chunk order, after the last chunk.
    End,
}

/// The data in chunks, each encrypted by itself: `size` plain bytes each (of the padded bytes, for whole-block modes;
/// with its tag when `countsTag`; the last fewer), each with its IV or nonce from the file's by `nonce` (or `rule`)
/// and its number (`first` for the first), and its tag where `tags` says. `size_at` reads the size from the file's
/// header instead. A chunk's stored length may instead come from a `table` in the header or a length `prefix` before
/// each chunk (then `size` is what writing cuts the data into).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Chunk {
    #[serde(default, skip_serializing_if = "is_zero")]
    pub size: usize,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub size_at: Option<ChunkSizeAt>,
    pub nonce: Step,
    #[serde(default)]
    pub first: u64,
    #[serde(default)]
    pub tags: Tags,
    #[serde(default, skip_serializing_if = "is_false")]
    pub counts_tag: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub table: Option<SizeTable>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prefix: Option<Int>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rule: Option<NonceRule>,
}

/// What a size field counts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub enum SizeCounts {
    /// The plain bytes.
    #[default]
    Plain,
    /// The encrypted data's bytes (between the header and the trailer).
    Cipher,
    /// Every byte after the field itself (a size relative to where it lies).
    Rest,
}

/// A field holding a size: `width` 1, 2, 4 or 8 bytes, little-endian unless `bigEndian`, of what `counts` says.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SizeField {
    pub pos: Pos,
    pub width: usize,
    #[serde(default, skip_serializing_if = "is_false")]
    pub big_endian: bool,
    #[serde(default, skip_serializing_if = "is_plain")]
    pub counts: SizeCounts,
}

#[allow(clippy::trivially_copy_pass_by_ref)]
fn is_plain(c: &SizeCounts) -> bool {
    *c == SizeCounts::Plain
}

impl SizeField {
    /// The plain size, little-endian, `width` bytes at `pos`.
    pub const fn le(pos: Pos, width: usize) -> Self {
        Self {
            pos,
            width,
            big_endian: false,
            counts: SizeCounts::Plain,
        }
    }

    pub(crate) fn int(self) -> Int {
        Int {
            width: self.width,
            big_endian: self.big_endian,
        }
    }
}
