//! CFB with any segment size, OFB and CTR with a stated counter field (NIST SP 800-38A §6.3–6.5). All accept any
//! data length: a trailing partial segment or block uses the leading keystream bytes.

use serde::{Deserialize, Serialize};

use super::{block_size, check_iv, xor_into};
use crate::block::Block;
use crate::error::{CryptError, Result};

fn check_segment(segment: usize, bs: usize) -> Result<()> {
    if segment == 0 || segment > bs {
        return Err(CryptError::Param(format!(
            "a CFB segment is 1..={bs} bytes, not {segment}"
        )));
    }
    Ok(())
}

/// CFB with `segment` bytes of feedback (1 = CFB-8, the block size = full-block CFB).
pub fn cfb_encrypt(b: &dyn Block, iv: &[u8], segment: usize, data: &mut [u8]) -> Result<()> {
    cfb(b, iv, segment, data, true)
}

pub fn cfb_decrypt(b: &dyn Block, iv: &[u8], segment: usize, data: &mut [u8]) -> Result<()> {
    cfb(b, iv, segment, data, false)
}

fn cfb(b: &dyn Block, iv: &[u8], segment: usize, data: &mut [u8], encrypt: bool) -> Result<()> {
    let bs = block_size(b)?;
    check_iv(iv, bs)?;
    check_segment(segment, bs)?;
    let mut reg = iv.to_vec();
    let mut out = vec![0; bs];
    for seg in data.chunks_mut(segment) {
        out.copy_from_slice(&reg);
        b.encrypt_block(&mut out);
        let ct = if encrypt {
            xor_into(seg, &out);
            seg.to_vec()
        } else {
            let ct = seg.to_vec();
            xor_into(seg, &out);
            ct
        };
        // R = LSB_{b-s}(R) || C (a short last segment ends the stream, so its register is never used).
        reg.rotate_left(segment);
        if let Some(r) = reg.get_mut(bs - segment..) {
            r.iter_mut()
                .zip(ct.iter().chain(std::iter::repeat(&0)))
                .for_each(|(r, c)| *r = *c);
        }
    }
    Ok(())
}

/// OFB keystream XOR (encryption and decryption are the same).
pub fn ofb_apply(b: &dyn Block, iv: &[u8], data: &mut [u8]) -> Result<()> {
    let bs = block_size(b)?;
    check_iv(iv, bs)?;
    let mut o = iv.to_vec();
    for c in data.chunks_mut(bs) {
        b.encrypt_block(&mut o);
        xor_into(c, &o);
    }
    Ok(())
}

/// The counter field inside a CTR counter block: `width` bytes from byte `offset`, incremented with wrap-around
/// inside the field only (bytes outside it, such as a nonce, never change).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Counter {
    pub offset: usize,
    pub width: usize,
    pub big_endian: bool,
}

impl Counter {
    /// The whole block as one big-endian counter (SP 800-38A, EAX, SIV).
    pub fn full_be(block: usize) -> Self {
        Self {
            offset: 0,
            width: block,
            big_endian: true,
        }
    }

    fn check(&self, bs: usize) -> Result<()> {
        if self.width == 0
            || self
                .offset
                .checked_add(self.width)
                .is_none_or(|end| end > bs)
        {
            return Err(CryptError::Param(format!(
                "a counter field must lie inside the {bs}-byte block"
            )));
        }
        Ok(())
    }

    /// Adds `n` to the counter field of `block`, wrapping within the field. `check` has run.
    fn add(&self, block: &mut [u8], mut n: u64) {
        let Some(field) = block.get_mut(self.offset..self.offset + self.width) else {
            return;
        };
        let mut carry = 0u16;
        let mut step = |byte: &mut u8| {
            let v = u16::from(*byte) + (n & 0xff) as u16 + carry;
            *byte = v as u8;
            carry = v >> 8;
            n >>= 8;
        };
        if self.big_endian {
            field.iter_mut().rev().for_each(&mut step);
        } else {
            field.iter_mut().for_each(&mut step);
        }
    }
}

/// CTR keystream XOR from keystream byte `start_byte` on (random access): `iv` is the initial counter block,
/// block `i` of the keystream is `E(iv + i)` with the addition confined to the counter field.
pub fn ctr_apply(
    b: &dyn Block,
    iv: &[u8],
    counter: Counter,
    start_byte: u64,
    data: &mut [u8],
) -> Result<()> {
    let bs = block_size(b)?;
    check_iv(iv, bs)?;
    counter.check(bs)?;
    let bs64 = bs as u64;
    let mut ctr = iv.to_vec();
    counter.add(&mut ctr, start_byte / bs64);
    let mut skip = (start_byte % bs64) as usize;
    let mut ks = vec![0; bs];
    let mut rest = data;
    while !rest.is_empty() {
        ks.copy_from_slice(&ctr);
        b.encrypt_block(&mut ks);
        let take = (bs - skip).min(rest.len());
        let (now, later) = rest.split_at_mut(take);
        xor_into(now, ks.get(skip..).unwrap_or_default());
        rest = later;
        skip = 0;
        counter.add(&mut ctr, 1);
    }
    Ok(())
}
