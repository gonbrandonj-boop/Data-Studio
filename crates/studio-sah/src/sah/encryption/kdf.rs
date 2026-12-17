//! Turning a key file's bytes into the key of a stated layout ([`super::Kdf`]): as they are, a digest, HKDF-SHA256,
//! PBKDF2 or OpenSSL's `EVP_BytesToKey`, a salt from the file's own header. Every primitive is `studio_crypt`'s; what
//! is here is the layout's names for them and their fixed shapes.

use studio_crypt::hash::HashId;
use studio_crypt::kdf::Limits;
use zeroize::Zeroizing;

/// A digest a stated layout's key step may take (a recipe file's key steps take any hash).
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize, schemars::JsonSchema,
)]
#[serde(rename_all = "camelCase")]
pub enum Hash {
    Sha256,
    Sha512,
    Sha1,
    Md5,
}

impl Hash {
    /// How many bytes it gives.
    pub fn size(self) -> usize {
        studio_crypt::hash::output_len(self.id())
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Sha256 => "SHA-256",
            Self::Sha512 => "SHA-512",
            Self::Sha1 => "SHA-1",
            Self::Md5 => "MD5",
        }
    }

    pub fn id(self) -> HashId {
        match self {
            Self::Sha256 => HashId::Sha256,
            Self::Sha512 => HashId::Sha512,
            Self::Sha1 => HashId::Sha1,
            Self::Md5 => HashId::Md5,
        }
    }
}

/// The work a stated layout's derivation may take; [`super::recipe::Recipe::check`] refuses a layout over it first.
pub(crate) const LIMITS: Limits<'static> = Limits::DEFAULT;

pub(super) fn sha256(input: &[u8], len: usize) -> Zeroizing<Vec<u8>> {
    let mut d = digest(Hash::Sha256, input);
    d.truncate(len.min(32));
    d
}

/// HKDF-SHA256 of `input`, `len` bytes (1 to 8160; none past that). No salt is 32 zero bytes, as RFC 5869 says.
pub(super) fn hkdf(input: &[u8], salt: &[u8], info: &[u8], len: usize) -> Zeroizing<Vec<u8>> {
    hkdf_why(input, salt, info, len).unwrap_or_default()
}

/// [`hkdf`], or why not.
pub(super) fn hkdf_why(
    input: &[u8],
    salt: &[u8],
    info: &[u8],
    len: usize,
) -> Result<Zeroizing<Vec<u8>>, String> {
    let salt = (!salt.is_empty()).then_some(salt);
    studio_crypt::kdf::hkdf(HashId::Sha256, input, salt, info, len)
        .map_err(|e| format!("its HKDF: {e}"))
}

/// PBKDF2-HMAC-SHA256 of `input`, `len` bytes, `iterations` rounds (none past the rounds' bound).
#[cfg(test)]
pub(super) fn pbkdf2(input: &[u8], salt: &[u8], iterations: u32, len: usize) -> Zeroizing<Vec<u8>> {
    pbkdf2_by(Hash::Sha256, input, salt, iterations, len)
}

/// PBKDF2-HMAC-SHA1 of `input`, `len` bytes, `iterations` rounds.
#[cfg(test)]
pub(super) fn pbkdf2_sha1(
    input: &[u8],
    salt: &[u8],
    iterations: u32,
    len: usize,
) -> Zeroizing<Vec<u8>> {
    pbkdf2_by(Hash::Sha1, input, salt, iterations, len)
}

/// PBKDF2 of `input` with HMAC of `prf` (SHA-1, -256 or -512; MD5 is taken as SHA-256, never stated).
pub(super) fn pbkdf2_by(
    prf: Hash,
    input: &[u8],
    salt: &[u8],
    iterations: u32,
    len: usize,
) -> Zeroizing<Vec<u8>> {
    pbkdf2_why(prf, input, salt, iterations, len).unwrap_or_default()
}

/// [`pbkdf2_by`], or why not (past its work's bound).
pub(super) fn pbkdf2_why(
    prf: Hash,
    input: &[u8],
    salt: &[u8],
    iterations: u32,
    len: usize,
) -> Result<Zeroizing<Vec<u8>>, String> {
    let prf = if prf == Hash::Md5 { Hash::Sha256 } else { prf };
    super::budget::with_limits(|lim| {
        studio_crypt::kdf::pbkdf2(prf.id(), input, salt, iterations, len, lim)
    })
    .map_err(|e| format!("its PBKDF2: {e}"))
}

/// OpenSSL's `EVP_BytesToKey` with one round and a salt of any length (`studio_crypt`'s takes OpenSSL's 8 bytes or
/// none): D1 = H(input, salt), Dn = H(Dn-1, input, salt), their first `len` bytes.
pub(super) fn evp_bytes_to_key(
    hash: Hash,
    input: &[u8],
    salt: &[u8],
    len: usize,
) -> Zeroizing<Vec<u8>> {
    let mut out = Zeroizing::new(Vec::with_capacity(len + 64));
    let mut last: Zeroizing<Vec<u8>> = Zeroizing::new(Vec::new());
    while out.len() < len {
        last = Zeroizing::new(studio_crypt::hash::digest(hash.id(), &[&last, input, salt]));
        out.extend_from_slice(&last);
    }
    out.truncate(len);
    out
}

/// The digest `hash` of `input`, whole.
pub(super) fn digest(hash: Hash, input: &[u8]) -> Zeroizing<Vec<u8>> {
    Zeroizing::new(studio_crypt::hash::digest(hash.id(), &[input]))
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn hex(text: &str) -> Vec<u8> {
        hex::decode(text).unwrap()
    }

    /// RFC 5869, A.1 and A.3.
    #[test]
    fn hkdf_matches_rfc_5869() {
        let ikm = [0x0bu8; 22];
        let okm = hkdf(
            &ikm,
            &hex("000102030405060708090a0b0c"),
            &hex("f0f1f2f3f4f5f6f7f8f9"),
            42,
        );
        assert_eq!(
            okm[..],
            hex(
                "3cb25f25faacd57a90434f64d0362f2a2d2d0a90cf1a5a4c5db02d56ecc4c5bf34007208d5b887185865"
            )[..]
        );
        let okm = hkdf(&ikm, &[], &[], 42);
        assert_eq!(
            okm[..],
            hex(
                "8da4e775a563c18f715f802a063c5a31b8a11f5c5ee1879ec3454e5f3c738d2d9d201395faa4b61a96c8"
            )[..]
        );
    }

    /// RFC 7914 §11 and RFC 6070, and the digests of "abc".
    #[test]
    fn pbkdf2_and_the_digests_match_their_vectors() {
        let out = pbkdf2(b"passwd", b"salt", 1, 64);
        assert_eq!(
            out[..],
            hex(
                "55ac046e56e3089fec1691c22544b605f94185216dde0465e68b9d57c20dacbc49ca9cccf179b645991664b39d77ef317c71b845b1e30bd509112041d3a19783"
            )[..]
        );
        assert_eq!(
            hex::encode(pbkdf2_sha1(b"password", b"salt", 4096, 20)),
            "4b007901b765489abead49d926f721d065a429c1"
        );
        assert_eq!(
            hex::encode(digest(Hash::Md5, b"abc")),
            "900150983cd24fb0d6963f7d28e17f72"
        );
        assert!(hex::encode(digest(Hash::Sha512, b"abc")).starts_with("ddaf35a193617aba"));
        assert_eq!(Hash::Sha1.size(), 20);
    }

    /// With OpenSSL's 8-byte salt, the layout's EVP is `studio_crypt`'s.
    #[test]
    fn evp_matches_studio_crypt_for_an_8_byte_salt() {
        let (key, iv) = studio_crypt::kdf::evp_bytes_to_key(
            HashId::Md5,
            b"pass",
            Some(*b"saltsalt"),
            1,
            32,
            16,
            &LIMITS,
        )
        .unwrap();
        let ours = evp_bytes_to_key(Hash::Md5, b"pass", b"saltsalt", 48);
        assert_eq!(&ours[..32], &key[..]);
        assert_eq!(&ours[32..], &iv[..]);
    }
}
