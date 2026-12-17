//! Hashes, HMAC and CRC-32 behind one recipe-facing id (RustCrypto crates and `crc32fast`).
//!
//! Recipe names (`serde`): `md5`, `sha1`, `sha224`, `sha256`, `sha384`, `sha512`, `sha512_224`, `sha512_256`,
//! `sha3_224`, `sha3_256`, `sha3_384`, `sha3_512`, `keccak256` (the original Keccak padding, as Ethereum uses),
//! `blake2b512`, `blake2s256`, `crc32` (IEEE 802.3, reflected, as zlib; written as 4 big-endian bytes).

#[cfg(test)]
pub(crate) mod test_rng;
#[cfg(test)]
mod tests;

use digest::{Digest, KeyInit, Mac};
use hmac::SimpleHmac;
use serde::{Deserialize, Serialize};

use crate::{CryptError, Result};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum HashId {
    Md5,
    Sha1,
    Sha224,
    Sha256,
    Sha384,
    Sha512,
    Sha512_224,
    Sha512_256,
    Sha3_224,
    Sha3_256,
    Sha3_384,
    Sha3_512,
    Keccak256,
    Blake2b512,
    Blake2s256,
    Crc32,
}

/// Runs `$body` with `$D` bound to the RustCrypto type of a hash id, or `$crc` for CRC-32.
macro_rules! with_digest {
    ($id:expr, $D:ident => $body:expr, crc32 => $crc:expr) => {
        match $id {
            $crate::hash::HashId::Md5 => {
                type $D = md5::Md5;
                $body
            }
            $crate::hash::HashId::Sha1 => {
                type $D = sha1::Sha1;
                $body
            }
            $crate::hash::HashId::Sha224 => {
                type $D = sha2::Sha224;
                $body
            }
            $crate::hash::HashId::Sha256 => {
                type $D = sha2::Sha256;
                $body
            }
            $crate::hash::HashId::Sha384 => {
                type $D = sha2::Sha384;
                $body
            }
            $crate::hash::HashId::Sha512 => {
                type $D = sha2::Sha512;
                $body
            }
            $crate::hash::HashId::Sha512_224 => {
                type $D = sha2::Sha512_224;
                $body
            }
            $crate::hash::HashId::Sha512_256 => {
                type $D = sha2::Sha512_256;
                $body
            }
            $crate::hash::HashId::Sha3_224 => {
                type $D = sha3::Sha3_224;
                $body
            }
            $crate::hash::HashId::Sha3_256 => {
                type $D = sha3::Sha3_256;
                $body
            }
            $crate::hash::HashId::Sha3_384 => {
                type $D = sha3::Sha3_384;
                $body
            }
            $crate::hash::HashId::Sha3_512 => {
                type $D = sha3::Sha3_512;
                $body
            }
            $crate::hash::HashId::Keccak256 => {
                type $D = sha3::Keccak256;
                $body
            }
            $crate::hash::HashId::Blake2b512 => {
                type $D = blake2::Blake2b512;
                $body
            }
            $crate::hash::HashId::Blake2s256 => {
                type $D = blake2::Blake2s256;
                $body
            }
            $crate::hash::HashId::Crc32 => $crc,
        }
    };
}
pub(crate) use with_digest;

/// The digest length in bytes (4 for CRC-32).
pub fn output_len(id: HashId) -> usize {
    with_digest!(id, D => <D as Digest>::output_size(), crc32 => 4)
}

/// The digest of the concatenation of `parts`.
pub fn digest(id: HashId, parts: &[&[u8]]) -> Vec<u8> {
    with_digest!(id, D => {
        let mut h = <D as Digest>::new();
        for part in parts {
            Digest::update(&mut h, part);
        }
        h.finalize().to_vec()
    }, crc32 => {
        let mut h = crc32fast::Hasher::new();
        for part in parts {
            h.update(part);
        }
        h.finalize().to_be_bytes().to_vec()
    })
}

/// HMAC (RFC 2104) of the concatenation of `parts`; any key length. CRC-32 is refused (`Param`).
pub fn hmac(id: HashId, key: &[u8], parts: &[&[u8]]) -> Result<Vec<u8>> {
    with_digest!(id, D => {
        let mut mac = <SimpleHmac<D> as KeyInit>::new_from_slice(key)
            .map_err(|_| CryptError::Param("the HMAC key is refused".into()))?;
        for part in parts {
            Mac::update(&mut mac, part);
        }
        Ok(mac.finalize().into_bytes().to_vec())
    }, crc32 => Err(no_crc("HMAC")))
}

pub(crate) fn no_crc(what: &str) -> CryptError {
    CryptError::Param(format!("{what} needs a cryptographic hash, not crc32"))
}
