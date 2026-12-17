//! SIV (RFC 5297): S2V with CMAC under the first cipher, CTR under the second. Each AAD component (a nonce
//! included) is one S2V string; the synthetic IV V is the tag.

use zeroize::Zeroizing;

use super::aead_cmac::cmac;
use super::{Counter, block16, ctr_apply, dbl, tag_eq, xor_into};
use crate::block::Block;
use crate::error::{CryptError, Result};

/// RFC 5297 §7: at most 126 associated-data components.
const MAX_COMPONENTS: usize = 126;

/// S2V over `aad` components then `pt` (RFC 5297 §2.4).
fn s2v(mac: &dyn Block, aad: &[&[u8]], pt: &[u8]) -> Result<Vec<u8>> {
    let mut d = cmac(mac, &[0; 16])?;
    for s in aad {
        d = dbl(&d);
        xor_into(&mut d, &cmac(mac, s)?);
    }
    let mut t = Zeroizing::new(pt.to_vec());
    if pt.len() >= 16 {
        // xorend: D into the last 16 bytes.
        let start = pt.len() - 16;
        xor_into(t.get_mut(start..).unwrap_or_default(), &d);
    } else {
        t.push(0x80);
        t.resize(16, 0);
        xor_into(&mut t, &dbl(&d));
    }
    cmac(mac, &t)
}

fn check(mac: &dyn Block, ctr: &dyn Block, aad: &[&[u8]]) -> Result<()> {
    block16(mac, "SIV")?;
    block16(ctr, "SIV")?;
    if aad.len() > MAX_COMPONENTS {
        return Err(CryptError::Param(format!(
            "SIV takes at most {MAX_COMPONENTS} AAD components"
        )));
    }
    Ok(())
}

/// Q = V with bits 63 and 31 cleared (RFC 5297 §2.6), then a full 128-bit big-endian counter.
fn ctr(ctr: &dyn Block, v: &[u8], data: &mut [u8]) -> Result<()> {
    let mut q = v.to_vec();
    for i in [8, 12] {
        if let Some(byte) = q.get_mut(i) {
            *byte &= 0x7f;
        }
    }
    ctr_apply(ctr, &q, Counter::full_be(16), 0, data)
}

/// SIV encryption; returns (ciphertext, V the 16-byte tag). RFC 5297 output is `V || ciphertext`.
pub fn siv_seal(
    mac: &dyn Block,
    ctr_key: &dyn Block,
    aad: &[&[u8]],
    pt: &[u8],
) -> Result<(Vec<u8>, Vec<u8>)> {
    check(mac, ctr_key, aad)?;
    let v = s2v(mac, aad, pt)?;
    let mut ct = pt.to_vec();
    ctr(ctr_key, &v, &mut ct)?;
    Ok((ct, v))
}

/// SIV decryption; on a bad tag the decrypted buffer is wiped and only [`CryptError::Auth`] comes back.
pub fn siv_open(
    mac: &dyn Block,
    ctr_key: &dyn Block,
    aad: &[&[u8]],
    ct: &[u8],
    tag: &[u8],
) -> Result<Vec<u8>> {
    check(mac, ctr_key, aad)?;
    if tag.len() != 16 {
        return Err(CryptError::Param("an SIV tag is 16 bytes".into()));
    }
    let mut pt = Zeroizing::new(ct.to_vec());
    ctr(ctr_key, tag, &mut pt)?;
    if !tag_eq(&s2v(mac, aad, &pt)?, tag) {
        return Err(CryptError::Auth);
    }
    Ok(std::mem::take(&mut *pt))
}
