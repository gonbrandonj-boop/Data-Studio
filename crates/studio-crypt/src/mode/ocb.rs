//! OCB3 (RFC 7253) over a 128-bit block cipher: nonces of 1..=15 bytes, tags of 1..=16 bytes.

use zeroize::Zeroizing;

use super::{block16, dbl, tag_eq, xor_into};
use crate::block::Block;
use crate::error::{CryptError, Result};

type B16 = [u8; 16];

/// L_*, L_$ and L_0.. L_63 (RFC 7253 §4.1); 64 entries cover every block index a slice can hold.
struct Keys {
    star: Zeroizing<B16>,
    dollar: Zeroizing<B16>,
    l: Zeroizing<Vec<B16>>,
}

fn to16(v: &[u8]) -> B16 {
    let mut b = [0; 16];
    b.iter_mut().zip(v).for_each(|(b, v)| *b = *v);
    b
}

impl Keys {
    fn new(b: &dyn Block) -> Self {
        let mut star = Zeroizing::new([0u8; 16]);
        b.encrypt_block(star.as_mut_slice());
        let dollar = Zeroizing::new(to16(&dbl(star.as_slice())));
        let mut l = Zeroizing::new(Vec::with_capacity(64));
        let mut cur = to16(&dbl(dollar.as_slice()));
        for _ in 0..64 {
            l.push(cur);
            cur = to16(&dbl(&cur));
        }
        Self { star, dollar, l }
    }

    /// L_{ntz(i)} for block index i ≥ 1.
    fn l_ntz(&self, i: u64) -> B16 {
        self.l
            .get(i.trailing_zeros() as usize)
            .copied()
            .unwrap_or_default()
    }
}

fn check(b: &dyn Block, nonce: &[u8], tag_len: usize) -> Result<()> {
    block16(b, "OCB3")?;
    if !(1..=15).contains(&nonce.len()) {
        return Err(CryptError::Param("an OCB3 nonce is 1..=15 bytes".into()));
    }
    if !(1..=16).contains(&tag_len) {
        return Err(CryptError::Param("an OCB3 tag is 1..=16 bytes".into()));
    }
    Ok(())
}

/// Offset_0 from the nonce (RFC 7253 §4.2).
fn offset0(b: &dyn Block, nonce: &[u8], tag_len: usize) -> B16 {
    let mut n = [0u8; 16];
    n[0] = (((tag_len * 8) % 128) as u8) << 1;
    n[15 - nonce.len()] |= 1;
    n[16 - nonce.len()..].copy_from_slice(nonce);
    let bottom = usize::from(n[15] & 0x3f);
    n[15] &= 0xc0;
    b.encrypt_block(&mut n);
    let mut stretch = [0u8; 24];
    stretch[..16].copy_from_slice(&n);
    for i in 0..8 {
        stretch[16 + i] = n[i] ^ n[i + 1];
    }
    let (byte, bit) = (bottom / 8, bottom % 8);
    let mut off = [0u8; 16];
    for (i, o) in off.iter_mut().enumerate() {
        let hi = stretch[i + byte];
        *o = if bit == 0 {
            hi
        } else {
            (hi << bit) | (stretch[i + byte + 1] >> (8 - bit))
        };
    }
    off
}

/// HASH(K, A) (RFC 7253 §4.1).
fn hash(b: &dyn Block, k: &Keys, aad: &[u8]) -> B16 {
    let mut sum = [0u8; 16];
    let mut off = [0u8; 16];
    let mut i = 0u64;
    let (blocks, rest) = aad.as_chunks::<16>();
    for c in blocks {
        i += 1;
        xor_into(&mut off, &k.l_ntz(i));
        let mut x = to16(c);
        xor_into(&mut x, &off);
        b.encrypt_block(&mut x);
        xor_into(&mut sum, &x);
    }
    if !rest.is_empty() {
        xor_into(&mut off, k.star.as_slice());
        let mut x = to16(rest);
        x[rest.len()] = 0x80;
        xor_into(&mut x, &off);
        b.encrypt_block(&mut x);
        xor_into(&mut sum, &x);
    }
    sum
}

/// The OCB3 core: transforms `data` in place and returns the full tag (RFC 7253 §4.2 / §4.3).
fn ocb(
    b: &dyn Block,
    nonce: &[u8],
    aad: &[u8],
    data: &mut [u8],
    tag_len: usize,
    encrypt: bool,
) -> B16 {
    let k = Keys::new(b);
    let mut off = offset0(b, nonce, tag_len);
    let mut sum = Zeroizing::new([0u8; 16]);
    let (body, rest) = data.as_chunks_mut::<16>();
    for (i, c) in (1u64..).zip(body.iter_mut()) {
        xor_into(&mut off, &k.l_ntz(i));
        if encrypt {
            xor_into(sum.as_mut_slice(), c);
        }
        xor_into(c, &off);
        if encrypt {
            b.encrypt_block(c);
        } else {
            b.decrypt_block(c);
        }
        xor_into(c, &off);
        if !encrypt {
            xor_into(sum.as_mut_slice(), c);
        }
    }
    if !rest.is_empty() {
        xor_into(&mut off, k.star.as_slice());
        let mut pad = off;
        b.encrypt_block(&mut pad);
        if encrypt {
            xor_into(sum.as_mut_slice(), rest);
        }
        xor_into(rest, &pad);
        if !encrypt {
            xor_into(sum.as_mut_slice(), rest);
        }
        sum[rest.len()] ^= 0x80;
    }
    let mut tag = *sum;
    xor_into(&mut tag, &off);
    xor_into(&mut tag, k.dollar.as_slice());
    b.encrypt_block(&mut tag);
    xor_into(&mut tag, &hash(b, &k, aad));
    tag
}

/// OCB3 encryption; returns (ciphertext, tag of `tag_len` bytes).
pub fn ocb3_seal(
    b: &dyn Block,
    nonce: &[u8],
    aad: &[u8],
    pt: &[u8],
    tag_len: usize,
) -> Result<(Vec<u8>, Vec<u8>)> {
    check(b, nonce, tag_len)?;
    let mut ct = pt.to_vec();
    let tag = ocb(b, nonce, aad, &mut ct, tag_len, true);
    Ok((ct, tag.get(..tag_len).unwrap_or_default().to_vec()))
}

/// OCB3 decryption; `tag` must be exactly `tag_len` bytes (`Data` otherwise). On a bad tag the decrypted buffer is
/// wiped and only [`CryptError::Auth`] comes back.
pub fn ocb3_open(
    b: &dyn Block,
    nonce: &[u8],
    aad: &[u8],
    ct: &[u8],
    tag: &[u8],
    tag_len: usize,
) -> Result<Vec<u8>> {
    super::expect_tag(tag, tag_len)?;
    check(b, nonce, tag.len())?;
    let mut pt = Zeroizing::new(ct.to_vec());
    let expect = ocb(b, nonce, aad, &mut pt, tag.len(), false);
    if !tag_eq(expect.get(..tag.len()).unwrap_or_default(), tag) {
        return Err(CryptError::Auth);
    }
    Ok(std::mem::take(&mut *pt))
}
