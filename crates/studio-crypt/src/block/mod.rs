//! Block ciphers behind one object-safe trait, so every mode runs over any of them.

mod aes_std;
mod rc56;
mod rijndael;
mod seed;
mod spec;
mod tea;
mod twofish;
mod wrap;
mod xxtea;

#[cfg(test)]
mod fuzz_tests;
#[cfg(test)]
mod kat_source_tests;
#[cfg(test)]
mod kat_tests;
#[cfg(test)]
mod rc2_sbox_tests;
#[cfg(test)]
mod rijndael_tests;

pub use aes_std::Aes;
pub use rc56::{Rc5, Rc6};
pub use rijndael::{AES_SBOX, Rijndael, RijndaelParams};
pub use seed::Seed;
pub use spec::{
    BlockSpec, CipherId, Variant, block_size, key_lengths, new_block, new_block_with_sbox,
    new_search_block, parse_rcon, parse_sbox,
};
pub use tea::Tea;
pub use xxtea::{xxtea_decrypt, xxtea_encrypt};

/// A keyed block cipher. `block` is exactly [`Block::block_size`] bytes; callers guarantee it (a mode checks lengths
/// before calling), and an implementation given another length leaves the bytes unchanged rather than panic in
/// release builds; debug builds stop on it with a `debug_assert_eq!` so a misusing caller shows up in tests.
pub trait Block: Send + Sync {
    fn block_size(&self) -> usize;
    fn encrypt_block(&self, block: &mut [u8]);
    fn decrypt_block(&self, block: &mut [u8]);
}
