//! CCM (NIST SP 800-38C, RFC 3610) over a 128-bit block cipher: nonces of 7..=13 bytes, tags of 4, 6, …, 16 bytes.

use zeroize::Zeroizing;

use super::{Counter, block16, ctr_apply, tag_eq, xor_into};
use crate::block::Block;
use crate::error::{CryptError, Result};

/// L, the width of the length / counter field, after checking the parameters and the message length.
fn check(b: &dyn Block, nonce: &[u8], tag_len: usize, msg_len: usize) -> Result<usize> {
    block16(b, "CCM")?;
    if !(7..=13).contains(&nonce.len()) {
        return Err(CryptError::Param("a CCM nonce is 7..=13 bytes".into()));
    }
    if !(4..=16).contains(&tag_len) || !tag_len.is_multiple_of(2) {
        return Err(CryptError::Param(
            "a CCM tag is 4, 6, 8, 10, 12, 14 or 16 bytes".into(),
        ));
    }
    let l = 15 - nonce.len();
    if l < 8 && (msg_len as u64) >> (8 * l) != 0 {
        return Err(CryptError::TooLarge((1usize << (8 * l)) - 1));
    }
    Ok(l)
}

/// The CBC-MAC T over B0 || encoded AAD || padded message (SP 800-38C §A.2, §6.1 steps 1–4).
fn cbc_mac(
    b: &dyn Block,
    nonce: &[u8],
    l: usize,
    aad: &[u8],
    msg: &[u8],
    tag_len: usize,
) -> Vec<u8> {
    let mut x = [0u8; 16];
    x[0] = (u8::from(!aad.is_empty()) << 6) | ((((tag_len - 2) / 2) as u8) << 3) | (l as u8 - 1);
    x[1..=nonce.len()].copy_from_slice(nonce);
    let len = (msg.len() as u64).to_be_bytes();
    x[16 - l..].copy_from_slice(len.get(8 - l..).unwrap_or_default());
    b.encrypt_block(&mut x);
    let mut absorb = |data: &[u8]| {
        for c in data.chunks(16) {
            xor_into(&mut x, c);
            b.encrypt_block(&mut x);
        }
    };
    if !aad.is_empty() {
        let a = aad.len() as u64;
        let mut enc = Zeroizing::new(Vec::with_capacity(aad.len() + 10));
        if a < 0xff00 {
            enc.extend_from_slice(&(a as u16).to_be_bytes());
        } else if a <= u64::from(u32::MAX) {
            enc.extend_from_slice(&[0xff, 0xfe]);
            enc.extend_from_slice(&(a as u32).to_be_bytes());
        } else {
            enc.extend_from_slice(&[0xff, 0xff]);
            enc.extend_from_slice(&a.to_be_bytes());
        }
        enc.extend_from_slice(aad);
        absorb(&enc);
    }
    absorb(msg);
    x.get(..tag_len).unwrap_or_default().to_vec()
}

/// A0 = flags(L-1) || nonce || 0; the counter is its last L bytes.
fn a0(nonce: &[u8], l: usize) -> ([u8; 16], Counter) {
    let mut a = [0u8; 16];
    a[0] = l as u8 - 1;
    a[1..=nonce.len()].copy_from_slice(nonce);
    (
        a,
        Counter {
            offset: 16 - l,
            width: l,
            big_endian: true,
        },
    )
}

/// CCM encryption; returns (ciphertext, tag of `tag_len` bytes).
pub fn ccm_seal(
    b: &dyn Block,
    nonce: &[u8],
    aad: &[u8],
    pt: &[u8],
    tag_len: usize,
) -> Result<(Vec<u8>, Vec<u8>)> {
    let l = check(b, nonce, tag_len, pt.len())?;
    let mut tag = cbc_mac(b, nonce, l, aad, pt, tag_len);
    let (a, ctr) = a0(nonce, l);
    ctr_apply(b, &a, ctr, 0, &mut tag)?;
    let mut ct = pt.to_vec();
    ctr_apply(b, &a, ctr, 16, &mut ct)?;
    Ok((ct, tag))
}

/// CCM decryption; `tag` must be exactly `tag_len` bytes (`Data` otherwise). On a bad tag the decrypted buffer is
/// wiped and only [`CryptError::Auth`] comes back.
pub fn ccm_open(
    b: &dyn Block,
    nonce: &[u8],
    aad: &[u8],
    ct: &[u8],
    tag: &[u8],
    tag_len: usize,
) -> Result<Vec<u8>> {
    super::expect_tag(tag, tag_len)?;
    let l = check(b, nonce, tag.len(), ct.len())?;
    let (a, ctr) = a0(nonce, l);
    let mut pt = Zeroizing::new(ct.to_vec());
    ctr_apply(b, &a, ctr, 16, &mut pt)?;
    let mut expect = cbc_mac(b, nonce, l, aad, &pt, tag.len());
    ctr_apply(b, &a, ctr, 0, &mut expect)?;
    if !tag_eq(&expect, tag) {
        return Err(CryptError::Auth);
    }
    Ok(std::mem::take(&mut *pt))
}
