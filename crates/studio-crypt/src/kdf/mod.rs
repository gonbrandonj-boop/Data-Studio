//! Key derivation: HKDF, PBKDF1, PBKDF2, OpenSSL's `EVP_BytesToKey`, the PKCS#12 KDF, scrypt, bcrypt, OpenSSH's
//! bcrypt_pbkdf and Argon2. Every costly KDF takes [`Limits`] and refuses (`Param`) a cost over them before
//! allocating or working, and stops with `Param("cancelled")` once the limits' cancel flag is set.

#[cfg(test)]
mod cost_tests;
mod password;
mod pkcs12;
#[cfg(test)]
mod tests;

use std::sync::atomic::{AtomicBool, Ordering};

use digest::{KeyInit, Mac};
use hkdf::SimpleHkdf;
use hmac::SimpleHmac;
use zeroize::Zeroizing;

use crate::hash::{HashId, no_crc, output_len, with_digest};
use crate::{CryptError, Result};

pub use password::{Argon2Params, Argon2Type, Argon2Version, argon2, bcrypt, bcrypt_pbkdf, scrypt};
pub use pkcs12::{Pkcs12Purpose, pkcs12_kdf, pkcs12_password};

/// Caps on the cost of a derivation, checked before any work, and an optional cancel flag.
///
/// `max_memory_bytes` bounds working memory and the output. `max_iterations` bounds the work in weighted units of
/// about 90 ns each (one PBKDF2-HMAC-SHA-256 round): each KDF counts its own unit times a weight measured in a release
/// build (see [`weights`]), so [`Limits::DEFAULT`] lets every KDF run for about 1 to 1.7 s at most.
///
/// `cancel`: when set to `true` (by another thread), a running derivation stops with `Param("cancelled")`. KDFs
/// whose loop is ours (PBKDF1, PBKDF2, `EVP_BytesToKey`, the PKCS#12 KDF, bcrypt) look at it every
/// [`CANCEL_CHECK_EVERY`] steps; those that run inside a crate (scrypt, bcrypt_pbkdf, Argon2) look before and after,
/// their cost being capped.
#[derive(Debug, Clone, Copy)]
pub struct Limits<'a> {
    pub max_memory_bytes: u64,
    pub max_iterations: u64,
    pub cancel: Option<&'a AtomicBool>,
}

impl<'a> Limits<'a> {
    /// 256 MiB and 15 000 000 weighted units (about 1.3 s), no cancel flag.
    pub const DEFAULT: Self = Self {
        max_memory_bytes: 256 << 20,
        max_iterations: 15_000_000,
        cancel: None,
    };

    /// These limits, stopped when `flag` becomes `true`.
    pub fn with_cancel(self, flag: &'a AtomicBool) -> Self {
        Self {
            cancel: Some(flag),
            ..self
        }
    }

    pub(crate) fn check_cancel(&self) -> Result<()> {
        match self.cancel {
            Some(c) if c.load(Ordering::Relaxed) => Err(CryptError::Param("cancelled".into())),
            _ => Ok(()),
        }
    }
}

impl Default for Limits<'_> {
    fn default() -> Self {
        Self::DEFAULT
    }
}

/// Hash-loop steps between two looks at the cancel flag (at most about 2 ms of work; bcrypt, whose step is about
/// 41 µs, looks every 64 steps instead).
pub const CANCEL_CHECK_EVERY: u32 = 4096;

/// Work weights: how many ~90 ns units one step of each KDF costs. Measured with a release build on the development
/// machine (x86-64, 2026-12; `examples/kdf_cost` style timing of each KDF at a large cost):
///
/// | step | measured | weight |
/// |---|---|---|
/// | PBKDF2 round: HMAC-SHA-1 / SHA-256 / MD5 | 93 / 87 / 257 ns | 1 / 1 / 3 |
/// | PBKDF2 round: SHA-512 family / BLAKE2b / BLAKE2s / SHA-3, Keccak | 392 / 440 / 332 / 550 ns | 5 / 5 / 4 / 7 |
/// | one hash (PBKDF1, `EVP_BytesToKey`, PKCS#12 KDF): MD5 / SHA-1 / SHA-256 / SHA-512 / SHA3-512 | 129 / 67 / 60 / 164 / 240 ns | 2 / 1 / 1 / 3 / 4 |
/// | scrypt, per N·r·p (Salsa20/8 BlockMix share) | 155 ns | 2 |
/// | bcrypt, per 2^cost step (two Blowfish key expansions) | 41.2 µs | 450 |
/// | bcrypt_pbkdf, per round × 32-byte block | 2.66 ms | 29 600 |
/// | Argon2, per KiB block × pass | 386 ns | 5 |
///
/// With the default 15 000 000 units the largest accepted cost then runs in 0.95 to 1.65 s for every KDF, measured
/// at each maximum by the ignored test `kdf::cost_tests::kdf_max_cost` in a release build (PBKDF2-SHA-256 15 M
/// rounds 1.65 s, bcrypt cost 15 1.61 s, bcrypt_pbkdf 506 round-blocks 1.60 s, scrypt N·r·p = 7.5 M 1.22 s,
/// Argon2 2.9 M KiB-passes 1.52 s, `EVP_BytesToKey`-MD5 7.5 M 0.95 s).
pub mod weights {
    use crate::hash::HashId;

    pub const SCRYPT: u64 = 2;
    pub const BCRYPT: u64 = 450;
    pub const BCRYPT_PBKDF: u64 = 29_600;
    pub const ARGON2: u64 = 5;

    /// One PBKDF2 round (an HMAC: two hash calls on short input).
    pub fn hmac_round(h: HashId) -> u64 {
        match h {
            HashId::Sha1 | HashId::Sha224 | HashId::Sha256 | HashId::Crc32 => 1,
            HashId::Md5 => 3,
            HashId::Blake2s256 => 4,
            HashId::Sha384
            | HashId::Sha512
            | HashId::Sha512_224
            | HashId::Sha512_256
            | HashId::Blake2b512 => 5,
            HashId::Sha3_224
            | HashId::Sha3_256
            | HashId::Sha3_384
            | HashId::Sha3_512
            | HashId::Keccak256 => 7,
        }
    }

    /// One hash call on short input (PBKDF1, `EVP_BytesToKey`).
    pub fn hash_call(h: HashId) -> u64 {
        hmac_round(h).div_ceil(2)
    }
}

pub(crate) fn check_memory(bytes: Option<u64>, limits: &Limits) -> Result<()> {
    match bytes {
        Some(b) if b <= limits.max_memory_bytes => Ok(()),
        _ => Err(CryptError::Param(format!(
            "the derivation needs more than {} bytes of memory",
            limits.max_memory_bytes
        ))),
    }
}

pub(crate) fn check_work(work: Option<u64>, limits: &Limits) -> Result<()> {
    match work {
        Some(w) if w <= limits.max_iterations => Ok(()),
        _ => Err(CryptError::Param(format!(
            "the derivation costs more than {} iterations",
            limits.max_iterations
        ))),
    }
}

pub(crate) fn check_len(len: usize, limits: &Limits) -> Result<()> {
    if len == 0 {
        return Err(CryptError::Param("the derived length is 0".into()));
    }
    check_memory(u64::try_from(len).ok(), limits)
}

/// HKDF (RFC 5869) with HMAC over `hash`; `len` is 1..=255 × the digest length.
pub fn hkdf(
    hash: HashId,
    ikm: &[u8],
    salt: Option<&[u8]>,
    info: &[u8],
    len: usize,
) -> Result<Zeroizing<Vec<u8>>> {
    if len == 0 || len > 255 * output_len(hash) {
        return Err(CryptError::Param(format!(
            "HKDF gives 1..={} bytes with this hash",
            255 * output_len(hash)
        )));
    }
    let mut out = Zeroizing::new(vec![0u8; len]);
    with_digest!(hash, D => {
        SimpleHkdf::<D>::new(salt, ikm)
            .expand(info, &mut out)
            .map_err(|_| CryptError::Param("HKDF output length".into()))?;
    }, crc32 => return Err(no_crc("HKDF")));
    Ok(out)
}

/// PBKDF1 (RFC 8018 section 5.1): `T1 = H(P || S)`, `Ti = H(Ti-1)`, `rounds` times; `hash` is MD5 or SHA-1 and
/// `len` at most its digest length. Hand-written (no vetted crate), proven by the vectors in the tests.
pub fn pbkdf1(
    hash: HashId,
    pass: &[u8],
    salt: &[u8],
    rounds: u32,
    len: usize,
    limits: &Limits,
) -> Result<Zeroizing<Vec<u8>>> {
    if !matches!(hash, HashId::Md5 | HashId::Sha1) {
        return Err(CryptError::Param(
            "PBKDF1 is defined over MD5 or SHA-1".into(),
        ));
    }
    if rounds == 0 || len == 0 || len > output_len(hash) {
        return Err(CryptError::Param(format!(
            "PBKDF1 needs rounds ≥ 1 and a length 1..={}",
            output_len(hash)
        )));
    }
    check_work(
        u64::from(rounds).checked_mul(weights::hash_call(hash)),
        limits,
    )?;
    limits.check_cancel()?;
    let mut t = Zeroizing::new(crate::hash::digest(hash, &[pass, salt]));
    for i in 1..rounds {
        if i % CANCEL_CHECK_EVERY == 0 {
            limits.check_cancel()?;
        }
        t = Zeroizing::new(crate::hash::digest(hash, &[&t]));
    }
    t.truncate(len);
    Ok(t)
}

/// PBKDF2 (RFC 8018 section 5.2) with HMAC over `hash`.
pub fn pbkdf2(
    hash: HashId,
    pass: &[u8],
    salt: &[u8],
    rounds: u32,
    len: usize,
    limits: &Limits,
) -> Result<Zeroizing<Vec<u8>>> {
    if rounds == 0 {
        return Err(CryptError::Param("PBKDF2 needs at least 1 round".into()));
    }
    if hash == HashId::Crc32 {
        return Err(no_crc("PBKDF2"));
    }
    check_len(len, limits)?;
    let blocks = len.div_ceil(output_len(hash)) as u64;
    check_work(
        blocks
            .checked_mul(u64::from(rounds))
            .and_then(|v| v.checked_mul(weights::hmac_round(hash))),
        limits,
    )?;
    let mut out = Zeroizing::new(vec![0u8; len]);
    with_digest!(hash, D => {
        pbkdf2_cancellable::<SimpleHmac<D>>(pass, salt, rounds, &mut out, limits)?;
    }, crc32 => return Err(no_crc("PBKDF2")));
    Ok(out)
}

/// RFC 8018 section 5.2, `F(P, S, c, i) = U_1 ^ ... ^ U_c`, written out (the `pbkdf2` crate cannot be interrupted)
/// so the cancel flag is seen every [`CANCEL_CHECK_EVERY`] rounds. Differential-tested against the `pbkdf2` crate.
fn pbkdf2_cancellable<M: Mac + KeyInit + Clone>(
    pass: &[u8],
    salt: &[u8],
    rounds: u32,
    out: &mut [u8],
    limits: &Limits,
) -> Result<()> {
    limits.check_cancel()?;
    let prf =
        <M as KeyInit>::new_from_slice(pass).map_err(|_| CryptError::Param("PBKDF2 key".into()))?;
    let h_len = <M as digest::OutputSizeUser>::output_size();
    let mut u = Zeroizing::new([0u8; 64]);
    let mut t = Zeroizing::new([0u8; 64]);
    for (i, chunk) in out.chunks_mut(h_len).enumerate() {
        let index =
            u32::try_from(i + 1).map_err(|_| CryptError::Param("PBKDF2 output too long".into()))?;
        let mut m = prf.clone();
        m.update(salt);
        m.update(&index.to_be_bytes());
        let (u, t) = (
            u.get_mut(..h_len).unwrap_or_default(),
            t.get_mut(..h_len).unwrap_or_default(),
        );
        u.copy_from_slice(&m.finalize().into_bytes());
        t.copy_from_slice(u);
        for r in 1..rounds {
            if r % CANCEL_CHECK_EVERY == 0 {
                limits.check_cancel()?;
            }
            let mut m = prf.clone();
            m.update(u);
            u.copy_from_slice(&m.finalize().into_bytes());
            t.iter_mut().zip(u.iter()).for_each(|(t, u)| *t ^= u);
        }
        chunk.iter_mut().zip(t.iter()).for_each(|(c, t)| *c = *t);
    }
    Ok(())
}

/// A derived key and IV.
pub type KeyAndIv = (Zeroizing<Vec<u8>>, Zeroizing<Vec<u8>>);

/// OpenSSL's `EVP_BytesToKey`: `D_i = H^count(D_{i-1} || pass || salt)`, concatenated until `key_len + iv_len`
/// bytes, split into key and IV. Hand-written; cross-checked with `openssl enc -P` (count 1) and Python hashlib.
pub fn evp_bytes_to_key(
    hash: HashId,
    pass: &[u8],
    salt: Option<[u8; 8]>,
    count: u32,
    key_len: usize,
    iv_len: usize,
    limits: &Limits,
) -> Result<KeyAndIv> {
    if hash == HashId::Crc32 {
        return Err(no_crc("EVP_BytesToKey"));
    }
    if count == 0 {
        return Err(CryptError::Param(
            "EVP_BytesToKey needs a count of at least 1".into(),
        ));
    }
    let total = key_len
        .checked_add(iv_len)
        .ok_or_else(|| CryptError::Param("key and IV lengths overflow".into()))?;
    check_len(total, limits)?;
    let blocks = total.div_ceil(output_len(hash)) as u64;
    check_work(
        blocks
            .checked_mul(u64::from(count))
            .and_then(|v| v.checked_mul(weights::hash_call(hash))),
        limits,
    )?;
    limits.check_cancel()?;
    let salt = salt.as_ref().map_or(&[][..], |s| &s[..]);
    let mut out = Zeroizing::new(Vec::with_capacity(total + output_len(hash)));
    let mut prev = Zeroizing::new(Vec::new());
    while out.len() < total {
        let mut d = Zeroizing::new(crate::hash::digest(hash, &[&prev, pass, salt]));
        for i in 1..count {
            if i % CANCEL_CHECK_EVERY == 0 {
                limits.check_cancel()?;
            }
            d = Zeroizing::new(crate::hash::digest(hash, &[&d]));
        }
        out.extend_from_slice(&d);
        prev = d;
    }
    out.truncate(total);
    let iv = Zeroizing::new(out.split_off(key_len));
    Ok((out, iv))
}
