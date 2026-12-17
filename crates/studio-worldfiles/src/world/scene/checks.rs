//! The value checks the world loaders share, with the client's exact messages: the legacy reader's reference and
//! scalar checks, and asset-name validation.

/// `ValidateAssetName(std::filesystem::path(name))` on the name's bytes: not empty,
/// relative (no leading separator, no drive), no `:` or NUL; every component of the path's iteration (both separators
/// split, repeated separators collapse, a trailing separator yields one empty component) non-empty, not `.`/`..`, not
/// ending in `.` or space, free of `< > " | ? *`. Bytes from 0x80 are taken one byte per character, which is what a
/// single-byte ANSI code page gives; a double-byte ANSI code page whose trail byte is `\` is not modelled.
pub fn validate_asset_name(name: &[u8]) -> Result<(), &'static str> {
    let separator = |b: u8| b == b'\\' || b == b'/';
    if name.is_empty() || separator(name[0]) || name.contains(&b':') || name.contains(&0) {
        return Err("Asset name must be a relative path without streams");
    }
    let mut parts: Vec<&[u8]> = name
        .split(|&b| separator(b))
        .filter(|p| !p.is_empty())
        .collect();
    if name.last().copied().is_some_and(separator) {
        parts.push(&[]);
    }
    for p in parts {
        let bad = p.is_empty()
            || p == b"."
            || p == b".."
            || matches!(p.last(), Some(b'.' | b' '))
            || p.iter()
                .any(|b| matches!(b, b'<' | b'>' | b'"' | b'|' | b'?' | b'*'));
        if bad {
            return Err("Invalid asset path component");
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn asset_names_follow_validate_asset_name() {
        for ok in [
            &b"A1_Grass.dds"[..],
            b"sub\\x.smod",
            b"sub/x.smod",
            b"a\\\\b",
            b".hidden",
            b"x.y.z",
        ] {
            assert_eq!(validate_asset_name(ok), Ok(()), "{ok:?}");
        }
        let root = Err("Asset name must be a relative path without streams");
        for bad in [&b""[..], b"\\x", b"/x", b"C:x", b"a:b.smod", b"a\0b"] {
            assert_eq!(validate_asset_name(bad), root, "{bad:?}");
        }
        let part = Err("Invalid asset path component");
        for bad in [
            &b"..\\A1_x.dds"[..],
            b"x\\..\\y.wav",
            b"a.",
            b"a ",
            b"a\\",
            b"a\\.\\b",
            b"a<b",
            b"a|b",
            b"q?",
            b"st*r",
            b"\"q\"",
        ] {
            assert_eq!(validate_asset_name(bad), part, "{bad:?}");
        }
    }
}
