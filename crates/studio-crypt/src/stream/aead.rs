//! ChaCha20-Poly1305 (RFC 8439) and XChaCha20-Poly1305 (draft-irtf-cfrg-xchacha-03): the sealed form is the
//! ciphertext followed by the 16-byte tag.

use chacha20poly1305::aead::{Aead as _, Payload};
use chacha20poly1305::{ChaCha20Poly1305, KeyInit, XChaCha20Poly1305};
use serde::{Deserialize, Serialize};
use zeroize::Zeroizing;

use crate::{CryptError, Result};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Aead {
    /// 32-byte key, 12-byte nonce.
    ChaCha20Poly1305,
    /// 32-byte key, 24-byte nonce.
    XChaCha20Poly1305,
}

const TAG_LEN: usize = 16;

/// Encrypts and authenticates `plain` with `aad`; returns ciphertext || tag.
pub fn seal(aead: Aead, key: &[u8], nonce: &[u8], aad: &[u8], plain: &[u8]) -> Result<Vec<u8>> {
    let payload = Payload { msg: plain, aad };
    match aead {
        ChaCha => cipher::<ChaCha20Poly1305>(key)?.encrypt(nonce_of(nonce)?, payload),
        XChaCha => cipher::<XChaCha20Poly1305>(key)?.encrypt(nonce_of(nonce)?, payload),
    }
    .map_err(|_| CryptError::Param("the message is too long for this AEAD".into()))
}

/// Checks the tag and decrypts; `Auth` if the key, nonce, AAD or any byte is wrong.
pub fn open(
    aead: Aead,
    key: &[u8],
    nonce: &[u8],
    aad: &[u8],
    sealed: &[u8],
) -> Result<Zeroizing<Vec<u8>>> {
    if sealed.len() < TAG_LEN {
        return Err(CryptError::Data(
            "the sealed data is shorter than its 16-byte tag".into(),
        ));
    }
    let payload = Payload { msg: sealed, aad };
    match aead {
        ChaCha => cipher::<ChaCha20Poly1305>(key)?.decrypt(nonce_of(nonce)?, payload),
        XChaCha => cipher::<XChaCha20Poly1305>(key)?.decrypt(nonce_of(nonce)?, payload),
    }
    .map(Zeroizing::new)
    .map_err(|_| CryptError::Auth)
}

/// [`open`] with a tag cut to its first `tag.len()` bytes (4 to 16): the ciphertext decrypted by the AEAD's own
/// keystream (block 1 on), sealed again by the crate, and the first bytes of that tag compared in constant time.
pub fn open_truncated(
    aead: Aead,
    key: &[u8],
    nonce: &[u8],
    aad: &[u8],
    ct: &[u8],
    tag: &[u8],
) -> Result<Zeroizing<Vec<u8>>> {
    if !(4..=TAG_LEN).contains(&tag.len()) {
        return Err(CryptError::Param("a cut tag is 4 to 16 bytes".into()));
    }
    let stream = match aead {
        ChaCha => super::StreamCipher::ChaCha {
            rounds: super::Rounds::R20,
            counter: 1,
        },
        XChaCha => super::StreamCipher::XChaCha20 { counter: 1 },
    };
    let mut plain = Zeroizing::new(ct.to_vec());
    super::apply(key, nonce, &stream, 0, &mut plain)?;
    let again = seal(aead, key, nonce, aad, &plain)?;
    let full = again.get(ct.len()..).unwrap_or_default();
    use subtle::ConstantTimeEq as _;
    match bool::from(full.get(..tag.len()).unwrap_or_default().ct_eq(tag)) {
        true => Ok(plain),
        false => Err(CryptError::Auth),
    }
}

use Aead::{ChaCha20Poly1305 as ChaCha, XChaCha20Poly1305 as XChaCha};

fn cipher<C: KeyInit>(key: &[u8]) -> Result<C> {
    C::new_from_slice(key)
        .map_err(|_| CryptError::Param(format!("this AEAD needs a 32-byte key, not {}", key.len())))
}

fn nonce_of<'a, N>(nonce: &'a [u8]) -> Result<&'a N>
where
    &'a N: TryFrom<&'a [u8]>,
{
    <&N>::try_from(nonce)
        .map_err(|_| CryptError::Param(format!("wrong nonce length {} for this AEAD", nonce.len())))
}
