//! Twofish for a format search's probes only ([`super::new_search_block`]), its key-dependent S-boxes built once per
//! key (the "full keying" of the Twofish paper, section 7.3):
//! the same cipher as the `twofish` crate. That crate (0.8) keeps only the S-box key and rebuilds the q-box chain and
//! MDS products (by bitwise GF multiplication) in every round, about 6 us a block even with its key expanded once;
//! this is about 0.36 us.
//! Its key schedule follows that crate's (and the paper's sections 4.3 and 4.4) step by step. Proven equal to the crate,
//! which the AES submission's KAT files check (`kat_source_tests`), by a random-key test (`matches_the_twofish_crate`).

use std::sync::OnceLock;

use zeroize::Zeroize;

use super::Block;
use crate::error::{CryptError, Result};

/// The paper's q0 and q1 nibble tables t0..t3.
#[rustfmt::skip]
const QBOX: [[[u8; 16]; 4]; 2] = [
    [
        [0x8, 0x1, 0x7, 0xD, 0x6, 0xF, 0x3, 0x2, 0x0, 0xB, 0x5, 0x9, 0xE, 0xC, 0xA, 0x4],
        [0xE, 0xC, 0xB, 0x8, 0x1, 0x2, 0x3, 0x5, 0xF, 0x4, 0xA, 0x6, 0x7, 0x0, 0x9, 0xD],
        [0xB, 0xA, 0x5, 0xE, 0x6, 0xD, 0x9, 0x0, 0xC, 0x8, 0xF, 0x3, 0x2, 0x4, 0x7, 0x1],
        [0xD, 0x7, 0xF, 0x4, 0x1, 0x2, 0x6, 0xE, 0x9, 0xB, 0x3, 0x0, 0x8, 0x5, 0xC, 0xA],
    ],
    [
        [0x2, 0x8, 0xB, 0xD, 0xF, 0x7, 0x6, 0xE, 0x3, 0x1, 0x9, 0x4, 0x0, 0xA, 0xC, 0x5],
        [0x1, 0xE, 0x2, 0xB, 0x4, 0xC, 0x3, 0x7, 0x6, 0xD, 0xA, 0x5, 0xF, 0x9, 0x0, 0x8],
        [0x4, 0xC, 0x7, 0x5, 0x1, 0x6, 0x9, 0xA, 0x0, 0xE, 0xD, 0x8, 0x2, 0xB, 0x3, 0xF],
        [0xB, 0x9, 0x5, 0x1, 0xC, 0x3, 0xD, 0xE, 0x6, 0x4, 0x7, 0xF, 0x2, 0x0, 0x8, 0xA],
    ],
];

/// Which q permutation each byte of g goes through, by stage (the first used is 0 for a 256-bit key).
const QORD: [[usize; 5]; 4] = [
    [1, 1, 0, 0, 1],
    [0, 1, 1, 0, 0],
    [0, 0, 0, 1, 1],
    [1, 0, 1, 1, 0],
];

/// The Reed-Solomon matrix that makes the S-box key words.
const RS: [[u8; 8]; 4] = [
    [0x01, 0xa4, 0x55, 0x87, 0x5a, 0x58, 0xdb, 0x9e],
    [0xa4, 0x56, 0x82, 0xf3, 0x1e, 0xc6, 0x68, 0xe5],
    [0x02, 0xa1, 0xfc, 0xc1, 0x47, 0xae, 0x3d, 0x19],
    [0xa4, 0x55, 0x87, 0x5a, 0x58, 0xdb, 0x9e, 0x03],
];

/// x^8 + x^6 + x^5 + x^3 + 1, the MDS field; x^8 + x^6 + x^3 + x^2 + 1, the RS field.
const MDS_POLY: u8 = 0x69;
const RS_POLY: u8 = 0x4d;

fn gf_mult(mut a: u8, mut b: u8, p: u8) -> u8 {
    let mut out = 0;
    while a > 0 {
        if a & 1 == 1 {
            out ^= b;
        }
        a >>= 1;
        b = if b & 0x80 == 0x80 {
            (b << 1) ^ p
        } else {
            b << 1
        };
    }
    out
}

fn q_nibbles(i: usize, x: u8) -> u8 {
    let (a0, b0) = ((x >> 4) & 15, x & 15);
    let a1 = a0 ^ b0;
    let b1 = (a0 ^ ((b0 << 3) | (b0 >> 1)) ^ (a0 << 3)) & 15;
    let (a2, b2) = (QBOX[i][0][a1 as usize], QBOX[i][1][b1 as usize]);
    let a3 = a2 ^ b2;
    let b3 = (a2 ^ ((b2 << 3) | (b2 >> 1)) ^ (a2 << 3)) & 15;
    let (a4, b4) = (QBOX[i][2][a3 as usize], QBOX[i][3][b3 as usize]);
    (b4 << 4) + a4
}

/// q0 and q1 as byte tables, and the MDS column words for each byte (columns 0..3).
struct Tables {
    q: [[u8; 256]; 2],
    mds: [[u32; 256]; 4],
}

fn tables() -> &'static Tables {
    static T: OnceLock<Tables> = OnceLock::new();
    T.get_or_init(|| {
        let mut q = [[0u8; 256]; 2];
        let mut mds = [[0u32; 256]; 4];
        for x in 0..=255u8 {
            q[0][x as usize] = q_nibbles(0, x);
            q[1][x as usize] = q_nibbles(1, x);
            let x5b = gf_mult(x, 0x5b, MDS_POLY);
            let xef = gf_mult(x, 0xef, MDS_POLY);
            for (c, v) in [
                [x, x5b, xef, xef],
                [xef, xef, x5b, x],
                [x5b, xef, x, xef],
                [x5b, x, xef, x5b],
            ]
            .into_iter()
            .enumerate()
            {
                mds[c][x as usize] = u32::from_le_bytes(v);
            }
        }
        Tables { q, mds }
    })
}

/// The paper's h: word `x` through the q permutations keyed by the words of `m` (every other one from `offset`).
fn h(t: &Tables, x: u32, m: &[u8], k: usize, offset: usize) -> u32 {
    let q = |i: usize, b: u8| t.q[i][b as usize];
    let mut y = x.to_le_bytes();
    if k == 4 {
        let a = 4 * (6 + offset);
        y = [
            q(1, y[0]) ^ m[a],
            q(0, y[1]) ^ m[a + 1],
            q(0, y[2]) ^ m[a + 2],
            q(1, y[3]) ^ m[a + 3],
        ];
    }
    if k >= 3 {
        let a = 4 * (4 + offset);
        y = [
            q(1, y[0]) ^ m[a],
            q(1, y[1]) ^ m[a + 1],
            q(0, y[2]) ^ m[a + 2],
            q(0, y[3]) ^ m[a + 3],
        ];
    }
    let (a, b) = (4 * (2 + offset), 4 * offset);
    let y = [
        q(1, q(0, q(0, y[0]) ^ m[a]) ^ m[b]),
        q(0, q(0, q(1, y[1]) ^ m[a + 1]) ^ m[b + 1]),
        q(1, q(1, q(0, y[2]) ^ m[a + 2]) ^ m[b + 2]),
        q(0, q(1, q(1, y[3]) ^ m[a + 3]) ^ m[b + 3]),
    ];
    (0..4).fold(0, |z, i| z ^ t.mds[i][y[i] as usize])
}

/// A keyed Twofish: its 40 subkey words and g as four tables of the key-dependent S-boxes through the MDS matrix.
pub(crate) struct SearchTwofish {
    k: [u32; 40],
    g: Box<[[u32; 256]; 4]>,
}

impl SearchTwofish {
    pub(crate) fn new(key: &[u8]) -> Result<Self> {
        if !matches!(key.len(), 16 | 24 | 32) {
            return Err(CryptError::Param(format!(
                "a Twofish key of {} bytes is refused",
                key.len()
            )));
        }
        let t = tables();
        let n = key.len() / 8;
        let mut k = [0u32; 40];
        let rho: u32 = 0x0101_0101;
        for x in 0..20u32 {
            let a = h(t, rho * (2 * x), key, n, 0);
            let b = h(t, rho * (2 * x + 1), key, n, 1).rotate_left(8);
            let v = a.wrapping_add(b);
            k[2 * x as usize] = v;
            k[2 * x as usize + 1] = v.wrapping_add(b).rotate_left(9);
        }
        let mut s = [0u8; 16];
        for i in 0..n {
            for (r, row) in RS.iter().enumerate() {
                s[i * 4 + r] =
                    (0..8).fold(0, |acc, j| acc ^ gf_mult(key[i * 8 + j], row[j], RS_POLY));
            }
        }
        let start = 4 - n;
        let mut g = Box::new([[0u32; 256]; 4]);
        for (y, col) in g.iter_mut().enumerate() {
            for (x, slot) in col.iter_mut().enumerate() {
                let mut v = t.q[QORD[y][start]][x];
                for z in start + 1..5 {
                    v ^= s[4 * (z - start - 1) + y];
                    v = t.q[QORD[y][z]][v as usize];
                }
                *slot = t.mds[y][v as usize];
            }
        }
        s.zeroize();
        Ok(Self { k, g })
    }

    fn g(&self, x: u32) -> u32 {
        let b = x.to_le_bytes();
        self.g[0][b[0] as usize]
            ^ self.g[1][b[1] as usize]
            ^ self.g[2][b[2] as usize]
            ^ self.g[3][b[3] as usize]
    }
}

fn words(b: &[u8]) -> [u32; 4] {
    let w = |i: usize| u32::from_le_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]]);
    [w(0), w(4), w(8), w(12)]
}

impl Block for SearchTwofish {
    fn block_size(&self) -> usize {
        16
    }

    fn encrypt_block(&self, block: &mut [u8]) {
        debug_assert_eq!(block.len(), 16, "wrong block length");
        if block.len() != 16 {
            return;
        }
        let k = &self.k;
        let mut p = words(block);
        for (w, key) in p.iter_mut().zip(k) {
            *w ^= key;
        }
        for r in 0..8 {
            let i = 4 * r + 8;
            let t1 = self.g(p[1].rotate_left(8));
            let t0 = self.g(p[0]).wrapping_add(t1);
            p[2] = (p[2] ^ t0.wrapping_add(k[i])).rotate_right(1);
            p[3] = p[3].rotate_left(1) ^ t1.wrapping_add(t0).wrapping_add(k[i + 1]);
            let t1 = self.g(p[3].rotate_left(8));
            let t0 = self.g(p[2]).wrapping_add(t1);
            p[0] = (p[0] ^ t0.wrapping_add(k[i + 2])).rotate_right(1);
            p[1] = p[1].rotate_left(1) ^ t1.wrapping_add(t0).wrapping_add(k[i + 3]);
        }
        let out = [p[2] ^ k[4], p[3] ^ k[5], p[0] ^ k[6], p[1] ^ k[7]];
        for (chunk, w) in block.as_chunks_mut::<4>().0.iter_mut().zip(out) {
            chunk.copy_from_slice(&w.to_le_bytes());
        }
    }

    fn decrypt_block(&self, block: &mut [u8]) {
        debug_assert_eq!(block.len(), 16, "wrong block length");
        if block.len() != 16 {
            return;
        }
        let k = &self.k;
        let w = words(block);
        let mut c = [w[2] ^ k[6], w[3] ^ k[7], w[0] ^ k[4], w[1] ^ k[5]];
        for r in (0..8).rev() {
            let i = 4 * r + 8;
            let t1 = self.g(c[3].rotate_left(8));
            let t0 = self.g(c[2]).wrapping_add(t1);
            c[0] = c[0].rotate_left(1) ^ t0.wrapping_add(k[i + 2]);
            c[1] = (c[1] ^ t1.wrapping_add(t0).wrapping_add(k[i + 3])).rotate_right(1);
            let t1 = self.g(c[1].rotate_left(8));
            let t0 = self.g(c[0]).wrapping_add(t1);
            c[2] = c[2].rotate_left(1) ^ t0.wrapping_add(k[i]);
            c[3] = (c[3] ^ t1.wrapping_add(t0).wrapping_add(k[i + 1])).rotate_right(1);
        }
        for (chunk, (v, key)) in block.as_chunks_mut::<4>().0.iter_mut().zip(c.iter().zip(k)) {
            chunk.copy_from_slice(&(v ^ key).to_le_bytes());
        }
    }
}

impl Drop for SearchTwofish {
    fn drop(&mut self) {
        self.k.zeroize();
        for col in self.g.iter_mut() {
            col.zeroize();
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::block::wrap::rc;

    /// The same cipher as the `twofish` crate, for keys of each length and random blocks.
    #[test]
    fn matches_the_twofish_crate() {
        let mut seed = 0x2545_f491_4f6c_dd1du64;
        let mut next = || {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed as u8
        };
        for len in [16, 24, 32] {
            for _ in 0..20 {
                let key: Vec<u8> = (0..len).map(|_| next()).collect();
                let fast = SearchTwofish::new(&key).unwrap();
                let slow = rc::<twofish::Twofish>(&key, "Twofish").unwrap();
                let mut a: Vec<u8> = (0..16).map(|_| next()).collect();
                let mut b = a.clone();
                fast.encrypt_block(&mut a);
                slow.encrypt_block(&mut b);
                assert_eq!(a, b);
                fast.decrypt_block(&mut a);
                slow.decrypt_block(&mut b);
                assert_eq!(a, b);
            }
        }
    }
}
