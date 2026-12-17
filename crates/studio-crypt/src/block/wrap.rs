//! Adapters: a RustCrypto block cipher behind [`Block`], and the per-word byte swap some games apply around a cipher.

use aes::cipher::array::Array;
use aes::cipher::{BlockCipherDecrypt, BlockCipherEncrypt, BlockSizeUser, KeyInit};

use super::Block;
use crate::error::{CryptError, Result};

/// A RustCrypto cipher (`cipher` 0.5). The crates are built with their `zeroize` feature, so the key schedule is
/// wiped on drop.
pub(crate) struct Rc<C>(pub(crate) C);

/// Keys a RustCrypto cipher; `name` only feeds the error message.
pub(crate) fn rc<C>(key: &[u8], name: &str) -> Result<Box<dyn Block>>
where
    C: KeyInit + BlockCipherEncrypt + BlockCipherDecrypt + Send + Sync + 'static,
{
    C::new_from_slice(key)
        .map(|c| Box::new(Rc(c)) as Box<dyn Block>)
        .map_err(|_| CryptError::Param(format!("a {name} key of {} bytes is refused", key.len())))
}

impl<C> Block for Rc<C>
where
    C: BlockCipherEncrypt + BlockCipherDecrypt + Send + Sync,
{
    fn block_size(&self) -> usize {
        C::block_size()
    }

    fn encrypt_block(&self, block: &mut [u8]) {
        debug_assert_eq!(block.len(), self.block_size(), "wrong block length");
        if let Ok(b) = <&mut Array<u8, <C as BlockSizeUser>::BlockSize>>::try_from(block) {
            self.0.encrypt_block(b);
        }
    }

    fn decrypt_block(&self, block: &mut [u8]) {
        debug_assert_eq!(block.len(), self.block_size(), "wrong block length");
        if let Ok(b) = <&mut Array<u8, <C as BlockSizeUser>::BlockSize>>::try_from(block) {
            self.0.decrypt_block(b);
        }
    }
}

/// Reverses the bytes of each 32-bit word in place (a trailing partial word is left alone; callers pass multiples
/// of 4).
pub(crate) fn swap_words(bytes: &mut [u8]) {
    for w in bytes.as_chunks_mut::<4>().0 {
        w.reverse();
    }
}

/// Swaps the bytes of every 32-bit word of the block before and after the inner cipher: a cipher defined on
/// big-endian words run by a program that loads them little-endian, or the reverse.
pub(crate) struct SwapBlock(pub(crate) Box<dyn Block>);

impl Block for SwapBlock {
    fn block_size(&self) -> usize {
        self.0.block_size()
    }

    fn encrypt_block(&self, block: &mut [u8]) {
        debug_assert_eq!(block.len(), self.block_size(), "wrong block length");
        if block.len() != self.block_size() {
            return;
        }
        swap_words(block);
        self.0.encrypt_block(block);
        swap_words(block);
    }

    fn decrypt_block(&self, block: &mut [u8]) {
        debug_assert_eq!(block.len(), self.block_size(), "wrong block length");
        if block.len() != self.block_size() {
            return;
        }
        swap_words(block);
        self.0.decrypt_block(block);
        swap_words(block);
    }
}
