//! CMAC / OMAC1 (NIST SP 800-38B, RFC 4493) over 64- or 128-bit blocks, and EAX (Bellare, Rogaway, Wagner,
//! "The EAX Mode of Operation", FSE 2004) over 128-bit blocks.

use zeroize::Zeroizing;

use super::{Counter, block16, ctr_apply, dbl, tag_eq, xor_into};
use crate::block::Block;
use crate::error::{CryptError, Result};

/// CMAC of `msg`: a full block of tag. Block sizes other than 8 and 16 bytes have no CMAC constant (`Param`).
pub fn cmac(b: &dyn Block, msg: &[u8]) -> Result<Vec<u8>> {
    let bs = b.block_size();
    if bs != 8 && bs != 16 {
        return Err(CryptError::Param(
            "CMAC needs a 64- or 128-bit block cipher".into(),
        ));
    }
    let mut l = Zeroizing::new(vec![0; bs]);
    b.encrypt_block(&mut l);
    let k1 = Zeroizing::new(dbl(&l));
    let k2 = Zeroizing::new(dbl(&k1));
    // Every block but the last is chained plainly; the last is whole (K1) or 10*-padded (K2).
    let split = if msg.is_empty() {
        0
    } else {
        (msg.len() - 1) / bs * bs
    };
    let (head, last) = msg.split_at(split);
    let mut x = vec![0; bs];
    for c in head.chunks_exact(bs) {
        xor_into(&mut x, c);
        b.encrypt_block(&mut x);
    }
    let mut m = Zeroizing::new(vec![0; bs]);
    m.iter_mut().zip(last).for_each(|(m, l)| *m = *l);
    if last.len() == bs {
        xor_into(&mut m, &k1);
    } else {
        if let Some(p) = m.get_mut(last.len()) {
            *p = 0x80;
        }
        xor_into(&mut m, &k2);
    }
    xor_into(&mut x, &m);
    b.encrypt_block(&mut x);
    Ok(x)
}

/// OMAC^t(M) = CMAC([t]_128 || M).
fn omac_t(b: &dyn Block, t: u8, msg: &[u8]) -> Result<Vec<u8>> {
    let mut m = Zeroizing::new(vec![0; 16]);
    if let Some(last) = m.last_mut() {
        *last = t;
    }
    m.extend_from_slice(msg);
    cmac(b, &m)
}

fn check_eax(b: &dyn Block, tag_len: usize) -> Result<()> {
    block16(b, "EAX")?;
    if !(1..=16).contains(&tag_len) {
        return Err(CryptError::Param("an EAX tag is 1..=16 bytes".into()));
    }
    Ok(())
}

/// The EAX tag of a ciphertext; `n` is N' = OMAC^0(nonce), also the CTR start block.
fn eax_tag(b: &dyn Block, n: &[u8], aad: &[u8], ct: &[u8], tag_len: usize) -> Result<Vec<u8>> {
    let h = omac_t(b, 1, aad)?;
    let mut tag = omac_t(b, 2, ct)?;
    xor_into(&mut tag, n);
    xor_into(&mut tag, &h);
    tag.truncate(tag_len);
    Ok(tag)
}

/// EAX encryption; returns (ciphertext, tag of `tag_len` bytes). Any nonce length, empty included.
pub fn eax_seal(
    b: &dyn Block,
    nonce: &[u8],
    aad: &[u8],
    pt: &[u8],
    tag_len: usize,
) -> Result<(Vec<u8>, Vec<u8>)> {
    check_eax(b, tag_len)?;
    let n = omac_t(b, 0, nonce)?;
    let mut ct = pt.to_vec();
    ctr_apply(b, &n, Counter::full_be(16), 0, &mut ct)?;
    let tag = eax_tag(b, &n, aad, &ct, tag_len)?;
    Ok((ct, tag))
}

/// EAX decryption; the tag is checked before any decryption. As with GCM, a prefix of a valid tag is a valid
/// shorter tag: `tag` must be exactly `tag_len` bytes (`Data` otherwise).
pub fn eax_open(
    b: &dyn Block,
    nonce: &[u8],
    aad: &[u8],
    ct: &[u8],
    tag: &[u8],
    tag_len: usize,
) -> Result<Vec<u8>> {
    super::expect_tag(tag, tag_len)?;
    check_eax(b, tag.len())?;
    let n = omac_t(b, 0, nonce)?;
    let expect = eax_tag(b, &n, aad, ct, tag.len())?;
    if !tag_eq(&expect, tag) {
        return Err(CryptError::Auth);
    }
    let mut pt = ct.to_vec();
    ctr_apply(b, &n, Counter::full_be(16), 0, &mut pt)?;
    Ok(pt)
}
