//! Memory- or time-hard password KDFs: scrypt, bcrypt, bcrypt_pbkdf (OpenSSH) and Argon2.

use serde::{Deserialize, Serialize};
use zeroize::Zeroizing;

use super::{Limits, check_len, check_memory, check_work, weights};
use crate::{CryptError, Result};

/// scrypt (RFC 7914) with cost `n` (a power of two ≥ 2), block size `r` and parallelism `p`.
/// Memory counted: 128·r·(N + p + 2) bytes; work N·r·p × [`weights::SCRYPT`].
pub fn scrypt(
    pass: &[u8],
    salt: &[u8],
    n: u64,
    r: u32,
    p: u32,
    len: usize,
    limits: &Limits,
) -> Result<Zeroizing<Vec<u8>>> {
    if n < 2 || !n.is_power_of_two() || r == 0 || p == 0 {
        return Err(CryptError::Param(
            "scrypt needs N a power of two ≥ 2, r ≥ 1 and p ≥ 1".into(),
        ));
    }
    check_len(len, limits)?;
    let memory = n
        .checked_add(u64::from(p))
        .and_then(|v| v.checked_add(2))
        .and_then(|v| v.checked_mul(128))
        .and_then(|v| v.checked_mul(u64::from(r)));
    check_memory(memory, limits)?;
    check_work(
        n.checked_mul(u64::from(r))
            .and_then(|v| v.checked_mul(u64::from(p)))
            .and_then(|v| v.checked_mul(weights::SCRYPT)),
        limits,
    )?;
    limits.check_cancel()?;
    let params = scrypt::Params::new(n.trailing_zeros() as u8, r, p)
        .map_err(|_| CryptError::Param("scrypt parameters out of range".into()))?;
    let mut out = Zeroizing::new(vec![0u8; len]);
    scrypt::scrypt(pass, salt, &params, &mut out)
        .map_err(|_| CryptError::Param("scrypt output length".into()))?;
    limits.check_cancel()?;
    Ok(out)
}

/// The raw 23-byte bcrypt hash (the bytes a `$2b$` string encodes after its salt), cost 4..=31.
///
/// The Blowfish key is the password, a NUL byte, truncated to 72 bytes (`$2b$` rules; for passwords under 72 bytes
/// `$2a$`/`$2y$` agree). EksBlowfish from the `blowfish` crate's bcrypt primitives (Provos and Mazières, 1999).
pub fn bcrypt(
    password: &[u8],
    cost: u32,
    salt: &[u8; 16],
    limits: &Limits,
) -> Result<Zeroizing<Vec<u8>>> {
    if !(4..=31).contains(&cost) {
        return Err(CryptError::Param("bcrypt cost is 4..=31".into()));
    }
    check_work((1u64 << cost).checked_mul(weights::BCRYPT), limits)?;
    limits.check_cancel()?;
    let mut key = Zeroizing::new(Vec::with_capacity(73));
    key.extend_from_slice(password.get(..72).unwrap_or(password));
    if key.len() < 72 {
        key.push(0);
    }
    let mut state = blowfish::Blowfish::bc_init_state();
    state.salted_expand_key(salt, &key);
    for i in 0..1u64 << cost {
        // A step is about 41 µs, so the flag is seen every 64 steps (under 3 ms).
        if i % 64 == 0 {
            limits.check_cancel()?;
        }
        state.bc_expand_key(&key);
        state.bc_expand_key(salt);
    }
    // "OrpheanBeholderScryDoubt" as six big-endian words, encrypted 64 times.
    let mut text = [
        0x4f72_7068u32,
        0x6561_6e42,
        0x6568_6f6c,
        0x6465_7253,
        0x6372_7944,
        0x6f75_6274,
    ];
    let mut out = Zeroizing::new(Vec::with_capacity(24));
    for pair in text.as_chunks_mut::<2>().0 {
        let mut lr = *pair;
        for _ in 0..64 {
            lr = state.bc_encrypt(lr);
        }
        out.extend_from_slice(&lr[0].to_be_bytes());
        out.extend_from_slice(&lr[1].to_be_bytes());
        pair.fill(0);
    }
    out.truncate(23);
    Ok(out)
}

/// OpenSSH's bcrypt_pbkdf (the `bcrypt-pbkdf` crate): non-empty password and salt, rounds ≥ 1, 1..=1024 bytes.
pub fn bcrypt_pbkdf(
    pass: &[u8],
    salt: &[u8],
    rounds: u32,
    len: usize,
    limits: &Limits,
) -> Result<Zeroizing<Vec<u8>>> {
    if pass.is_empty() || salt.is_empty() || rounds == 0 || len == 0 || len > 1024 {
        return Err(CryptError::Param(
            "bcrypt_pbkdf needs a non-empty password and salt, rounds ≥ 1 and 1..=1024 bytes"
                .into(),
        ));
    }
    // Each round of each 32-byte block runs a cost-6 bcrypt hash (128 Blowfish key expansions).
    check_work(
        (len.div_ceil(32) as u64)
            .checked_mul(u64::from(rounds))
            .and_then(|v| v.checked_mul(weights::BCRYPT_PBKDF)),
        limits,
    )?;
    limits.check_cancel()?;
    let mut out = Zeroizing::new(vec![0u8; len]);
    bcrypt_pbkdf::bcrypt_pbkdf(pass, salt, rounds, &mut out)
        .map_err(|_| CryptError::Param("bcrypt_pbkdf parameters".into()))?;
    limits.check_cancel()?;
    Ok(out)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Argon2Type {
    Argon2d,
    Argon2i,
    Argon2id,
}

/// Serialized as `"v0x10"` and `"v0x13"`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Argon2Version {
    V0x10,
    V0x13,
}

/// Argon2 cost parameters (RFC 9106): memory in KiB (≥ 8 × parallelism), passes ≥ 1, lanes 1..=2^24-1.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Argon2Params {
    pub variant: Argon2Type,
    pub version: Argon2Version,
    pub memory_kib: u32,
    pub iterations: u32,
    pub parallelism: u32,
}

/// Argon2 (the `argon2` crate). Salt ≥ 8 bytes, associated data ≤ 32 bytes (the crate's limit), output ≥ 4 bytes.
pub fn argon2(
    params: &Argon2Params,
    pass: &[u8],
    salt: &[u8],
    secret: Option<&[u8]>,
    ad: Option<&[u8]>,
    len: usize,
    limits: &Limits,
) -> Result<Zeroizing<Vec<u8>>> {
    check_len(len, limits)?;
    check_memory(u64::from(params.memory_kib).checked_mul(1024), limits)?;
    check_work(
        u64::from(params.memory_kib)
            .checked_mul(u64::from(params.iterations))
            .and_then(|v| v.checked_mul(weights::ARGON2)),
        limits,
    )?;
    limits.check_cancel()?;
    let bad = |e: argon2::Error| CryptError::Param(format!("Argon2: {e}"));
    let mut builder = argon2::ParamsBuilder::new();
    builder
        .m_cost(params.memory_kib)
        .t_cost(params.iterations)
        .p_cost(params.parallelism)
        .output_len(len);
    if let Some(ad) = ad {
        builder.data(argon2::AssociatedData::new(ad).map_err(bad)?);
    }
    let crate_params = builder.build().map_err(bad)?;
    let algorithm = match params.variant {
        Argon2Type::Argon2d => argon2::Algorithm::Argon2d,
        Argon2Type::Argon2i => argon2::Algorithm::Argon2i,
        Argon2Type::Argon2id => argon2::Algorithm::Argon2id,
    };
    let version = match params.version {
        Argon2Version::V0x10 => argon2::Version::V0x10,
        Argon2Version::V0x13 => argon2::Version::V0x13,
    };
    let hasher = match secret {
        Some(s) => {
            argon2::Argon2::new_with_secret(s, algorithm, version, crate_params).map_err(bad)?
        }
        None => argon2::Argon2::new(algorithm, version, crate_params),
    };
    let mut out = Zeroizing::new(vec![0u8; len]);
    hasher
        .hash_password_into(pass, salt, &mut out)
        .map_err(bad)?;
    limits.check_cancel()?;
    Ok(out)
}
