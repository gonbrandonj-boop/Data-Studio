//! ECB, CBC, PCBC over whole blocks (padding is the caller's) and CBC with ciphertext stealing
//! (NIST SP 800-38A addendum, "Three Variants of Ciphertext Stealing for CBC Mode", 2010).

use serde::{Deserialize, Serialize};

use super::{block_size, check_iv, check_whole, xor_into};
use crate::block::Block;
use crate::error::{CryptError, Result};

pub fn ecb_encrypt(b: &dyn Block, data: &mut [u8]) -> Result<()> {
    let bs = block_size(b)?;
    check_whole(data, bs)?;
    data.chunks_exact_mut(bs).for_each(|c| b.encrypt_block(c));
    Ok(())
}

pub fn ecb_decrypt(b: &dyn Block, data: &mut [u8]) -> Result<()> {
    let bs = block_size(b)?;
    check_whole(data, bs)?;
    data.chunks_exact_mut(bs).for_each(|c| b.decrypt_block(c));
    Ok(())
}

pub fn cbc_encrypt(b: &dyn Block, iv: &[u8], data: &mut [u8]) -> Result<()> {
    let bs = block_size(b)?;
    check_iv(iv, bs)?;
    check_whole(data, bs)?;
    let mut prev = iv.to_vec();
    for c in data.chunks_exact_mut(bs) {
        xor_into(c, &prev);
        b.encrypt_block(c);
        prev.copy_from_slice(c);
    }
    Ok(())
}

pub fn cbc_decrypt(b: &dyn Block, iv: &[u8], data: &mut [u8]) -> Result<()> {
    let bs = block_size(b)?;
    check_iv(iv, bs)?;
    check_whole(data, bs)?;
    let mut prev = iv.to_vec();
    let mut cur = vec![0; bs];
    for c in data.chunks_exact_mut(bs) {
        cur.copy_from_slice(c);
        b.decrypt_block(c);
        xor_into(c, &prev);
        std::mem::swap(&mut prev, &mut cur);
    }
    Ok(())
}

/// Propagating CBC: `C_i = E(P_i ^ P_{i-1} ^ C_{i-1})`, the IV standing for `P_0 ^ C_0`.
pub fn pcbc_encrypt(b: &dyn Block, iv: &[u8], data: &mut [u8]) -> Result<()> {
    let bs = block_size(b)?;
    check_iv(iv, bs)?;
    check_whole(data, bs)?;
    let mut x = iv.to_vec();
    let mut p = vec![0; bs];
    for c in data.chunks_exact_mut(bs) {
        p.copy_from_slice(c);
        xor_into(c, &x);
        b.encrypt_block(c);
        x.copy_from_slice(&p);
        xor_into(&mut x, c);
    }
    Ok(())
}

pub fn pcbc_decrypt(b: &dyn Block, iv: &[u8], data: &mut [u8]) -> Result<()> {
    let bs = block_size(b)?;
    check_iv(iv, bs)?;
    check_whole(data, bs)?;
    let mut x = iv.to_vec();
    let mut ct = vec![0; bs];
    for c in data.chunks_exact_mut(bs) {
        ct.copy_from_slice(c);
        b.decrypt_block(c);
        xor_into(c, &x);
        x.copy_from_slice(c);
        xor_into(&mut x, &ct);
    }
    Ok(())
}

/// Where the last two ciphertext blocks go (SP 800-38A addendum): CS1 keeps CBC order with the partial block
/// first, CS2 swaps them only when the last block is partial, CS3 (Kerberos, RFC 3962) always swaps them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum CtsVariant {
    Cs1,
    Cs2,
    #[default]
    Cs3,
}

/// Bytes in the last (possibly partial) block, and the start of the next-to-last block.
fn cts_split(n: usize, bs: usize) -> Result<(usize, usize)> {
    if n < bs {
        return Err(CryptError::Data(format!(
            "ciphertext stealing needs at least one {bs}-byte block"
        )));
    }
    let d = match n % bs {
        0 => bs,
        d => d,
    };
    Ok((d, n - d - bs))
}

fn cts_swaps(v: CtsVariant, d: usize, bs: usize) -> bool {
    v == CtsVariant::Cs3 || (v == CtsVariant::Cs2 && d != bs)
}

/// CBC with ciphertext stealing; the output has the input's length, at least one block.
pub fn cts_encrypt(b: &dyn Block, iv: &[u8], data: &mut [u8], v: CtsVariant) -> Result<()> {
    let bs = block_size(b)?;
    check_iv(iv, bs)?;
    if data.len() == bs {
        return cbc_encrypt(b, iv, data);
    }
    let (d, head) = cts_split(data.len(), bs)?;
    let (front, last) = data.split_at_mut(head + bs);
    cbc_encrypt(b, iv, front)?;
    let prev = front
        .get(head..)
        .ok_or_else(|| CryptError::Data("short data".into()))?
        .to_vec();
    let mut pn = vec![0; bs];
    pn.iter_mut().zip(last.iter()).for_each(|(p, l)| *p = *l);
    xor_into(&mut pn, &prev);
    b.encrypt_block(&mut pn);
    // CS1 layout: C_{n-1}* (d bytes) then C_n.
    let tail = data
        .get_mut(head..)
        .ok_or_else(|| CryptError::Data("short data".into()))?;
    let (star, cn) = tail.split_at_mut(d);
    star.copy_from_slice(prev.get(..d).unwrap_or_default());
    cn.copy_from_slice(&pn);
    if cts_swaps(v, d, bs) {
        tail.rotate_left(d);
    }
    Ok(())
}

pub fn cts_decrypt(b: &dyn Block, iv: &[u8], data: &mut [u8], v: CtsVariant) -> Result<()> {
    let bs = block_size(b)?;
    check_iv(iv, bs)?;
    if data.len() == bs {
        return cbc_decrypt(b, iv, data);
    }
    let (d, head) = cts_split(data.len(), bs)?;
    let tail = data
        .get_mut(head..)
        .ok_or_else(|| CryptError::Data("short data".into()))?;
    if cts_swaps(v, d, bs) {
        tail.rotate_right(d);
    }
    let (star, cn) = tail.split_at_mut(d);
    let mut z = cn.to_vec();
    b.decrypt_block(&mut z);
    // C_{n-1} = C_{n-1}* || LSB(Z); P_n* = MSB_d(Z) ^ C_{n-1}*.
    let mut prev = star.to_vec();
    prev.extend_from_slice(z.get(d..).unwrap_or_default());
    let mut pn = z.get(..d).unwrap_or_default().to_vec();
    xor_into(&mut pn, star);
    tail.get_mut(..bs)
        .unwrap_or_default()
        .copy_from_slice(&prev);
    tail.get_mut(bs..).unwrap_or_default().copy_from_slice(&pn);
    cbc_decrypt(b, iv, data.get_mut(..head + bs).unwrap_or_default())
}
