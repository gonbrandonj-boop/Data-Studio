//! Block paddings: PKCS#7 (RFC 5652 §6.3), zero, ANSI X9.23, ISO 10126, ISO/IEC 7816-4 and none.
//!
//! Padding checks are strict but not constant time: callers that expose the outcome of a padding check to an
//! attacker should authenticate the ciphertext first.

use serde::{Deserialize, Serialize};

use crate::error::{CryptError, Result};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum Padding {
    /// n bytes of value n.
    #[default]
    Pkcs7,
    /// Zeros up to the block, none when already whole; unpadding strips every trailing zero.
    Zero,
    /// n-1 zeros then n.
    AnsiX923,
    /// n-1 random bytes then n.
    Iso10126,
    /// 0x80 then zeros.
    Iso7816,
    /// Nothing added or removed.
    None,
}

fn check_block(block: usize, p: Padding) -> Result<()> {
    let max = if matches!(p, Padding::Pkcs7 | Padding::AnsiX923 | Padding::Iso10126) {
        255
    } else {
        256
    };
    if block == 0 || block > max {
        return Err(CryptError::Param(format!(
            "a {block}-byte block cannot be padded this way"
        )));
    }
    Ok(())
}

/// `data` padded to whole `block`-byte blocks; `random` fills the ISO 10126 filler.
pub fn pad(
    data: &[u8],
    block: usize,
    p: Padding,
    random: &mut dyn FnMut(&mut [u8]),
) -> Result<Vec<u8>> {
    check_block(block, p)?;
    let n = block - data.len() % block;
    let mut out = Vec::with_capacity(data.len() + n);
    out.extend_from_slice(data);
    match p {
        Padding::None => {}
        Padding::Zero => out.resize(data.len() + n % block, 0),
        Padding::Pkcs7 => out.resize(data.len() + n, n as u8),
        Padding::AnsiX923 | Padding::Iso10126 => {
            out.resize(data.len() + n - 1, 0);
            if p == Padding::Iso10126 {
                random(out.get_mut(data.len()..).unwrap_or_default());
            }
            out.push(n as u8);
        }
        Padding::Iso7816 => {
            out.push(0x80);
            out.resize(data.len() + n, 0);
        }
    }
    Ok(out)
}

/// The unpadded length of `data`, which must be whole blocks (any length for `None`).
pub fn unpad_len(data: &[u8], block: usize, p: Padding) -> Result<usize> {
    check_block(block, p)?;
    if p == Padding::None {
        return Ok(data.len());
    }
    if !data.len().is_multiple_of(block) {
        return Err(CryptError::Data(format!(
            "the data is not whole {block}-byte blocks"
        )));
    }
    let bad = || CryptError::Data("the padding does not check".into());
    if p == Padding::Zero {
        return Ok(data.iter().rposition(|&b| b != 0).map_or(0, |i| i + 1));
    }
    let last_block = data
        .len()
        .checked_sub(block)
        .and_then(|s| data.get(s..))
        .ok_or_else(bad)?;
    let n = match p {
        Padding::Iso7816 => {
            let i = last_block.iter().rposition(|&b| b != 0).ok_or_else(bad)?;
            if last_block.get(i) != Some(&0x80) {
                return Err(bad());
            }
            block - i
        }
        _ => {
            let n = usize::from(*last_block.last().ok_or_else(bad)?);
            if n == 0 || n > block {
                return Err(bad());
            }
            let filler = last_block.get(block - n..block - 1).ok_or_else(bad)?;
            let ok = match p {
                Padding::Pkcs7 => filler.iter().all(|&b| usize::from(b) == n),
                Padding::AnsiX923 => filler.iter().all(|&b| b == 0),
                _ => true,
            };
            if !ok {
                return Err(bad());
            }
            n
        }
    };
    Ok(data.len() - n)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;

    fn no_random(_: &mut [u8]) {}

    /// Expected bytes from pycryptodome 3.x `Crypto.Util.Padding.pad(data, 8, style)` (pkcs7, x923, iso7816).
    #[test]
    fn known_paddings() {
        for (p, data, want) in [
            (Padding::Pkcs7, "", "0808080808080808"),
            (Padding::Pkcs7, "616263", "6162630505050505"),
            (
                Padding::Pkcs7,
                "0000000000000000",
                "00000000000000000808080808080808",
            ),
            (Padding::AnsiX923, "", "0000000000000008"),
            (Padding::AnsiX923, "616263", "6162630000000005"),
            (
                Padding::AnsiX923,
                "0000000000000000",
                "00000000000000000000000000000008",
            ),
            (Padding::Iso7816, "", "8000000000000000"),
            (Padding::Iso7816, "616263", "6162638000000000"),
            (
                Padding::Iso7816,
                "0000000000000000",
                "00000000000000008000000000000000",
            ),
            (Padding::Zero, "616263", "6162630000000000"),
            (Padding::Zero, "0000000000000000", "0000000000000000"),
            (Padding::None, "616263", "616263"),
        ] {
            let data = hex::decode(data).unwrap();
            let out = pad(&data, 8, p, &mut no_random).unwrap();
            assert_eq!(hex::encode(&out), want, "{p:?}");
            if p != Padding::Zero {
                assert_eq!(unpad_len(&out, 8, p).unwrap(), data.len());
            }
        }
        let out = pad(b"abc", 8, Padding::Iso10126, &mut |b: &mut [u8]| {
            b.fill(0xee)
        })
        .unwrap();
        assert_eq!(hex::encode(&out), "616263eeeeeeee05");
        assert_eq!(unpad_len(&out, 8, Padding::Iso10126).unwrap(), 3);
    }

    #[test]
    fn bad_paddings_refused() {
        for (p, data) in [
            (Padding::Pkcs7, "6162630505050405"),
            (Padding::Pkcs7, "6162630505050500"),
            (Padding::Pkcs7, "6162630505050509"),
            (Padding::AnsiX923, "6162630000010005"),
            (Padding::Iso7816, "6162638000000100"),
            (Padding::Iso7816, "0000000000000000"),
            (Padding::Pkcs7, "61626305050505"),
            (Padding::Pkcs7, ""),
        ] {
            let data = hex::decode(data).unwrap();
            assert!(
                matches!(unpad_len(&data, 8, p), Err(CryptError::Data(_))),
                "{p:?} {data:?}"
            );
        }
        assert!(matches!(
            pad(b"", 0, Padding::Pkcs7, &mut no_random),
            Err(CryptError::Param(_))
        ));
        assert!(matches!(
            pad(b"", 256, Padding::Pkcs7, &mut no_random),
            Err(CryptError::Param(_))
        ));
        assert_eq!(unpad_len(&[1, 0, 0, 0], 4, Padding::Zero).unwrap(), 1);
    }
}
