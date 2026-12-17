//! A port of the C++ `flatbuffers::FlatBufferBuilder` (25.12.19, default options: `force_defaults` off, vtable
//! deduplication on, no size prefix, no file identifier) that produces the same bytes for the same sequence of
//! calls. The buffer grows downward, so every "offset" here is, as in C++, the distance from the end of the
//! finished buffer (`GetSize()` at the time the object was written).
//!
//! Callers decide what to write and in which order; this type only lays bytes out the way the C++ builder does.

use crate::error::{FormatError, Result};

/// Size of `uoffset_t` / `soffset_t`.
const UOFFSET: usize = 4;
/// Size of `voffset_t`.
const VOFFSET: usize = 2;

/// An object written earlier (`Offset<T>` in C++): its distance from the end of the buffer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Offset(pub usize);

/// A field recorded between `start_table` and `end_table` (`FieldLoc`).
#[derive(Debug, Clone, Copy)]
struct FieldLoc {
    off: usize,
    voffset: u16,
}

#[derive(Debug, Default)]
pub struct Builder {
    /// The buffer reversed: `rev[i]` is the byte `i` positions from the end of the finished buffer.
    rev: Vec<u8>,
    minalign: usize,
    nested: bool,
    finished: bool,
    fields: Vec<FieldLoc>,
    max_voffset: u16,
    /// Every vtable written, in the order written (`GetSize()` at the vtable).
    vtables: Vec<usize>,
}

fn misuse(message: &str) -> FormatError {
    FormatError::Invalid(format!("FlatBuffers builder: {message}"))
}

/// `PaddingBytes(buf_size, scalar_size)`: bytes needed so `buf_size` becomes a multiple of `scalar_size`.
fn padding(buf_size: usize, scalar_size: usize) -> usize {
    (!buf_size).wrapping_add(1) & (scalar_size.max(1) - 1)
}

impl Builder {
    pub fn new() -> Self {
        Self {
            minalign: 1,
            ..Self::default()
        }
    }

    /// `GetSize()`.
    pub fn size(&self) -> usize {
        self.rev.len()
    }

    fn track_min_align(&mut self, align: usize) {
        if align > self.minalign {
            self.minalign = align;
        }
    }

    fn fill(&mut self, zeros: usize) {
        self.rev.resize(self.rev.len() + zeros, 0);
    }

    /// Pushes `bytes` so they read in order in the finished buffer (`buf_.push`).
    fn push_bytes(&mut self, bytes: &[u8]) {
        self.rev.extend(bytes.iter().rev());
    }

    /// `Align(elem_size)`.
    pub fn align(&mut self, elem_size: usize) {
        self.track_min_align(elem_size);
        let pad = padding(self.size(), elem_size);
        self.fill(pad);
    }

    /// `PreAlign(len, alignment)`: pads so that after `len` more bytes the size is a multiple of `alignment`.
    pub fn pre_align(&mut self, len: usize, alignment: usize) {
        if len == 0 {
            return;
        }
        self.track_min_align(alignment);
        let pad = padding(self.size() + len, alignment);
        self.fill(pad);
    }

    /// `PushElement<T>`: aligns to the scalar's size and pushes its little-endian bytes. Returns `GetSize()`.
    pub fn push_scalar(&mut self, le_bytes: &[u8]) -> usize {
        self.align(le_bytes.len());
        self.push_bytes(le_bytes);
        self.size()
    }

    fn not_nested(&self) -> Result<()> {
        if self.nested {
            return Err(misuse("an object was started while another was open"));
        }
        if self.finished {
            return Err(misuse("the buffer is already finished"));
        }
        Ok(())
    }

    /// `ReferTo(off)`: aligns to 4 and returns the relative offset that, stored next, points at `off`.
    fn refer_to(&mut self, off: Offset) -> Result<u32> {
        self.align(UOFFSET);
        let here = self.size() + UOFFSET;
        here.checked_sub(off.0)
            .and_then(|v| u32::try_from(v).ok())
            .ok_or_else(|| misuse("reference to an object that is not behind the write position"))
    }

    /// `PushElement(Offset<T>)`.
    fn push_offset(&mut self, off: Offset) -> Result<usize> {
        let rel = self.refer_to(off)?;
        Ok(self.push_scalar(&rel.to_le_bytes()))
    }

    // ---- tables -----------------------------------------------------------------------------------------------

    /// `StartTable()`. Returns the start position for `end_table`.
    pub fn start_table(&mut self) -> Result<usize> {
        self.not_nested()?;
        self.nested = true;
        Ok(self.size())
    }

    fn track_field(&mut self, voffset: u16, off: usize) -> Result<()> {
        // Slots 0 and 2 are the vtable header; odd slots are not slots.
        if voffset < 4 || !voffset.is_multiple_of(2) {
            return Err(misuse("invalid field slot"));
        }
        self.fields.push(FieldLoc { off, voffset });
        if voffset > self.max_voffset {
            self.max_voffset = voffset;
        }
        Ok(())
    }

    /// Writes a scalar field unconditionally (`AddElement` when the value differs from the default, or a present
    /// default copied from a source file).
    pub fn add_scalar(&mut self, voffset: u16, le_bytes: &[u8]) -> Result<()> {
        if !self.nested {
            return Err(misuse("field added outside a table"));
        }
        let off = self.push_scalar(le_bytes);
        self.track_field(voffset, off)
    }

    /// `AddOffset(field, off)` for a non-null offset.
    pub fn add_offset(&mut self, voffset: u16, off: Offset) -> Result<()> {
        if !self.nested {
            return Err(misuse("field added outside a table"));
        }
        let rel = self.refer_to(off)?;
        let at = self.push_scalar(&rel.to_le_bytes());
        self.track_field(voffset, at)
    }

    /// `AddStruct(field, ptr)`: aligns to the struct's `minalign` and pushes its bytes.
    pub fn add_struct(&mut self, voffset: u16, bytes: &[u8], minalign: usize) -> Result<()> {
        if !self.nested {
            return Err(misuse("field added outside a table"));
        }
        self.align(minalign);
        self.push_bytes(bytes);
        let off = self.size();
        self.track_field(voffset, off)
    }

    /// `EndTable(start)`: writes the `soffset_t`, builds the vtable, reuses an identical earlier vtable when one
    /// exists (searching in the order they were written), and returns the table's offset.
    pub fn end_table(&mut self, start: usize) -> Result<Offset> {
        if !self.nested {
            return Err(misuse("end_table without start_table"));
        }
        let table = self.push_scalar(&0i32.to_le_bytes());
        // max_voffset_ = max(max_voffset_ + sizeof(voffset_t), FieldIndexToOffset(0))
        let vt_size = (usize::from(self.max_voffset) + VOFFSET).max(2 * VOFFSET);
        let object_size = table
            .checked_sub(start)
            .and_then(|v| u16::try_from(v).ok())
            .ok_or_else(|| misuse("table larger than 65535 bytes"))?;
        let vt_len =
            u16::try_from(vt_size).map_err(|_| misuse("vtable larger than 65535 bytes"))?;
        let mut vt = vec![0u8; vt_size];
        vt[0..2].copy_from_slice(&vt_len.to_le_bytes());
        vt[2..4].copy_from_slice(&object_size.to_le_bytes());
        for loc in &self.fields {
            let pos =
                u16::try_from(table - loc.off).map_err(|_| misuse("field offset too large"))?;
            let at = usize::from(loc.voffset);
            vt[at..at + 2].copy_from_slice(&pos.to_le_bytes());
        }
        self.fields.clear();
        self.max_voffset = 0;

        let existing = self
            .vtables
            .iter()
            .copied()
            .find(|&vt_off| self.vtable_matches(vt_off, &vt));
        let vt_use = match existing {
            Some(v) => v,
            None => {
                self.push_bytes(&vt);
                let v = self.size();
                self.vtables.push(v);
                v
            }
        };
        // soffset at the table = vt_use - table (the vtable lies before the table in the finished buffer).
        let soffset =
            i32::try_from(vt_use as i64 - table as i64).map_err(|_| misuse("vtable too far"))?;
        self.write_at(table, &soffset.to_le_bytes());
        self.nested = false;
        Ok(Offset(table))
    }

    /// True when the vtable written at `vt_off` has the same size and bytes as `vt` (byte `k` of the object at
    /// offset `o` is `rev[o - 1 - k]`).
    fn vtable_matches(&self, vt_off: usize, vt: &[u8]) -> bool {
        if vt_off < vt.len() || vt_off < 2 || vt_off > self.rev.len() {
            return false;
        }
        let len = usize::from(u16::from_le_bytes([
            self.rev[vt_off - 1],
            self.rev[vt_off - 2],
        ]));
        len == vt.len()
            && vt
                .iter()
                .enumerate()
                .all(|(k, b)| self.rev[vt_off - 1 - k] == *b)
    }

    /// Overwrites the bytes of the object at offset `off` (its first byte is `rev[off - 1]`).
    fn write_at(&mut self, off: usize, bytes: &[u8]) {
        for (k, b) in bytes.iter().enumerate() {
            self.rev[off - 1 - k] = *b;
        }
    }

    // ---- strings and vectors ----------------------------------------------------------------------------------

    /// `CreateString(data, len)`.
    pub fn create_string(&mut self, bytes: &[u8]) -> Result<Offset> {
        self.not_nested()?;
        self.pre_align(bytes.len() + 1, UOFFSET);
        self.fill(1);
        self.push_bytes(bytes);
        let len = u32::try_from(bytes.len()).map_err(|_| misuse("string too long"))?;
        Ok(Offset(self.push_scalar(&len.to_le_bytes())))
    }

    /// `StartVector(len, elemsize, alignment)`.
    fn start_vector(&mut self, count: usize, elem_size: usize, alignment: usize) -> Result<()> {
        self.not_nested()?;
        self.nested = true;
        let bytes = count
            .checked_mul(elem_size)
            .ok_or_else(|| misuse("vector too long"))?;
        self.pre_align(bytes, UOFFSET);
        self.pre_align(bytes, alignment);
        Ok(())
    }

    /// `EndVector(len)`.
    fn end_vector(&mut self, count: usize) -> Result<Offset> {
        self.nested = false;
        let len = u32::try_from(count).map_err(|_| misuse("vector too long"))?;
        Ok(Offset(self.push_scalar(&len.to_le_bytes())))
    }

    /// `CreateVector(const T*, len)` for scalars, or `CreateVectorOfStructs` / `StartVector`+`PushBytes` for
    /// structs: the elements' raw bytes, `elem_size` each, aligned to `alignment`.
    pub fn create_vector_bytes(
        &mut self,
        bytes: &[u8],
        elem_size: usize,
        alignment: usize,
    ) -> Result<Offset> {
        if elem_size == 0 || !bytes.len().is_multiple_of(elem_size) {
            return Err(misuse("vector bytes are not a whole number of elements"));
        }
        let count = bytes.len() / elem_size;
        self.start_vector(count, elem_size, alignment)?;
        self.push_bytes(bytes);
        self.end_vector(count)
    }

    /// `CreateVector(const Offset<T>*, len)`: pushes the offsets last to first.
    pub fn create_vector_offsets(&mut self, items: &[Offset]) -> Result<Offset> {
        self.start_vector(items.len(), UOFFSET, UOFFSET)?;
        for item in items.iter().rev() {
            self.push_offset(*item)?;
        }
        self.end_vector(items.len())
    }

    /// `Finish(root)` without a file identifier or size prefix. Returns the finished buffer.
    pub fn finish(mut self, root: Offset) -> Result<Vec<u8>> {
        self.not_nested()?;
        self.vtables.clear();
        let minalign = self.minalign;
        self.pre_align(UOFFSET, minalign);
        self.push_offset(root)?;
        self.finished = true;
        let mut out = self.rev;
        out.reverse();
        Ok(out)
    }
}
