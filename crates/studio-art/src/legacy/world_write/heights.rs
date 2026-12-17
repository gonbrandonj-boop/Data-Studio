//! A field's heights out and in: as `.raw` (16-bit, the form Unity reads) and as an 8-bit
//! grey `.bmp`. Out and in without an edit changes no byte.

use super::{Form, edited, map, refuse};
use crate::error::Result;

/// A field's heights as it stores them, and the side of their square.
pub fn heights(episode8: bool, bytes: &[u8]) -> Result<(usize, Vec<u16>)> {
    let map = map(Form::World { episode8 }, bytes)?;
    let h = map
        .heights
        .ok_or_else(|| refuse("A dungeon has no heights: only a field (FLD) has"))?;
    let raw = &bytes[h.at..h.at + h.side * h.side * 2];
    Ok((
        h.side,
        raw.as_chunks::<2>()
            .0
            .iter()
            .map(|&b| u16::from_le_bytes(b))
            .collect(),
    ))
}

/// Puts `heights` in the field's place for them: only the heights that differ change.
pub fn set_heights(episode8: bool, bytes: &mut Vec<u8>, heights: &[u16]) -> Result<bool> {
    let form = Form::World { episode8 };
    let map = map(form, bytes)?;
    let h = map
        .heights
        .ok_or_else(|| refuse("A dungeon has no heights: only a field (FLD) has"))?;
    if heights.len() != h.side * h.side {
        return Err(refuse(format!(
            "This field's heights are {0} by {0}; the file brought in holds {1} heights",
            h.side,
            heights.len()
        )));
    }
    edited(form, bytes, |b| {
        for (k, v) in heights.iter().enumerate() {
            b[h.at + k * 2..h.at + k * 2 + 2].copy_from_slice(&v.to_le_bytes());
        }
        Ok(())
    })
}

/// The heights as a `.raw` file: each a 16-bit little-endian number, in the field's own order (row by row), the form
/// Unity reads with byte order "Windows".
pub fn raw_of(heights: &[u16]) -> Vec<u8> {
    heights.iter().flat_map(|h| h.to_le_bytes()).collect()
}

/// Heights from a `.raw` file of a field whose side is `side`.
pub fn from_raw(side: usize, raw: &[u8]) -> Result<Vec<u16>> {
    if raw.len() != side * side * 2 {
        return Err(refuse(format!(
            "A .raw for this field holds {0} by {0} 16-bit heights ({1} bytes); this one holds {2} bytes",
            side,
            side * side * 2,
            raw.len()
        )));
    }
    Ok(raw
        .as_chunks::<2>()
        .0
        .iter()
        .map(|&b| u16::from_le_bytes(b))
        .collect())
}

/// The grey of height `h` in a picture that runs from the field's lowest height `low` (black) to its highest `high`
/// (white).
fn grey(h: u16, low: u16, high: u16) -> u8 {
    match high > low {
        true => {
            ((u32::from(h - low) * 255 + u32::from(high - low) / 2) / u32::from(high - low)) as u8
        }
        false => 0,
    }
}

fn range(heights: &[u16]) -> (u16, u16) {
    let low = heights.iter().copied().min().unwrap_or(0);
    (low, heights.iter().copied().max().unwrap_or(low))
}

/// The heights as an 8-bit grey `.bmp`, row by row from the top, black the field's lowest height and white its
/// highest.
pub fn bmp_of(side: usize, heights: &[u16]) -> Result<Vec<u8>> {
    let (low, high) = range(heights);
    let pixels: Vec<u8> = heights.iter().map(|&h| grey(h, low, high)).collect();
    let side = u32::try_from(side).map_err(|_| refuse("too large"))?;
    let mut out = Vec::new();
    image::ImageEncoder::write_image(
        image::codecs::bmp::BmpEncoder::new(&mut out),
        &pixels,
        side,
        side,
        image::ExtendedColorType::L8,
    )
    .map_err(|e| refuse(e.to_string()))?;
    Ok(out)
}

/// Heights from a `.bmp` of a field whose side is `side` and whose heights are `now`: a pixel still the grey
/// [`bmp_of`] gives its height keeps that height, so a picture brought back unchanged changes nothing; another grey
/// is that far from the field's lowest height to its highest.
pub fn from_bmp(side: usize, now: &[u16], bmp: &[u8]) -> Result<Vec<u16>> {
    let picture = image::load_from_memory_with_format(bmp, image::ImageFormat::Bmp)
        .map_err(|e| refuse(format!("This .bmp cannot be read: {e}")))?
        .to_luma8();
    if (picture.width() as usize, picture.height() as usize) != (side, side)
        || now.len() != side * side
    {
        return Err(refuse(format!(
            "A picture for this field is {side} by {side}; this one is {} by {}",
            picture.width(),
            picture.height()
        )));
    }
    let (low, high) = range(now);
    Ok((now.iter().zip(picture.as_raw()))
        .map(|(&h, &g)| match g == grey(h, low, high) {
            true => h,
            false => low + ((u32::from(g) * u32::from(high - low) + 127) / 255) as u16,
        })
        .collect())
}
