//! Block-cipher modes of operation over any [`Block`]: plain functions, lengths checked before any work.
//!
//! Confidentiality modes work in place on `&mut [u8]` and run over any block size (8-byte ciphers included) unless
//! noted. XTS and the AEAD modes need a 128-bit block and return [`CryptError::Param`] otherwise. AEAD `open`
//! functions check the tag in constant time and return [`CryptError::Auth`] without releasing any plaintext. GCM, CCM, EAX and
//! OCB3 `open` take the expected `tag_len` and refuse (`Data`) a tag of any other length, so a hostile file cannot
//! shorten the tag it is checked against; SIV and GCM-SIV tags are always 16 bytes.

mod aead_cmac;
mod basic;
mod ccm;
mod gcm;
mod gcm_siv;
mod ocb;
mod siv;
mod stream;
mod wide;

pub use aead_cmac::{cmac, eax_open, eax_seal};
pub use basic::{
    CtsVariant, cbc_decrypt, cbc_encrypt, cts_decrypt, cts_encrypt, ecb_decrypt, ecb_encrypt,
    pcbc_decrypt, pcbc_encrypt,
};
pub use ccm::{ccm_open, ccm_seal};
pub use gcm::{gcm_open, gcm_seal};
pub use gcm_siv::{BlockFactory, gcm_siv_open, gcm_siv_seal};
pub use ocb::{ocb3_open, ocb3_seal};
pub use siv::{siv_open, siv_seal};
pub use stream::{Counter, cfb_decrypt, cfb_encrypt, ctr_apply, ofb_apply};
pub use wide::{ige_decrypt, ige_encrypt, sector_tweak, xts_decrypt, xts_encrypt};

use crate::block::Block;
use crate::error::{CryptError, Result};

/// The largest block size a mode accepts; real ciphers use 8, 16 or 32 bytes.
const MAX_BLOCK: usize = 256;

/// The cipher's block size, refused when 0 or absurd so no loop can stall or over-allocate.
fn block_size(b: &dyn Block) -> Result<usize> {
    let bs = b.block_size();
    if bs == 0 || bs > MAX_BLOCK {
        return Err(CryptError::Param(format!(
            "a block size of {bs} bytes is not supported"
        )));
    }
    Ok(bs)
}

/// The cipher's block size when the mode is defined for 128-bit blocks only.
fn block16(b: &dyn Block, mode: &str) -> Result<()> {
    if b.block_size() != 16 {
        return Err(CryptError::Param(format!(
            "{mode} needs a 128-bit block cipher"
        )));
    }
    Ok(())
}

/// An IV of exactly `len` bytes.
fn check_iv(iv: &[u8], len: usize) -> Result<()> {
    if iv.len() != len {
        return Err(CryptError::Param(format!(
            "the IV is {} bytes, the mode needs {len}",
            iv.len()
        )));
    }
    Ok(())
}

/// Data that is whole blocks.
fn check_whole(data: &[u8], bs: usize) -> Result<()> {
    if !data.len().is_multiple_of(bs) {
        return Err(CryptError::Data(format!(
            "the data is {} bytes, not whole {bs}-byte blocks",
            data.len()
        )));
    }
    Ok(())
}

fn xor_into(dst: &mut [u8], src: &[u8]) {
    dst.iter_mut().zip(src).for_each(|(d, s)| *d ^= s);
}

/// Doubling in GF(2^n) of a big-endian block (SP 800-38B §6.1, RFC 7253 §2): 128-bit blocks reduce by 0x87,
/// 64-bit blocks by 0x1b.
fn dbl(block: &[u8]) -> Vec<u8> {
    let rb = if block.len() == 8 { 0x1b } else { 0x87 };
    let carry = block.first().is_some_and(|b| b & 0x80 != 0);
    let mut out: Vec<u8> = block
        .iter()
        .zip(block.iter().skip(1).map(Some).chain([None]))
        .map(|(b, next)| (b << 1) | next.map_or(0, |n| n >> 7))
        .collect();
    if carry && let Some(last) = out.last_mut() {
        *last ^= rb;
    }
    out
}

/// Refuses a tag whose length is not the one the caller expects.
fn expect_tag(tag: &[u8], tag_len: usize) -> Result<()> {
    if tag.len() != tag_len {
        return Err(CryptError::Data(format!(
            "the tag is {} bytes, not the expected {tag_len}",
            tag.len()
        )));
    }
    Ok(())
}

/// Constant-time tag check.
fn tag_eq(a: &[u8], b: &[u8]) -> bool {
    use subtle::ConstantTimeEq;
    a.len() == b.len() && bool::from(a.ct_eq(b))
}
