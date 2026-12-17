//! AES-GCM-SIV (RFC 8452), POLYVAL from the `polyval` crate. The key-generating cipher derives per-nonce keys;
//! `factory` builds the message-encryption cipher from the derived key (16 or 32 bytes, `enc_key_len`).

use polyval::Polyval;
use polyval::universal_hash::UniversalHash;
use zeroize::Zeroizing;

use super::{Counter, block16, ctr_apply, tag_eq, xor_into};
use crate::block::Block;
use crate::error::{CryptError, Result};

/// Builds a block cipher from derived key bytes.
pub type BlockFactory<'a> = &'a dyn Fn(&[u8]) -> Result<Box<dyn Block>>;

/// RFC 8452 §6: plaintext and AAD are at most 2^36 bytes.
const MAX_LEN: u64 = 1 << 36;
/// The 32-bit little-endian counter in the first four bytes (RFC 8452 §4).
const SIV_CTR: Counter = Counter {
    offset: 0,
    width: 4,
    big_endian: false,
};

struct Derived {
    auth: Zeroizing<[u8; 16]>,
    enc: Box<dyn Block>,
}

/// Per-nonce keys (RFC 8452 §4): block i is E(LE32(i) || nonce), of which the first 8 bytes are kept.
fn derive(
    kg: &dyn Block,
    factory: BlockFactory<'_>,
    enc_key_len: usize,
    nonce: &[u8],
) -> Result<Derived> {
    block16(kg, "GCM-SIV")?;
    if nonce.len() != 12 {
        return Err(CryptError::Param("a GCM-SIV nonce is 12 bytes".into()));
    }
    if enc_key_len != 16 && enc_key_len != 32 {
        return Err(CryptError::Param("a GCM-SIV key is 16 or 32 bytes".into()));
    }
    let mut keys = Zeroizing::new(Vec::with_capacity(16 + enc_key_len));
    for i in 0..(2 + enc_key_len / 8) as u32 {
        let mut blk = Zeroizing::new([0u8; 16]);
        blk[..4].copy_from_slice(&i.to_le_bytes());
        blk[4..].copy_from_slice(nonce);
        kg.encrypt_block(blk.as_mut_slice());
        keys.extend_from_slice(&blk[..8]);
    }
    let mut auth = Zeroizing::new([0u8; 16]);
    auth.copy_from_slice(keys.get(..16).unwrap_or_default());
    let enc = factory(keys.get(16..).unwrap_or_default())?;
    block16(enc.as_ref(), "GCM-SIV")?;
    Ok(Derived { auth, enc })
}

fn tag(d: &Derived, nonce: &[u8], aad: &[u8], pt: &[u8]) -> [u8; 16] {
    let mut p = Polyval::new(&(*d.auth).into());
    p.update_padded(aad);
    p.update_padded(pt);
    let mut lens = [0u8; 16];
    lens[..8].copy_from_slice(&(aad.len() as u64 * 8).to_le_bytes());
    lens[8..].copy_from_slice(&(pt.len() as u64 * 8).to_le_bytes());
    p.update_padded(&lens);
    let mut s: [u8; 16] = p.finalize().into();
    xor_into(&mut s, nonce);
    s[15] &= 0x7f;
    d.enc.encrypt_block(&mut s);
    s
}

fn keystream(d: &Derived, tag: &[u8], data: &mut [u8]) -> Result<()> {
    let mut ctr = tag.to_vec();
    if let Some(last) = ctr.last_mut() {
        *last |= 0x80;
    }
    ctr_apply(d.enc.as_ref(), &ctr, SIV_CTR, 0, data)
}

fn check_lens(aad: &[u8], data: &[u8]) -> Result<()> {
    if aad.len() as u64 > MAX_LEN || data.len() as u64 > MAX_LEN {
        return Err(CryptError::TooLarge(MAX_LEN as usize));
    }
    Ok(())
}

/// GCM-SIV encryption; returns (ciphertext, 16-byte tag).
pub fn gcm_siv_seal(
    kg: &dyn Block,
    factory: BlockFactory<'_>,
    enc_key_len: usize,
    nonce: &[u8],
    aad: &[u8],
    pt: &[u8],
) -> Result<(Vec<u8>, Vec<u8>)> {
    check_lens(aad, pt)?;
    let d = derive(kg, factory, enc_key_len, nonce)?;
    let t = tag(&d, nonce, aad, pt);
    let mut ct = pt.to_vec();
    keystream(&d, &t, &mut ct)?;
    Ok((ct, t.to_vec()))
}

/// GCM-SIV decryption; on a bad tag the decrypted buffer is wiped and only [`CryptError::Auth`] comes back.
pub fn gcm_siv_open(
    kg: &dyn Block,
    factory: BlockFactory<'_>,
    enc_key_len: usize,
    nonce: &[u8],
    aad: &[u8],
    ct: &[u8],
    tag_in: &[u8],
) -> Result<Vec<u8>> {
    check_lens(aad, ct)?;
    if tag_in.len() != 16 {
        return Err(CryptError::Param("a GCM-SIV tag is 16 bytes".into()));
    }
    let d = derive(kg, factory, enc_key_len, nonce)?;
    let mut pt = Zeroizing::new(ct.to_vec());
    keystream(&d, tag_in, &mut pt)?;
    if !tag_eq(&tag(&d, nonce, aad, &pt), tag_in) {
        return Err(CryptError::Auth);
    }
    Ok(std::mem::take(&mut *pt))
}
