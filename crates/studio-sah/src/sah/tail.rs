//! The bytes after the tree, read as a free list: a `u32` count, that many file records naming space of `data.saf` no
//! file uses (after the file that used it, or `rest space` / `Space left`), then one `u32` (close to the bytes of
//! `data.saf` that neither a file nor a record covers, in EP4, EP5 and EP8; 0 in EP6's compact client). All four
//! samples' tails have this shape. They are only read: a tail is always written back as its bytes.

use crate::binary::ByteReader;

use super::SahFile;

/// The smallest record: an empty name, the offset, the size and the last dword.
const MIN_RECORD: usize = 4 + 16;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FreeList {
    pub records: Vec<SahFile>,
    /// The `u32` after the records.
    pub last: u32,
}

impl FreeList {
    /// The tail as a free list, or `None` when it does not have exactly that shape.
    pub fn parse(tail: &[u8]) -> Option<Self> {
        Self::prefix(tail)
            .filter(|(_, len)| *len == tail.len())
            .map(|(list, _)| list)
    }

    /// The free list at the start of `bytes`, and how many bytes it takes (what follows it is not read).
    pub(crate) fn prefix(bytes: &[u8]) -> Option<(Self, usize)> {
        let mut r = ByteReader::new(bytes, "data.sah free list");
        let count = r.u32().ok()? as usize;
        if count > r.remaining() / MIN_RECORD {
            return None;
        }
        let mut records = Vec::with_capacity(count);
        for _ in 0..count {
            let len = r.u32().ok()? as usize;
            records.push(SahFile {
                name: r.take(len).ok()?.to_vec(),
                offset: r.u64().ok()?,
                size: r.u32().ok()?,
                kept: r.u32().ok()?,
            });
        }
        let last = r.u32().ok()?;
        Some((Self { records, last }, r.position()))
    }
}
