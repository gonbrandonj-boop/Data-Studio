//! How an old client reads a picture where [`super::import::read_image`] does not: a 32-bit BMP's high bytes
//! that vary are its alpha. That import reads a BMP through Windows' decoders, which leave them out.

use super::legacy_write::{u16_at, u32_at};

/// `rgba`, the decoded level 0 of `bytes`, as an old client reads it: a 32-bit BMP's varying high bytes ([`bmp_alpha`])
/// are its alpha.
pub fn client_alpha(bytes: &[u8], rgba: &mut [u8]) {
    if let Some(alpha) = bmp_alpha(bytes).filter(|a| a.len() * 4 == rgba.len()) {
        (rgba.as_chunks_mut::<4>().0.iter_mut())
            .zip(alpha)
            .for_each(|(p, a)| p[3] = a);
    }
}

/// A 32-bit uncompressed BMP's high bytes, top row first, when they are not all one value (BI_RGB leaves them unused; 86
/// of EP8's `world\field\...\*_a0.bmp` hold alpha there). `None` for any other file.
fn bmp_alpha(bytes: &[u8]) -> Option<Vec<u8>> {
    if bytes.len() < 54
        || !bytes.starts_with(b"BM")
        || u16_at(bytes, 28) != 32
        || u32_at(bytes, 30) != 0
    {
        return None;
    }
    let offset = u32_at(bytes, 10) as usize;
    let (w, h) = (u32_at(bytes, 18) as i32, u32_at(bytes, 22) as i32);
    let width = w.unsigned_abs() as usize;
    let len = width
        .checked_mul(h.unsigned_abs() as usize)?
        .checked_mul(4)?;
    let pixels = bytes.get(offset..offset.checked_add(len)?)?;
    let high: Vec<u8> = pixels.iter().skip(3).step_by(4).copied().collect();
    let first = *high.first()?;
    if high.iter().all(|&b| b == first) {
        return None;
    }
    Some(match h >= 0 {
        true => high.chunks(width).rev().flatten().copied().collect(),
        false => high,
    })
}
