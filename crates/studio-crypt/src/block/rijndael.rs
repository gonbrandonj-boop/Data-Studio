//! Rijndael with 128–256-bit blocks and keys in 32-bit steps, a free round count and an optional custom S-box or
//! round-constant table (AES variants games ship).
//!
//! Source: J. Daemen, V. Rijmen, "AES Proposal: Rijndael" (1999), section 4 (Nr = max(Nb, Nk) + 6, ShiftRows offsets
//! C1..C3 per Nb, key expansion with the extra SubWord for Nk > 6), and "The Design of Rijndael" (2002) section 3.5
//! for the Nb = 5 and Nb = 7 offsets. Proven by FIPS-197 vectors, a differential test against `block::Aes` and
//! Brian Gladman's vectors for the other block/key sizes (as carried in Bouncy Castle's `RijndaelTest.java`).
//!
//! Not constant time: table look-ups depend on key and data. Acceptable here (local decryption with the user's own
//! key), never for a networked service.

use zeroize::Zeroizing;

use super::Block;
use crate::error::{CryptError, Result};

/// The FIPS-197 S-box (section 5.1.1, figure 7).
pub const AES_SBOX: [u8; 256] = [
    0x63, 0x7c, 0x77, 0x7b, 0xf2, 0x6b, 0x6f, 0xc5, 0x30, 0x01, 0x67, 0x2b, 0xfe, 0xd7, 0xab, 0x76,
    0xca, 0x82, 0xc9, 0x7d, 0xfa, 0x59, 0x47, 0xf0, 0xad, 0xd4, 0xa2, 0xaf, 0x9c, 0xa4, 0x72, 0xc0,
    0xb7, 0xfd, 0x93, 0x26, 0x36, 0x3f, 0xf7, 0xcc, 0x34, 0xa5, 0xe5, 0xf1, 0x71, 0xd8, 0x31, 0x15,
    0x04, 0xc7, 0x23, 0xc3, 0x18, 0x96, 0x05, 0x9a, 0x07, 0x12, 0x80, 0xe2, 0xeb, 0x27, 0xb2, 0x75,
    0x09, 0x83, 0x2c, 0x1a, 0x1b, 0x6e, 0x5a, 0xa0, 0x52, 0x3b, 0xd6, 0xb3, 0x29, 0xe3, 0x2f, 0x84,
    0x53, 0xd1, 0x00, 0xed, 0x20, 0xfc, 0xb1, 0x5b, 0x6a, 0xcb, 0xbe, 0x39, 0x4a, 0x4c, 0x58, 0xcf,
    0xd0, 0xef, 0xaa, 0xfb, 0x43, 0x4d, 0x33, 0x85, 0x45, 0xf9, 0x02, 0x7f, 0x50, 0x3c, 0x9f, 0xa8,
    0x51, 0xa3, 0x40, 0x8f, 0x92, 0x9d, 0x38, 0xf5, 0xbc, 0xb6, 0xda, 0x21, 0x10, 0xff, 0xf3, 0xd2,
    0xcd, 0x0c, 0x13, 0xec, 0x5f, 0x97, 0x44, 0x17, 0xc4, 0xa7, 0x7e, 0x3d, 0x64, 0x5d, 0x19, 0x73,
    0x60, 0x81, 0x4f, 0xdc, 0x22, 0x2a, 0x90, 0x88, 0x46, 0xee, 0xb8, 0x14, 0xde, 0x5e, 0x0b, 0xdb,
    0xe0, 0x32, 0x3a, 0x0a, 0x49, 0x06, 0x24, 0x5c, 0xc2, 0xd3, 0xac, 0x62, 0x91, 0x95, 0xe4, 0x79,
    0xe7, 0xc8, 0x37, 0x6d, 0x8d, 0xd5, 0x4e, 0xa9, 0x6c, 0x56, 0xf4, 0xea, 0x65, 0x7a, 0xae, 0x08,
    0xba, 0x78, 0x25, 0x2e, 0x1c, 0xa6, 0xb4, 0xc6, 0xe8, 0xdd, 0x74, 0x1f, 0x4b, 0xbd, 0x8b, 0x8a,
    0x70, 0x3e, 0xb5, 0x66, 0x48, 0x03, 0xf6, 0x0e, 0x61, 0x35, 0x57, 0xb9, 0x86, 0xc1, 0x1d, 0x9e,
    0xe1, 0xf8, 0x98, 0x11, 0x69, 0xd9, 0x8e, 0x94, 0x9b, 0x1e, 0x87, 0xe9, 0xce, 0x55, 0x28, 0xdf,
    0x8c, 0xa1, 0x89, 0x0d, 0xbf, 0xe6, 0x42, 0x68, 0x41, 0x99, 0x2d, 0x0f, 0xb0, 0x54, 0xbb, 0x16,
];

/// Most round constants any shape needs: 8-word blocks, 64 rounds, 4-word key -> 8 * 65 / 4 = 130.
pub const MAX_RCON: usize = 130;
/// Most rounds accepted.
pub const MAX_ROUNDS: u8 = 64;

/// The shape and tweaks of a Rijndael instance.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RijndaelParams {
    /// 16, 20, 24, 28 or 32.
    pub block_bytes: usize,
    /// `None`: max(Nb, Nk) + 6.
    pub rounds: Option<u8>,
    /// `None`: the FIPS-197 S-box. Must be a permutation.
    pub sbox: Option<[u8; 256]>,
    /// `None`: 01, 02, 04, … (powers of x in GF(2^8)). Must hold at least [`rcon_needed`] bytes.
    pub rcon: Option<Vec<u8>>,
}

impl Default for RijndaelParams {
    fn default() -> Self {
        Self {
            block_bytes: 16,
            rounds: None,
            sbox: None,
            rcon: None,
        }
    }
}

/// A keyed Rijndael instance.
pub struct Rijndael {
    nb: usize,
    nr: usize,
    shifts: [usize; 4],
    sbox: [u8; 256],
    inv: [u8; 256],
    /// (nr + 1) round keys of 4 * nb bytes, column-major like the state.
    rk: Zeroizing<Vec<u8>>,
}

impl std::fmt::Debug for Rijndael {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "Rijndael(block {} bytes, {} rounds, ..)",
            self.nb * 4,
            self.nr
        )
    }
}

/// The inverse of `sbox`, or `None` when it is not a permutation.
pub fn invert_sbox(sbox: &[u8; 256]) -> Option<[u8; 256]> {
    let mut inv = [0u8; 256];
    let mut seen = [false; 256];
    for (i, &s) in (0u8..=255).zip(sbox.iter()) {
        let slot = seen.get_mut(usize::from(s))?;
        if *slot {
            return None;
        }
        *slot = true;
        *inv.get_mut(usize::from(s))? = i;
    }
    Some(inv)
}

/// Round constants the key expansion uses for this shape.
pub fn rcon_needed(block_bytes: usize, key_bytes: usize, rounds: usize) -> usize {
    let (nb, nk) = (block_bytes / 4, (key_bytes / 4).max(1));
    (nb * (rounds + 1)).saturating_sub(1) / nk
}

/// The standard rule Nr = max(Nb, Nk) + 6.
pub fn default_rounds(block_bytes: usize, key_bytes: usize) -> usize {
    (block_bytes / 4).max(key_bytes / 4) + 6
}

fn xtime(b: u8) -> u8 {
    (b << 1) ^ if b & 0x80 != 0 { 0x1b } else { 0 }
}

fn mul(mut a: u8, mut b: u8) -> u8 {
    let mut r = 0;
    while b != 0 {
        if b & 1 != 0 {
            r ^= a;
        }
        a = xtime(a);
        b >>= 1;
    }
    r
}

impl Rijndael {
    pub fn new(key: &[u8], p: &RijndaelParams) -> Result<Self> {
        let sizes = [16, 20, 24, 28, 32];
        if !sizes.contains(&p.block_bytes) {
            return Err(CryptError::Param(
                "a Rijndael block is 16, 20, 24, 28 or 32 bytes".into(),
            ));
        }
        if !sizes.contains(&key.len()) {
            return Err(CryptError::Param(
                "a Rijndael key is 16, 20, 24, 28 or 32 bytes".into(),
            ));
        }
        let nr = match p.rounds {
            Some(r) if r == 0 || r > MAX_ROUNDS => {
                return Err(CryptError::Param(format!(
                    "Rijndael rounds are 1..={MAX_ROUNDS}"
                )));
            }
            Some(r) => usize::from(r),
            None => default_rounds(p.block_bytes, key.len()),
        };
        let sbox = p.sbox.unwrap_or(AES_SBOX);
        let inv = invert_sbox(&sbox)
            .ok_or_else(|| CryptError::Param("the S-box is not a permutation".into()))?;
        let need = rcon_needed(p.block_bytes, key.len(), nr);
        let rcon: Vec<u8> = match &p.rcon {
            Some(r) if r.len() < need => {
                return Err(CryptError::Param(format!(
                    "this shape needs {need} round constants, {} given",
                    r.len()
                )));
            }
            Some(r) => r.clone(),
            None => std::iter::successors(Some(1u8), |&c| Some(xtime(c)))
                .take(need)
                .collect(),
        };
        let nb = p.block_bytes / 4;
        let shifts = match nb {
            7 => [0, 1, 2, 4],
            8 => [0, 1, 3, 4],
            _ => [0, 1, 2, 3],
        };
        let rk = expand(key, nb, nr, &sbox, &rcon);
        Ok(Self {
            nb,
            nr,
            shifts,
            sbox,
            inv,
            rk,
        })
    }

    fn add_round_key(&self, s: &mut [u8], round: usize) {
        let n = 4 * self.nb;
        if let Some(k) = self.rk.get(round * n..(round + 1) * n) {
            s.iter_mut().zip(k).for_each(|(a, b)| *a ^= b);
        }
    }

    /// Row r of column c moves to column c - shift[r] (encrypt) or c + shift[r] (decrypt).
    fn shift_rows(&self, s: &mut [u8], inverse: bool) {
        let nb = self.nb;
        let mut t = [0u8; 32];
        for c in 0..nb {
            for (r, &sh) in self.shifts.iter().enumerate() {
                let from = if inverse {
                    (c + nb - sh) % nb
                } else {
                    (c + sh) % nb
                };
                if let (Some(d), Some(&v)) = (t.get_mut(c * 4 + r), s.get(from * 4 + r)) {
                    *d = v;
                }
            }
        }
        s.iter_mut().zip(t.iter()).for_each(|(a, &b)| *a = b);
    }

    fn mix_columns(s: &mut [u8], m: [u8; 4]) {
        for col in s.as_chunks_mut::<4>().0 {
            let a = *col;
            for (r, out) in col.iter_mut().enumerate() {
                *out = (0..4).fold(0, |acc, j| acc ^ mul(m[(j + 4 - r) % 4], a[j]));
            }
        }
    }
}

/// FIPS-197 section 5.2, generalised to any Nb and Nr.
fn expand(key: &[u8], nb: usize, nr: usize, sbox: &[u8; 256], rcon: &[u8]) -> Zeroizing<Vec<u8>> {
    let nk = key.len() / 4;
    let total = nb * (nr + 1);
    let mut w = Zeroizing::new(vec![0u8; total * 4]);
    w.iter_mut().zip(key).for_each(|(d, &k)| *d = k);
    let sub = |t: [u8; 4]| t.map(|b| sbox[usize::from(b)]);
    for i in nk..total {
        let p = (i - 1) * 4;
        let mut t = [w[p], w[p + 1], w[p + 2], w[p + 3]];
        if i % nk == 0 {
            t = sub([t[1], t[2], t[3], t[0]]);
            t[0] ^= rcon.get(i / nk - 1).copied().unwrap_or(0);
        } else if nk > 6 && i % nk == 4 {
            t = sub(t);
        }
        for (j, &tj) in t.iter().enumerate() {
            w[i * 4 + j] = w[(i - nk) * 4 + j] ^ tj;
        }
    }
    w
}

impl Block for Rijndael {
    fn block_size(&self) -> usize {
        self.nb * 4
    }

    fn encrypt_block(&self, s: &mut [u8]) {
        debug_assert_eq!(s.len(), self.block_size(), "wrong block length");
        if s.len() != self.block_size() {
            return;
        }
        self.add_round_key(s, 0);
        for round in 1..=self.nr {
            s.iter_mut().for_each(|b| *b = self.sbox[usize::from(*b)]);
            self.shift_rows(s, false);
            if round != self.nr {
                Self::mix_columns(s, [2, 3, 1, 1]);
            }
            self.add_round_key(s, round);
        }
    }

    fn decrypt_block(&self, s: &mut [u8]) {
        debug_assert_eq!(s.len(), self.block_size(), "wrong block length");
        if s.len() != self.block_size() {
            return;
        }
        for round in (1..=self.nr).rev() {
            self.add_round_key(s, round);
            if round != self.nr {
                Self::mix_columns(s, [14, 11, 13, 9]);
            }
            self.shift_rows(s, true);
            s.iter_mut().for_each(|b| *b = self.inv[usize::from(*b)]);
        }
        self.add_round_key(s, 0);
    }
}
