//! Text shown in and typed into cells. Two kinds of text live in table files:
//! `string` fields hold UTF-8 (the client rejects invalid UTF-8), and `[ubyte]` text fields hold client code-page
//! bytes that must round-trip byte for byte. Bytes that do not survive a decode/encode round trip in the chosen
//! code page, or that hold control characters, are shown and typed as `#` followed by hex bytes (`#00 41`), the
//! convention of the client's own table editor.

use encoding_rs::Encoding;

use crate::error::{FormatError, Result};

/// The code pages offered for `[ubyte]` text, by WHATWG name, which is what [`CodePage::label`] gives.
pub const CODE_PAGES: &[(&str, &str)] = &[
    ("windows-1252", "Western European (1252)"),
    ("windows-1250", "Central European (1250)"),
    ("windows-1251", "Cyrillic (1251)"),
    ("windows-1253", "Greek (1253)"),
    ("windows-1254", "Turkish (1254)"),
    ("windows-874", "Thai (874)"),
    ("windows-1258", "Vietnamese (1258)"),
    ("EUC-KR", "Korean (949)"),
    ("Shift_JIS", "Japanese (932)"),
    ("GBK", "Simplified Chinese (936)"),
    ("Big5", "Traditional Chinese (950)"),
    // No old client is known to write it; a table someone converted is read in it all the same.
    ("UTF-8", "Unicode (UTF-8)"),
];

/// A code page for `[ubyte]` text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CodePage(&'static Encoding);

impl Default for CodePage {
    fn default() -> Self {
        Self(encoding_rs::WINDOWS_1252)
    }
}

impl CodePage {
    pub fn from_label(label: &str) -> Result<Self> {
        if !CODE_PAGES
            .iter()
            .any(|(l, _)| l.eq_ignore_ascii_case(label))
        {
            return Err(FormatError::invalid(format!("unknown code page {label}")));
        }
        Encoding::for_label(label.as_bytes())
            .map(Self)
            .ok_or_else(|| FormatError::invalid(format!("unknown code page {label}")))
    }

    pub fn label(&self) -> &'static str {
        self.0.name()
    }

    /// The bytes as text, a byte sequence the code page lacks as U+FFFD (how the client's `AnsiWide` reads names).
    pub fn decode_lossy(&self, bytes: &[u8]) -> String {
        self.0.decode_without_bom_handling(bytes).0.into_owned()
    }

    /// The bytes as text when they decode and re-encode to exactly the same bytes and hold no control characters
    /// other than tab, CR and LF; otherwise `None`.
    pub fn decode_exact(&self, bytes: &[u8]) -> Option<String> {
        let text = self
            .0
            .decode_without_bom_handling_and_without_replacement(bytes)?;
        if has_controls(&text) {
            return None;
        }
        let (back, _, errors) = self.0.encode(&text);
        (!errors && back.as_ref() == bytes).then(|| text.into_owned())
    }

    /// Encodes typed text; refuses characters the code page cannot hold.
    pub fn encode_exact(&self, text: &str) -> Result<Vec<u8>> {
        let (bytes, _, errors) = self.0.encode(text);
        if errors {
            return Err(FormatError::invalid(format!(
                "the text has characters {} cannot hold; type them as #hex bytes",
                self.0.name()
            )));
        }
        Ok(bytes.into_owned())
    }
}

fn has_controls(text: &str) -> bool {
    text.chars()
        .any(|c| c.is_control() && !matches!(c, '\t' | '\n' | '\r'))
}

/// True when `text` is the hex form (`#` then whitespace-separated pairs of hex digits, or `#` alone).
pub fn is_hex_form(text: &str) -> bool {
    let Some(rest) = text.strip_prefix('#') else {
        return false;
    };
    let digits: String = rest.chars().filter(|c| !c.is_whitespace()).collect();
    digits.len().is_multiple_of(2) && digits.chars().all(|c| c.is_ascii_hexdigit())
}

/// The hex form of `bytes`.
pub fn hex_form(bytes: &[u8]) -> String {
    let mut out = String::from("#");
    for (i, b) in bytes.iter().enumerate() {
        if i > 0 {
            out.push(' ');
        }
        out.push_str(&format!("{b:02X}"));
    }
    out
}

fn parse_hex_form(text: &str) -> Result<Vec<u8>> {
    let digits: String = text[1..].chars().filter(|c| !c.is_whitespace()).collect();
    (0..digits.len())
        .step_by(2)
        .map(|i| {
            u8::from_str_radix(&digits[i..i + 2], 16)
                .map_err(|_| FormatError::invalid("bad hex byte".to_owned()))
        })
        .collect()
}

/// Code-page text for display: the text, or the hex form when it does not round-trip (or would read as hex).
pub fn show_codepage(bytes: &[u8], page: CodePage) -> String {
    match page.decode_exact(bytes) {
        Some(text) if !is_hex_form(&text) => text,
        _ => hex_form(bytes),
    }
}

/// UTF-8 text for display: the text, or the hex form when it is not valid UTF-8 or holds control characters.
pub fn show_utf8(bytes: &[u8]) -> String {
    match std::str::from_utf8(bytes) {
        Ok(text) if !has_controls(text) && !is_hex_form(text) => text.to_owned(),
        _ => hex_form(bytes),
    }
}

/// Parses typed code-page text (hex form or text).
pub fn parse_codepage(text: &str, page: CodePage) -> Result<Vec<u8>> {
    if is_hex_form(text) {
        return parse_hex_form(text);
    }
    page.encode_exact(text)
}

/// Parses typed UTF-8 text (hex form or text). The hex form must still be valid UTF-8: the client rejects any
/// other string (`Wide`, `MB_ERR_INVALID_CHARS`).
pub fn parse_utf8(text: &str) -> Result<Vec<u8>> {
    if is_hex_form(text) {
        let bytes = parse_hex_form(text)?;
        if std::str::from_utf8(&bytes).is_err() {
            return Err(FormatError::invalid(
                "those bytes are not valid UTF-8; the client rejects such text".to_owned(),
            ));
        }
        return Ok(bytes);
    }
    Ok(text.as_bytes().to_vec())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codepage_text_round_trips_or_falls_back_to_hex() {
        let page = CodePage::default();
        assert_eq!(show_codepage(b"Sword", page), "Sword");
        assert_eq!(show_codepage(&[0x41, 0x00, 0x42], page), "#41 00 42");
        assert_eq!(
            show_codepage(b"#41", page),
            "#23 34 31",
            "literal hex-looking text stays unambiguous"
        );
        for bytes in [&b"Caf\xe9"[..], &[0u8, 255, 0x81], b"#41", b""] {
            let shown = show_codepage(bytes, page);
            assert_eq!(
                parse_codepage(&shown, page).ok().as_deref(),
                Some(bytes),
                "{shown}"
            );
        }
    }

    #[test]
    fn utf8_rejects_invalid_hex_bytes() {
        assert!(parse_utf8("#FF").is_err());
        assert_eq!(parse_utf8("#41 42").ok(), Some(b"AB".to_vec()));
        assert_eq!(show_utf8("héllo".as_bytes()), "héllo");
        assert_eq!(show_utf8(&[0xFF]), "#FF");
    }

    /// The window's lists find the page chosen by its label.
    #[test]
    fn each_page_is_offered_by_the_label_it_answers_with() {
        for (label, _) in CODE_PAGES {
            let page = CodePage::from_label(label).ok();
            assert_eq!(page.map(|p| p.label()), Some(*label));
        }
    }

    #[test]
    fn korean_code_page_is_available() {
        let page = CodePage::from_label("euc-kr").ok();
        let bytes = page.and_then(|p| p.encode_exact("검").ok());
        assert_eq!(bytes.as_deref().map(<[u8]>::len), Some(2));
    }
}
