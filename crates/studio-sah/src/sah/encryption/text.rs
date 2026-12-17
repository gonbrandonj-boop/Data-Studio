//! A sealed index kept as text: the whole file base64 (OpenSSL's `-a`, a Fernet token) or hex, perhaps in lines.

use std::borrow::Cow;

use base64::Engine as _;
use base64::engine::general_purpose::{STANDARD, STANDARD_NO_PAD, URL_SAFE, URL_SAFE_NO_PAD};
use serde::{Deserialize, Serialize};

/// How the file's text holds the sealed bytes, so they are written back alike.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct TextForm {
    pub kind: TextKind,
    /// Characters a line, when the text is in lines.
    #[serde(default)]
    pub line: Option<usize>,
    #[serde(default)]
    pub crlf: bool,
    /// A line break after the last line.
    #[serde(default)]
    pub final_break: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub enum TextKind {
    Base64,
    Base64NoPad,
    Base64Url,
    Base64UrlNoPad,
    Hex,
    HexUpper,
    /// RFC 4648 base32, padded with `=`.
    Base32,
    Base32NoPad,
    /// Adobe's Ascii85 with no `<~ ~>` delimiters: a group of four zero bytes is `z`.
    Ascii85,
}

impl TextKind {
    pub fn name(self) -> &'static str {
        match self {
            Self::Base64 | Self::Base64NoPad => "base64",
            Self::Base64Url | Self::Base64UrlNoPad => "URL-safe base64",
            Self::Hex | Self::HexUpper => "hex",
            Self::Base32 | Self::Base32NoPad => "base32",
            Self::Ascii85 => "Ascii85",
        }
    }
}

/// The longest line [`TextForm::line`] may name.
const MAX_LINE: usize = 1 << 16;

impl TextForm {
    pub fn check(&self) -> Result<(), String> {
        match self.line {
            Some(n) if n == 0 || n > MAX_LINE => {
                Err(format!("a text line is 1 to {MAX_LINE} characters"))
            }
            _ => Ok(()),
        }
    }

    /// The bytes `file`'s text holds in this form; `None` when it does not hold them so.
    pub fn decode(&self, file: &[u8]) -> Option<Vec<u8>> {
        let text: Vec<u8> = file
            .iter()
            .copied()
            .filter(|b| !b.is_ascii_whitespace())
            .collect();
        match self.kind {
            TextKind::Base64 => STANDARD.decode(&text).ok(),
            TextKind::Base64NoPad => STANDARD_NO_PAD.decode(&text).ok(),
            TextKind::Base64Url => URL_SAFE.decode(&text).ok(),
            TextKind::Base64UrlNoPad => URL_SAFE_NO_PAD.decode(&text).ok(),
            TextKind::Hex | TextKind::HexUpper => hex::decode(&text).ok(),
            TextKind::Base32 => data_encoding::BASE32.decode(&text).ok(),
            TextKind::Base32NoPad => data_encoding::BASE32_NOPAD.decode(&text).ok(),
            TextKind::Ascii85 => a85_decode(&text),
        }
    }

    /// `bytes` written in this form.
    pub fn encode(&self, bytes: &[u8]) -> Vec<u8> {
        let text = match self.kind {
            TextKind::Base64 => STANDARD.encode(bytes),
            TextKind::Base64NoPad => STANDARD_NO_PAD.encode(bytes),
            TextKind::Base64Url => URL_SAFE.encode(bytes),
            TextKind::Base64UrlNoPad => URL_SAFE_NO_PAD.encode(bytes),
            TextKind::Hex => hex::encode(bytes),
            TextKind::HexUpper => hex::encode_upper(bytes),
            TextKind::Base32 => data_encoding::BASE32.encode(bytes),
            TextKind::Base32NoPad => data_encoding::BASE32_NOPAD.encode(bytes),
            TextKind::Ascii85 => a85_encode(bytes),
        };
        let brk: &[u8] = if self.crlf { b"\r\n" } else { b"\n" };
        let mut out = Vec::with_capacity(text.len() + text.len() / 32 + 2);
        match self.line {
            Some(n) => {
                for (i, line) in text.as_bytes().chunks(n).enumerate() {
                    if i > 0 {
                        out.extend_from_slice(brk);
                    }
                    out.extend_from_slice(line);
                }
            }
            None => out.extend_from_slice(text.as_bytes()),
        }
        if self.final_break {
            out.extend_from_slice(brk);
        }
        out
    }

    /// The forms `file`'s text may be in (none when it is not all text), each with the bytes it holds.
    pub fn of(file: &[u8]) -> Vec<(Self, Vec<u8>)> {
        let printable =
            |b: &u8| (0x21..0x7F).contains(b) || matches!(b, b'\r' | b'\n' | b' ' | b'\t');
        if file.len() < 32 || !file.iter().all(printable) {
            return Vec::new();
        }
        let crlf = file.windows(2).any(|w| w == b"\r\n");
        let lines: Vec<&[u8]> = file
            .split(|&b| b == b'\n')
            .map(|l| l.strip_suffix(b"\r").unwrap_or(l))
            .filter(|l| !l.is_empty())
            .collect();
        let line = (lines.len() > 1).then(|| lines[0].len());
        if line.is_some_and(|n| n > MAX_LINE) {
            return Vec::new();
        }
        let final_break = file.ends_with(b"\n");
        let upper = file.iter().any(u8::is_ascii_uppercase);
        let mut out: Vec<(Self, Vec<u8>)> = Vec::new();
        for kind in [
            if upper {
                TextKind::HexUpper
            } else {
                TextKind::Hex
            },
            TextKind::Base64,
            TextKind::Base64Url,
            TextKind::Base64NoPad,
            TextKind::Base64UrlNoPad,
        ] {
            let form = Self {
                kind,
                line,
                crlf,
                final_break,
            };
            // Only a form that writes the same text back is the file's.
            if let Some(bytes) = form.decode(file)
                && form.encode(&bytes) == file
                && !out.iter().any(|(_, b)| *b == bytes)
            {
                out.push((form, bytes));
            }
        }
        out
    }
}

/// Ascii85 (Adobe's, as Python's `base64.a85encode`): each 4 bytes a base-85 number in 5 characters from `!`, all
/// zeros `z`; a last group of n bytes, padded with zeros, its first n + 1 characters.
fn a85_encode(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() / 4 * 5 + 5);
    for group in bytes.chunks(4) {
        let mut word = [0u8; 4];
        word[..group.len()].copy_from_slice(group);
        let mut n = u32::from_be_bytes(word);
        if n == 0 && group.len() == 4 {
            out.push('z');
            continue;
        }
        let mut digits = [0u8; 5];
        for d in digits.iter_mut().rev() {
            *d = b'!' + (n % 85) as u8;
            n /= 85;
        }
        out.extend(digits[..=group.len()].iter().map(|&d| char::from(d)));
    }
    out
}

/// The bytes Ascii85 `text` holds; `None` when it is not Ascii85 (a character outside `!`..`u` but a group's `z`, a
/// group past 32 bits, a last group of one character).
fn a85_decode(text: &[u8]) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(text.len() / 5 * 4 + 4);
    let mut group = Vec::with_capacity(5);
    for &c in text {
        match c {
            b'z' if group.is_empty() => out.extend_from_slice(&[0; 4]),
            b'!'..=b'u' => {
                group.push(c - b'!');
                if group.len() == 5 {
                    out.extend(a85_word(&group)?);
                    group.clear();
                }
            }
            _ => return None,
        }
    }
    match group.len() {
        0 => {}
        1 => return None,
        n => {
            // Padded with the highest digit, the first n - 1 bytes are the group's.
            group.resize(5, 84);
            out.extend(&a85_word(&group)?[..n - 1]);
        }
    }
    Some(out)
}

fn a85_word(digits: &[u8]) -> Option<[u8; 4]> {
    let n = digits
        .iter()
        .try_fold(0u32, |n, &d| n.checked_mul(85)?.checked_add(u32::from(d)))?;
    Some(n.to_be_bytes())
}

/// The sealed bytes of `file` under an optional text form.
pub(crate) fn inner(form: Option<TextForm>, file: &[u8]) -> Option<Cow<'_, [u8]>> {
    match form {
        None => Some(Cow::Borrowed(file)),
        Some(f) => f.decode(file).map(Cow::Owned),
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn text_forms_read_and_write_alike() {
        let bytes: Vec<u8> = (0..=255u8).cycle().take(300).collect();
        let lines = base64::engine::general_purpose::STANDARD
            .encode(&bytes)
            .as_bytes()
            .chunks(64)
            .map(|l| String::from_utf8(l.to_vec()).unwrap())
            .collect::<Vec<_>>()
            .join("\n")
            + "\n";
        let forms = TextForm::of(lines.as_bytes());
        let (form, back) = &forms[0];
        assert_eq!(form.kind, TextKind::Base64);
        assert_eq!(form.line, Some(64));
        assert_eq!(*back, bytes);
        assert_eq!(form.encode(back), lines.as_bytes());
        let url = URL_SAFE.encode(&bytes);
        assert!(
            TextForm::of(url.as_bytes())
                .iter()
                .any(|(f, b)| f.kind == TextKind::Base64Url && *b == bytes)
        );
        assert!(TextForm::of(&[0u8; 64]).is_empty());
    }

    /// Ascii85 and base32 as CPython's `base64.a85encode` and `b32encode` write them.
    #[test]
    fn ascii85_and_base32_match_the_reference() {
        let form = |kind| TextForm {
            kind,
            line: None,
            crlf: false,
            final_break: false,
        };
        for (plain, a85, b32) in [
            ("68", "BE", "NA======"),
            ("6865", "BOq", "NBSQ===="),
            ("68656c", "BOtu", "NBSWY==="),
            ("68656c6c", "BOu!r", "NBSWY3A="),
            ("68656c6c6f", "BOu!rDZ", "NBSWY3DP"),
            ("00000000", "z", "AAAAAAA="),
            ("0000000001", "z!<", "AAAAAAAB"),
            ("fafbfcfdfeffffff", "qYU3hrr<#u", "7L57Z7P677776==="),
        ] {
            let plain = hex::decode(plain).unwrap();
            for (kind, text) in [(TextKind::Ascii85, a85), (TextKind::Base32, b32)] {
                assert_eq!(form(kind).encode(&plain), text.as_bytes());
                assert_eq!(form(kind).decode(text.as_bytes()).unwrap(), plain);
            }
        }
        // Past 32 bits, a lone last character, a stray `z` or `~`: not Ascii85.
        for bad in ["s8W-\"", "BOu!rD", "BOzu", "BE~>"] {
            assert!(
                form(TextKind::Ascii85).decode(bad.as_bytes()).is_none(),
                "{bad}"
            );
        }
    }
}
