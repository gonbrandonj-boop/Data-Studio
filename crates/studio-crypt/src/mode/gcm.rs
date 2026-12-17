//! GCM (NIST SP 800-38D) over a 128-bit block cipher, GHASH from the `ghash` crate. Any nonce length of at least one
//! byte (96-bit nonces take the fast path, others go through GHASH), tags of 4..=16 bytes.

use ghash::GHash;
use ghash::universal_hash::UniversalHash;
use zeroize::Zeroizing;

use super::{Counter, block16, ctr_apply, tag_eq, xor_into};
use crate::block::Block;
use crate::error::{CryptError, Result};

/// The 32-bit counter in the last four bytes of the counter block (SP 800-38D §6.5 inc32).
const GCM_CTR: Counter = Counter {
    offset: 12,
    width: 4,
    big_endian: true,
};
/// Plaintext limit: 2^32 - 2 blocks (SP 800-38D §5.2.1.1).
const MAX_PT: u64 = ((1 << 32) - 2) * 16;

fn ghash_key(b: &dyn Block) -> Zeroizing<[u8; 16]> {
    let mut h = Zeroizing::new([0u8; 16]);
    b.encrypt_block(h.as_mut_slice());
    h
}

fn lengths(a: usize, c: usize) -> [u8; 16] {
    let mut l = [0u8; 16];
    l[..8].copy_from_slice(&((a as u64).wrapping_mul(8)).to_be_bytes());
    l[8..].copy_from_slice(&((c as u64).wrapping_mul(8)).to_be_bytes());
    l
}

/// J0 (SP 800-38D §7.1 step 2) and the hash key.
fn setup(
    b: &dyn Block,
    nonce: &[u8],
    tag_len: usize,
    data_len: usize,
) -> Result<(GHash, [u8; 16])> {
    block16(b, "GCM")?;
    if nonce.is_empty() {
        return Err(CryptError::Param("a GCM nonce is at least one byte".into()));
    }
    if !(4..=16).contains(&tag_len) {
        return Err(CryptError::Param("a GCM tag is 4..=16 bytes".into()));
    }
    if data_len as u64 > MAX_PT {
        return Err(CryptError::TooLarge(MAX_PT as usize));
    }
    let h = ghash_key(b);
    let gh = GHash::new(&(*h).into());
    let mut j0 = [0u8; 16];
    if nonce.len() == 12 {
        j0[..12].copy_from_slice(nonce);
        j0[15] = 1;
    } else {
        let mut g = gh.clone();
        g.update_padded(nonce);
        g.update_padded(&lengths(0, nonce.len()));
        j0 = g.finalize().into();
    }
    Ok((gh, j0))
}

fn tag(
    b: &dyn Block,
    mut gh: GHash,
    j0: &[u8; 16],
    aad: &[u8],
    ct: &[u8],
    tag_len: usize,
) -> Vec<u8> {
    gh.update_padded(aad);
    gh.update_padded(ct);
    gh.update_padded(&lengths(aad.len(), ct.len()));
    let s: [u8; 16] = gh.finalize().into();
    let mut t = *j0;
    b.encrypt_block(&mut t);
    xor_into(&mut t, &s);
    t.get(..tag_len).unwrap_or_default().to_vec()
}

/// GCM encryption; returns (ciphertext, tag of `tag_len` bytes).
pub fn gcm_seal(
    b: &dyn Block,
    nonce: &[u8],
    aad: &[u8],
    pt: &[u8],
    tag_len: usize,
) -> Result<(Vec<u8>, Vec<u8>)> {
    let (gh, j0) = setup(b, nonce, tag_len, pt.len())?;
    let mut ct = pt.to_vec();
    ctr_apply(b, &j0, GCM_CTR, 16, &mut ct)?;
    let t = tag(b, gh, &j0, aad, &ct, tag_len);
    Ok((ct, t))
}

/// GCM decryption; the tag (4..=16 bytes) is checked before any decryption. A prefix of a valid tag is a valid
/// shorter tag, so `tag_in` must be exactly `tag_len` bytes, the length the format fixes (`Data` otherwise).
pub fn gcm_open(
    b: &dyn Block,
    nonce: &[u8],
    aad: &[u8],
    ct: &[u8],
    tag_in: &[u8],
    tag_len: usize,
) -> Result<Vec<u8>> {
    super::expect_tag(tag_in, tag_len)?;
    let (gh, j0) = setup(b, nonce, tag_in.len(), ct.len())?;
    if !tag_eq(&tag(b, gh, &j0, aad, ct, tag_in.len()), tag_in) {
        return Err(CryptError::Auth);
    }
    let mut pt = ct.to_vec();
    ctr_apply(b, &j0, GCM_CTR, 16, &mut pt)?;
    Ok(pt)
}
