//! Replacement textures from image files:
//!
//! - a DXT1 DDS keeps its BC1 blocks (BC7 would double the memory for nothing);
//! - anything else is encoded as BC7 when both sides are whole blocks and level 0 stays at or above 38 dB PSNR;
//! - otherwise a DXT3/DXT5 DDS keeps its BC2/BC3 blocks, and anything else is stored as R8G8B8A8.
//!
//! The levels the source stored are the texture's file levels; the rest of the chain is box-filtered from the
//! smallest stored level as the client does, then encoded in the texture's format.

use super::ktx2::{TexFormat, full_mip_count, level_size};
use crate::error::{FormatError, Result};

fn bad(message: impl Into<String>) -> FormatError {
    FormatError::Invalid(format!("image: {}", message.into()))
}

/// The levels an image file stored.
#[derive(Debug, Clone)]
pub enum Stored {
    /// DDS block levels (BC1 from DXT1, BC2 from DXT2/DXT3, BC3 from DXT5), level 0 first.
    Blocks {
        format: TexFormat,
        levels: Vec<Vec<u8>>,
    },
    /// RGBA levels, level 0 first.
    Rgba(Vec<Vec<u8>>),
}

#[derive(Debug, Clone)]
pub struct Image {
    pub width: u32,
    pub height: u32,
    pub stored: Stored,
    /// What the file was, for the report (`DDS DXT1`, `TGA`, ...).
    pub kind: String,
}

impl Image {
    pub fn stored_levels(&self) -> usize {
        match &self.stored {
            Stored::Blocks { levels, .. } | Stored::Rgba(levels) => levels.len(),
        }
    }
}

/// How a replacement was built.
#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BuildReport {
    pub source: String,
    pub format: TexFormat,
    pub width: u32,
    pub height: u32,
    pub levels: u32,
    pub file_levels: u32,
    /// Level-0 PSNR of the encoded texture against the source, when it was re-encoded.
    pub psnr: Option<f64>,
    pub reason: String,
    /// What the format chosen drops ([`build_as`]).
    pub notes: Vec<String>,
    /// The size of the file it makes; 0 until it was made.
    pub size: usize,
}

/// Reads an image file by its extension: `dds` (DXT1/DXT2/DXT3/DXT5 or uncompressed 24/32-bit), `tga`, `bmp`, `jpg`,
/// `jpeg`, `png`.
pub fn read_image(bytes: &[u8], extension: &str) -> Result<Image> {
    let ext = extension.to_ascii_lowercase();
    if ext == "dds" {
        // 10 to 19 of each old client's `.dds` files are BMP or TGA, which the client reads by their
        // bytes; so does this.
        return match super::legacy_write::Own::of(bytes) {
            Some(own) if own != super::legacy_write::Own::Dds => read_image(bytes, own.extension()),
            _ => read_dds(bytes),
        };
    }
    if ext == "cur" {
        // An old client's cursor, its first picture.
        let cursor = crate::legacy::cursor::read(bytes)?;
        let kind = crate::legacy::cursor::words(&cursor);
        return Ok(Image {
            width: cursor.width,
            height: cursor.height,
            stored: Stored::Rgba(vec![cursor.rgba]),
            kind,
        });
    }
    let format = match ext.as_str() {
        "tga" => image::ImageFormat::Tga,
        "bmp" => image::ImageFormat::Bmp,
        "jpg" | "jpeg" => image::ImageFormat::Jpeg,
        "png" => image::ImageFormat::Png,
        other => {
            return Err(bad(format!(
                ".{other} is not an image the studio reads (dds, tga, bmp, jpg, png)"
            )));
        }
    };
    let img = image::load_from_memory_with_format(bytes, format).map_err(|e| bad(e.to_string()))?;
    let rgba = img.to_rgba8();
    Ok(Image {
        width: rgba.width(),
        height: rgba.height(),
        stored: Stored::Rgba(vec![rgba.into_raw()]),
        kind: ext.to_ascii_uppercase(),
    })
}

/// The width and height in the header of the picture `bytes`, a TGA when nothing else names it; no pixel is read. `None`:
/// the header does not read.
pub fn header_size(bytes: &[u8]) -> Option<(u32, u32)> {
    let word = |at: usize| Some(u32::from_le_bytes(bytes.get(at..at + 4)?.try_into().ok()?));
    let short = |at: usize| Some(word(at)? & 0xFFFF);
    let format = match bytes {
        [b'D', b'D', b'S', b' ', ..] => return Some((word(16)?, word(12)?)),
        [b'G', b'I', b'F', b'8', ..] => return Some((short(6)?, short(8)?)),
        [b'B', b'M', ..] => image::ImageFormat::Bmp,
        [0xFF, 0xD8, 0xFF, ..] => image::ImageFormat::Jpeg,
        [0x89, b'P', b'N', b'G', ..] => image::ImageFormat::Png,
        _ => image::ImageFormat::Tga,
    };
    image::ImageReader::with_format(std::io::Cursor::new(bytes), format)
        .into_dimensions()
        .ok()
}

fn read_dds(bytes: &[u8]) -> Result<Image> {
    let dds = ddsfile::Dds::read(bytes).map_err(|e| bad(format!("DDS: {e}")))?;
    let (width, height) = (dds.get_width(), dds.get_height());
    let mips = dds
        .get_num_mipmap_levels()
        .max(1)
        .min(full_mip_count(width.max(1), height.max(1)));
    if dds.get_depth() > 1 || dds.header.caps2.contains(ddsfile::Caps2::CUBEMAP) {
        return Err(bad(
            "DDS volume and cube textures are not textures the client reads",
        ));
    }
    let fourcc = dds.header.spf.fourcc.as_ref().map(|f| f.0);
    let block = match fourcc {
        Some(f) if f == ddsfile::FourCC::DXT1 => Some(TexFormat::Bc1),
        Some(f) if f == ddsfile::FourCC::DXT2 || f == ddsfile::FourCC::DXT3 => Some(TexFormat::Bc2),
        Some(f) if f == ddsfile::FourCC::DXT4 || f == ddsfile::FourCC::DXT5 => Some(TexFormat::Bc3),
        Some(_) => {
            return Err(bad(
                "this DDS compression is not one the client reads (DXT1, DXT3 or DXT5)",
            ));
        }
        None => None,
    };
    let data = &dds.data;
    let mut at = 0usize;
    match block {
        Some(format) => {
            let mut levels = Vec::new();
            for n in 0..mips {
                let (w, h) = level_size(width, height, n);
                let len = format.level_bytes(w, h);
                let level = data
                    .get(at..at + len)
                    .ok_or_else(|| bad("DDS data is shorter than its levels"))?;
                levels.push(level.to_vec());
                at += len;
            }
            let name = match format {
                TexFormat::Bc1 => "DXT1",
                TexFormat::Bc2 => "DXT3",
                _ => "DXT5",
            };
            Ok(Image {
                width,
                height,
                stored: Stored::Blocks { format, levels },
                kind: format!("DDS {name}"),
            })
        }
        None => {
            let spf = &dds.header.spf;
            let bits = spf.rgb_bit_count.unwrap_or(0);
            if bits != 24 && bits != 32 {
                return Err(bad("uncompressed DDS must be 24 or 32 bits per pixel"));
            }
            let masks = [
                spf.r_bit_mask.unwrap_or(0),
                spf.g_bit_mask.unwrap_or(0),
                spf.b_bit_mask.unwrap_or(0),
            ];
            let alpha_mask = if bits == 32 {
                spf.a_bit_mask.unwrap_or(0)
            } else {
                0
            };
            let shift = |m: u32| if m == 0 { 0 } else { m.trailing_zeros() };
            let bpp = (bits / 8) as usize;
            let mut levels = Vec::new();
            for n in 0..mips {
                let (w, h) = level_size(width, height, n);
                let len = w as usize * h as usize * bpp;
                let src = data
                    .get(at..at + len)
                    .ok_or_else(|| bad("DDS data is shorter than its levels"))?;
                let mut out = Vec::with_capacity(w as usize * h as usize * 4);
                for p in src.chunks_exact(bpp) {
                    let mut v = 0u32;
                    for (i, b) in p.iter().enumerate() {
                        v |= u32::from(*b) << (8 * i);
                    }
                    let ch = |m: u32| ((v & m) >> shift(m)) as u8;
                    out.extend_from_slice(&[
                        ch(masks[0]),
                        ch(masks[1]),
                        ch(masks[2]),
                        if alpha_mask != 0 { ch(alpha_mask) } else { 255 },
                    ]);
                }
                levels.push(out);
                at += len;
            }
            Ok(Image {
                width,
                height,
                stored: Stored::Rgba(levels),
                kind: format!("DDS {bits}-bit"),
            })
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;

    #[test]
    fn unknown_extensions_are_refused() {
        assert!(read_image(b"x", "gif").is_err());
    }
}
