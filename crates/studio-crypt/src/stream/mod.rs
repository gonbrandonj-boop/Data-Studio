//! Stream ciphers with random access (`apply` at any byte of the keystream) and the two ChaCha-Poly1305 AEADs, over
//! the RustCrypto `rc4`, `chacha20`, `salsa20` and `chacha20poly1305` crates.
//!
//! Keystream positions: ChaCha, XChaCha and Salsa seek in O(1). RC4 has no seek: reaching byte `drop + start_byte`
//! means generating and discarding that many bytes, so it is capped at [`RC4_MAX_SKIP`].

mod aead;
#[cfg(test)]
mod tests;

use std::marker::PhantomData;

use chacha20::cipher::array::Array;
use chacha20::cipher::consts::U64;
use chacha20::cipher::{KeyInit, KeyIvInit, StreamCipher as _, StreamCipherCore};
use chacha20::variants::Ietf;
use chacha20::{ChaChaCore, R8, R12, R20, Rounds as ChaChaRounds};
use serde::{Deserialize, Serialize};
use zeroize::Zeroizing;

use crate::{CryptError, Result};

pub use aead::{Aead, open, open_truncated, seal};

/// The most RC4 keystream bytes that are generated and discarded to reach a position (64 MiB).
pub const RC4_MAX_SKIP: u64 = 64 << 20;

/// The last Salsa/XSalsa block reachable: the `salsa20` crate increments its 64-bit counter with `+` after every
/// block, which overflows (a panic in debug builds) after block 2^64 - 1, so that block is refused.
const SALSA_LAST_BLOCK: u64 = u64::MAX - 1;

/// Double rounds of a ChaCha or Salsa variant: 8, 12 or 20 rounds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Rounds {
    R8,
    R12,
    R20,
}

/// A keystream cipher and its parameters. Counters count 64-byte blocks; `start_byte` in [`apply`] adds to them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
pub enum StreamCipher {
    /// RC4 (key 1..=256 bytes, empty nonce), discarding the first `drop` keystream bytes (RC4-drop\[n\]).
    Rc4 {
        #[serde(default)]
        drop: u64,
    },
    /// ChaCha as in RFC 8439: 32-byte key, 12-byte nonce, 32-bit block counter starting at `counter`.
    ChaCha {
        rounds: Rounds,
        #[serde(default)]
        counter: u32,
    },
    /// Bernstein's original ChaCha: 32-byte key, 8-byte nonce, 64-bit block counter starting at `counter`.
    ChaChaDjb {
        rounds: Rounds,
        #[serde(default)]
        counter: u64,
    },
    /// XChaCha20 (draft-irtf-cfrg-xchacha-03): 32-byte key, 24-byte nonce, 32-bit block counter.
    XChaCha20 {
        #[serde(default)]
        counter: u32,
    },
    /// Salsa20/8, /12, /20 (eSTREAM): 32-byte key ("expand 32-byte k") or 16-byte key ("expand 16-byte k", the key
    /// used twice), 8-byte nonce, 64-bit block counter.
    Salsa {
        rounds: Rounds,
        #[serde(default)]
        counter: u64,
    },
    /// XSalsa20 (Bernstein, "Extending the Salsa20 nonce", 2011): 32-byte key, 24-byte nonce, 64-bit block counter.
    XSalsa20 {
        #[serde(default)]
        counter: u64,
    },
}

/// XORs the keystream of `params` under `key`/`nonce`, from keystream byte `start_byte` on, into `data`.
/// Encryption and decryption are the same call. On an error `data` is unchanged.
pub fn apply(
    key: &[u8],
    nonce: &[u8],
    params: &StreamCipher,
    start_byte: u64,
    data: &mut [u8],
) -> Result<()> {
    if let StreamCipher::Rc4 { drop } = params {
        return rc4(key, nonce, *drop, start_byte, data);
    }
    let first_block = |counter: u64| {
        counter
            .checked_add(start_byte / 64)
            .ok_or_else(|| CryptError::Param("the keystream position overflows".into()))
    };
    let skip = (start_byte % 64) as usize;
    if let StreamCipher::Salsa { rounds, counter } = *params
        && key.len() == 16
    {
        let nonce: [u8; 8] = sized(nonce, "Salsa")?;
        let block = first_block(counter)?;
        check_end(block, skip, data.len(), SALSA_LAST_BLOCK)?;
        let key = Zeroizing::new(sized::<16>(key, "Salsa")?);
        let state = || salsa16_state(&key, &nonce);
        use salsa20::SalsaCore;
        use salsa20::cipher::consts::{U4, U6, U10};
        match rounds {
            Rounds::R8 => run_salsa(SalsaCore::<U4>::from_raw_state(*state()), block, skip, data),
            Rounds::R12 => run_salsa(SalsaCore::<U6>::from_raw_state(*state()), block, skip, data),
            Rounds::R20 => run_salsa(
                SalsaCore::<U10>::from_raw_state(*state()),
                block,
                skip,
                data,
            ),
        }
        return Ok(());
    }
    let key = key32(key)?;
    match *params {
        StreamCipher::Rc4 { .. } => Ok(()),
        StreamCipher::ChaCha { rounds, counter } => {
            let nonce: [u8; 12] = sized(nonce, "ChaCha")?;
            with_rounds(rounds, |r| {
                r.ietf(&key, &nonce, first_block(u64::from(counter))?, skip, data)
            })
        }
        StreamCipher::ChaChaDjb { rounds, counter } => {
            let nonce: [u8; 8] = sized(nonce, "ChaCha (DJB)")?;
            with_rounds(rounds, |r| {
                r.djb(&key, &nonce, first_block(counter)?, skip, data)
            })
        }
        StreamCipher::XChaCha20 { counter } => {
            let nonce: [u8; 24] = sized(nonce, "XChaCha20")?;
            let (head, tail) = nonce.split_at(16);
            let head: [u8; 16] = sized(head, "HChaCha20")?;
            let mut sub = chacha20::hchacha::<R20>(&Array::from(*key), &Array::from(head));
            let subkey = Zeroizing::new(<[u8; 32]>::from(sub));
            sub.fill(0);
            let mut ietf_nonce = [0u8; 12];
            ietf_nonce[4..].copy_from_slice(tail);
            RoundsOf::<R20>(PhantomData).ietf(
                &subkey,
                &ietf_nonce,
                first_block(u64::from(counter))?,
                skip,
                data,
            )
        }
        StreamCipher::Salsa { rounds, counter } => {
            let nonce: [u8; 8] = sized(nonce, "Salsa")?;
            let block = first_block(counter)?;
            check_end(block, skip, data.len(), SALSA_LAST_BLOCK)?;
            match rounds {
                Rounds::R8 => salsa::<salsa20::SalsaCore<salsa20::cipher::consts::U4>>(
                    &key, &nonce, block, skip, data,
                ),
                Rounds::R12 => salsa::<salsa20::SalsaCore<salsa20::cipher::consts::U6>>(
                    &key, &nonce, block, skip, data,
                ),
                Rounds::R20 => salsa::<salsa20::SalsaCore<salsa20::cipher::consts::U10>>(
                    &key, &nonce, block, skip, data,
                ),
            }
        }
        StreamCipher::XSalsa20 { counter } => {
            let nonce: [u8; 24] = sized(nonce, "XSalsa20")?;
            let block = first_block(counter)?;
            check_end(block, skip, data.len(), SALSA_LAST_BLOCK)?;
            salsa::<salsa20::XSalsaCore<salsa20::cipher::consts::U10>>(
                &key, &nonce, block, skip, data,
            )
        }
    }
}

fn key32(key: &[u8]) -> Result<Zeroizing<[u8; 32]>> {
    let arr: [u8; 32] = key.try_into().map_err(|_| {
        CryptError::Param(format!(
            "this cipher needs a 32-byte key, not {}",
            key.len()
        ))
    })?;
    Ok(Zeroizing::new(arr))
}

fn sized<const N: usize>(bytes: &[u8], what: &str) -> Result<[u8; N]> {
    bytes.try_into().map_err(|_| {
        CryptError::Param(format!(
            "{what} needs a {N}-byte nonce, not {}",
            bytes.len()
        ))
    })
}

/// Refuses data that would run past block `last_block` of the keystream.
fn check_end(first_block: u64, skip: usize, len: usize, last_block: u64) -> Result<()> {
    if len == 0 {
        return Ok(());
    }
    let span = (skip as u64).checked_add(len as u64 - 1).map(|v| v / 64);
    match span.and_then(|s| first_block.checked_add(s)) {
        Some(end) if end <= last_block => Ok(()),
        _ => Err(CryptError::Param(
            "the data runs past the end of the keystream".into(),
        )),
    }
}

/// XORs keystream into `data`, the core already at the first block, starting `skip` bytes into it.
fn run_core<C: StreamCipherCore<BlockSize = U64>>(core: &mut C, skip: usize, data: &mut [u8]) {
    let mut ks = Zeroizing::new([0u8; 64]);
    let mut xor_partial = |core: &mut C, skip: usize, part: &mut [u8]| {
        let mut block = Array::from(*ks);
        core.write_keystream_block(&mut block);
        ks.copy_from_slice(&block);
        block.fill(0);
        part.iter_mut()
            .zip(ks.iter().skip(skip))
            .for_each(|(d, k)| *d ^= k);
    };
    let mut rest = data;
    if skip > 0 {
        let (head, tail) = rest.split_at_mut(rest.len().min(64 - skip.min(64)));
        xor_partial(core, skip, head);
        rest = tail;
    }
    let (blocks, tail) = Array::<u8, U64>::slice_as_chunks_mut(rest);
    core.apply_keystream_blocks(blocks);
    if !tail.is_empty() {
        xor_partial(core, 0, tail);
    }
}

fn salsa<C>(key: &[u8; 32], nonce: &[u8], block: u64, skip: usize, data: &mut [u8]) -> Result<()>
where
    C: KeyIvInit
        + StreamCipherCore<BlockSize = U64>
        + chacha20::cipher::StreamCipherSeekCore<Counter = u64>,
{
    let mut core = C::new_from_slices(key, nonce)
        .map_err(|_| CryptError::Param("Salsa key or nonce length".into()))?;
    core.set_block_pos(block);
    run_core(&mut core, skip, data);
    Ok(())
}

/// The Salsa20 input with a 16-byte key: constants "expand 16-byte k" (tau) and the key in both key slots
/// (Bernstein, "Salsa20 specification", 2005, section 9, https://cr.yp.to/snuffle/spec.pdf). Counter words are 0.
fn salsa16_state(key: &[u8; 16], nonce: &[u8; 8]) -> Zeroizing<[u32; 16]> {
    const TAU: [u32; 4] = [0x6170_7865, 0x3120_646e, 0x7962_2d36, 0x6b20_6574];
    let mut s = Zeroizing::new([0u32; 16]);
    let (k, n) = (key.as_chunks::<4>().0, nonce.as_chunks::<4>().0);
    for (i, w) in k.iter().enumerate() {
        s[1 + i] = u32::from_le_bytes(*w);
        s[11 + i] = u32::from_le_bytes(*w);
    }
    for (i, w) in n.iter().enumerate() {
        s[6 + i] = u32::from_le_bytes(*w);
    }
    (s[0], s[5], s[10], s[15]) = (TAU[0], TAU[1], TAU[2], TAU[3]);
    s
}

fn run_salsa<C>(mut core: C, block: u64, skip: usize, data: &mut [u8])
where
    C: StreamCipherCore<BlockSize = U64> + chacha20::cipher::StreamCipherSeekCore<Counter = u64>,
{
    core.set_block_pos(block);
    run_core(&mut core, skip, data);
}

struct RoundsOf<R>(PhantomData<R>);

fn with_rounds<T>(rounds: Rounds, f: impl FnOnce(&dyn ChaChaRun) -> T) -> T {
    match rounds {
        Rounds::R8 => f(&RoundsOf::<R8>(PhantomData)),
        Rounds::R12 => f(&RoundsOf::<R12>(PhantomData)),
        Rounds::R20 => f(&RoundsOf::<R20>(PhantomData)),
    }
}

trait ChaChaRun {
    fn ietf(
        &self,
        key: &[u8; 32],
        nonce: &[u8; 12],
        block: u64,
        skip: usize,
        data: &mut [u8],
    ) -> Result<()>;
    fn djb(
        &self,
        key: &[u8; 32],
        nonce: &[u8; 8],
        block: u64,
        skip: usize,
        data: &mut [u8],
    ) -> Result<()>;
}

impl<R: ChaChaRounds> ChaChaRun for RoundsOf<R> {
    /// RFC 8439 ChaCha: the 32-bit counter must not wrap (blocks 0..=2^32-1).
    fn ietf(
        &self,
        key: &[u8; 32],
        nonce: &[u8; 12],
        block: u64,
        skip: usize,
        data: &mut [u8],
    ) -> Result<()> {
        check_end(block, skip, data.len(), u64::from(u32::MAX))?;
        let mut core = ChaChaCore::<R, Ietf>::new(&Array::from(*key), &Array::from(*nonce));
        core.set_block_pos(block as u32);
        run_core(&mut core, skip, data);
        Ok(())
    }

    /// The DJB layout is the IETF one with the counter's high word in the first nonce word, so it runs as IETF
    /// segments of up to 2^32 blocks, the high word carried between them.
    fn djb(
        &self,
        key: &[u8; 32],
        nonce: &[u8; 8],
        block: u64,
        skip: usize,
        data: &mut [u8],
    ) -> Result<()> {
        check_end(block, skip, data.len(), u64::MAX)?;
        let (mut block, mut skip, mut rest) = (block, skip, data);
        while !rest.is_empty() {
            let mut ietf_nonce = [0u8; 12];
            ietf_nonce[..4].copy_from_slice(&((block >> 32) as u32).to_le_bytes());
            ietf_nonce[4..].copy_from_slice(nonce);
            let segment_blocks = (1u64 << 32) - (block & 0xFFFF_FFFF);
            let segment_bytes = segment_blocks
                .saturating_mul(64)
                .saturating_sub(skip as u64);
            let take = usize::try_from(segment_bytes)
                .unwrap_or(usize::MAX)
                .min(rest.len());
            let (head, tail) = rest.split_at_mut(take);
            let mut core = ChaChaCore::<R, Ietf>::new(&Array::from(*key), &Array::from(ietf_nonce));
            core.set_block_pos(block as u32);
            run_core(&mut core, skip, head);
            rest = tail;
            skip = 0;
            block = block.wrapping_add(segment_blocks);
        }
        Ok(())
    }
}

fn rc4(key: &[u8], nonce: &[u8], drop: u64, start_byte: u64, data: &mut [u8]) -> Result<()> {
    if !nonce.is_empty() {
        return Err(CryptError::Param("RC4 takes no nonce".into()));
    }
    let skip = drop
        .checked_add(start_byte)
        .filter(|s| *s <= RC4_MAX_SKIP)
        .ok_or_else(|| {
            CryptError::Param(format!(
                "RC4 can only start within the first {RC4_MAX_SKIP} keystream bytes"
            ))
        })?;
    let mut cipher = rc4::Rc4::new_from_slice(key).map_err(|_| {
        CryptError::Param(format!("RC4 needs a 1..=256-byte key, not {}", key.len()))
    })?;
    let mut sink = [0u8; 4096];
    let mut left = skip;
    while left > 0 {
        let n = usize::try_from(left).unwrap_or(sink.len()).min(sink.len());
        cipher.apply_keystream(sink.get_mut(..n).unwrap_or_default());
        left -= n as u64;
    }
    zeroize::Zeroize::zeroize(&mut sink);
    cipher.apply_keystream(data);
    Ok(())
}
