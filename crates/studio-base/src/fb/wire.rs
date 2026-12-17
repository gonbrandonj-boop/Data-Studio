//! Bounds-checked access to a FlatBuffers buffer: little-endian scalars at absolute offsets, offsets followed to
//! tables, vectors and strings. Every access checks the buffer length first and returns an error instead of
//! panicking; alignment is checked where the C++ `flatbuffers::Verifier` checks it (`check_alignment` is on by
//! default).

use crate::error::{FormatError, Result};

/// A verified table position: the table's start and its vtable's start and byte length.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TablePos {
    pub table: usize,
    pub vtable: usize,
    /// Byte length of the vtable (its first `u16`): even; below 4 when it records no fields (and no object size).
    pub vtable_len: usize,
}

/// A read-only view of a FlatBuffers buffer.
#[derive(Debug, Clone, Copy)]
pub struct Wire<'a> {
    data: &'a [u8],
}

fn bad(message: impl Into<String>) -> FormatError {
    FormatError::Invalid(format!("FlatBuffers: {}", message.into()))
}

impl<'a> Wire<'a> {
    pub fn new(data: &'a [u8]) -> Self {
        Self { data }
    }

    /// `len` bytes at `at`, or an error when they run past the buffer.
    pub fn bytes(&self, at: usize, len: usize) -> Result<&'a [u8]> {
        at.checked_add(len)
            .filter(|end| *end <= self.data.len())
            .map(|end| &self.data[at..end])
            .ok_or_else(|| {
                bad(format!(
                    "{len} bytes at {at} run past the {}-byte buffer",
                    self.data.len()
                ))
            })
    }

    /// Checks that `at` is a multiple of `align` (a power of two, or 1).
    pub fn aligned(&self, at: usize, align: usize, what: &str) -> Result<()> {
        if align > 1 && !at.is_multiple_of(align) {
            return Err(bad(format!("{what} at {at} is not {align}-byte aligned")));
        }
        Ok(())
    }

    pub fn u8(&self, at: usize) -> Result<u8> {
        Ok(self.bytes(at, 1)?[0])
    }

    pub fn u16(&self, at: usize) -> Result<u16> {
        let b = self.bytes(at, 2)?;
        Ok(u16::from_le_bytes([b[0], b[1]]))
    }

    pub fn u32(&self, at: usize) -> Result<u32> {
        let b = self.bytes(at, 4)?;
        Ok(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }

    pub fn i32(&self, at: usize) -> Result<i32> {
        Ok(self.u32(at)? as i32)
    }

    /// Follows the `uoffset_t` stored at `at` (aligned to 4) and returns the absolute position it points to.
    pub fn follow(&self, at: usize, what: &str) -> Result<usize> {
        self.aligned(at, 4, what)?;
        let offset = self.u32(at)? as usize;
        let target = at
            .checked_add(offset)
            .ok_or_else(|| bad(format!("{what} offset overflows")))?;
        // VerifyOffset: not zero, not negative as a soffset_t, and pointing inside the buffer.
        if offset == 0 || offset > i32::MAX as usize || target >= self.data.len() {
            return Err(bad(format!("{what} at {at} points outside the buffer")));
        }
        Ok(target)
    }

    /// Follows a vector element's `uoffset_t` at `at` as `Vector::Get` does: no zero or sign check (an element offset of
    /// 0 points at the element itself, which the C++ verifier then reads as the string or table there); the target must
    /// lie inside the buffer, as the string or table read that follows verifies.
    pub fn follow_element(&self, at: usize, what: &str) -> Result<usize> {
        self.aligned(at, 4, what)?;
        let offset = self.u32(at)? as usize;
        at.checked_add(offset)
            .filter(|t| *t < self.data.len())
            .ok_or_else(|| bad(format!("{what} element at {at} points outside the buffer")))
    }

    /// Reads the table header at `table`: its `soffset_t` to the vtable, and the vtable's length, with the C++
    /// verifier's checks (`VerifyTableStart`: 4-aligned table, 2-aligned vtable, even vtable size within the buffer).
    pub fn table(&self, table: usize) -> Result<TablePos> {
        self.aligned(table, 4, "table")?;
        let soffset = i64::from(self.i32(table)?);
        let vtable = i64::try_from(table)
            .ok()
            .and_then(|t| t.checked_sub(soffset))
            .filter(|v| *v >= 0)
            .and_then(|v| usize::try_from(v).ok())
            .ok_or_else(|| bad(format!("table at {table} has a vtable outside the buffer")))?;
        self.aligned(vtable, 2, "vtable")?;
        let vtable_len = usize::from(self.u16(vtable)?);
        // Any even size within the buffer passes, 0 and 2 included (`VerifyTableStart` checks only alignment and
        // bounds); fields past the vtable's end read as absent (`GetOptionalFieldOffset`).
        if !vtable_len.is_multiple_of(2) {
            return Err(bad(format!(
                "vtable at {vtable} has an invalid size {vtable_len}"
            )));
        }
        self.bytes(vtable, vtable_len)?;
        Ok(TablePos {
            table,
            vtable,
            vtable_len,
        })
    }

    /// The field offset (relative to the table) a vtable records for the field at `voffset` (4 + 2 * id), or 0 when
    /// the vtable is shorter or records 0 (field absent).
    pub fn field(&self, pos: TablePos, voffset: usize) -> Result<usize> {
        if voffset + 2 > pos.vtable_len {
            return Ok(0);
        }
        Ok(usize::from(self.u16(pos.vtable + voffset)?))
    }

    /// The length-prefixed vector at `at` (aligned to 4): the position of its first element and its element count,
    /// checking that `count * elem_size` bytes fit (`VerifyVectorOrString`).
    pub fn vector(&self, at: usize, elem_size: usize, what: &str) -> Result<(usize, usize)> {
        self.aligned(at, 4, what)?;
        let count = self.u32(at)? as usize;
        let len = count
            .checked_mul(elem_size)
            .ok_or_else(|| bad(format!("{what} at {at} is too long")))?;
        self.bytes(at + 4, len).map_err(|_| {
            bad(format!(
                "{what} at {at} ({count} elements) runs past the buffer"
            ))
        })?;
        Ok((at + 4, count))
    }

    /// The string at `at`: its bytes (without the terminator), checking the terminating zero (`VerifyString`).
    pub fn string(&self, at: usize, what: &str) -> Result<&'a [u8]> {
        let (start, len) = self.vector(at, 1, what)?;
        if self.u8(start + len)? != 0 {
            return Err(bad(format!("{what} at {at} is not zero-terminated")));
        }
        self.bytes(start, len)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_reads_past_the_end_and_misaligned_offsets() {
        let data = [8u8, 0, 0, 0, 0, 0, 0, 0, 1];
        let w = Wire::new(&data);
        assert_eq!(w.u32(0).ok(), Some(8));
        assert!(w.u32(6).is_err());
        assert!(w.follow(1, "x").is_err());
        assert_eq!(w.follow(0, "x").ok(), Some(8));
        assert!(w.follow(4, "x").is_err(), "zero offset is refused");
        assert_eq!(
            w.follow_element(4, "x").ok(),
            Some(4),
            "a zero element offset points at itself"
        );
    }

    #[test]
    fn strings_need_a_terminator() {
        // len 2, "ab", 0
        let ok = [2u8, 0, 0, 0, b'a', b'b', 0, 0];
        assert_eq!(Wire::new(&ok).string(0, "s").ok(), Some(&b"ab"[..]));
        let bad = [2u8, 0, 0, 0, b'a', b'b', 1, 0];
        assert!(Wire::new(&bad).string(0, "s").is_err());
        let short = [2u8, 0, 0, 0, b'a', b'b'];
        assert!(Wire::new(&short).string(0, "s").is_err());
    }
}
