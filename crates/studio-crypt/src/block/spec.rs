//! A serialisable description of a block cipher, as written in recipe JSON files, and the factory that keys it.

use serde::{Deserialize, Serialize};
use zeroize::{Zeroize, Zeroizing};

use super::rc56::{Rc5, Rc6};
use super::rijndael::{MAX_RCON, MAX_ROUNDS, Rijndael, RijndaelParams, invert_sbox};
use super::seed::Seed;
use super::tea::{DEFAULT_CYCLES, Tea};
use super::wrap::{Rc, SwapBlock, rc, swap_words};
use super::{Aes, Block};
use crate::error::{CryptError, Result};

/// The cipher a [`BlockSpec`] names.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum CipherId {
    Aes,
    Rijndael,
    Camellia,
    Aria,
    Twofish,
    Serpent,
    Sm4,
    Seed,
    Blowfish,
    Des,
    TripleDes,
    Rc5,
    Rc6,
    Tea,
    Xtea,
    Cast5,
    Idea,
    /// RC2 (RFC 2268): 1..=128-byte key, 64-bit block, with an effective key length ([`BlockSpec::effective_bits`]).
    Rc2,
}

/// Tweaks games apply to a standard cipher.
///
/// `swapKeyWords` / `swapBlockWords` reverse the bytes of every 32-bit word of the key (before the key schedule) and
/// of each block (before and after the cipher): a program that loads a big-endian-defined cipher's words
/// little-endian, or the reverse. They apply to every cipher (the key must then be a multiple of 4 bytes).
/// `sbox` (512 hex digits, a permutation; the inverse is derived) and `rcon` (hex bytes, the key-expansion round
/// constants in order) apply to AES and Rijndael only.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct Variant {
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub swap_key_words: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub swap_block_words: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sbox: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rcon: Option<String>,
    /// TEA and XTEA only: the round constant in place of `0x9e3779b9`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub delta: Option<u32>,
}

impl Variant {
    fn is_default(&self) -> bool {
        *self == Self::default()
    }
}

/// A block cipher: which one, its shape and its tweaks.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct BlockSpec {
    pub cipher: CipherId,
    /// Rijndael only: 128, 160, 192, 224 or 256 (default 128).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub block_bits: Option<u16>,
    /// AES/Rijndael 1..=64 (default max(Nb, Nk) + 6), RC5 and RC6 1..=255 (default 12 and 20), TEA/XTEA cycles
    /// 1..=255 (default 32). Refused for the other ciphers.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rounds: Option<u8>,
    /// RC2 only: the effective key length T1 in bits (RFC 2268 section 2), 1..=1024; default the key's bits
    /// (key bytes × 8, at most 1024). Refused for the other ciphers.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub effective_bits: Option<u16>,
    #[serde(default, skip_serializing_if = "Variant::is_default")]
    pub variant: Variant,
}

impl BlockSpec {
    /// The plain cipher with no tweaks.
    pub fn new(cipher: CipherId) -> Self {
        Self {
            cipher,
            block_bits: None,
            rounds: None,
            effective_bits: None,
            variant: Variant::default(),
        }
    }

    fn is_aes_family(&self) -> bool {
        matches!(self.cipher, CipherId::Aes | CipherId::Rijndael)
    }

    /// Bounds every field against the cipher.
    pub fn check(&self) -> Result<()> {
        if let Some(bits) = self.block_bits {
            if self.cipher != CipherId::Rijndael {
                return Err(CryptError::Param(
                    "blockBits applies to Rijndael only".into(),
                ));
            }
            if ![128, 160, 192, 224, 256].contains(&bits) {
                return Err(CryptError::Param(
                    "Rijndael blockBits is 128, 160, 192, 224 or 256".into(),
                ));
            }
        }
        if let Some(r) = self.rounds {
            let max = match self.cipher {
                CipherId::Aes | CipherId::Rijndael => MAX_ROUNDS,
                CipherId::Rc5 | CipherId::Rc6 | CipherId::Tea | CipherId::Xtea => u8::MAX,
                _ => {
                    return Err(CryptError::Param(format!(
                        "rounds do not apply to {:?}",
                        self.cipher
                    )));
                }
            };
            if r == 0 || r > max {
                return Err(CryptError::Param(format!(
                    "{:?} rounds are 1..={max}",
                    self.cipher
                )));
            }
        }
        if let Some(bits) = self.effective_bits {
            if self.cipher != CipherId::Rc2 {
                return Err(CryptError::Param(
                    "effectiveBits applies to RC2 only".into(),
                ));
            }
            if !(1..=RC2_MAX_EFFECTIVE_BITS).contains(&bits) {
                return Err(CryptError::Param(format!(
                    "RC2 effectiveBits are 1..={RC2_MAX_EFFECTIVE_BITS}"
                )));
            }
        }
        let v = &self.variant;
        if (v.sbox.is_some() || v.rcon.is_some()) && !self.is_aes_family() {
            return Err(CryptError::Param(
                "sbox and rcon apply to AES and Rijndael only".into(),
            ));
        }
        if v.delta.is_some() && !matches!(self.cipher, CipherId::Tea | CipherId::Xtea) {
            return Err(CryptError::Param(
                "delta applies to TEA and XTEA only".into(),
            ));
        }
        if let Some(s) = &v.sbox {
            parse_sbox(s)?;
        }
        if let Some(r) = &v.rcon {
            parse_rcon(r)?;
        }
        Ok(())
    }
}

/// RFC 2268 section 2: T1 is at most 1024 bits (the 128-byte expanded key).
const RC2_MAX_EFFECTIVE_BITS: u16 = 1024;

fn hex(s: &str) -> Result<Vec<u8>> {
    let bad = || CryptError::Param("not an even run of hex digits".into());
    let digit = |c: u8| (c as char).to_digit(16).map(|d| d as u8);
    let b = s.as_bytes();
    if !b.len().is_multiple_of(2) {
        return Err(bad());
    }
    b.as_chunks::<2>()
        .0
        .iter()
        .map(|&[h, l]| {
            digit(h)
                .zip(digit(l))
                .map(|(h, l)| h << 4 | l)
                .ok_or_else(bad)
        })
        .collect()
}

/// A custom S-box: 512 hex digits forming a permutation of 0..=255.
pub fn parse_sbox(s: &str) -> Result<[u8; 256]> {
    if s.len() != 512 {
        return Err(CryptError::Param("an sbox is 512 hex digits".into()));
    }
    let sbox: [u8; 256] = hex(s)?
        .try_into()
        .map_err(|_| CryptError::Param("an sbox is 512 hex digits".into()))?;
    invert_sbox(&sbox).ok_or_else(|| CryptError::Param("the sbox is not a permutation".into()))?;
    Ok(sbox)
}

/// A custom round-constant table: 1..=130 hex bytes.
pub fn parse_rcon(s: &str) -> Result<Vec<u8>> {
    if s.is_empty() || s.len() > 2 * MAX_RCON {
        return Err(CryptError::Param(format!(
            "an rcon table is 1..={MAX_RCON} hex bytes"
        )));
    }
    hex(s)
}

/// Key byte lengths the cipher accepts (before any word swap, which also needs a multiple of 4).
pub fn key_lengths(spec: &BlockSpec) -> Vec<usize> {
    match spec.cipher {
        CipherId::Aes if !needs_rijndael(spec) => vec![16, 24, 32],
        CipherId::Aes | CipherId::Rijndael => vec![16, 20, 24, 28, 32],
        CipherId::Camellia | CipherId::Aria | CipherId::Twofish => vec![16, 24, 32],
        CipherId::Serpent => (16..=32).collect(),
        CipherId::Sm4 | CipherId::Seed | CipherId::Tea | CipherId::Xtea | CipherId::Idea => {
            vec![16]
        }
        CipherId::Blowfish => (4..=56).collect(),
        CipherId::Des => vec![8],
        CipherId::TripleDes => vec![16, 24],
        CipherId::Rc5 | CipherId::Rc6 => (0..=255).collect(),
        CipherId::Cast5 => (5..=16).collect(),
        CipherId::Rc2 => (1..=128).collect(),
    }
}

/// Block size in bytes.
pub fn block_size(spec: &BlockSpec) -> Result<usize> {
    spec.check()?;
    Ok(match spec.cipher {
        CipherId::Rijndael => usize::from(spec.block_bits.unwrap_or(128) / 8),
        CipherId::Aes
        | CipherId::Camellia
        | CipherId::Aria
        | CipherId::Twofish
        | CipherId::Serpent
        | CipherId::Sm4
        | CipherId::Seed
        | CipherId::Rc6 => 16,
        CipherId::Blowfish
        | CipherId::Des
        | CipherId::TripleDes
        | CipherId::Rc5
        | CipherId::Tea
        | CipherId::Xtea
        | CipherId::Cast5
        | CipherId::Idea
        | CipherId::Rc2 => 8,
    })
}

/// AES with any tweak beyond the word swaps runs on the Rijndael implementation.
fn needs_rijndael(spec: &BlockSpec) -> bool {
    spec.rounds.is_some() || spec.variant.sbox.is_some() || spec.variant.rcon.is_some()
}

/// Keys the cipher a spec describes.
pub fn new_block(spec: &BlockSpec, key: &[u8]) -> Result<Box<dyn Block>> {
    new_block_with_sbox(spec, key, None)
}

/// [`new_block`] for a format search's probes: the same cipher, Twofish by a table-driven version (its
/// key-dependent S-boxes built once per key, some 17 times faster than the `twofish` crate). Opening and writing a
/// found format goes through [`new_block`], the crate.
pub fn new_search_block(spec: &BlockSpec, key: &[u8]) -> Result<Box<dyn Block>> {
    match spec.cipher {
        CipherId::Twofish if *spec == BlockSpec::new(CipherId::Twofish) => {
            Ok(Box::new(super::twofish::SearchTwofish::new(key)?))
        }
        _ => new_block(spec, key),
    }
}

/// Keys the cipher a spec describes, with an S-box supplied at run time (for example read from a key role file) in
/// place of `variant.sbox`. `Param` when `sbox` is given for a cipher that takes no S-box (all but AES and Rijndael),
/// when `variant.sbox` is set as well, or when `sbox` is not a permutation of 0..=255. With `None` this is
/// [`new_block`].
pub fn new_block_with_sbox(
    spec: &BlockSpec,
    key: &[u8],
    sbox: Option<&[u8; 256]>,
) -> Result<Box<dyn Block>> {
    spec.check()?;
    if let Some(s) = sbox {
        if !spec.is_aes_family() {
            return Err(CryptError::Param(format!(
                "{:?} takes no S-box",
                spec.cipher
            )));
        }
        if spec.variant.sbox.is_some() {
            return Err(CryptError::Param(
                "the S-box is given both in the spec and at run time".into(),
            ));
        }
        let mut inv = invert_sbox(s)
            .ok_or_else(|| CryptError::Param("the sbox is not a permutation".into()))?;
        inv.zeroize();
    }
    let mut swapped = Zeroizing::new(Vec::new());
    let key = if spec.variant.swap_key_words {
        if !key.len().is_multiple_of(4) {
            return Err(CryptError::Param(
                "swapKeyWords needs a key of whole 32-bit words".into(),
            ));
        }
        swapped.extend_from_slice(key);
        swap_words(&mut swapped);
        &swapped[..]
    } else {
        key
    };
    if !key_lengths(spec).contains(&key.len()) {
        return Err(CryptError::Param(format!(
            "a {:?} key of {} bytes is refused",
            spec.cipher,
            key.len()
        )));
    }
    let mut sbox = match sbox {
        Some(s) => Some(*s),
        None => spec.variant.sbox.as_deref().map(parse_sbox).transpose()?,
    };
    let inner = build(spec, key, sbox);
    sbox.zeroize();
    let inner = inner?;
    Ok(if spec.variant.swap_block_words {
        Box::new(SwapBlock(inner))
    } else {
        inner
    })
}

/// `sbox` is the resolved custom S-box (from the spec or given at run time); AES and Rijndael only.
fn build(spec: &BlockSpec, key: &[u8], sbox: Option<[u8; 256]>) -> Result<Box<dyn Block>> {
    let n = key.len();
    Ok(match spec.cipher {
        CipherId::Aes if !needs_rijndael(spec) && sbox.is_none() => Box::new(Aes::new(key)?),
        CipherId::Aes | CipherId::Rijndael => {
            let mut p = RijndaelParams {
                block_bytes: block_size(spec)?,
                rounds: spec.rounds,
                sbox,
                rcon: spec.variant.rcon.as_deref().map(parse_rcon).transpose()?,
            };
            let r = Rijndael::new(key, &p);
            p.sbox.zeroize();
            Box::new(r?)
        }
        CipherId::Camellia if n == 16 => rc::<camellia::Camellia128>(key, "Camellia")?,
        CipherId::Camellia if n == 24 => rc::<camellia::Camellia192>(key, "Camellia")?,
        CipherId::Camellia => rc::<camellia::Camellia256>(key, "Camellia")?,
        CipherId::Aria if n == 16 => rc::<aria::Aria128>(key, "ARIA")?,
        CipherId::Aria if n == 24 => rc::<aria::Aria192>(key, "ARIA")?,
        CipherId::Aria => rc::<aria::Aria256>(key, "ARIA")?,
        CipherId::Twofish => rc::<twofish::Twofish>(key, "Twofish")?,
        CipherId::Serpent => rc::<serpent::Serpent>(key, "Serpent")?,
        CipherId::Sm4 => rc::<sm4::Sm4>(key, "SM4")?,
        CipherId::Seed => Box::new(Seed::new(key)?),
        CipherId::Blowfish => rc::<blowfish::Blowfish>(key, "Blowfish")?,
        CipherId::Des => rc::<des::Des>(key, "DES")?,
        CipherId::TripleDes if n == 16 => rc::<des::TdesEde2>(key, "3DES")?,
        CipherId::TripleDes => rc::<des::TdesEde3>(key, "3DES")?,
        CipherId::Rc5 => Box::new(Rc5::new(key, spec.rounds.unwrap_or(12))?),
        CipherId::Rc6 => Box::new(Rc6::new(key, spec.rounds.unwrap_or(20))?),
        CipherId::Tea | CipherId::Xtea => {
            let tea = Tea::new(
                key,
                spec.rounds.unwrap_or(DEFAULT_CYCLES),
                spec.cipher == CipherId::Xtea,
            )?;
            Box::new(match spec.variant.delta {
                Some(d) => tea.with_delta(d),
                None => tea,
            })
        }
        CipherId::Cast5 => rc::<cast5::Cast5>(key, "CAST5")?,
        CipherId::Idea => rc::<idea::Idea>(key, "IDEA")?,
        CipherId::Rc2 => {
            // `rc2` indexes out of bounds outside these ranges, so they are checked here as well as in `check`.
            let bits = spec
                .effective_bits
                .unwrap_or_else(|| u16::try_from(n * 8).unwrap_or(RC2_MAX_EFFECTIVE_BITS));
            if !(1..=128).contains(&n) || !(1..=RC2_MAX_EFFECTIVE_BITS).contains(&bits) {
                return Err(CryptError::Param(format!(
                    "an RC2 key of {n} bytes is refused"
                )));
            }
            Box::new(Rc(rc2::Rc2::new_with_eff_key_len(key, usize::from(bits))))
        }
    })
}
