//! The names a client's files have: Windows ANSI bytes, parts split by `\`. Comparing always works on those bytes, never
//! on a re-encoded string; for display they are decoded as Windows-1252.

use crate::crypto::sha256;

/// Upper-cases ASCII `a`..`z` and nothing else.
pub fn fold(name: &[u8]) -> Vec<u8> {
    name.to_ascii_uppercase()
}

/// The part after the last backslash.
pub fn basename(path: &[u8]) -> &[u8] {
    match path.iter().rposition(|&b| b == b'\\') {
        Some(at) => &path[at + 1..],
        None => path,
    }
}

/// The last directory name of `name`, empty for a name with no folder. Case is kept as the name spells it.
pub fn folder_of(name: &[u8]) -> &[u8] {
    match name.iter().rposition(|&b| b == b'\\') {
        Some(slash) => basename(&name[..slash]),
        None => &[],
    }
}

/// Windows' device names a name part's stem may not be, beside `COM1`-`COM9` and `LPT1`-`LPT9`. The one list for every
/// name the studio writes, extracts or copies out.
const DEVICES: [&[u8]; 6] = [b"CON", b"PRN", b"AUX", b"NUL", b"CONIN$", b"CONOUT$"];

/// Why `path` cannot be a file's name, or `None` when it can: at most 240 bytes and 32 folders, no character Windows
/// refuses, no empty part or one that ends in a dot or a space, and no device name ([`DEVICES`]).
pub fn name_problem(path: &[u8]) -> Option<&'static str> {
    if path.is_empty() || path.len() > 240 {
        return Some("invalid file name");
    }
    if path
        .iter()
        .any(|&ch| ch < 32 || ch == 127 || b"<>:\"/|?*".contains(&ch))
    {
        return Some("invalid file name");
    }
    let mut depth = 0usize;
    for part in path.split(|&b| b == b'\\') {
        depth += 1;
        if depth > 32 || part.is_empty() || matches!(part.last(), Some(b'.' | b' ')) {
            return Some("unsafe file name");
        }
        let stem = match part.iter().position(|&b| b == b'.') {
            Some(dot) => &part[..dot],
            None => part,
        };
        // `CON .txt` is CON to Windows.
        let upper = stem.trim_ascii_end().to_ascii_uppercase();
        // Windows-1252's superscript ¹ ² ³ are digits to Windows.
        let reserved = DEVICES.contains(&upper.as_slice())
            || (upper.len() == 4
                && (upper.starts_with(b"COM") || upper.starts_with(b"LPT"))
                && matches!(upper[3], b'1'..=b'9' | 0xB9 | 0xB2 | 0xB3));
        if reserved {
            return Some("reserved file name");
        }
    }
    None
}

/// Whether `name` is one file's name with no folder: nothing [`name_problem`] refuses, and no `\`. So it cannot lead
/// out of the folder it is joined to, name a device, or be another file's name to Windows.
pub fn plain_name(name: &[u8]) -> bool {
    !name.contains(&b'\\') && name_problem(name).is_none()
}

/// The number a name is looked up by: the same for two spellings that differ only in ASCII case.
pub fn id_of(name: &[u8]) -> u64 {
    let digest = sha256(&fold(name));
    let mut first = [0u8; 8];
    first.copy_from_slice(&digest[..8]);
    u64::from_le_bytes(first)
}

/// ANSI bytes as text for display (Windows-1252; never fails).
pub fn decode_ansi(bytes: &[u8]) -> String {
    let (text, _, _) = encoding_rs::WINDOWS_1252.decode(bytes);
    text.into_owned()
}

/// Text as ANSI bytes, or `None` when a character has no Windows-1252 byte.
pub fn encode_ansi(text: &str) -> Option<Vec<u8>> {
    let (bytes, _, unmappable) = encoding_rs::WINDOWS_1252.encode(text);
    (!unmappable).then(|| bytes.into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fold_only_touches_ascii_lowercase() {
        assert_eq!(fold(b"Item\\item.SData"), b"ITEM\\ITEM.SDATA");
        assert_eq!(fold(&[0xe9, b'a']), vec![0xe9, b'A']);
    }

    #[test]
    fn basename_takes_text_after_last_backslash() {
        assert_eq!(basename(b"a\\b\\c.dds"), b"c.dds");
        assert_eq!(basename(b"c.dds"), b"c.dds");
        assert_eq!(basename(b"a\\"), b"");
    }

    #[test]
    fn folder_of_is_the_last_directory_name() {
        assert_eq!(folder_of(b"Entity\\Texture\\x.dds"), b"Texture");
        assert_eq!(folder_of(b"tables\\item.tbl"), b"tables");
        assert_eq!(folder_of(b"item.tbl"), b"");
    }

    #[test]
    fn name_rules_match_the_game_reader() {
        assert_eq!(name_problem(b"interface\\icon\\a.dds"), None);
        assert!(name_problem(b"").is_some());
        assert!(name_problem(b"a/b").is_some());
        assert!(name_problem(b"a:b").is_some());
        assert!(name_problem(b"..\\x").is_some());
        assert!(name_problem(b"a\\\\b").is_some());
        assert!(name_problem(b"dir.\\x").is_some());
        assert!(name_problem(b"x\\CON.txt").is_some());
        assert!(name_problem(b"x\\com1").is_some());
        assert_eq!(name_problem(b"x\\com0"), None);
        assert_eq!(name_problem(b"x\\console.txt"), None);
        assert!(name_problem(&[b'a'; 241]).is_some());
        assert!(name_problem(b"a\tb").is_some());
    }

    /// Windows' other device names (CONIN$, CONOUT$, COM¹-³ and LPT¹-³ in Windows-1252), and a
    /// device name whose stem ends in spaces (`CON .txt`), are reserved too, so neither extraction nor an outside copy
    /// makes them.
    #[test]
    fn windows_other_device_names_are_reserved_too() {
        for name in [
            b"x\\CONIN$.txt".as_slice(),
            b"conout$",
            b"x\\COM\xb9.txt",
            b"Com\xb2",
            b"x\\LPT\xb3.dds",
            b"x\\CON .txt",
            b"aux  .ini\\x.ini",
        ] {
            assert_eq!(name_problem(name), Some("reserved file name"), "{name:?}");
        }
        assert_eq!(name_problem(b"x\\COM\xb4.txt"), None);
        assert_eq!(name_problem(b"x\\con x.txt"), None);
        assert_eq!(name_problem(b"x\\conin.txt"), None);
    }

    #[test]
    fn ansi_round_trip_and_refusal() {
        assert_eq!(
            encode_ansi("café").map(|b| decode_ansi(&b)),
            Some("café".to_owned())
        );
        assert_eq!(encode_ansi("日本"), None);
    }
}
