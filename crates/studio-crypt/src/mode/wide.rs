//! IGE (two-block IV, the OpenSSL `AES_ige_encrypt` / Telegram MTProto convention) and XTS (IEEE 1619-2007).

use super::{block_size, block16, check_iv, check_whole, xor_into};
use crate::block::Block;
use crate::error::{CryptError, Result};

/// IGE: `C_i = E(P_i ^ C_{i-1}) ^ P_{i-1}`; `iv` is `C_0 || P_0`, two blocks.
pub fn ige_encrypt(b: &dyn Block, iv: &[u8], data: &mut [u8]) -> Result<()> {
    ige(b, iv, data, true)
}

/// IGE inverse: `P_i = D(C_i ^ P_{i-1}) ^ C_{i-1}`.
pub fn ige_decrypt(b: &dyn Block, iv: &[u8], data: &mut [u8]) -> Result<()> {
    ige(b, iv, data, false)
}

fn ige(b: &dyn Block, iv: &[u8], data: &mut [u8], encrypt: bool) -> Result<()> {
    let bs = block_size(b)?;
    check_iv(iv, 2 * bs)?;
    check_whole(data, bs)?;
    let (c0, p0) = iv.split_at(bs);
    // `x` is the previous block of the input side, `y` of the output side.
    let (mut x, mut y) = if encrypt {
        (c0.to_vec(), p0.to_vec())
    } else {
        (p0.to_vec(), c0.to_vec())
    };
    let mut input = vec![0; bs];
    for c in data.chunks_exact_mut(bs) {
        input.copy_from_slice(c);
        // Encrypt: x = C_{i-1}, y = P_{i-1}; decrypt: x = P_{i-1}, y = C_{i-1}.
        xor_into(c, &x);
        if encrypt {
            b.encrypt_block(c);
        } else {
            b.decrypt_block(c);
        }
        xor_into(c, &y);
        x.copy_from_slice(c);
        y.copy_from_slice(&input);
    }
    Ok(())
}

/// The IEEE 1619 tweak of a data-unit (sector) number: the number little-endian, zero-filled to 16 bytes.
pub fn sector_tweak(sector: u64) -> [u8; 16] {
    let mut t = [0; 16];
    t[..8].copy_from_slice(&sector.to_le_bytes());
    t
}

/// Multiplication by α in GF(2^128), little-endian byte order (IEEE 1619 §5.2).
fn mul_alpha(t: &mut [u8; 16]) {
    let mut carry = 0;
    for byte in t.iter_mut() {
        let next = *byte >> 7;
        *byte = (*byte << 1) | carry;
        carry = next;
    }
    if carry != 0 {
        t[0] ^= 0x87;
    }
}

fn xts_block(b: &dyn Block, t: &[u8; 16], block: &mut [u8], encrypt: bool) {
    xor_into(block, t);
    if encrypt {
        b.encrypt_block(block);
    } else {
        b.decrypt_block(block);
    }
    xor_into(block, t);
}

/// XTS-AES of one data unit: `data_key` encrypts the data, `tweak_key` the tweak (see [`sector_tweak`]). The
/// unit is at least 16 bytes; a partial last block uses ciphertext stealing.
pub fn xts_encrypt(
    data_key: &dyn Block,
    tweak_key: &dyn Block,
    tweak: &[u8; 16],
    data: &mut [u8],
) -> Result<()> {
    xts(data_key, tweak_key, tweak, data, true)
}

pub fn xts_decrypt(
    data_key: &dyn Block,
    tweak_key: &dyn Block,
    tweak: &[u8; 16],
    data: &mut [u8],
) -> Result<()> {
    xts(data_key, tweak_key, tweak, data, false)
}

fn xts(
    k1: &dyn Block,
    k2: &dyn Block,
    tweak: &[u8; 16],
    data: &mut [u8],
    encrypt: bool,
) -> Result<()> {
    block16(k1, "XTS")?;
    block16(k2, "XTS")?;
    if data.len() < 16 {
        return Err(CryptError::Data(
            "an XTS data unit is at least 16 bytes".into(),
        ));
    }
    let rem = data.len() % 16;
    let mut t = *tweak;
    k2.encrypt_block(&mut t);
    // With a partial tail the last full block is handled with the stealing step below.
    let full = data.len() / 16 - usize::from(rem != 0);
    let (body, tail) = data.split_at_mut(full * 16);
    for c in body.as_chunks_mut::<16>().0 {
        xts_block(k1, &t, c, encrypt);
        mul_alpha(&mut t);
    }
    if rem == 0 {
        return Ok(());
    }
    // tail = block m-1 (16 bytes) || partial block m (rem bytes); IEEE 1619 §5.3.2 / §5.4.2.
    let mut t_next = t;
    mul_alpha(&mut t_next);
    let (first_t, second_t) = if encrypt {
        (&t, &t_next)
    } else {
        (&t_next, &t)
    };
    let (last_full, partial) = tail.split_at_mut(16);
    let mut cc = last_full.to_vec();
    xts_block(k1, first_t, &mut cc, encrypt);
    let mut pp = partial.to_vec();
    pp.extend_from_slice(cc.get(rem..).unwrap_or_default());
    xts_block(k1, second_t, &mut pp, encrypt);
    partial.copy_from_slice(cc.get(..rem).unwrap_or_default());
    last_full.copy_from_slice(&pp);
    Ok(())
}
