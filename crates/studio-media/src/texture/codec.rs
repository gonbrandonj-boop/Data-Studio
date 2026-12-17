//! Pixels: block-compressed levels decoded to RGBA for previews and exports, the client's mip filter, block
//! encoding for replacements, and their PSNR.
//!
//! Decoding uses `bcdec_rs` (a port of bcdec). Encoding uses Intel's ISPC texture compressor (`intel_tex_2`); its
//! blocks differ from the original encoder's, so a replacement is checked by PSNR (38 dB on level 0).

use super::ktx2::{TexFormat, full_mip_count, level_size};
use crate::error::{FormatError, Result};

fn bad(message: impl Into<String>) -> FormatError {
    FormatError::Invalid(format!("texture: {}", message.into()))
}

/// Decodes one level to tightly packed RGBA (`width * height * 4`). BC4 shows its channel as grey; BC5 as red/green
/// with blue 0.
pub fn decode_level(format: TexFormat, width: u32, height: u32, data: &[u8]) -> Result<Vec<u8>> {
    let (w, h) = (width as usize, height as usize);
    if data.len() != format.level_bytes(width, height) {
        return Err(bad("level size does not match its format"));
    }
    let mut out = vec![0u8; w * h * 4];
    if format == TexFormat::Rgba8 {
        out.copy_from_slice(data);
        return Ok(out);
    }
    let block_bytes = format.block_bytes();
    let (bw, bh) = (w.div_ceil(4), h.div_ceil(4));
    let mut px = [0u8; 64];
    let mut one = [0u8; 16];
    let mut two = [0u8; 32];
    for by in 0..bh {
        for bx in 0..bw {
            let block = &data[(by * bw + bx) * block_bytes..][..block_bytes];
            match format {
                TexFormat::Bc1 => bcdec_rs::bc1(block, &mut px, 16),
                TexFormat::Bc2 => bcdec_rs::bc2(block, &mut px, 16),
                TexFormat::Bc3 => bcdec_rs::bc3(block, &mut px, 16),
                TexFormat::Bc7 => bcdec_rs::bc7(block, &mut px, 16),
                TexFormat::Bc4 => {
                    bcdec_rs::bc4(block, &mut one, 4, false);
                    for i in 0..16 {
                        px[i * 4..i * 4 + 4].copy_from_slice(&[one[i], one[i], one[i], 255]);
                    }
                }
                TexFormat::Bc5 => {
                    bcdec_rs::bc5(block, &mut two, 8, false);
                    for i in 0..16 {
                        px[i * 4..i * 4 + 4].copy_from_slice(&[two[i * 2], two[i * 2 + 1], 0, 255]);
                    }
                }
                TexFormat::Rgba8 => unreachable!("handled above"),
            }
            for y in 0..4 {
                let oy = by * 4 + y;
                if oy >= h {
                    break;
                }
                for x in 0..4 {
                    let ox = bx * 4 + x;
                    if ox >= w {
                        break;
                    }
                    out[(oy * w + ox) * 4..][..4].copy_from_slice(&px[(y * 4 + x) * 4..][..4]);
                }
            }
        }
    }
    Ok(out)
}

/// `BoxFilterHalfLevel`: each pixel the rounded mean of a 2x2 square, edges clamped.
pub fn box_filter_half(width: u32, height: u32, rgba: &[u8]) -> (u32, u32, Vec<u8>) {
    let (w, h) = (width as usize, height as usize);
    let (hw, hh) = ((w / 2).max(1), (h / 2).max(1));
    let mut out = vec![0u8; hw * hh * 4];
    for y in 0..hh {
        let top = (y * 2).min(h - 1);
        let bottom = (y * 2 + 1).min(h - 1);
        for x in 0..hw {
            let left = (x * 2).min(w - 1);
            let right = (x * 2 + 1).min(w - 1);
            for c in 0..4 {
                let sum = u32::from(rgba[(top * w + left) * 4 + c])
                    + u32::from(rgba[(top * w + right) * 4 + c])
                    + u32::from(rgba[(bottom * w + left) * 4 + c])
                    + u32::from(rgba[(bottom * w + right) * 4 + c]);
                out[(y * hw + x) * 4 + c] = ((sum + 2) / 4) as u8;
            }
        }
    }
    (hw as u32, hh as u32, out)
}

/// A full RGBA chain from the stored levels: the given levels as they are, then each further level box-filtered from
/// the previous one.
pub fn rgba_chain(width: u32, height: u32, stored: Vec<Vec<u8>>) -> Result<Vec<Vec<u8>>> {
    let count = full_mip_count(width, height) as usize;
    if stored.is_empty() || stored.len() > count {
        return Err(bad("the stored levels do not fit the chain"));
    }
    let mut chain = stored;
    while chain.len() < count {
        let n = chain.len() as u32 - 1;
        let (w, h) = level_size(width, height, n);
        let (_, _, next) = box_filter_half(w, h, &chain[chain.len() - 1]);
        chain.push(next);
    }
    Ok(chain)
}

/// Pads RGBA to whole 4x4 blocks by repeating the last row and column (the encoder works on whole blocks).
fn pad_to_blocks(width: u32, height: u32, rgba: &[u8]) -> (u32, u32, Vec<u8>) {
    let (w, h) = (width as usize, height as usize);
    let (pw, ph) = (w.div_ceil(4) * 4, h.div_ceil(4) * 4);
    if (pw, ph) == (w, h) {
        return (width, height, rgba.to_vec());
    }
    let mut out = vec![0u8; pw * ph * 4];
    for y in 0..ph {
        for x in 0..pw {
            let (sx, sy) = (x.min(w - 1), y.min(h - 1));
            out[(y * pw + x) * 4..][..4].copy_from_slice(&rgba[(sy * w + sx) * 4..][..4]);
        }
    }
    (pw as u32, ph as u32, out)
}

fn has_alpha(rgba: &[u8]) -> bool {
    rgba.as_chunks::<4>().0.iter().any(|p| p[3] != 255)
}

/// Encodes one RGBA level in `format`. BC2 has no encoder here (BC2 is kept only from BC2 sources).
pub fn encode_level(format: TexFormat, width: u32, height: u32, rgba: &[u8]) -> Result<Vec<u8>> {
    if rgba.len() != width as usize * height as usize * 4 {
        return Err(bad("RGBA level size mismatch"));
    }
    if format == TexFormat::Rgba8 {
        return Ok(rgba.to_vec());
    }
    let (pw, ph, padded) = pad_to_blocks(width, height, rgba);
    let surface = intel_tex_2::RgbaSurface {
        data: &padded,
        width: pw,
        height: ph,
        stride: pw * 4,
    };
    let blocks = match format {
        TexFormat::Bc1 => intel_tex_2::bc1::compress_blocks(&surface),
        TexFormat::Bc3 => intel_tex_2::bc3::compress_blocks(&surface),
        TexFormat::Bc7 => {
            let settings = if has_alpha(&padded) {
                intel_tex_2::bc7::alpha_basic_settings()
            } else {
                intel_tex_2::bc7::opaque_basic_settings()
            };
            intel_tex_2::bc7::compress_blocks(&settings, &surface)
        }
        TexFormat::Bc4 => {
            let r: Vec<u8> = padded.as_chunks::<4>().0.iter().map(|p| p[0]).collect();
            intel_tex_2::bc4::compress_blocks(&intel_tex_2::RSurface {
                data: &r,
                width: pw,
                height: ph,
                stride: pw,
            })
        }
        TexFormat::Bc5 => {
            let rg: Vec<u8> = padded
                .as_chunks::<4>()
                .0
                .iter()
                .flat_map(|p| [p[0], p[1]])
                .collect();
            intel_tex_2::bc5::compress_blocks(&intel_tex_2::RgSurface {
                data: &rg,
                width: pw,
                height: ph,
                stride: pw * 2,
            })
        }
        TexFormat::Bc2 | TexFormat::Rgba8 => {
            return Err(bad(format!("{} cannot be encoded here", format.name())));
        }
    };
    if blocks.len() != format.level_bytes(width, height) {
        return Err(bad("encoder produced the wrong number of blocks"));
    }
    Ok(blocks)
}

/// Encodes tightly packed RGBA as a PNG (for exports).
pub fn encode_png(width: u32, height: u32, rgba: &[u8]) -> Result<Vec<u8>> {
    let img = image::RgbaImage::from_raw(width, height, rgba.to_vec())
        .ok_or_else(|| bad("pixel buffer does not match its size"))?;
    let mut out = std::io::Cursor::new(Vec::new());
    img.write_to(&mut out, image::ImageFormat::Png)
        .map_err(|e| bad(format!("PNG encoding failed: {e}")))?;
    Ok(out.into_inner())
}

/// PSNR over every R, G, B and A byte as one mean squared error. Identical images give
/// infinity.
#[cfg(test)]
pub fn psnr(a: &[u8], b: &[u8]) -> f64 {
    if a.len() != b.len() || a.is_empty() {
        return 0.0;
    }
    let sum: f64 = a
        .iter()
        .zip(b)
        .map(|(x, y)| (f64::from(*x) - f64::from(*y)).powi(2))
        .sum();
    let mse = sum / a.len() as f64;
    if mse == 0.0 {
        f64::INFINITY
    } else {
        10.0 * (255.0f64 * 255.0 / mse).log10()
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;

    fn gradient(w: u32, h: u32, alpha: bool) -> Vec<u8> {
        let mut v = Vec::with_capacity((w * h * 4) as usize);
        for y in 0..h {
            for x in 0..w {
                v.extend_from_slice(&[
                    (x * 255 / w.max(1)) as u8,
                    (y * 255 / h.max(1)) as u8,
                    96,
                    if alpha { (x * 7 + y) as u8 } else { 255 },
                ]);
            }
        }
        v
    }

    #[test]
    fn box_filter_rounds_and_clamps_like_the_client() {
        // 3x1 -> 1x1: pixels (0,0),(1,0) twice (rows clamp): (10+20+10+20+2)/4 = 15.
        let src = [10, 10, 10, 10, 20, 20, 20, 20, 90, 90, 90, 90];
        let (w, h, out) = box_filter_half(3, 1, &src);
        assert_eq!((w, h), (1, 1));
        assert_eq!(out, vec![15, 15, 15, 15]);
        let chain = rgba_chain(8, 2, vec![gradient(8, 2, false)]).unwrap();
        assert_eq!(chain.len(), 4);
        assert_eq!(chain[3].len(), 4);
    }

    #[test]
    fn encoded_levels_decode_close_to_the_source() {
        for (f, alpha) in [
            (TexFormat::Bc7, false),
            (TexFormat::Bc7, true),
            (TexFormat::Bc1, false),
            (TexFormat::Bc3, true),
        ] {
            let src = gradient(32, 16, alpha);
            let blocks = encode_level(f, 32, 16, &src).unwrap();
            let back = decode_level(f, 32, 16, &blocks).unwrap();
            let p = psnr(&src, &back);
            assert!(p > 30.0, "{f:?} psnr {p}");
        }
        // Not whole blocks: padded to encode, cropped on decode.
        let src = gradient(6, 5, false);
        let blocks = encode_level(TexFormat::Bc1, 6, 5, &src).unwrap();
        assert_eq!(
            decode_level(TexFormat::Bc1, 6, 5, &blocks).unwrap().len(),
            6 * 5 * 4
        );
        assert!(encode_level(TexFormat::Bc2, 4, 4, &gradient(4, 4, true)).is_err());
        assert_eq!(psnr(&src, &src), f64::INFINITY);
    }
}
