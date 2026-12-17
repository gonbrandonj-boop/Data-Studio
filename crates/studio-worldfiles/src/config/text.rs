//! Bytes to editable text and back, and positions in that text.
//!
//! The editor works on the decoded text, so every byte the file holds must come back unchanged when the text is
//! encoded again: a byte order mark stays in the text as U+FEFF (each kind's validator then treats it as the client's
//! reader does), UTF-16LE is recognised by its FF FE mark (the only Unicode form the Win32 profile API reads, measured
//! with `GetPrivateProfileStringW` on Windows 10.0.26100), and bytes that are not UTF-8 are shown through
//! Windows-1252, which maps every byte to one character and back.
//!
//! Positions: lines are 1-based and split at CR LF, CR and LF (as the editor splits them); columns are 1-based and
//! count UTF-16 code units of the decoded line, as the editor and the client's wide strings count characters.

use serde::Serialize;

/// How the file's bytes became text.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum TextEncoding {
    /// Valid UTF-8 (a UTF-8 byte order mark, if any, is the text's leading U+FEFF).
    Utf8,
    /// UTF-16 little-endian after an FF FE mark (the mark is the text's leading U+FEFF).
    Utf16Le,
    /// Not UTF-8: every byte shown as its Windows-1252 character, so saving writes the same bytes back.
    Windows1252,
}

/// A file decoded for editing.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DecodedText {
    pub text: String,
    pub encoding: TextEncoding,
    /// True when the file started with a byte order mark (kept in `text` as U+FEFF).
    pub bom: bool,
    /// For `Windows1252`: the byte offset of the first byte that is not valid UTF-8.
    pub invalid_utf8_at: Option<usize>,
}

const UTF8_BOM: &[u8] = b"\xEF\xBB\xBF";

/// Decodes a configuration file for editing. Never fails: any byte sequence becomes text that encodes back to it.
pub fn decode_text(bytes: &[u8]) -> DecodedText {
    if bytes.len() >= 2 && bytes[0] == 0xFF && bytes[1] == 0xFE {
        // UTF-16LE with its mark; an odd last byte or an unpaired surrogate cannot round-trip, so such a file is shown
        // as bytes instead.
        if bytes.len().is_multiple_of(2) {
            let units: Vec<u16> = bytes
                .as_chunks::<2>()
                .0
                .iter()
                .map(|c| u16::from_le_bytes([c[0], c[1]]))
                .collect();
            if let Ok(text) = String::from_utf16(&units) {
                return DecodedText {
                    text,
                    encoding: TextEncoding::Utf16Le,
                    bom: true,
                    invalid_utf8_at: None,
                };
            }
        }
    }
    match std::str::from_utf8(bytes) {
        Ok(text) => DecodedText {
            text: text.to_owned(),
            encoding: TextEncoding::Utf8,
            bom: bytes.starts_with(UTF8_BOM),
            invalid_utf8_at: None,
        },
        Err(e) => {
            // Without BOM sniffing: `decode` would turn EF BB BF or FF FE into UTF-8 or UTF-16 decoding with U+FFFD
            // replacements, which do not encode back. Each byte is one Windows-1252 character, as the ANSI reader
            // of the measuring machine sees it.
            let (text, _) = encoding_rs::WINDOWS_1252.decode_without_bom_handling(bytes);
            DecodedText {
                text: text.into_owned(),
                encoding: TextEncoding::Windows1252,
                bom: bytes.starts_with(UTF8_BOM),
                invalid_utf8_at: Some(e.valid_up_to()),
            }
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;

    #[test]
    fn utf8_with_bom_keeps_the_mark() {
        let bytes = b"\xEF\xBB\xBF[Text]\r\nLanguage=es\r\n";
        let d = decode_text(bytes);
        assert_eq!(d.encoding, TextEncoding::Utf8);
        assert!(d.bom);
        assert!(d.text.starts_with('\u{FEFF}'));
    }

    #[test]
    fn utf16le_and_ansi_decode() {
        let utf16: Vec<u8> = [0xFF, 0xFE]
            .into_iter()
            .chain(
                "[T]\r\nA=\u{e9}\r\n"
                    .encode_utf16()
                    .flat_map(u16::to_le_bytes),
            )
            .collect();
        let d = decode_text(&utf16);
        assert_eq!(d.encoding, TextEncoding::Utf16Le);
        let ansi: Vec<u8> = (0u8..=255).collect();
        let d = decode_text(&ansi);
        assert_eq!(d.encoding, TextEncoding::Windows1252);
        assert_eq!(d.invalid_utf8_at, Some(128));
        // A UTF-8 byte order mark before bytes that are not UTF-8, or FF FE with an odd length, is not a mark here:
        // every byte stays one character, so the file saves back unchanged.
        for bytes in [
            &b"\xEF\xBB\xBF[Text]\r\nA=caf\xe9\r\n"[..],
            b"\xFF\xFE[\x00T",
        ] {
            let d = decode_text(bytes);
            assert_eq!(d.encoding, TextEncoding::Windows1252);
            assert_eq!(d.text.chars().count(), bytes.len());
        }
    }
}
