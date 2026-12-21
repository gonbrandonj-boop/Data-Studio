//! A KTX 2.0 file read to look at, by the Khronos specification (KTX File Format 2.0, sections 3.1 to 3.9): the
//! header, the level index and the levels' bytes. Nothing here writes one.
//!
//! Read: one 2D picture (no array, cube or volume), not supercompressed, in RGBA8, BGRA8 or a BC1, BC2, BC3, BC4,
//! BC5 or BC7 block format. Anything else is refused by name. No old client holds a KTX2 file; this is for a texture
//! made by today's tools, looked at before it is converted.

use super::import::{Image, Stored};
use super::ktx2::{TexFormat, check_size, full_mip_count, level_size};
use crate::error::{FormatError, Result};

/// The 12 bytes every KTX 2.0 file starts with (section 3.1).
pub const IDENTIFIER: [u8; 12] = [
    0xAB, b'K', b'T', b'X', b' ', b'2', b'0', 0xBB, b'\r', b'\n', 0x1A, b'\n',
];
/// The header and its index, before the level index (sections 3.2 to 3.8).
const HEADER: usize = 80;
/// One entry of the level index: where the level is, its length there and its length unpacked.
const LEVEL_ENTRY: usize = 24;

fn bad(what: impl std::fmt::Display) -> FormatError {
    FormatError::invalid(format!("KTX2: {what}"))
}

/// Whether `bytes` start as a KTX 2.0 file.
pub fn is(bytes: &[u8]) -> bool {
    bytes.starts_with(&IDENTIFIER)
}

/// How a `vkFormat` is stored: the studio's format, whether its bytes are blue first, and whether its colours are
/// sRGB (else linear). `None` for a format not read here.
fn format_of(vk: u32) -> Option<(TexFormat, bool, bool)> {
    Some(match vk {
        37 => (TexFormat::Rgba8, false, false),
        43 => (TexFormat::Rgba8, false, true),
        44 => (TexFormat::Rgba8, true, false),
        50 => (TexFormat::Rgba8, true, true),
        131 | 133 => (TexFormat::Bc1, false, false),
        132 | 134 => (TexFormat::Bc1, false, true),
        135 => (TexFormat::Bc2, false, false),
        136 => (TexFormat::Bc2, false, true),
        137 => (TexFormat::Bc3, false, false),
        138 => (TexFormat::Bc3, false, true),
        139 => (TexFormat::Bc4, false, false),
        141 => (TexFormat::Bc5, false, false),
        145 => (TexFormat::Bc7, false, false),
        146 => (TexFormat::Bc7, false, true),
        _ => return None,
    })
}

fn u32_at(bytes: &[u8], at: usize) -> u32 {
    u32::from_le_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]])
}

fn u64_at(bytes: &[u8], at: usize) -> u64 {
    (u64::from(u32_at(bytes, at + 4)) << 32) | u64::from(u32_at(bytes, at))
}

/// The value of the key `KTXorientation` (section 5.2), when the file's key and value data hold it.
fn orientation(bytes: &[u8]) -> Option<String> {
    let (at, length) = (u32_at(bytes, 56) as usize, u32_at(bytes, 60) as usize);
    let mut data = bytes.get(at..at.checked_add(length)?)?;
    while data.len() >= 4 {
        let size = u32_at(data, 0) as usize;
        let pair = data.get(4..4usize.checked_add(size)?)?;
        if let Some(value) = pair.strip_prefix(b"KTXorientation\0") {
            let value = value.strip_suffix(&[0]).unwrap_or(value);
            return Some(String::from_utf8_lossy(value).into_owned());
        }
        // Each pair is padded to four bytes.
        data = data.get(4 + size.next_multiple_of(4)..)?;
    }
    None
}

/// Reads a KTX 2.0 file: every level it stores, the largest first, and its kind in words (format, colour space, levels,
/// and how its rows lie when not top row first).
pub fn read(bytes: &[u8]) -> Result<Image> {
    if !is(bytes) {
        return Err(bad("the file does not start as one"));
    }
    if bytes.len() < HEADER {
        return Err(bad("the file is cut before its header ends"));
    }
    let field = |n: usize| u32_at(bytes, 12 + n * 4);
    let (vk, width, height, depth) = (field(0), field(2), field(3), field(4));
    let (layers, faces, levels, packed) = (field(5), field(6), field(7), field(8));
    if packed != 0 {
        let scheme = match packed {
            1 => "BasisLZ",
            2 => "Zstandard",
            3 => "ZLIB",
            _ => "a scheme of its maker",
        };
        return Err(bad(format!(
            "its levels are packed again with {scheme}, which is not unpacked here"
        )));
    }
    if depth != 0 || layers != 0 || faces != 1 {
        return Err(bad(
            "it is a volume, an array or a cube map: one flat picture is read here",
        ));
    }
    let (format, blue_first, srgb) = format_of(vk).ok_or_else(|| match vk {
        0 => bad("it names no format (a Basis Universal texture): it is not unpacked here"),
        143 | 144 => bad("BC6H (HDR) is not read here"),
        _ => bad(format!(
            "its format (Vulkan format {vk}) is not one read here: RGBA8, BGRA8, BC1, BC2, BC3, BC4, BC5 and BC7 are"
        )),
    })?;
    check_size(format, width, height).map_err(|e| bad(format!("{width}x{height}: {e}")))?;
    // No level count: one level, and whoever loads it makes the rest (section 3.7).
    let count = levels.max(1);
    if count > full_mip_count(width, height) {
        return Err(bad(format!(
            "{count} levels are more than a picture of {width}x{height} has"
        )));
    }
    let mut stored = Vec::with_capacity(count as usize);
    for n in 0..count {
        let entry = HEADER + n as usize * LEVEL_ENTRY;
        if bytes.len() < entry + LEVEL_ENTRY {
            return Err(bad("the file is cut inside its list of levels"));
        }
        let (at, length) = (u64_at(bytes, entry), u64_at(bytes, entry + 8));
        let (w, h) = level_size(width, height, n);
        let want = match format {
            TexFormat::Rgba8 => w as usize * h as usize * 4,
            _ => format.level_bytes(w, h),
        };
        if length != want as u64 {
            return Err(bad(format!(
                "level {n} ({w}x{h}) holds {length} bytes where {want} are due"
            )));
        }
        let level = usize::try_from(at)
            .ok()
            .and_then(|at| bytes.get(at..at.checked_add(want)?))
            .ok_or_else(|| bad(format!("level {n} lies past the end of the file")))?;
        let mut level = level.to_vec();
        if blue_first {
            level
                .as_chunks_mut::<4>()
                .0
                .iter_mut()
                .for_each(|p| p.swap(0, 2));
        }
        stored.push(level);
    }
    let rows = match orientation(bytes).as_deref() {
        None | Some("rd") => String::new(),
        Some(other) => format!(", rows stored as \"{other}\" (shown as stored, not turned)"),
    };
    let kind = format!(
        "KTX2 {}{}, {} colours, {}{rows}",
        format.name(),
        if blue_first { " (blue first)" } else { "" },
        if srgb { "sRGB" } else { "linear" },
        match levels {
            0 => "1 level, the rest left to the loader".to_owned(),
            1 => "1 level".to_owned(),
            n => format!("{n} levels"),
        }
    );
    Ok(Image {
        width,
        height,
        stored: match format {
            TexFormat::Rgba8 => Stored::Rgba(stored),
            _ => Stored::Blocks {
                format,
                levels: stored,
            },
        },
        kind,
    })
}
