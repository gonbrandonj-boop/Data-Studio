//! Key bytes held in a recipe: zeroized on drop, never printed, serialized as a lowercase hex string.

use std::fmt;

use serde::{Deserialize, Deserializer, Serialize, Serializer};
use zeroize::Zeroizing;

use crate::{CryptError, Result};

/// The most bytes a recipe key may hold.
pub const MAX_KEY_BYTES: usize = 4096;

/// 1..=[`MAX_KEY_BYTES`] key bytes.
#[derive(Clone, PartialEq, Eq)]
pub struct SecretBytes(Zeroizing<Vec<u8>>);

impl SecretBytes {
    /// Copies `bytes`; refuses an empty key or one over [`MAX_KEY_BYTES`].
    pub fn new(bytes: &[u8]) -> Result<Self> {
        if bytes.is_empty() {
            return Err(CryptError::Param("the key is empty".into()));
        }
        if bytes.len() > MAX_KEY_BYTES {
            return Err(CryptError::TooLarge(MAX_KEY_BYTES));
        }
        Ok(Self(Zeroizing::new(bytes.to_vec())))
    }

    pub fn as_bytes(&self) -> &[u8] {
        &self.0
    }
}

impl fmt::Debug for SecretBytes {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "SecretBytes({} bytes)", self.0.len())
    }
}

impl Serialize for SecretBytes {
    fn serialize<S: Serializer>(&self, serializer: S) -> std::result::Result<S::Ok, S::Error> {
        const DIGITS: &[u8; 16] = b"0123456789abcdef";
        let mut text = Zeroizing::new(String::with_capacity(self.0.len() * 2));
        for &b in self.0.iter() {
            text.push(char::from(DIGITS[usize::from(b >> 4)]));
            text.push(char::from(DIGITS[usize::from(b & 15)]));
        }
        serializer.serialize_str(&text)
    }
}

impl<'de> Deserialize<'de> for SecretBytes {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> std::result::Result<Self, D::Error> {
        let text = Zeroizing::new(String::deserialize(deserializer)?);
        if text.len() > MAX_KEY_BYTES * 2 {
            return Err(serde::de::Error::custom(CryptError::TooLarge(
                MAX_KEY_BYTES,
            )));
        }
        let bytes = super::read(&super::KeyForm::Hex, text.as_bytes(), MAX_KEY_BYTES)
            .map_err(serde::de::Error::custom)?;
        Self::new(&bytes).map_err(serde::de::Error::custom)
    }
}
