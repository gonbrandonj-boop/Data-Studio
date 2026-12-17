//! RC5-32/r/b and RC6-32/r/b with a key of 0..=255 bytes and 1..=255 rounds chosen at run time.
//!
//! The `rc5`/`rc6` crates fix rounds and key length as type parameters, so they cannot serve a run-time spec; these
//! are hand-written from R. Rivest, "The RC5 Encryption Algorithm" (FSE 1994, sections 4.1–4.3) and Rivest, Robshaw,
//! Sidney, Yin, "The RC6 Block Cipher" (1998, section 2), proven by the papers' vectors and differential tests against
//! the crates for the shapes they instantiate.

use zeroize::Zeroizing;

use super::Block;
use crate::error::{CryptError, Result};

const P32: u32 = 0xb7e1_5163;
const Q32: u32 = 0x9e37_79b9;

fn le(b: &[u8], i: usize) -> u32 {
    let mut w = [0u8; 4];
    if let Some(s) = b.get(i * 4..i * 4 + 4) {
        w.copy_from_slice(s);
    }
    u32::from_le_bytes(w)
}

fn put(b: &mut [u8], words: &[u32]) {
    for (dst, w) in b.as_chunks_mut::<4>().0.iter_mut().zip(words) {
        *dst = w.to_le_bytes();
    }
}

/// The shared key schedule: `t` words of S from a key of 0..=255 bytes (RC5 paper section 4.3).
fn schedule(key: &[u8], t: usize) -> Result<Zeroizing<Vec<u32>>> {
    if key.len() > 255 {
        return Err(CryptError::Param("an RC5/RC6 key is 0..=255 bytes".into()));
    }
    let c = key.len().div_ceil(4).max(1);
    let mut l = Zeroizing::new(vec![0u32; c]);
    for (i, &k) in key.iter().enumerate() {
        l[i / 4] |= u32::from(k) << (8 * (i % 4));
    }
    let mut s = Zeroizing::new(vec![0u32; t]);
    let mut v = P32;
    for x in s.iter_mut() {
        *x = v;
        v = v.wrapping_add(Q32);
    }
    let (mut a, mut b, mut i, mut j) = (0u32, 0u32, 0, 0);
    for _ in 0..3 * t.max(c) {
        a = s[i].wrapping_add(a).wrapping_add(b).rotate_left(3);
        s[i] = a;
        b = l[j]
            .wrapping_add(a)
            .wrapping_add(b)
            .rotate_left(a.wrapping_add(b) & 31);
        l[j] = b;
        i = (i + 1) % t;
        j = (j + 1) % c;
    }
    Ok(s)
}

fn check_rounds(rounds: u8) -> Result<usize> {
    if rounds == 0 {
        return Err(CryptError::Param("RC5/RC6 rounds are 1..=255".into()));
    }
    Ok(usize::from(rounds))
}

/// RC5 with 32-bit words (64-bit block).
pub struct Rc5 {
    r: usize,
    s: Zeroizing<Vec<u32>>,
}

/// RC6 with 32-bit words (128-bit block).
pub struct Rc6 {
    r: usize,
    s: Zeroizing<Vec<u32>>,
}

impl std::fmt::Debug for Rc5 {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Rc5({} rounds, ..)", self.r)
    }
}

impl std::fmt::Debug for Rc6 {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Rc6({} rounds, ..)", self.r)
    }
}

impl Rc5 {
    pub fn new(key: &[u8], rounds: u8) -> Result<Self> {
        let r = check_rounds(rounds)?;
        Ok(Self {
            r,
            s: schedule(key, 2 * r + 2)?,
        })
    }
}

impl Block for Rc5 {
    fn block_size(&self) -> usize {
        8
    }

    fn encrypt_block(&self, block: &mut [u8]) {
        debug_assert_eq!(block.len(), self.block_size(), "wrong block length");
        if block.len() != 8 {
            return;
        }
        let s = &self.s;
        let mut a = le(block, 0).wrapping_add(s[0]);
        let mut b = le(block, 1).wrapping_add(s[1]);
        for i in 1..=self.r {
            a = (a ^ b).rotate_left(b & 31).wrapping_add(s[2 * i]);
            b = (b ^ a).rotate_left(a & 31).wrapping_add(s[2 * i + 1]);
        }
        put(block, &[a, b]);
    }

    fn decrypt_block(&self, block: &mut [u8]) {
        debug_assert_eq!(block.len(), self.block_size(), "wrong block length");
        if block.len() != 8 {
            return;
        }
        let s = &self.s;
        let (mut a, mut b) = (le(block, 0), le(block, 1));
        for i in (1..=self.r).rev() {
            b = b.wrapping_sub(s[2 * i + 1]).rotate_right(a & 31) ^ a;
            a = a.wrapping_sub(s[2 * i]).rotate_right(b & 31) ^ b;
        }
        put(block, &[a.wrapping_sub(s[0]), b.wrapping_sub(s[1])]);
    }
}

impl Rc6 {
    pub fn new(key: &[u8], rounds: u8) -> Result<Self> {
        let r = check_rounds(rounds)?;
        Ok(Self {
            r,
            s: schedule(key, 2 * r + 4)?,
        })
    }
}

fn f6(x: u32) -> u32 {
    x.wrapping_mul(x.wrapping_mul(2).wrapping_add(1))
        .rotate_left(5)
}

impl Block for Rc6 {
    fn block_size(&self) -> usize {
        16
    }

    fn encrypt_block(&self, block: &mut [u8]) {
        debug_assert_eq!(block.len(), self.block_size(), "wrong block length");
        if block.len() != 16 {
            return;
        }
        let (s, r) = (&self.s, self.r);
        let (mut a, mut b, mut c, mut d) = (le(block, 0), le(block, 1), le(block, 2), le(block, 3));
        b = b.wrapping_add(s[0]);
        d = d.wrapping_add(s[1]);
        for i in 1..=r {
            let (t, u) = (f6(b), f6(d));
            a = (a ^ t).rotate_left(u & 31).wrapping_add(s[2 * i]);
            c = (c ^ u).rotate_left(t & 31).wrapping_add(s[2 * i + 1]);
            (a, b, c, d) = (b, c, d, a);
        }
        a = a.wrapping_add(s[2 * r + 2]);
        c = c.wrapping_add(s[2 * r + 3]);
        put(block, &[a, b, c, d]);
    }

    fn decrypt_block(&self, block: &mut [u8]) {
        debug_assert_eq!(block.len(), self.block_size(), "wrong block length");
        if block.len() != 16 {
            return;
        }
        let (s, r) = (&self.s, self.r);
        let (mut a, mut b, mut c, mut d) = (le(block, 0), le(block, 1), le(block, 2), le(block, 3));
        c = c.wrapping_sub(s[2 * r + 3]);
        a = a.wrapping_sub(s[2 * r + 2]);
        for i in (1..=r).rev() {
            (a, b, c, d) = (d, a, b, c);
            let (t, u) = (f6(b), f6(d));
            c = c.wrapping_sub(s[2 * i + 1]).rotate_right(t & 31) ^ u;
            a = a.wrapping_sub(s[2 * i]).rotate_right(u & 31) ^ t;
        }
        put(block, &[a, b.wrapping_sub(s[0]), c, d.wrapping_sub(s[1])]);
    }
}
