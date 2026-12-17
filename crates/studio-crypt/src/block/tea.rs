//! TEA and XTEA with a free cycle count (32 by default; one cycle is two Feistel rounds).
//!
//! Sources: D. Wheeler, R. Needham, "TEA, a Tiny Encryption Algorithm" (FSE 1994) and "Tea extensions" (1997);
//! the reference code on Klockstone's TEA vector page (http://www.cix.co.uk/~klockstone/teavect.htm).
//! Words load little-endian (as the reference code on x86 and the Linux kernel's `tea.c` do); set the spec's
//! `swapBlockWords` / `swapKeyWords` for big-endian loading (Crypto++, Bouncy Castle, the Klockstone tables).

use zeroize::Zeroizing;

use super::Block;
use crate::error::{CryptError, Result};

const DELTA: u32 = 0x9e37_79b9;
/// Cycles when the spec gives none.
pub const DEFAULT_CYCLES: u8 = 32;

/// TEA (`xtea == false`) or XTEA with a 16-byte key.
pub struct Tea {
    k: Zeroizing<[u32; 4]>,
    cycles: u32,
    xtea: bool,
    delta: u32,
}

impl std::fmt::Debug for Tea {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let name = if self.xtea { "Xtea" } else { "Tea" };
        write!(f, "{name}({} cycles, ..)", self.cycles)
    }
}

fn le(b: &[u8], i: usize) -> u32 {
    let mut w = [0u8; 4];
    if let Some(s) = b.get(i * 4..i * 4 + 4) {
        w.copy_from_slice(s);
    }
    u32::from_le_bytes(w)
}

impl Tea {
    pub fn new(key: &[u8], cycles: u8, xtea: bool) -> Result<Self> {
        if key.len() != 16 {
            return Err(CryptError::Param("a TEA/XTEA key is 16 bytes".into()));
        }
        if cycles == 0 {
            return Err(CryptError::Param("TEA/XTEA cycles are 1..=255".into()));
        }
        let k = Zeroizing::new([le(key, 0), le(key, 1), le(key, 2), le(key, 3)]);
        Ok(Self {
            k,
            cycles: u32::from(cycles),
            xtea,
            delta: DELTA,
        })
    }

    /// The same cipher with another round constant (a variant's; [`DELTA`] is the published one). An XTEA that
    /// subtracts `0x61c88647` from its sum adds the published delta.
    pub fn with_delta(self, delta: u32) -> Self {
        Self { delta, ..self }
    }

    fn ks(&self, i: u32) -> u32 {
        self.k[(i & 3) as usize]
    }

    fn enc(&self, mut y: u32, mut z: u32) -> (u32, u32) {
        let mut sum = 0u32;
        let [a, b, c, d] = *self.k;
        for _ in 0..self.cycles {
            if self.xtea {
                y = y.wrapping_add(
                    (((z << 4) ^ (z >> 5)).wrapping_add(z)) ^ sum.wrapping_add(self.ks(sum)),
                );
                sum = sum.wrapping_add(self.delta);
                z = z.wrapping_add(
                    (((y << 4) ^ (y >> 5)).wrapping_add(y)) ^ sum.wrapping_add(self.ks(sum >> 11)),
                );
            } else {
                sum = sum.wrapping_add(self.delta);
                y = y.wrapping_add(
                    (z << 4).wrapping_add(a) ^ z.wrapping_add(sum) ^ (z >> 5).wrapping_add(b),
                );
                z = z.wrapping_add(
                    (y << 4).wrapping_add(c) ^ y.wrapping_add(sum) ^ (y >> 5).wrapping_add(d),
                );
            }
        }
        (y, z)
    }

    fn dec(&self, mut y: u32, mut z: u32) -> (u32, u32) {
        let mut sum = self.delta.wrapping_mul(self.cycles);
        let [a, b, c, d] = *self.k;
        for _ in 0..self.cycles {
            if self.xtea {
                z = z.wrapping_sub(
                    (((y << 4) ^ (y >> 5)).wrapping_add(y)) ^ sum.wrapping_add(self.ks(sum >> 11)),
                );
                sum = sum.wrapping_sub(self.delta);
                y = y.wrapping_sub(
                    (((z << 4) ^ (z >> 5)).wrapping_add(z)) ^ sum.wrapping_add(self.ks(sum)),
                );
            } else {
                z = z.wrapping_sub(
                    (y << 4).wrapping_add(c) ^ y.wrapping_add(sum) ^ (y >> 5).wrapping_add(d),
                );
                y = y.wrapping_sub(
                    (z << 4).wrapping_add(a) ^ z.wrapping_add(sum) ^ (z >> 5).wrapping_add(b),
                );
                sum = sum.wrapping_sub(self.delta);
            }
        }
        (y, z)
    }

    fn run(&self, block: &mut [u8], decrypt: bool) {
        if block.len() != 8 {
            return;
        }
        let (y, z) = (le(block, 0), le(block, 1));
        let (y, z) = if decrypt {
            self.dec(y, z)
        } else {
            self.enc(y, z)
        };
        block[..4].copy_from_slice(&y.to_le_bytes());
        block[4..].copy_from_slice(&z.to_le_bytes());
    }
}

impl Block for Tea {
    fn block_size(&self) -> usize {
        8
    }

    fn encrypt_block(&self, block: &mut [u8]) {
        debug_assert_eq!(block.len(), self.block_size(), "wrong block length");
        self.run(block, false);
    }

    fn decrypt_block(&self, block: &mut [u8]) {
        debug_assert_eq!(block.len(), self.block_size(), "wrong block length");
        self.run(block, true);
    }
}
