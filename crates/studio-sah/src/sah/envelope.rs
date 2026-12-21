//! The ESAH tool's layout of an encrypted `data.sah` (one [`super::encryption`] finds like any other): a 64-byte
//! header, then the index sealed with AES-GCM. It is known here by its shape only, to word a refusal:
//!
//! | Bytes | Field |
//! |---|---|
//! | 0..4 | signature, chosen by the server (`ESAH` in the tool that makes them) |
//! | 4..6 | `u16` version, 1 |
//! | 6..8 | `u16` flags, 1 (AES-GCM) |
//! | 8..16 | `u64` size of the plain index, which is the size of the sealed bytes |
//! | 16..28 | the nonce |
//! | 28..44 | the tag |
//! | 44..64 | reserved, zero |
//!
//! Nothing else is authenticated. Also here: reading a data.sah key file.

use super::encryption::SahKey;
use crate::error::{FormatError, Result};

const HEADER: usize = 64;
const VERSION: u16 = 1;
const FLAG_AES_GCM: u16 = 1;
const RESERVED: std::ops::Range<usize> = 44..64;

/// A signature as text, its bytes that are not printable shown as `?`.
pub fn signature_text(signature: &[u8; 4]) -> String {
    signature
        .iter()
        .map(|&b| if b.is_ascii_graphic() { b as char } else { '?' })
        .collect()
}

/// The signature `bytes` start with, when they have this header's shape: version 1, AES-GCM, a plain size equal to the
/// bytes after the header, and the reserved bytes zero. Any signature is taken, as servers choose their own.
pub fn envelope_of(bytes: &[u8]) -> Option<[u8; 4]> {
    let header = bytes.get(..HEADER)?;
    let u16_at = |at: usize| u16::from_le_bytes([header[at], header[at + 1]]);
    let plain = u64::from_le_bytes(header[8..16].try_into().ok()?);
    let shaped = u16_at(4) == VERSION
        && u16_at(6) == FLAG_AES_GCM
        && plain == (bytes.len() - HEADER) as u64
        && header[RESERVED].iter().all(|&b| b == 0);
    shaped.then(|| header[..4].try_into().unwrap_or_default())
}

/// The most bytes a data.sah key file may hold: a key as base64, as hex or as a C array of its bytes, with room for
/// spaces, commas and line breaks.
const MAX_KEY_FILE: u64 = 4096;

/// Reads a data.sah key file: the key's 16, 24 or 32 bytes, optionally followed by a 16-byte IV, as base64, as hex
/// digits, or as `0x..` bytes (as a C array lists them; two arrays, the key's and the IV's, are read one after the
/// other). Its contents are never put in an error.
pub fn read_key_file(path: &std::path::Path) -> Result<SahKey> {
    use std::io::Read as _;
    let refused = |why: &str| FormatError::Key(format!("{}: {why}", path.display()));
    let mut raw = zeroize::Zeroizing::new(Vec::new());
    // Read through a cap, so a file that grows after a size check cannot make it read more.
    std::fs::File::open(path)
        .and_then(|f| f.take(MAX_KEY_FILE + 1).read_to_end(&mut raw))
        .map_err(|e| FormatError::io(path, e))?;
    if raw.is_empty() || raw.len() as u64 > MAX_KEY_FILE {
        return Err(refused("a data.sah key file holds 1 to 4096 bytes of text"));
    }
    let text = raw.trim_ascii();
    // Each reading the file allows, tried in this order: hex first (hex digits are also base64, of other bytes, while
    // most keys' base64 holds letters past `f` or `=`), then base64, then the file's bytes as they are (a binary key).
    let squeezed: zeroize::Zeroizing<Vec<u8>> = zeroize::Zeroizing::new(
        text.iter()
            .copied()
            .filter(|b| !b.is_ascii_whitespace())
            .collect(),
    );
    // The likeliest reading is the first the whole text gives (hex, else base64 in mixed case, else the text); the others
    // are searched after it.
    let mut forms: Vec<Vec<u8>> = Vec::new();
    let mut primary: Vec<Vec<u8>> = Vec::new();
    match hex_bytes(text) {
        Some(bytes) => primary.push(bytes.to_vec()),
        None if mixed_case(&squeezed) => primary.extend(decoded(&squeezed)),
        None => {}
    }
    forms.extend(decoded(&squeezed));
    // A key inside other text (`{"key": "..."}`, `KEY=...`): each long enough run of base64 or hex, decoded and as it
    // is (split at `=` too: base64's padding is read without it).
    let tokens: Vec<&[u8]> = text
        .split(|b| !(b.is_ascii_alphanumeric() || b"+/_-".contains(b)))
        .filter(|t| t.len() >= MIN_TOKEN)
        .collect();
    if tokens.len() > 1 || tokens.first().is_some_and(|t| t.len() < squeezed.len()) {
        for token in tokens.iter().take(MAX_TOKENS) {
            // A key inside other text: its hex, else its base64, is as likely as the file's.
            let first = primary.is_empty();
            match hex_bytes(token) {
                Some(bytes) if first => primary.push(bytes.to_vec()),
                Some(bytes) => forms.push(bytes.to_vec()),
                None if first && mixed_case(token) => primary.extend(decoded(token)),
                None => {}
            }
            forms.extend(decoded(token));
            forms.push(token.to_vec());
        }
    }
    let texts = primary.len() + forms.len();
    // Text as it is, trimmed: a passphrase, or the key's text itself (some tools hash or derive from the text).
    let text_only = raw
        .iter()
        .all(|b| (0x20..0x7F).contains(b) || b.is_ascii_whitespace());
    if text_only && !text.is_empty() {
        // When nothing in it reads as hex or base64, the text is the likeliest reading (a passphrase).
        match primary.is_empty() {
            true => primary.push(text.to_vec()),
            false => forms.push(text.to_vec()),
        }
    }
    // A binary key file: an AES key or a secret, perhaps followed by its 16-byte IV.
    if !text_only {
        primary.push(raw.to_vec());
    }
    SahKey::from_ranked_forms(primary, forms)
        .map(|key| key.with_file(&raw))
        .map_err(|e| match texts {
        0 => refused(
            "not a key as base64, as hex digits, as 0x.. bytes, or as 16, 24 or 32 raw bytes (and a 16-byte IV)",
        ),
        _ => refused(&e.to_string().replace("key error: ", "")),
    })
}

/// Random bytes' base64 holds both cases; text in one case (`kittendragon2026`) is likelier a passphrase, though it is
/// base64 too.
fn mixed_case(text: &[u8]) -> bool {
    text.iter().any(u8::is_ascii_uppercase) && text.iter().any(u8::is_ascii_lowercase)
}

/// A run this long is taken for a key inside other text, at most this many of them.
const MIN_TOKEN: usize = 16;
const MAX_TOKENS: usize = 8;

/// `text` as base64, standard or URL-safe (Fernet's), padded or not.
fn decoded(text: &[u8]) -> Vec<Vec<u8>> {
    use base64::Engine as _;
    use base64::engine::general_purpose::{STANDARD, STANDARD_NO_PAD, URL_SAFE, URL_SAFE_NO_PAD};
    let mut out: Vec<Vec<u8>> = Vec::new();
    for engine in [&STANDARD, &URL_SAFE, &STANDARD_NO_PAD, &URL_SAFE_NO_PAD] {
        if let Ok(bytes) = engine.decode(text)
            && !out.contains(&bytes)
        {
            out.push(bytes);
        }
    }
    out
}

/// The bytes of `text` as hex: `0x..` items (a C array, any separators), else its hex digits with spaces, commas and
/// line breaks left out. `None` when anything else is in it. The bytes are wiped when dropped, also a part read before
/// a refusal, and they are written into room made first, so no moved copy is left behind.
pub(crate) fn hex_bytes(text: &[u8]) -> Option<zeroize::Zeroizing<Vec<u8>>> {
    let digit = |b: u8| (b as char).to_digit(16).and_then(|d| u8::try_from(d).ok());
    let lower = zeroize::Zeroizing::new(text.to_ascii_lowercase());
    if lower.windows(2).any(|w| w == b"0x") {
        let separator = |b: &u8| matches!(b, b',' | b'{' | b'}' | b';') || b.is_ascii_whitespace();
        // Each item one byte (`0x7`, `0x7f`) or a run of them (`0x7f00ab..`).
        let mut out = zeroize::Zeroizing::new(Vec::with_capacity(text.len() / 2));
        for item in lower.split(separator).filter(|item| !item.is_empty()) {
            match item.strip_prefix(b"0x")? {
                [h] => out.push(digit(*h)?),
                run if !run.is_empty() && run.len().is_multiple_of(2) => {
                    for pair in run.chunks(2) {
                        out.push((digit(pair[0])? << 4) | digit(pair[1])?);
                    }
                }
                _ => return None,
            }
        }
        return Some(out);
    }
    let digits: zeroize::Zeroizing<Vec<u8>> = zeroize::Zeroizing::new(
        text.iter()
            .copied()
            .filter(|b| !(b.is_ascii_whitespace() || *b == b','))
            .collect(),
    );
    if !digits.len().is_multiple_of(2) {
        return None;
    }
    let mut out = zeroize::Zeroizing::new(Vec::with_capacity(digits.len() / 2));
    for pair in digits.chunks(2) {
        out.push((digit(pair[0])? << 4) | digit(pair[1])?);
    }
    Some(out)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use base64::Engine as _;

    fn key_from(text: &str) -> Result<SahKey> {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("server.key");
        std::fs::write(&path, text).unwrap();
        read_key_file(&path)
    }

    #[test]
    fn a_key_file_is_read_as_base64_as_hex_or_as_a_c_array() {
        for len in [16u8, 24, 32, 48] {
            let bytes: Vec<u8> = (0..len).collect();
            let base64 = base64::engine::general_purpose::STANDARD.encode(&bytes);
            let hex: String = bytes.iter().map(|b| format!("{b:02X}")).collect();
            let array = |b: &[u8]| {
                b.iter()
                    .map(|b| format!("0x{b:02X}"))
                    .collect::<Vec<_>>()
                    .join(", ")
            };
            let arrays = format!(
                "{{ {} }};\n{{ {} }};\n",
                array(&bytes[..16]),
                array(&bytes[16..])
            );
            for text in [
                base64,
                hex.clone(),
                format!("{{\n    {}\n}};\n", array(&bytes)),
                arrays,
                format!("0x{}\n", hex.to_lowercase()),
            ] {
                assert_eq!(key_from(&text).unwrap().first_form(), &bytes[..], "{text}");
            }
        }
    }

    #[test]
    fn text_that_is_no_key_is_a_passphrase_and_an_empty_file_is_refused() {
        // Text that holds no key is read as a passphrase (OpenSSL's `-pass file:`), trimmed.
        let words = key_from("not a key at all\n").unwrap();
        assert!(words.readings().any(|(f, _)| f == b"not a key at all"));
        // Text in one case is base64 too, but likelier a passphrase: that reading comes first.
        let phrase = key_from("kittendragonarchive2026server853\n").unwrap();
        assert_eq!(phrase.first_form(), b"kittendragonarchive2026server853");
        let empty = key_from("").err().unwrap().to_string();
        assert!(empty.contains("server.key"), "{empty}");
        // 16 bytes that are no text key are a binary one.
        let binary: Vec<u8> = (0..16u8).map(|b| b.wrapping_mul(97) | 0x80).collect();
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("k.bin"), &binary).unwrap();
        assert_eq!(
            read_key_file(&dir.path().join("k.bin"))
                .unwrap()
                .first_form(),
            &binary[..]
        );
    }
}
