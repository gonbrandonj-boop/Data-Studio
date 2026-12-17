//! Byte-level schemes older games use instead of a cipher: repeating-key XOR/add/subtract, bit rotation, chained XOR
//! and add, and XOR with a keystream from a small PRNG (LCG, xorshift32, MT19937). Hand-written: no vetted crate
//! covers them; each is proven by the reference sequences cited in its test.
//!
//! Every scheme works in place from the first byte of the data (position 0). Keys are 1..=4096 bytes.

mod prng;
#[cfg(test)]
mod tests;

use serde::{Deserialize, Serialize};

use crate::keytext::SecretBytes;
use crate::{CryptError, Result};

pub use prng::{Lcg, Mt19937, Xorshift32};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
pub enum ByteScheme {
    /// `c[i] = p[i] ^ k[i % n]`.
    Xor { key: SecretBytes },
    /// `c[i] = p[i] + k[i % n]` (mod 256).
    Add { key: SecretBytes },
    /// `c[i] = p[i] - k[i % n]` (mod 256).
    Sub { key: SecretBytes },
    /// `c[i] = p[i].rotate_left(bits)`; `bits` 0..=7.
    RotateLeft { bits: u8 },
    /// `c[i] = p[i].rotate_left(k[i % n] & 7)`.
    RotateByKey { key: SecretBytes },
    /// `c[i] = p[i] ^ k[i % n] ^ c[i - 1]`, with `c[-1] = seed`.
    XorChain { key: SecretBytes, seed: u8 },
    /// `c[i] = p[i] + k[i % n] + c[i - 1]` (mod 256), with `c[-1] = seed`.
    AddChain { key: SecretBytes, seed: u8 },
    /// `c[i] = p[i] ^ byte(state)` where, before each byte, `state = state * mul + inc` (mod 2^32) and the keystream
    /// byte is `(state >> (8 * shift)) as u8`; `shift` 0..=3. `shift: 2` with mul 214013 / inc 2531011 is the low
    /// byte of MSVC `rand()`; with mul 1103515245 / inc 12345 the low byte of the C standard's example `rand()`.
    Lcg {
        mul: u32,
        inc: u32,
        seed: u32,
        shift: u8,
    },
    /// `c[i] = p[i] ^ (next() as u8)`: the low byte of each output of Marsaglia's xorshift32 (13, 17, 5); seed ≠ 0.
    Xorshift32 { seed: u32 },
    /// `c[i] = p[i] ^ (next() as u8)`: the low byte of each tempered output of MT19937 seeded by `init_genrand`.
    Mt19937 { seed: u32 },
    /// `c[i] = p[i] ^ k[i % n] ^ (i as u8)`.
    PositionXor { key: SecretBytes },
}

/// Encrypts `data` in place.
pub fn encrypt(scheme: &ByteScheme, data: &mut [u8]) -> Result<()> {
    run(scheme, data, true)
}

/// Decrypts `data` in place.
pub fn decrypt(scheme: &ByteScheme, data: &mut [u8]) -> Result<()> {
    run(scheme, data, false)
}

fn run(scheme: &ByteScheme, data: &mut [u8], enc: bool) -> Result<()> {
    match scheme {
        ByteScheme::Xor { key } => keyed(key, data, |p, k, _| p ^ k),
        ByteScheme::Add { key } => keyed(key, data, |p, k, _| {
            if enc {
                p.wrapping_add(k)
            } else {
                p.wrapping_sub(k)
            }
        }),
        ByteScheme::Sub { key } => keyed(key, data, |p, k, _| {
            if enc {
                p.wrapping_sub(k)
            } else {
                p.wrapping_add(k)
            }
        }),
        ByteScheme::RotateLeft { bits } => {
            if *bits > 7 {
                return Err(CryptError::Param("a byte rotation is 0..=7 bits".into()));
            }
            let bits = u32::from(*bits);
            data.iter_mut().for_each(|b| {
                *b = if enc {
                    b.rotate_left(bits)
                } else {
                    b.rotate_right(bits)
                }
            });
            Ok(())
        }
        ByteScheme::RotateByKey { key } => keyed(key, data, |p, k, _| {
            let bits = u32::from(k & 7);
            if enc {
                p.rotate_left(bits)
            } else {
                p.rotate_right(bits)
            }
        }),
        ByteScheme::XorChain { key, seed } => chain(
            key,
            *seed,
            data,
            enc,
            |p, k, prev| p ^ k ^ prev,
            |c, k, prev| c ^ k ^ prev,
        ),
        ByteScheme::AddChain { key, seed } => chain(
            key,
            *seed,
            data,
            enc,
            |p, k, prev| p.wrapping_add(k).wrapping_add(prev),
            |c, k, prev| c.wrapping_sub(k).wrapping_sub(prev),
        ),
        ByteScheme::Lcg {
            mul,
            inc,
            seed,
            shift,
        } => {
            let mut lcg = Lcg::new(*mul, *inc, *seed, *shift)?;
            data.iter_mut().for_each(|b| *b ^= lcg.next_byte());
            Ok(())
        }
        ByteScheme::Xorshift32 { seed } => {
            let mut x = Xorshift32::new(*seed)?;
            data.iter_mut().for_each(|b| *b ^= x.next_u32() as u8);
            Ok(())
        }
        ByteScheme::Mt19937 { seed } => {
            let mut mt = Mt19937::new(*seed);
            data.iter_mut().for_each(|b| *b ^= mt.next_u32() as u8);
            Ok(())
        }
        ByteScheme::PositionXor { key } => keyed(key, data, |p, k, i| p ^ k ^ i as u8),
    }
}

/// Applies `f(byte, key byte, position)` to each byte with the key repeated.
fn keyed(key: &SecretBytes, data: &mut [u8], f: impl Fn(u8, u8, usize) -> u8) -> Result<()> {
    let key = key.as_bytes();
    if key.is_empty() {
        return Err(CryptError::Param("the key is empty".into()));
    }
    for (i, (b, k)) in data.iter_mut().zip(key.iter().cycle()).enumerate() {
        *b = f(*b, *k, i);
    }
    Ok(())
}

/// A chained scheme: `enc_f(p, k, c_prev)` gives `c`; `dec_f(c, k, c_prev)` gives `p`.
fn chain(
    key: &SecretBytes,
    seed: u8,
    data: &mut [u8],
    enc: bool,
    enc_f: impl Fn(u8, u8, u8) -> u8,
    dec_f: impl Fn(u8, u8, u8) -> u8,
) -> Result<()> {
    let key = key.as_bytes();
    if key.is_empty() {
        return Err(CryptError::Param("the key is empty".into()));
    }
    let mut prev = seed;
    for (b, k) in data.iter_mut().zip(key.iter().cycle()) {
        if enc {
            *b = enc_f(*b, *k, prev);
            prev = *b;
        } else {
            let c = *b;
            *b = dec_f(c, *k, prev);
            prev = c;
        }
    }
    Ok(())
}
