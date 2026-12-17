//! Reading a key file's bytes into a secret: raw bytes, trimmed text, hex, Base64, a C array of `0x..` bytes, PEM, or
//! a password re-encoded into the code page the program hashed it in.
//!
//! Errors never quote the file's bytes (they are the key).

mod secret;
#[cfg(test)]
mod tests;

use base64::Engine;
use serde::{Deserialize, Serialize};
use zeroize::Zeroizing;

use crate::{CryptError, Result};

pub use secret::{MAX_KEY_BYTES, SecretBytes};

/// How a key file holds its key.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
pub enum KeyForm {
    /// The file's bytes are the key.
    Raw,
    /// The file is text; the key is its bytes without a UTF-8 BOM and without surrounding ASCII whitespace.
    Text,
    /// Hex digits; spaces, tabs, colons, dashes and line breaks between them are ignored, one leading `0x` allowed.
    Hex,
    /// Base64, standard or URL-safe alphabet, padded or not, whitespace anywhere.
    Base64,
    /// A C-style list of `0x..` bytes: `0x12, 0x34` or `{0x12,0x34}` or `unsigned char k[] = { 0x12, 0x34 };`.
    ZeroXList,
    /// A PEM block (any label); the key is the DER bytes inside.
    Pem,
    /// A password typed in a text file (UTF-8, or UTF-16 with a BOM; one trailing line break dropped), re-encoded
    /// into the bytes the program hashed.
    Password { encoding: TextEncoding },
}

/// A text encoding for [`KeyForm::Password`].
///
/// Serialized as `"utf8"`, `"utf16Le"`, `"utf16Be"` or `{"codePage": "<label>"}`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum TextEncoding {
    Utf8,
    Utf16Le,
    Utf16Be,
    /// A WHATWG Encoding Standard label: "windows-1252", "euc-kr" (= cp949), "shift_jis", "gbk", "big5", ….
    CodePage(String),
}

/// Reads `bytes` as `form`. The key must be 1..=`max_len` bytes (`TooLarge(max_len)` over it).
pub fn read(form: &KeyForm, bytes: &[u8], max_len: usize) -> Result<Zeroizing<Vec<u8>>> {
    let key = match form {
        KeyForm::Raw => Zeroizing::new(bytes.to_vec()),
        KeyForm::Text => Zeroizing::new(text_bytes(bytes).to_vec()),
        KeyForm::Hex => hex(text_bytes(bytes))?,
        KeyForm::Base64 => base64(text_bytes(bytes))?,
        KeyForm::ZeroXList => zero_x_list(text_bytes(bytes))?,
        KeyForm::Pem => pem(text_bytes(bytes))?,
        KeyForm::Password { encoding } => password(bytes, encoding)?,
    };
    if key.is_empty() {
        return Err(CryptError::Data("the key file holds no key bytes".into()));
    }
    if key.len() > max_len {
        return Err(CryptError::TooLarge(max_len));
    }
    Ok(key)
}

/// The bytes without a UTF-8 BOM and without surrounding ASCII whitespace.
fn text_bytes(bytes: &[u8]) -> &[u8] {
    bytes
        .strip_prefix(&[0xEF, 0xBB, 0xBF])
        .unwrap_or(bytes)
        .trim_ascii()
}

fn hex_digit(c: u8) -> Option<u8> {
    match c {
        b'0'..=b'9' => Some(c - b'0'),
        b'a'..=b'f' => Some(c - b'a' + 10),
        b'A'..=b'F' => Some(c - b'A' + 10),
        _ => None,
    }
}

fn hex(text: &[u8]) -> Result<Zeroizing<Vec<u8>>> {
    let text = text
        .strip_prefix(b"0x")
        .or_else(|| text.strip_prefix(b"0X"))
        .unwrap_or(text);
    let mut out = Zeroizing::new(Vec::with_capacity(text.len() / 2));
    let mut high: Option<u8> = None;
    for &c in text {
        if matches!(c, b' ' | b'\t' | b'\r' | b'\n' | b':' | b'-') {
            continue;
        }
        let d = hex_digit(c).ok_or_else(|| {
            CryptError::Data("the key is not hex: a character is not a hex digit".into())
        })?;
        match high.take() {
            Some(h) => out.push(h << 4 | d),
            None => high = Some(d),
        }
    }
    if high.is_some() {
        return Err(CryptError::Data(
            "the key is not hex: an odd number of hex digits".into(),
        ));
    }
    Ok(out)
}

fn base64(text: &[u8]) -> Result<Zeroizing<Vec<u8>>> {
    let mut clean = Zeroizing::new(Vec::with_capacity(text.len()));
    for &c in text {
        match c {
            b' ' | b'\t' | b'\r' | b'\n' => {}
            b'-' => clean.push(b'+'),
            b'_' => clean.push(b'/'),
            _ => clean.push(c),
        }
    }
    while clean.last() == Some(&b'=') {
        clean.pop();
    }
    base64::engine::general_purpose::STANDARD_NO_PAD
        .decode(clean.as_slice())
        .map(Zeroizing::new)
        .map_err(|_| CryptError::Data("the key is not Base64".into()))
}

fn zero_x_list(text: &[u8]) -> Result<Zeroizing<Vec<u8>>> {
    let not_list = || CryptError::Data("the key is not a list of 0x.. bytes".into());
    // Keep what is between the braces of a C initializer, if there are braces.
    let body = match (
        text.iter().position(|&c| c == b'{'),
        text.iter().rposition(|&c| c == b'}'),
    ) {
        (Some(open), Some(close)) if open < close => {
            text.get(open + 1..close).ok_or_else(not_list)?
        }
        (None, None) => text,
        _ => return Err(not_list()),
    };
    let mut out = Zeroizing::new(Vec::with_capacity(body.len() / 4 + 1));
    let tokens = body
        .split(|c| matches!(c, b',' | b' ' | b'\t' | b'\r' | b'\n' | b';'))
        .filter(|t| !t.is_empty());
    for token in tokens {
        let digits = token
            .strip_prefix(b"0x")
            .or_else(|| token.strip_prefix(b"0X"))
            .ok_or_else(not_list)?;
        let byte = match digits {
            [d] => hex_digit(*d),
            [h, l] => hex_digit(*h).zip(hex_digit(*l)).map(|(h, l)| h << 4 | l),
            _ => None,
        };
        out.push(byte.ok_or_else(not_list)?);
    }
    Ok(out)
}

fn pem(text: &[u8]) -> Result<Zeroizing<Vec<u8>>> {
    pem_rfc7468::decode_vec(text)
        .map(|(_label, der)| Zeroizing::new(der))
        .map_err(|_| {
            CryptError::Data(
                "the key is not a PEM block (or the PEM is encrypted or malformed)".into(),
            )
        })
}

/// Decodes a password file (UTF-16 by its BOM, else UTF-8) and drops one trailing line break.
fn password_text(bytes: &[u8]) -> Result<Zeroizing<String>> {
    let (encoding, body) = match encoding_rs::Encoding::for_bom(bytes) {
        Some((enc, bom_len)) => (enc, bytes.get(bom_len..).unwrap_or_default()),
        None => (encoding_rs::UTF_8, bytes),
    };
    // One copy, held wiped; a decoded (UTF-16) text is moved in, not copied.
    let mut text = Zeroizing::new(
        encoding
            .decode_without_bom_handling_and_without_replacement(body)
            .ok_or_else(|| {
                CryptError::Data(format!(
                    "the password file is not valid {}",
                    encoding.name()
                ))
            })?
            .into_owned(),
    );
    for end in ['\n', '\r'] {
        if text.ends_with(end) {
            text.pop();
        }
    }
    Ok(text)
}

/// `text` in UTF-16 in a buffer of its exact size: no growing, so no copy is left behind.
fn utf16(text: &str, unit: fn(u16) -> [u8; 2]) -> Vec<u8> {
    let mut out = Vec::with_capacity(text.encode_utf16().count() * 2);
    text.encode_utf16().for_each(|u| out.extend(unit(u)));
    out
}

fn password(bytes: &[u8], encoding: &TextEncoding) -> Result<Zeroizing<Vec<u8>>> {
    let text = password_text(bytes)?;
    let out = match encoding {
        TextEncoding::Utf8 => text.as_bytes().to_vec(),
        TextEncoding::Utf16Le => utf16(&text, u16::to_le_bytes),
        TextEncoding::Utf16Be => utf16(&text, u16::to_be_bytes),
        TextEncoding::CodePage(label) => {
            let enc = encoding_rs::Encoding::for_label_no_replacement(label.as_bytes())
                .ok_or_else(|| {
                    CryptError::Param(format!("unknown text encoding label {label:?}"))
                })?;
            // encoding_rs writes UTF-16 labels as UTF-8; those have their own variants.
            if enc.output_encoding() != enc {
                return Err(CryptError::Param(format!(
                    "use utf16Le or utf16Be instead of the label {label:?}"
                )));
            }
            let (encoded, _, unmappable) = enc.encode(&text);
            let encoded = Zeroizing::new(encoded.into_owned());
            if unmappable {
                return Err(CryptError::Data(format!(
                    "the password has characters that {} cannot write",
                    enc.name()
                )));
            }
            return Ok(encoded);
        }
    };
    Ok(Zeroizing::new(out))
}
