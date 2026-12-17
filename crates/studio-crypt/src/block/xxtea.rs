//! XXTEA (Corrected Block TEA) over a whole buffer, from D. Wheeler, R. Needham, "Correction to xtea" (October 1998),
//! the provisional `btea` routine. Words and key load little-endian (the reference code on x86, and the `xxtea`
//! library on PyPI). Proven by vectors from the authors' routine compiled verbatim and by the PyPI `xxtea` test vector.

use zeroize::Zeroizing;

use crate::error::{CryptError, Result};

const DELTA: u32 = 0x9e37_79b9;

fn words(data: &[u8]) -> Result<Zeroizing<Vec<u32>>> {
    if data.len() < 8 || !data.len().is_multiple_of(4) {
        return Err(CryptError::Param(
            "XXTEA data is at least 8 bytes and a multiple of 4".into(),
        ));
    }
    Ok(Zeroizing::new(
        data.as_chunks::<4>()
            .0
            .iter()
            .map(|&c| u32::from_le_bytes(c))
            .collect(),
    ))
}

fn store(data: &mut [u8], v: &[u32]) {
    for (dst, w) in data.as_chunks_mut::<4>().0.iter_mut().zip(v) {
        *dst = w.to_le_bytes();
    }
}

fn key_words(key: &[u8; 16]) -> Zeroizing<[u32; 4]> {
    let w = |i: usize| u32::from_le_bytes([key[i], key[i + 1], key[i + 2], key[i + 3]]);
    Zeroizing::new([w(0), w(4), w(8), w(12)])
}

fn mx(sum: u32, y: u32, z: u32, p: usize, e: u32, k: &[u32; 4]) -> u32 {
    let kp = k[(p & 3) ^ e as usize];
    (((z >> 5) ^ (y << 2)).wrapping_add((y >> 3) ^ (z << 4))) ^ ((sum ^ y).wrapping_add(kp ^ z))
}

/// Encrypts `data` in place (at least 8 bytes, a multiple of 4).
pub fn xxtea_encrypt(data: &mut [u8], key: &[u8; 16]) -> Result<()> {
    let mut v = words(data)?;
    let k = key_words(key);
    let n = v.len();
    let mut z = v[n - 1];
    let mut sum = 0u32;
    for _ in 0..6 + 52 / n {
        sum = sum.wrapping_add(DELTA);
        let e = (sum >> 2) & 3;
        for p in 0..n {
            let y = v[(p + 1) % n];
            v[p] = v[p].wrapping_add(mx(sum, y, z, p, e, &k));
            z = v[p];
        }
    }
    store(data, &v);
    Ok(())
}

/// Decrypts `data` in place (at least 8 bytes, a multiple of 4).
pub fn xxtea_decrypt(data: &mut [u8], key: &[u8; 16]) -> Result<()> {
    let mut v = words(data)?;
    let k = key_words(key);
    let n = v.len();
    let rounds = 6 + 52 / n;
    // n >= 2 so rounds <= 32: the product fits.
    let mut sum = DELTA.wrapping_mul(rounds as u32);
    let mut y = v[0];
    for _ in 0..rounds {
        let e = (sum >> 2) & 3;
        for p in (0..n).rev() {
            let z = v[(p + n - 1) % n];
            v[p] = v[p].wrapping_sub(mx(sum, y, z, p, e, &k));
            y = v[p];
        }
        sum = sum.wrapping_sub(DELTA);
    }
    store(data, &v);
    Ok(())
}
