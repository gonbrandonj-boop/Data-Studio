//! Bounds-checked little-endian reading. No read can panic or run past its slice.

use crate::error::{FormatError, Result};

/// A cursor over a byte slice. Every read checks the remaining length first.
#[derive(Debug, Clone)]
pub struct ByteReader<'a> {
    data: &'a [u8],
    pos: usize,
    context: &'static str,
}

impl<'a> ByteReader<'a> {
    /// `context` names the structure being read; it appears in truncation errors.
    pub fn new(data: &'a [u8], context: &'static str) -> Self {
        Self {
            data,
            pos: 0,
            context,
        }
    }

    pub fn position(&self) -> usize {
        self.pos
    }

    pub fn remaining(&self) -> usize {
        self.data.len() - self.pos
    }

    pub fn is_at_end(&self) -> bool {
        self.pos == self.data.len()
    }

    /// The next `count` bytes.
    pub fn take(&mut self, count: usize) -> Result<&'a [u8]> {
        if self.remaining() < count {
            return Err(FormatError::Truncated {
                context: self.context,
                offset: self.pos as u64,
                needed: count as u64,
                available: self.remaining() as u64,
            });
        }
        let bytes = &self.data[self.pos..self.pos + count];
        self.pos += count;
        Ok(bytes)
    }

    pub fn array<const N: usize>(&mut self) -> Result<[u8; N]> {
        let mut out = [0u8; N];
        out.copy_from_slice(self.take(N)?);
        Ok(out)
    }

    pub fn u8(&mut self) -> Result<u8> {
        Ok(self.take(1)?[0])
    }

    pub fn u16(&mut self) -> Result<u16> {
        Ok(u16::from_le_bytes(self.array()?))
    }

    pub fn u32(&mut self) -> Result<u32> {
        Ok(u32::from_le_bytes(self.array()?))
    }

    pub fn u64(&mut self) -> Result<u64> {
        Ok(u64::from_le_bytes(self.array()?))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_little_endian_values_in_order() {
        let data = [1, 2, 0, 3, 0, 0, 0, 4, 0, 0, 0, 0, 0, 0, 0];
        let mut r = ByteReader::new(&data, "test");
        assert_eq!(r.u8().ok(), Some(1));
        assert_eq!(r.u16().ok(), Some(2));
        assert_eq!(r.u32().ok(), Some(3));
        assert_eq!(r.u64().ok(), Some(4));
        assert!(r.is_at_end());
    }

    #[test]
    fn truncation_reports_offset_and_does_not_advance() {
        let data = [1, 2, 3];
        let mut r = ByteReader::new(&data, "test");
        r.u8().ok();
        let err = r.u32().err();
        assert!(matches!(
            err,
            Some(FormatError::Truncated {
                offset: 1,
                needed: 4,
                available: 2,
                ..
            })
        ));
        assert_eq!(r.position(), 1);
    }
}
