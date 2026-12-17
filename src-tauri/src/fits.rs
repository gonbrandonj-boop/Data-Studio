//! What the game can read in the place of an entry: the check before a file replaces one.
//!
//! The game takes a texture from its bytes, not from its name, so a `.tga` may stand in for a `.dds`. Which pictures it
//! takes depends on who asks for the name ([`takes`]).

use studio_formats::archive::ClientArchive;
use studio_formats::file_name::decode_ansi;
use studio_formats::sound;
use studio_formats::texture::import;
use studio_formats::texture::legacy_write::{Form, Own};

/// The most a picture read by Windows' own decoders may hold (`DecodeInterfaceImage`).
const IMAGE_FILE: usize = 16 * 1024 * 1024;
const IMAGE_SIDE: u32 = 4096;
const IMAGE_PIXELS: u64 = 32 * 1024 * 1024;

/// The name the game asks for entry `index` by, when it is known.
pub(crate) fn asked_name(pack: &ClientArchive, index: usize) -> Option<String> {
    pack.entry_name_bytes(index).map(decode_ansi)
}

/// The kind of picture `bytes` are, as an extension, told as the game tells it.
pub(crate) fn picture(bytes: &[u8]) -> Option<&'static str> {
    match bytes {
        [b'D', b'D', b'S', b' ', ..] => Some("dds"),
        [b'B', b'M', ..] => Some("bmp"),
        [0xFF, 0xD8, 0xFF, ..] => Some("jpg"),
        [0x89, b'P', b'N', b'G', ..] => Some("png"),
        [_, 0, 2 | 10, ..] => Some("tga"),
        _ => None,
    }
}

/// The picture `bytes` are ([`picture`]), in words from the header fields `DecodeSceneTexture` reads:
/// a DDS's codec (or its RGB bits), cube map, size and mip levels; a TGA's type, bits
/// and size; a BMP's bits and size (the Inspector names them). `None` for no picture, or a cut
/// header.
pub(crate) fn picture_words(b: &[u8]) -> Option<String> {
    let header = |len: usize| (b.len() >= len).then_some(());
    Some(match picture(b)? {
        "dds" => {
            header(128)?;
            let codec = match word(b, 80) & 4 != 0 {
                true => String::from_utf8_lossy(&b[84..88])
                    .trim_end_matches('\0')
                    .to_owned(),
                false => format!("RGB {}-bit", word(b, 88)),
            };
            // DDSCAPS2_CUBEMAP; the game takes no cube map.
            let cube = if word(b, 112) & 0x200 != 0 {
                " cube map (the game does not load it)"
            } else {
                ""
            };
            let mips = word(b, 28).max(1);
            let s = if mips == 1 { "" } else { "s" };
            format!(
                "DDS {codec}{cube} · {} x {} · {mips} mip level{s}",
                word(b, 16),
                word(b, 12)
            )
        }
        "tga" => {
            header(18)?;
            let kind = match b[2] {
                2 => "type 2 (uncompressed)",
                _ => "type 10 (run-length)",
            };
            format!(
                "TGA {kind} · {}-bit · {} x {}",
                b[16],
                short(b, 12),
                short(b, 14)
            )
        }
        "bmp" => {
            header(30)?;
            let height = word(b, 22).cast_signed().unsigned_abs();
            format!(
                "BMP {}-bit · {} x {height}",
                short(b, 28),
                word(b, 18).cast_signed()
            )
        }
        other => other.to_ascii_uppercase(),
    })
}

fn word(bytes: &[u8], at: usize) -> u32 {
    let word = bytes.get(at..at + 4).and_then(|w| w.try_into().ok());
    word.map_or(0, u32::from_le_bytes)
}

fn short(bytes: &[u8], at: usize) -> u32 {
    word(bytes, at) & 0xFFFF
}

/// `DecodeSceneTexture`'s limits on both sides.
fn side_fits(width: u32, height: u32) -> bool {
    let sides = 1..=16384;
    sides.contains(&width)
        && sides.contains(&height)
        && u64::from(width) * u64::from(height) <= 8192 * 8192
}

/// Whether the game reads this DDS.
fn dds_fits(b: &[u8]) -> bool {
    let (flags, height, width, pitch) = (word(b, 8), word(b, 12), word(b, 16), word(b, 20));
    let (depth, mips, caps2) = (word(b, 24), word(b, 28).max(1), word(b, 112));
    if b.len() < 128
        || (word(b, 4), word(b, 76)) != (124, 32)
        || !side_fits(width, height)
        || depth > 1
        || !matches!(caps2, 0 | 0x20_0000)
        || mips > width.max(height).ilog2() + 1
    {
        return false;
    }
    let (kind, bits) = (word(b, 80), word(b, 88));
    let block = match (kind & 4 != 0, &b[84..88]) {
        (true, b"DXT1") => 8,
        (true, b"DXT2" | b"DXT3" | b"DXT5") => 16,
        (true, _) => return false,
        (false, _) => 0,
    };
    if block == 0 {
        let masks = [92, 96, 100, 104].map(|at| word(b, at));
        let mut used = 0;
        for (channel, mask) in masks.into_iter().enumerate() {
            let low = mask.checked_shr(mask.trailing_zeros()).unwrap_or(0);
            if (channel < 3 && mask == 0)
                || used & mask != 0
                || (bits == 24 && mask > 0xFF_FFFF)
                || low > 255
                || low & (low + 1) != 0
            {
                return false;
            }
            used |= mask;
        }
        if kind & 0x40 == 0
            || !matches!(bits, 24 | 32)
            || (flags & 8 != 0 && pitch != width * (bits / 8))
        {
            return false;
        }
    }
    let levels = (0..mips).map(|n| {
        let side = |s: u32| u64::from((s >> n).max(1));
        match block {
            0 => side(width) * side(height) * u64::from(bits / 8),
            _ => side(width).div_ceil(4) * side(height).div_ceil(4) * block,
        }
    });
    128 + levels.sum::<u64>() <= b.len() as u64
}

/// Whether the game reads this TGA.
fn tga_fits(b: &[u8]) -> bool {
    let &[
        id,
        map,
        kind,
        _,
        _,
        _,
        _,
        _,
        _,
        _,
        _,
        _,
        _,
        _,
        _,
        _,
        bits,
        descriptor,
        ..,
    ] = b
    else {
        return false;
    };
    let (width, height) = (short(b, 12), short(b, 14));
    if map != 0
        || !matches!(kind, 2 | 10)
        || !matches!(bits, 24 | 32)
        || descriptor & 0xC0 != 0
        || !side_fits(width, height)
    {
        return false;
    }
    let (pixel, total) = (usize::from(bits / 8), (width * height) as usize);
    let mut at = 18 + usize::from(id);
    if kind == 2 {
        return b.len() >= at + total * pixel;
    }
    let mut done = 0;
    while done < total {
        let Some(&packet) = b.get(at) else {
            return false;
        };
        let count = usize::from(packet & 127) + 1;
        done += count;
        at += 1 + pixel * if packet & 128 != 0 { 1 } else { count };
    }
    done == total && at <= b.len()
}

/// Whether `DecodeSceneTexture` reads this BMP (`DecodeBitmapTexture`).
fn bmp_fits(b: &[u8]) -> bool {
    let (width, height) = (word(b, 18).cast_signed(), word(b, 22).cast_signed());
    let (planes, bits) = (short(b, 26), short(b, 28));
    let rows = u64::from(height.unsigned_abs());
    b.len() >= 34
        && word(b, 14) >= 40
        && planes == 1
        && word(b, 30) == 0
        && matches!(bits, 24 | 32)
        && (1..=8192).contains(&width)
        && (1..=8192).contains(&rows)
        && u64::from(word(b, 10))
            + (u64::from(width.unsigned_abs()) * u64::from(bits / 8)).next_multiple_of(4) * rows
            <= b.len() as u64
}

/// Whether Windows' decoders read this JPG, PNG or BMP within the game's limits.
fn image_fits(b: &[u8], kind: &str) -> bool {
    b.len() <= IMAGE_FILE
        && import::read_image(b, kind).is_ok_and(|i| {
            (1..=IMAGE_SIDE).contains(&i.width)
                && (1..=IMAGE_SIDE).contains(&i.height)
                && u64::from(i.width) * u64::from(i.height) * 4 <= IMAGE_PIXELS
        })
}

/// The pictures the game reads under the name `asked`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Pictures {
    /// A DDS, TGA or BMP, told by its bytes.
    Any,
    /// The same without a DDS: windows read their `.tga` and `.bmp` files with `DecodeSceneTexture(…, false)`.
    NoDds,
    /// A JPG, PNG or BMP: the loading screens, the flares and the splash.
    Image,
}

/// Whether the entry `asked` (lower case) is in a folder of models, effects or the world, not of the windows.
fn drawn_in_the_world(asked: &str) -> bool {
    let top = asked.split_once('\\').map_or("", |(top, _)| top);
    matches!(
        top,
        "character"
            | "cloak"
            | "item"
            | "vehicle"
            | "monster"
            | "npc"
            | "strip"
            | "sources"
            | "world"
            | "entity"
            | "terrain"
            | "sky"
            | "effect"
            | "sound"
    )
}

/// `None` when `asked` is no picture's name.
fn takes(asked: &str) -> Option<Pictures> {
    let asked = asked.replace('/', "\\").to_ascii_lowercase();
    match asked.rsplit('.').next()? {
        "jpg" | "png" => Some(Pictures::Image),
        _ if asked == r"interface\nexon.bmp" => Some(Pictures::Image),
        "dds" => Some(Pictures::Any),
        // The windows' own pictures; the other folders' textures go by their bytes or are read as DDS, which takes
        // all three.
        "tga" | "bmp" if !drawn_in_the_world(&asked) => Some(Pictures::NoDds),
        "tga" | "bmp" => Some(Pictures::Any),
        _ => None,
    }
}

impl Pictures {
    fn fits(self, bytes: &[u8]) -> bool {
        match (picture(bytes), self) {
            (Some(kind @ ("jpg" | "png" | "bmp")), Self::Image) => image_fits(bytes, kind),
            (Some("dds"), Self::Any) => dds_fits(bytes),
            (Some("tga"), Self::Any | Self::NoDds) => tga_fits(bytes),
            (Some("bmp"), Self::Any | Self::NoDds) => bmp_fits(bytes),
            _ => false,
        }
    }

    fn named(self) -> &'static str {
        match self {
            Self::Any => {
                "a DDS (DXT1, DXT3, DXT5 or plain), TGA or BMP picture with 24 or 32 bits a pixel"
            }
            Self::NoDds => {
                "a TGA or BMP picture with 24 or 32 bits a pixel (the game reads no DDS under this name)"
            }
            Self::Image => "a JPG, PNG or BMP picture of at most 4096 pixels a side",
        }
    }
}

/// The forms the game reads a picture of `width` x `height` in under the name `asked`, the entry holding `base` now: a
/// name that says nothing of who reads it keeps to what reads `base`. A DXT is offered on whole blocks only, which is
/// what D3D creates.
pub(crate) fn forms(asked: &str, base: &[u8], width: u32, height: u32) -> Vec<Form> {
    let pictures = takes(asked).or_else(|| match picture(base)? {
        "dds" => Some(Pictures::Any),
        "tga" => Some(Pictures::NoDds),
        "jpg" | "png" => Some(Pictures::Image),
        _ => None,
    });
    if !side_fits(width, height) {
        return Vec::new();
    }
    let whole = width.is_multiple_of(4) && height.is_multiple_of(4);
    let small = width <= IMAGE_SIDE
        && height <= IMAGE_SIDE
        && u64::from(width) * u64::from(height) * 4 <= IMAGE_PIXELS;
    let reads = |form: &Form| match pictures {
        Some(Pictures::Any) => {
            !matches!(form.kind(), Own::Png | Own::Jpg) && (whole || form.blocks().is_none())
        }
        Some(Pictures::NoDds) => matches!(form.kind(), Own::Tga | Own::Bmp),
        Some(Pictures::Image) => small && matches!(form.kind(), Own::Png | Own::Jpg | Own::Bmp),
        None => false,
    };
    Form::ALL.into_iter().filter(reads).collect()
}

/// Why the game cannot read `bytes` in the place of an entry, or `None` when it can. `asked` is the name the game asks
/// for, when it is known.
pub(crate) fn misfit(asked: Option<&str>, bytes: &[u8]) -> Option<String> {
    let pictures = asked.and_then(takes);
    let extension = asked
        .and_then(|a| a.rsplit_once('.'))
        .map(|(_, e)| e.to_ascii_lowercase());
    let (fits, must_be) = if let Some(pictures) = pictures {
        (pictures.fits(bytes), pictures.named())
    } else if extension.as_deref() == Some("wav") {
        (
            sound::read_sound(bytes).is_ok(),
            "a WAV sound (PCM or ADPCM)",
        )
    } else {
        return None;
    };
    (!fits).then(|| format!("the game cannot read this file here: it must be {must_be}"))
}

#[cfg(test)]
pub(crate) mod tests {
    #![allow(clippy::unwrap_used)]

    use studio_formats::texture::legacy_write::write_form;

    use super::*;

    /// A 4x4 DXT1 DDS.
    pub(crate) fn dds(code: &[u8; 4]) -> Vec<u8> {
        let mut b = vec![0u8; 128 + 16];
        b[..4].copy_from_slice(b"DDS ");
        for (at, value) in [(4, 124u32), (12, 4), (16, 4), (76, 32), (80, 4)] {
            b[at..at + 4].copy_from_slice(&value.to_le_bytes());
        }
        b[84..88].copy_from_slice(code);
        b
    }

    /// A 2x1 TGA of 24 bits, plain (2) or packed (10, one repeated pixel).
    pub(crate) fn tga(kind: u8) -> Vec<u8> {
        let mut b = vec![0u8; 18];
        (b[2], b[12], b[14], b[16]) = (kind, 2, 1, 24);
        match kind {
            10 => b.extend([0x81, 1, 2, 3]),
            _ => b.extend([0; 6]),
        }
        b
    }

    /// A 2x1 BMP of 24 bits.
    fn bmp() -> Vec<u8> {
        let mut b = vec![0u8; 54 + 8];
        b[..2].copy_from_slice(b"BM");
        (b[10], b[14], b[18], b[22], b[26], b[28]) = (54, 40, 2, 1, 1, 24);
        b
    }

    fn fits(asked: &str, bytes: &[u8]) -> bool {
        misfit(Some(asked), bytes).is_none()
    }

    /// Every form offered for a name is one [`misfit`] lets into its place, and the others are not offered.
    #[test]
    fn the_forms_offered_are_the_ones_the_game_reads() {
        let image = import::Image {
            width: 8,
            height: 8,
            stored: import::Stored::Rgba(vec![vec![200; 256]]),
            kind: String::new(),
        };
        for name in [
            r"Monster\DDS\wolf.dds",
            r"interface\login.tga",
            r"Interface\nexon.bmp",
            r"interface\loading.jpg",
        ] {
            let offered = forms(name, b"", 8, 8);
            for form in Form::ALL {
                let bytes = write_form(b"", &image, form).unwrap().bytes;
                assert_eq!(
                    fits(name, &bytes),
                    offered.contains(&form),
                    "{name} {form:?}"
                );
            }
        }
        let odd = forms(r"Monster\DDS\wolf.dds", b"", 10, 8);
        assert_eq!(odd[0], Form::Dds32, "no DXT off whole blocks");
        assert_eq!(forms(r"~3\00ff", &dds(b"DXT1"), 8, 8).len(), 8);
        assert!(forms(r"~3\00ff", &bmp(), 8, 8).is_empty());
        assert!(forms(r"interface\loading.jpg", b"", 4100, 4).is_empty());
    }

    #[test]
    fn a_picture_the_decoder_refuses_does_not_fit() {
        let name = r"Monster\DDS\wolf.dds";
        assert!(fits(name, &dds(b"DXT5")) && fits(name, &tga(10)));
        assert!(
            !fits(name, &dds(b"DXT4")) && !fits(name, &dds(b"DX10")),
            "BC7"
        );
        let whole = dds(b"DXT1");
        assert!(!fits(name, &whole[..135]), "cut short");
        for (at, value, what) in [
            (28, 4u8, "more levels than 4x4 has"),
            (24, 2, "a volume"),
            (113, 2, "a cube"),
            (12, 0, "no rows"),
        ] {
            let mut b = whole.clone();
            b[at] = value;
            assert!(!fits(name, &b), "{what}");
        }
        // Plain pixels: every channel its own run of bits.
        let mut plain = vec![0u8; 128 + 64];
        plain[..128].copy_from_slice(&whole[..128]);
        (plain[80], plain[88]) = (0x40, 32);
        (plain[94], plain[97], plain[100]) = (255, 255, 255);
        assert!(fits(name, &plain));
        plain[97] = 0b101;
        assert!(!fits(name, &plain));

        assert!(!fits(name, &tga(2)[..23]) && !fits(name, &tga(10)[..20]));
        let mut mapped = tga(2);
        mapped[16] = 16;
        assert!(!fits(name, &mapped), "16 bits");
        assert!(!fits(name, &bmp()[..61]));
    }

    #[test]
    fn a_plain_entry_takes_anything() {
        assert!(super::misfit(Some("a.txt"), &[0, 1, 2]).is_none());
        assert!(super::misfit(None, &[0, 1, 2]).is_none());
    }
}
