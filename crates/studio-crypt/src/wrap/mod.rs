//! Key unwrapping (and wrapping): AES Key Wrap (RFC 3394) and AES Key Wrap with Padding (RFC 5649) over the
//! `aes-kw` crate, and RSA OAEP / PKCS#1 v1.5 encryption over the `rsa` crate.
//!
//! RSA note: the `rsa` crate carries RUSTSEC-2023-0071 (Marvin attack, a timing side channel in decryption). It is
//! acceptable here: unwrapping runs offline, locally, with the user's own key, and nothing remote can time it.
//! PKCS#1 v1.5 decryption in `rsa` 0.10 uses implicit rejection: a wrong key or bad padding yields deterministic
//! garbage instead of an error, so the caller must check the unwrapped key (its length, a MAC, a decrypt check).

mod legacy;
#[cfg(test)]
mod legacy_tests;
#[cfg(test)]
mod tests;

use std::fmt;

use aes_kw::{KeyInit, KwAes128, KwAes192, KwAes256, KwpAes128, KwpAes192, KwpAes256};
use rsa::pkcs1::DecodeRsaPrivateKey;
use rsa::pkcs8::pkcs5::{self, EncryptionScheme, pbes2};
use rsa::pkcs8::{DecodePrivateKey, EncryptedPrivateKeyInfoRef, Error as Pkcs8Error};
use rsa::traits::PublicKeyParts;
use rsa::{Oaep, Pkcs1v15Encrypt, PrivateKey};
use serde::{Deserialize, Serialize};
use sha1::Sha1;
use sha2::{Sha256, Sha512};
use zeroize::Zeroizing;

use crate::hash::HashId;
use crate::kdf::{Limits, check_memory, check_work, weights};
use crate::keytext::{KeyForm, read};
use crate::{CryptError, Result};

/// The largest key a key-wrap call accepts (and so the largest wrapped input, plus 8 bytes): 64 KiB.
pub const MAX_WRAPPED_KEY: usize = 64 * 1024;

macro_rules! with_kek {
    ($kek:expr, $k128:ty, $k192:ty, $k256:ty, |$w:ident| $body:expr) => {{
        let bad = || {
            CryptError::Param(format!(
                "an AES key-encryption key is 16, 24 or 32 bytes, not {}",
                $kek.len()
            ))
        };
        match $kek.len() {
            16 => {
                let $w = <$k128>::new_from_slice($kek).map_err(|_| bad())?;
                $body
            }
            24 => {
                let $w = <$k192>::new_from_slice($kek).map_err(|_| bad())?;
                $body
            }
            32 => {
                let $w = <$k256>::new_from_slice($kek).map_err(|_| bad())?;
                $body
            }
            _ => return Err(bad()),
        }
    }};
}

fn kw_error(e: aes_kw::Error) -> CryptError {
    match e {
        aes_kw::Error::IntegrityCheckFailed => CryptError::Auth,
        _ => CryptError::Data("the wrapped key has a wrong length".into()),
    }
}

/// AES Key Unwrap (RFC 3394); `Auth` if the integrity check fails (wrong KEK or corrupt data).
pub fn aes_kw_unwrap(kek: &[u8], wrapped: &[u8]) -> Result<Zeroizing<Vec<u8>>> {
    if wrapped.len() < 24 || !wrapped.len().is_multiple_of(8) || wrapped.len() > MAX_WRAPPED_KEY + 8
    {
        return Err(CryptError::Data(
            "an AES-KW wrapped key is 24 bytes or more, a multiple of 8".into(),
        ));
    }
    let mut out = Zeroizing::new(vec![0u8; wrapped.len() - 8]);
    with_kek!(kek, KwAes128, KwAes192, KwAes256, |w| w
        .unwrap_key(wrapped, &mut out)
        .map_err(kw_error)?);
    Ok(out)
}

/// AES Key Unwrap with Padding (RFC 5649); `Auth` if the integrity check or the padding check fails.
pub fn aes_kwp_unwrap(kek: &[u8], wrapped: &[u8]) -> Result<Zeroizing<Vec<u8>>> {
    if wrapped.len() < 16
        || !wrapped.len().is_multiple_of(8)
        || wrapped.len() > MAX_WRAPPED_KEY + 16
    {
        return Err(CryptError::Data(
            "an AES-KWP wrapped key is 16 bytes or more, a multiple of 8".into(),
        ));
    }
    let mut out = Zeroizing::new(vec![0u8; wrapped.len() - 8]);
    let len = with_kek!(kek, KwpAes128, KwpAes192, KwpAes256, |w| w
        .unwrap_key(wrapped, &mut out)
        .map_err(kw_error)?
        .len());
    out.truncate(len);
    Ok(out)
}

/// RSA encryption padding for a wrapped key. OAEP hashes the label and runs MGF1 with the named hash
/// (`oaepSha256Mgf1Sha1` is Java's and .NET's common "OAEP with SHA-256" whose MGF1 stays SHA-1).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum RsaPadding {
    OaepSha1,
    OaepSha256,
    OaepSha256Mgf1Sha1,
    /// OAEP with SHA-512, its MGF1 SHA-512 too.
    OaepSha512,
    Pkcs1v15,
}

/// An RSA private key: PKCS#1 or PKCS#8, PEM or DER, unencrypted; PKCS#8 encrypted with PBES2, PBES1 or a PKCS#12
/// PBE scheme; or a traditional OpenSSL encrypted PEM. `Debug` shows only its size; the key is
/// zeroized on drop by the `rsa` crate.
pub struct RsaKey(PrivateKey);

impl fmt::Debug for RsaKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "RsaKey({} bits)", self.bits())
    }
}

impl RsaKey {
    /// Reads DER: PKCS#8 `PrivateKeyInfo` or PKCS#1 `RSAPrivateKey`.
    pub fn from_der(der: &[u8]) -> Result<Self> {
        PrivateKey::from_pkcs8_der(der)
            .or_else(|_| PrivateKey::from_pkcs1_der(der))
            .map(Self)
            .map_err(|_| {
                CryptError::Data("not an unencrypted RSA private key (PKCS#1 or PKCS#8 DER)".into())
            })
    }

    /// Reads a PEM block ("PRIVATE KEY" or "RSA PRIVATE KEY"; the label is not checked) up to 64 KiB.
    pub fn from_pem(pem: &[u8]) -> Result<Self> {
        Self::from_der(&read(&KeyForm::Pem, pem, MAX_WRAPPED_KEY)?)
    }

    /// Reads a password-protected PKCS#8 `EncryptedPrivateKeyInfo` (DER):
    /// - PBES2 (RFC 8018) with PBKDF2 (HMAC-SHA-1/224/256/384/512) or scrypt (RFC 7914), and AES-128/192/256-CBC,
    ///   DES-EDE3-CBC or DES-CBC, via the `pkcs5` crate;
    /// - PBES1: pbeWithMD5AndDES-CBC, pbeWithSHA1AndDES-CBC, pbeWithMD5AndRC2-CBC, pbeWithSHA1AndRC2-CBC;
    /// - the PKCS#12 PBE schemes: pbeWithSHAAnd128BitRC4 / 40BitRC4 / 3-KeyTripleDES-CBC / 2-KeyTripleDES-CBC /
    ///   128BitRC2-CBC / 40BitRC2-CBC (the password must then be UTF-8).
    ///
    /// The KDF cost is checked against [`Limits::DEFAULT`] before any work (see [`crate::kdf::weights`]). A wrong
    /// password is `Auth` (the CBC padding or the decrypted structure fails to check; RC4 has no padding, so only the
    /// structure check catches it).
    pub fn from_der_encrypted(der: &[u8], password: &[u8]) -> Result<Self> {
        let limits = Limits::DEFAULT;
        let plain = match EncryptedPrivateKeyInfoRef::try_from(der) {
            Ok(info) => match &info.encryption_algorithm {
                EncryptionScheme::Pbes1(alg) => {
                    legacy::pbes1(alg, info.encrypted_data.as_bytes(), password, &limits)?
                }
                scheme => {
                    check_pbes_cost(scheme, &limits)?;
                    let doc = info.decrypt(password).map_err(|e| match e {
                        Pkcs8Error::EncryptedPrivateKey(pkcs5::Error::DecryptFailed) => {
                            CryptError::Auth
                        }
                        Pkcs8Error::EncryptedPrivateKey(_) => CryptError::Param(
                            "the key's encryption algorithm or its parameters are not supported"
                                .into(),
                        ),
                        // The padding checked but the plaintext is not DER: a wrong password (about 1 in 256).
                        _ => CryptError::Auth,
                    })?;
                    Zeroizing::new(doc.as_bytes().to_vec())
                }
            },
            Err(_) => legacy::pkcs12_pbe(der, password, &limits)?.ok_or_else(|| {
                CryptError::Data("not a PKCS#8 encrypted private key (DER)".into())
            })?,
        };
        PrivateKey::from_pkcs8_der(&plain)
            .map(Self)
            .map_err(|_| CryptError::Auth)
    }

    /// Reads an encrypted PEM up to 64 KiB: a traditional OpenSSL block ("Proc-Type: 4,ENCRYPTED", "DEK-Info:
    /// DES-CBC | DES-EDE3-CBC | AES-128/192/256-CBC,<iv>", key from `EVP_BytesToKey` MD5 with one round), or an
    /// "ENCRYPTED PRIVATE KEY" block (the label is not checked; see [`RsaKey::from_der_encrypted`]).
    pub fn from_pem_encrypted(pem: &[u8], password: &[u8]) -> Result<Self> {
        if pem.len() > MAX_WRAPPED_KEY {
            return Err(CryptError::TooLarge(MAX_WRAPPED_KEY));
        }
        if let Some(der) = legacy::traditional_pem(pem, password, &Limits::DEFAULT)? {
            return PrivateKey::from_pkcs1_der(&der)
                .or_else(|_| PrivateKey::from_pkcs8_der(&der))
                .map(Self)
                .map_err(|_| CryptError::Auth);
        }
        Self::from_der_encrypted(&read(&KeyForm::Pem, pem, MAX_WRAPPED_KEY)?, password)
    }

    /// The modulus size in bits.
    pub fn bits(&self) -> usize {
        self.0.size() * 8
    }
}

/// Decrypts an RSA-wrapped key. `label` is for OAEP only (`Param` with PKCS#1 v1.5). OAEP failures are `Auth`.
pub fn rsa_unwrap(
    key: &RsaKey,
    padding: RsaPadding,
    label: Option<&[u8]>,
    wrapped: &[u8],
) -> Result<Zeroizing<Vec<u8>>> {
    if wrapped.len() != key.0.size() {
        return Err(CryptError::Data(format!(
            "an RSA-{} wrapped key is {} bytes",
            key.bits(),
            key.0.size()
        )));
    }
    let out = match padding {
        RsaPadding::OaepSha1 => key.0.decrypt(oaep::<Sha1, Sha1>(label), wrapped),
        RsaPadding::OaepSha256 => key.0.decrypt(oaep::<Sha256, Sha256>(label), wrapped),
        RsaPadding::OaepSha256Mgf1Sha1 => key.0.decrypt(oaep::<Sha256, Sha1>(label), wrapped),
        RsaPadding::OaepSha512 => key.0.decrypt(oaep::<Sha512, Sha512>(label), wrapped),
        RsaPadding::Pkcs1v15 => {
            no_label(label)?;
            key.0.decrypt(Pkcs1v15Encrypt, wrapped)
        }
    };
    out.map(Zeroizing::new).map_err(|_| CryptError::Auth)
}

/// Refuses a PBES2 KDF costlier than `limits` (and any scheme but PBES2) before deriving.
fn check_pbes_cost(scheme: &EncryptionScheme, limits: &Limits) -> Result<()> {
    let EncryptionScheme::Pbes2(params) = scheme else {
        return Err(CryptError::Param(
            "PBES1 is decrypted by `legacy`, not here".into(),
        ));
    };
    match &params.kdf {
        pbes2::Kdf::Pbkdf2(p) => {
            // Up to 2 output blocks (AES-256 key from SHA-1/224) of HMAC rounds at the PRF's weight.
            let w = match p.prf {
                pbes2::Pbkdf2Prf::HmacWithSha384 | pbes2::Pbkdf2Prf::HmacWithSha512 => {
                    weights::hmac_round(HashId::Sha512)
                }
                _ => weights::hmac_round(HashId::Sha256),
            };
            check_work(u64::from(p.iteration_count).checked_mul(2 * w), limits)
        }
        pbes2::Kdf::Scrypt(p) => {
            let (n, r, par) = (
                p.cost_parameter,
                u64::from(p.block_size),
                u64::from(p.parallelization),
            );
            check_memory(
                n.checked_add(par)
                    .and_then(|v| v.checked_add(2))
                    .and_then(|v| v.checked_mul(128))
                    .and_then(|v| v.checked_mul(r)),
                limits,
            )?;
            check_work(
                n.checked_mul(r)
                    .and_then(|v| v.checked_mul(par))
                    .and_then(|v| v.checked_mul(weights::SCRYPT)),
                limits,
            )
        }
        _ => Err(CryptError::Param(
            "the key's password KDF is not supported".into(),
        )),
    }
}

fn no_label(label: Option<&[u8]>) -> Result<()> {
    match label {
        None => Ok(()),
        Some(_) => Err(CryptError::Param("PKCS#1 v1.5 has no label".into())),
    }
}

fn oaep<D, M>(label: Option<&[u8]>) -> Oaep<D, M>
where
    D: digest::Digest + digest::FixedOutputReset,
    M: digest::Digest + digest::FixedOutputReset,
{
    match label {
        Some(l) => Oaep::new_with_mgf_hash_and_label(l.to_vec()),
        None => Oaep::new_with_mgf_hash(),
    }
}

/// AES Key Wrap (RFC 3394): `key` is 16..=[`MAX_WRAPPED_KEY`] bytes, a multiple of 8; the result is 8 bytes longer.
pub fn aes_kw_wrap(kek: &[u8], key: &[u8]) -> Result<Vec<u8>> {
    if key.len() < 16 || !key.len().is_multiple_of(8) || key.len() > MAX_WRAPPED_KEY {
        return Err(CryptError::Param(
            "AES-KW wraps a key of 16 bytes or more, a multiple of 8".into(),
        ));
    }
    let mut out = vec![0u8; key.len() + 8];
    with_kek!(kek, KwAes128, KwAes192, KwAes256, |w| w
        .wrap_key(key, &mut out)
        .map_err(kw_error)?);
    Ok(out)
}

/// AES Key Wrap with Padding (RFC 5649): `key` is 1..=[`MAX_WRAPPED_KEY`] bytes.
pub fn aes_kwp_wrap(kek: &[u8], key: &[u8]) -> Result<Vec<u8>> {
    if key.is_empty() || key.len() > MAX_WRAPPED_KEY {
        return Err(CryptError::Param(format!(
            "AES-KWP wraps 1..={MAX_WRAPPED_KEY} bytes"
        )));
    }
    let mut out = vec![0u8; key.len().div_ceil(8) * 8 + 8];
    let len = with_kek!(kek, KwpAes128, KwpAes192, KwpAes256, |w| w
        .wrap_key(key, &mut out)
        .map_err(kw_error)?
        .len());
    out.truncate(len);
    Ok(out)
}

/// Encrypts `plain` to the key's public half (random padding from the OS generator).
pub fn rsa_wrap(
    key: &RsaKey,
    padding: RsaPadding,
    label: Option<&[u8]>,
    plain: &[u8],
) -> Result<Vec<u8>> {
    let public = key.0.to_public_key();
    let mut rng = getrandom::SysRng;
    let out = match padding {
        RsaPadding::OaepSha1 => public.encrypt(&mut rng, oaep::<Sha1, Sha1>(label), plain),
        RsaPadding::OaepSha256 => public.encrypt(&mut rng, oaep::<Sha256, Sha256>(label), plain),
        RsaPadding::OaepSha256Mgf1Sha1 => {
            public.encrypt(&mut rng, oaep::<Sha256, Sha1>(label), plain)
        }
        RsaPadding::OaepSha512 => public.encrypt(&mut rng, oaep::<Sha512, Sha512>(label), plain),
        RsaPadding::Pkcs1v15 => {
            no_label(label)?;
            public.encrypt(&mut rng, Pkcs1v15Encrypt, plain)
        }
    };
    out.map_err(|_| {
        CryptError::Param(format!(
            "the key is too long to wrap with RSA-{} and this padding",
            key.bits()
        ))
    })
}
