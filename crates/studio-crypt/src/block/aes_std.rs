//! AES (FIPS-197) from the `aes` crate.

use aes::cipher::{BlockCipherDecrypt, BlockCipherEncrypt, KeyInit};
use aes::{Aes128, Aes192, Aes256};

use super::Block;
use crate::error::{CryptError, Result};

/// AES of a 16, 24 or 32-byte key.
pub enum Aes {
    A128(Box<Aes128>),
    A192(Box<Aes192>),
    A256(Box<Aes256>),
}

impl Aes {
    pub fn new(key: &[u8]) -> Result<Self> {
        let bad = |_| CryptError::Param("an AES key is 16, 24 or 32 bytes".into());
        Ok(match key.len() {
            16 => Self::A128(Box::new(Aes128::new_from_slice(key).map_err(bad)?)),
            24 => Self::A192(Box::new(Aes192::new_from_slice(key).map_err(bad)?)),
            32 => Self::A256(Box::new(Aes256::new_from_slice(key).map_err(bad)?)),
            _ => return Err(CryptError::Param("an AES key is 16, 24 or 32 bytes".into())),
        })
    }
}

impl Block for Aes {
    fn block_size(&self) -> usize {
        16
    }

    fn encrypt_block(&self, block: &mut [u8]) {
        debug_assert_eq!(block.len(), self.block_size(), "wrong block length");
        let Ok(b) = <&mut [u8; 16]>::try_from(block) else {
            return;
        };
        let b: &mut aes::Block = b.into();
        match self {
            Self::A128(c) => c.encrypt_block(b),
            Self::A192(c) => c.encrypt_block(b),
            Self::A256(c) => c.encrypt_block(b),
        }
    }

    fn decrypt_block(&self, block: &mut [u8]) {
        debug_assert_eq!(block.len(), self.block_size(), "wrong block length");
        let Ok(b) = <&mut [u8; 16]>::try_from(block) else {
            return;
        };
        let b: &mut aes::Block = b.into();
        match self {
            Self::A128(c) => c.decrypt_block(b),
            Self::A192(c) => c.decrypt_block(b),
            Self::A256(c) => c.decrypt_block(b),
        }
    }
}

impl std::fmt::Debug for Aes {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Aes(..)")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// FIPS-197 appendix C.1–C.3.
    #[test]
    fn fips_197_vectors() {
        let plain = hex::decode("00112233445566778899aabbccddeeff").unwrap_or_default();
        for (key, out) in [
            (
                "000102030405060708090a0b0c0d0e0f",
                "69c4e0d86a7b0430d8cdb78070b4c55a",
            ),
            (
                "000102030405060708090a0b0c0d0e0f1011121314151617",
                "dda97ca4864cdfe06eaf70a0ec0d7191",
            ),
            (
                "000102030405060708090a0b0c0d0e0f101112131415161718191a1b1c1d1e1f",
                "8ea2b7ca516745bfeafc49904b496089",
            ),
        ] {
            let aes = Aes::new(&hex::decode(key).unwrap_or_default()).ok();
            let Some(aes) = aes else {
                panic!("key refused")
            };
            let mut b = plain.clone();
            aes.encrypt_block(&mut b);
            assert_eq!(hex::encode(&b), out);
            aes.decrypt_block(&mut b);
            assert_eq!(b, plain);
        }
    }
}
