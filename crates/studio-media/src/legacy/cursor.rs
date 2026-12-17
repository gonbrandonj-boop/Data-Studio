//! A Windows cursor (`.cur`): an old client's `data\Cursor\01.cur` to `07.cur`. No client reads one:
//! the old game.exe names no `.cur` file, so the file is read and written as Windows lays it out: a
//! 6-byte header (0, type 2, the number of pictures), a 16-byte entry a picture (width, height, colours, a reserved
//! byte, the hotspot's x and y, the picture's size and place), then each picture: a 40-byte bitmap header, its palette,
//! its colours bottom row first, then its 1-bit mask (a set bit leaves the pixel out), the height written twice; or a
//! PNG. The first picture is the one shown and replaced; each sample holds one, 24- or 32-bit.

use crate::error::{FormatError, Result};

const HEADER: usize = 6;
const ENTRY: usize = 16;
const INFO: usize = 40;
const PNG: &[u8] = b"\x89PNG\r\n\x1a\n";
/// The largest side an entry's byte holds (0 is 256).
const MAX_SIDE: usize = 256;

fn bad(message: impl Into<String>) -> FormatError {
    FormatError::invalid(message.into())
}

fn word(b: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes([*b.get(at)?, *b.get(at + 1)?]))
}

fn long(b: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes([
        *b.get(at)?,
        *b.get(at + 1)?,
        *b.get(at + 2)?,
        *b.get(at + 3)?,
    ]))
}

/// The first picture of a cursor file, decoded.
#[derive(Debug, Clone, PartialEq)]
pub struct Cursor {
    pub width: u32,
    pub height: u32,
    pub hotspot: (u16, u16),
    /// Its bits a pixel (1, 4, 8, 24 or 32); 0 for a PNG.
    pub bits: u16,
    /// How many pictures the file holds.
    pub pictures: u16,
    /// Top row first. A pixel the mask leaves out has alpha 0, its colour as stored.
    pub rgba: Vec<u8>,
}

/// A bitmap picture's layout: its size and bits, its palette's length, and where its colours and mask start (in the
/// file) and how long their rows are.
#[derive(Clone, Copy)]
struct Dib {
    width: usize,
    height: usize,
    bits: u16,
    palette: usize,
    xor: usize,
    stride: usize,
    mask: usize,
    mask_stride: usize,
}

/// Where a file's first picture is.
struct Picture {
    hotspot: (u16, u16),
    pictures: u16,
    start: usize,
    end: usize,
    /// `None`: a PNG.
    dib: Option<Dib>,
}

fn strides(width: usize, bits: u16) -> (usize, usize) {
    (
        (width * usize::from(bits)).div_ceil(32) * 4,
        width.div_ceil(32) * 4,
    )
}

fn parse(b: &[u8]) -> Result<Picture> {
    let short = || bad("the file is shorter than a cursor's header (22 bytes)");
    let (Some(reserved), Some(kind), Some(count)) = (word(b, 0), word(b, 2), word(b, 4)) else {
        return Err(short());
    };
    if reserved != 0 || kind != 2 {
        let icon = if kind == 1 { " (an icon)" } else { "" };
        return Err(bad(format!(
            "not a cursor: its header says type {kind}{icon}, and a cursor's says type 2 after a 0"
        )));
    }
    if count == 0 {
        return Err(bad("the cursor holds no picture"));
    }
    let entries = HEADER + ENTRY * usize::from(count);
    if b.len() < entries {
        return Err(bad(format!(
            "the cursor is cut: the entries of its {count} pictures need {entries} bytes, and it has {}",
            b.len()
        )));
    }
    let hotspot = (
        word(b, 10).ok_or_else(short)?,
        word(b, 12).ok_or_else(short)?,
    );
    let (size, offset) = (
        long(b, 14).ok_or_else(short)?,
        long(b, 18).ok_or_else(short)?,
    );
    let start = offset as usize;
    let end = start.saturating_add(size as usize);
    if start < entries || end > b.len() {
        return Err(bad(format!(
            "the cursor's first picture, {size} bytes at {offset}, is not inside the file ({} bytes)",
            b.len()
        )));
    }
    let data = &b[start..end];
    let dib = if data.starts_with(PNG) {
        None
    } else {
        Some(dib(data, start, end)?)
    };
    Ok(Picture {
        hotspot,
        pictures: count,
        start,
        end,
        dib,
    })
}

/// The layout of the bitmap `data`, which is the file's bytes `start` to `end`.
fn dib(data: &[u8], start: usize, end: usize) -> Result<Dib> {
    if data.len() < INFO || long(data, 0) != Some(INFO as u32) {
        return Err(bad("the cursor's picture has no 40-byte bitmap header"));
    }
    let number = |at| long(data, at).unwrap_or_default();
    let (width, twice) = (number(4) as i32, number(8) as i32);
    let bits = word(data, 14).unwrap_or_default();
    let sides = 1..=MAX_SIDE as i32;
    if !sides.contains(&width) || twice % 2 != 0 || !sides.contains(&(twice / 2)) {
        return Err(bad(format!(
            "the cursor's picture is {width} x {twice}: a cursor's is 1 to 256 pixels a side, its height written twice"
        )));
    }
    if !matches!(bits, 1 | 4 | 8 | 24 | 32) {
        return Err(bad(format!(
            "the cursor's picture is {bits}-bit: a cursor's is 1, 4, 8, 24 or 32-bit"
        )));
    }
    if number(16) != 0 {
        return Err(bad("the cursor's picture is compressed: a cursor's is not"));
    }
    // Above 8 bits a palette is optional (`biClrUsed`), and the pixels do not use it.
    let most = if bits <= 8 { 1usize << bits } else { 256 };
    let palette = match number(32) as usize {
        0 if bits <= 8 => most,
        used if used <= most => used,
        used => {
            return Err(bad(format!(
                "the cursor's palette has {used} colours, and {bits} bits name {most}"
            )));
        }
    };
    let (width, height) = (width as usize, twice as usize / 2);
    let (stride, mask_stride) = strides(width, bits);
    let xor = start + INFO + 4 * palette;
    let mask = xor + stride * height;
    let need = mask + mask_stride * height;
    if need > end {
        return Err(bad(format!(
            "the cursor's picture is cut: its colours and mask need {} bytes, and it holds {}",
            need - start,
            end - start
        )));
    }
    Ok(Dib {
        width,
        height,
        bits,
        palette,
        xor,
        stride,
        mask,
        mask_stride,
    })
}

/// Whether a 32-bit picture's fourth bytes hold its alpha: they do unless all are 0, when its mask alone says which
/// pixels show.
fn has_alpha(b: &[u8], d: &Dib) -> bool {
    d.bits == 32
        && (0..d.height).any(|row| {
            let at = d.xor + row * d.stride;
            b[at..at + 4 * d.width]
                .iter()
                .skip(3)
                .step_by(4)
                .any(|&a| a != 0)
        })
}

fn decode(b: &[u8], d: &Dib) -> Result<Vec<u8>> {
    let alpha = has_alpha(b, d);
    let mut rgba = Vec::with_capacity(d.width * d.height * 4);
    for y in 0..d.height {
        let row = d.height - 1 - y;
        let line = &b[d.xor + row * d.stride..][..d.stride];
        let mask = &b[d.mask + row * d.mask_stride..][..d.mask_stride];
        for x in 0..d.width {
            let (colour, a) = match d.bits {
                24 | 32 => {
                    let p = &line[x * usize::from(d.bits / 8)..];
                    ([p[2], p[1], p[0]], if d.bits == 32 { p[3] } else { 0 })
                }
                bits => {
                    let per = 8 / usize::from(bits);
                    let shift = 8 - usize::from(bits) * (x % per + 1);
                    let index = usize::from(line[x / per] >> shift) & ((1 << bits) - 1);
                    if index >= d.palette {
                        return Err(bad(format!(
                            "a pixel of the cursor names colour {index} of a palette of {}",
                            d.palette
                        )));
                    }
                    let p = &b[d.xor - 4 * d.palette + 4 * index..];
                    ([p[2], p[1], p[0]], 0)
                }
            };
            let clear = mask[x / 8] & (0x80 >> (x % 8)) != 0;
            let a = match (alpha, clear) {
                (true, _) => a,
                (false, true) => 0,
                (false, false) => 255,
            };
            rgba.extend([colour[0], colour[1], colour[2], a]);
        }
    }
    Ok(rgba)
}

/// The first picture of the cursor file `bytes`. Refused: a file that is not a cursor (type 2) or whose picture is cut.
pub fn read(bytes: &[u8]) -> Result<Cursor> {
    let p = parse(bytes)?;
    let (width, height, bits, rgba) = match &p.dib {
        Some(d) => (d.width as u32, d.height as u32, d.bits, decode(bytes, d)?),
        None => {
            let data = &bytes[p.start..p.end];
            let png = image::load_from_memory_with_format(data, image::ImageFormat::Png)
                .map_err(|e| bad(format!("the cursor's PNG picture: {e}")))?
                .to_rgba8();
            (png.width(), png.height(), 0, png.into_raw())
        }
    };
    Ok(Cursor {
        width,
        height,
        hotspot: p.hotspot,
        bits,
        pictures: p.pictures,
        rgba,
    })
}

/// The cursor in words, as the texture editor names a picture's kind: `CUR 24-bit, hotspot 3, 5`.
pub fn words(c: &Cursor) -> String {
    let kind = match c.bits {
        0 => "PNG".to_owned(),
        bits => format!("{bits}-bit"),
    };
    let more = match c.pictures {
        1 => String::new(),
        n => format!(", {n} pictures (the first shown)"),
    };
    format!("CUR {kind}, hotspot {}, {}{more}", c.hotspot.0, c.hotspot.1)
}

/// `Ok` when the cursor `original` is written back here: one whose first picture is a 24- or 32-bit bitmap.
pub fn writable(original: &[u8]) -> Result<()> {
    read(original)?;
    match parse(original)?.dib {
        Some(d) if matches!(d.bits, 24 | 32) => Ok(()),
        Some(d) => Err(bad(format!(
            "the cursor's picture is {}-bit: the studio writes back a cursor of 24 or 32 bits",
            d.bits
        ))),
        None => Err(bad(
            "the cursor's picture is a PNG: the studio writes back a cursor of 24 or 32 bits",
        )),
    }
}

/// The cursor `original` with the picture `rgba` (`width` x `height`, top row first) and its hotspot kept (`None`) or
/// set. A picture of the same size is written over the old one pixel by pixel, so a pixel that did not change keeps
/// its bytes; another size is written whole. A 24-bit cursor (or a 32-bit one without alpha) shows a pixel or leaves it
/// out by its mask: one less than half see-through is left out. The notes say what changed on the way.
pub fn write(
    original: &[u8],
    width: u32,
    height: u32,
    rgba: &[u8],
    hotspot: Option<(u16, u16)>,
) -> Result<(Vec<u8>, Vec<String>)> {
    writable(original)?;
    let p = parse(original)?;
    let d = p.dib.ok_or_else(|| bad("the cursor's picture is a PNG"))?;
    let was = read(original)?;
    let (w, h) = (width as usize, height as usize);
    if !(1..=MAX_SIDE).contains(&w) || !(1..=MAX_SIDE).contains(&h) {
        return Err(bad(format!(
            "a cursor's picture is 1 to 256 pixels a side, and this one is {width} x {height}"
        )));
    }
    if rgba.len() != w * h * 4 {
        return Err(bad("the picture's pixels do not fill its size"));
    }
    let same = (w, h) == (d.width, d.height);
    let hot = hotspot.unwrap_or(p.hotspot);
    if (hotspot.is_some() || !same) && (usize::from(hot.0) >= w || usize::from(hot.1) >= h) {
        return Err(bad(format!(
            "the hotspot {}, {} is outside the {width} x {height} picture: set one inside it",
            hot.0, hot.1
        )));
    }
    let mut notes = Vec::new();
    let masked = !has_alpha(original, &d);
    let (mut out, at) = if same {
        (original.to_vec(), d)
    } else {
        if p.pictures > 1 {
            return Err(bad(format!(
                "the cursor holds {} pictures: its first is replaced at its own size only, {} x {}",
                p.pictures, d.width, d.height
            )));
        }
        notes.push(format!(
            "The picture is now {width}x{height}; the cursor it replaces was {}x{}.",
            d.width, d.height
        ));
        resized(original, &p, &d, w, h)
    };
    let mut partly = 0;
    let bytes = usize::from(d.bits / 8);
    for y in 0..h {
        let row = h - 1 - y;
        for x in 0..w {
            let px = &rgba[(y * w + x) * 4..][..4];
            if same && *px == was.rgba[(y * w + x) * 4..][..4] {
                continue;
            }
            let clear = px[3] < 128;
            partly += usize::from(masked && px[3] != 0 && px[3] != 255);
            let colour = if masked && clear {
                [0; 3]
            } else {
                [px[2], px[1], px[0]]
            };
            let c = at.xor + row * at.stride + x * bytes;
            out[c..c + 3].copy_from_slice(&colour);
            if d.bits == 32 {
                out[c + 3] = if masked { 0 } else { px[3] };
            }
            let (m, bit) = (at.mask + row * at.mask_stride + x / 8, 0x80u8 >> (x % 8));
            out[m] = if clear { out[m] | bit } else { out[m] & !bit };
        }
    }
    if partly > 0 {
        notes.push(format!(
            "This cursor shows a pixel or leaves it out (its mask): {partly} partly see-through pixels were shown or \
             left out."
        ));
    }
    if hot != p.hotspot {
        notes.push(format!(
            "The hotspot is now {}, {}; it was {}, {}.",
            hot.0, hot.1, p.hotspot.0, p.hotspot.1
        ));
    }
    out[10..12].copy_from_slice(&hot.0.to_le_bytes());
    out[12..14].copy_from_slice(&hot.1.to_le_bytes());
    let back = read(&out)?;
    if (back.width, back.height, back.hotspot) != (width, height, hot) {
        return Err(bad(
            "written, the cursor would not read back as its picture: nothing was saved",
        ));
    }
    Ok((out, notes))
}

/// `original` with its one picture made `w` x `h` (its pixels 0) and the bytes after the picture kept, and its layout.
fn resized(original: &[u8], p: &Picture, d: &Dib, w: usize, h: usize) -> (Vec<u8>, Dib) {
    let (stride, mask_stride) = strides(w, d.bits);
    let pixels = (stride + mask_stride) * h;
    let mut out = original[..HEADER + ENTRY].to_vec();
    // An entry's side of 256 is written 0.
    (out[6], out[7]) = (w as u8, h as u8);
    out[14..18].copy_from_slice(&((INFO + pixels) as u32).to_le_bytes());
    out[18..22].copy_from_slice(&((HEADER + ENTRY) as u32).to_le_bytes());
    let mut info = original[p.start..p.start + INFO].to_vec();
    info[4..8].copy_from_slice(&(w as u32).to_le_bytes());
    info[8..12].copy_from_slice(&(2 * h as u32).to_le_bytes());
    info[20..24].copy_from_slice(&(pixels as u32).to_le_bytes());
    // The picture is written without the optional palette.
    info[32..36].fill(0);
    out.extend(info);
    out.resize(out.len() + pixels, 0);
    out.extend(&original[p.end..]);
    let xor = HEADER + ENTRY + INFO;
    let layout = Dib {
        width: w,
        height: h,
        bits: d.bits,
        palette: 0,
        xor,
        stride,
        mask: xor + stride * h,
        mask_stride,
    };
    (out, layout)
}

#[cfg(test)]
mod tests;
