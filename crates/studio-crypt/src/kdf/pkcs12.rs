//! The PKCS#12 password KDF (RFC 7292 appendix B.2), used by the PKCS#12 PBE schemes. Hand-written: the RustCrypto
//! `pkcs12` crate has only a pre-release that pulls in the CMS and X.509 stacks. Proven by `openssl kdf ...
//! PKCS12KDF` outputs and the `pkcs12` crate's published vectors (see `cost_tests`).

use zeroize::Zeroizing;

use super::{CANCEL_CHECK_EVERY, Limits, check_len, check_work, weights};
use crate::hash::{HashId, digest, output_len};
use crate::{CryptError, Result};

/// The key, IV or MAC-key purpose byte (RFC 7292 B.3).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pkcs12Purpose {
    Key = 1,
    Iv = 2,
    Mac = 3,
}

/// A password as PKCS#12 hashes it: UTF-8 re-encoded as big-endian UTF-16 with a two-byte NUL terminator
/// (`Param` when the bytes are not UTF-8).
pub fn pkcs12_password(password: &[u8]) -> Result<Zeroizing<Vec<u8>>> {
    let text = std::str::from_utf8(password)
        .map_err(|_| CryptError::Param("a PKCS#12 password must be UTF-8 text".into()))?;
    let mut out = Zeroizing::new(Vec::with_capacity(2 * text.len() + 2));
    for unit in text.encode_utf16().chain([0]) {
        out.extend_from_slice(&unit.to_be_bytes());
    }
    Ok(out)
}

/// RFC 7292 B.2 over `hash` (SHA-1 or SHA-2): `password_bmp` from [`pkcs12_password`], `iterations` ≥ 1.
/// Work: iterations × output blocks, weighted like one hash call each.
pub fn pkcs12_kdf(
    hash: HashId,
    password_bmp: &[u8],
    salt: &[u8],
    purpose: Pkcs12Purpose,
    iterations: u32,
    len: usize,
    limits: &Limits,
) -> Result<Zeroizing<Vec<u8>>> {
    let v = match hash {
        HashId::Sha1 | HashId::Sha224 | HashId::Sha256 => 64,
        HashId::Sha384 | HashId::Sha512 | HashId::Sha512_224 | HashId::Sha512_256 => 128,
        _ => {
            return Err(CryptError::Param(
                "the PKCS#12 KDF runs over SHA-1 or SHA-2".into(),
            ));
        }
    };
    if iterations == 0 {
        return Err(CryptError::Param(
            "the PKCS#12 KDF needs at least 1 iteration".into(),
        ));
    }
    check_len(len, limits)?;
    let u = output_len(hash);
    let blocks = len.div_ceil(u) as u64;
    check_work(
        blocks
            .checked_mul(u64::from(iterations))
            .and_then(|w| w.checked_mul(weights::hash_call(hash))),
        limits,
    )?;
    // Salt and password are each repeated to a whole number of v-byte blocks (an empty one stays empty).
    let fill = |src: &[u8]| -> Zeroizing<Vec<u8>> {
        Zeroizing::new(
            src.iter()
                .copied()
                .cycle()
                .take(src.len().div_ceil(v) * v)
                .collect(),
        )
    };
    let mut i = fill(salt);
    i.extend_from_slice(&fill(password_bmp));
    let d = vec![purpose as u8; v];
    let mut out = Zeroizing::new(Vec::with_capacity(len));
    let mut step = 0u32;
    while out.len() < len {
        let mut a = Zeroizing::new(digest(hash, &[&d, &i]));
        for _ in 1..iterations {
            step = step.wrapping_add(1);
            if step.is_multiple_of(CANCEL_CHECK_EVERY) {
                limits.check_cancel()?;
            }
            a = Zeroizing::new(digest(hash, &[&a]));
        }
        let take = u.min(len - out.len());
        out.extend_from_slice(a.get(..take).unwrap_or_default());
        if out.len() < len {
            // I_j = (I_j + B + 1) mod 2^(8v) for each v-byte block, B being A repeated to v bytes.
            let b: Zeroizing<Vec<u8>> = Zeroizing::new(a.iter().copied().cycle().take(v).collect());
            for block in i.chunks_exact_mut(v) {
                let mut carry = 1u16;
                for (x, y) in block.iter_mut().rev().zip(b.iter().rev()) {
                    let s = u16::from(*x) + u16::from(*y) + carry;
                    *x = s as u8;
                    carry = s >> 8;
                }
            }
        }
    }
    limits.check_cancel()?;
    Ok(out)
}
