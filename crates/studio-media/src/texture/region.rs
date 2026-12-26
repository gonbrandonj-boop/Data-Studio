//! One rectangle of a picture written over, the rest of the file kept: an icon in its sheet.
//!
//! - DDS: only the bytes of the rectangle change, and the file keeps its length. In a block format those are the 4x4
//!   blocks the rectangle touches, in every level the file holds; every other block stays byte for byte, so the other
//!   icons do not go through the encoder again. A level under the first takes the rectangle's pixels from the level
//!   above by the client's filter ([`box_filter_half`]); its other pixels are the file's own.
//! - TGA, BMP and PNG hold their pixels exactly: the file is written again in its own form ([`write`]) with the
//!   rectangle changed, and refused if a pixel outside it would read differently.
//! - A JPG packs the whole picture at once, and a cursor is one picture: refused.

use super::codec::{box_filter_half, decode_level};
use super::import::{Image, Stored, read_image};
use super::ktx2::{full_mip_count, level_size};
use super::legacy_read::client_alpha;
use super::legacy_write::{
    DDS_HEADER, DDS_MIPMAPCOUNT, Own, Pixels, Written, dds_pixels, encode_blocks, level0, losses,
    u32_at, write,
};
use crate::error::{FormatError, Result};

fn bad(message: impl Into<String>) -> FormatError {
    FormatError::Invalid(format!("picture: {}", message.into()))
}

/// A rectangle of a picture, in pixels of its largest level.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rect {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

impl Rect {
    /// The cell (`column`, `row`) of a sheet of `sheet` pixels cut into `grid` equal cells across and down. Refused
    /// when the sheet is not a whole number of cells, or the cell is outside it.
    pub fn cell(sheet: (u32, u32), grid: (u32, u32), at: (u32, u32)) -> Result<Self> {
        let ((w, h), (columns, rows), (column, row)) = (sheet, grid, at);
        if columns == 0 || rows == 0 || !w.is_multiple_of(columns) || !h.is_multiple_of(rows) {
            return Err(bad(format!(
                "a sheet of {w}x{h} is not a whole number of icons, {columns} across and {rows} down"
            )));
        }
        if column >= columns || row >= rows {
            return Err(bad(format!(
                "the sheet has no icon at column {column}, row {row}: it holds {columns} across and {rows} down"
            )));
        }
        let (cw, ch) = (w / columns, h / rows);
        Ok(Self {
            x: column * cw,
            y: row * ch,
            width: cw,
            height: ch,
        })
    }

    /// The icon (`column`, `row`) of an icon sheet of `sheet` pixels that is `columns` icons wide: an icon is as high
    /// as it is wide.
    ///
    /// The client names 16 rows for every sheet (`studio_tables::tables::icons`), which is so for the sheets 512
    /// pixels high. The four sample clients hold others: Episode 4's numbered sheets are 128x256 with 32-pixel icons
    /// 4 across and 8 down, and a few of every episode are 128x128. In every sheet seen an icon is square, so the rows
    /// are counted from the sheet, not named: a sixteenth of a 256-high sheet is the upper half of an icon. No client
    /// code was read for this; it is what the sheets hold (ruling, 2026-12-21, docs/FORMAT_MATRIX.md).
    pub fn icon(sheet: (u32, u32), columns: u32, at: (u32, u32)) -> Result<Self> {
        let (w, h) = sheet;
        if w == 0
            || h == 0
            || columns == 0
            || !w.is_multiple_of(columns)
            || !h.is_multiple_of(w / columns)
        {
            return Err(bad(format!(
                "a sheet of {w}x{h} is not a whole number of square icons, {columns} across"
            )));
        }
        Self::cell(sheet, (columns, h / (w / columns)), at)
    }

    /// The pixels of level `n` (of `lw` x `lh`) this rectangle's pixels are part of.
    fn at_level(self, n: u32, lw: u32, lh: u32) -> Self {
        let x = (self.x >> n).min(lw - 1);
        let y = (self.y >> n).min(lh - 1);
        let right = (((self.x + self.width - 1) >> n) + 1).min(lw);
        let bottom = (((self.y + self.height - 1) >> n) + 1).min(lh);
        Self {
            x,
            y,
            width: right - x,
            height: bottom - y,
        }
    }

    fn holds(self, x: u32, y: u32) -> bool {
        x >= self.x && x < self.x + self.width && y >= self.y && y < self.y + self.height
    }

    /// How many pixels it holds.
    pub fn pixels(self) -> usize {
        self.width as usize * self.height as usize
    }
}

/// The pixels of `rect` cut from `rgba`, a picture `width` across.
pub fn crop(rgba: &[u8], width: u32, rect: Rect) -> Result<Vec<u8>> {
    let (w, x, rw) = (width as usize, rect.x as usize, rect.width as usize);
    let mut out = Vec::with_capacity(rect.pixels() * 4);
    for y in rect.y as usize..(rect.y + rect.height) as usize {
        let row = rgba
            .get((y * w + x) * 4..(y * w + x + rw) * 4)
            .ok_or_else(|| bad("the rectangle is outside the picture"))?;
        out.extend_from_slice(row);
    }
    Ok(out)
}

/// A picture of `from` pixels made `to` pixels: its colours weighted by their alpha while they are mixed, so that a
/// clear pixel's colour does not show as a fringe around what is drawn.
pub fn fit(rgba: Vec<u8>, from: (u32, u32), to: (u32, u32)) -> Result<Vec<u8>> {
    if from == to {
        return Ok(rgba);
    }
    let mut picture = image::RgbaImage::from_raw(from.0, from.1, rgba)
        .ok_or_else(|| bad("the picture's pixels do not match its size"))?;
    if to.0 == 0 || to.1 == 0 {
        return Err(bad("a picture cannot be made empty"));
    }
    for p in picture.pixels_mut() {
        let a = u16::from(p[3]);
        for c in &mut p.0[..3] {
            *c = ((u16::from(*c) * a + 127) / 255) as u8;
        }
    }
    let mut out = image::imageops::resize(
        &picture,
        to.0,
        to.1,
        image::imageops::FilterType::CatmullRom,
    );
    for p in out.pixels_mut() {
        let a = u16::from(p[3]);
        for c in &mut p.0[..3] {
            // A clear pixel has no colour to bring back.
            if let Some(plain) = (u16::from(*c) * 255 + a / 2).checked_div(a) {
                *c = plain.min(255) as u8;
            }
        }
    }
    Ok(out.into_raw())
}

/// `pixels`, which fill `rect`, put into `rgba`, a picture `width` across.
fn paste(rgba: &mut [u8], width: u32, rect: Rect, pixels: &[u8]) {
    let (w, x, rw) = (width as usize, rect.x as usize, rect.width as usize);
    for (i, row) in pixels.chunks_exact(rw * 4).enumerate() {
        let at = ((rect.y as usize + i) * w + x) * 4;
        rgba[at..at + rw * 4].copy_from_slice(row);
    }
}

/// How many pixels outside `rect` differ between two pictures of one size, `width` across.
fn changed_outside(before: &[u8], after: &[u8], width: u32, rect: Rect) -> usize {
    let (a, b) = (before.as_chunks::<4>().0, after.as_chunks::<4>().0);
    (a.iter().zip(b).enumerate())
        .filter(|(i, (p, q))| {
            let (x, y) = ((i % width as usize) as u32, (i / width as usize) as u32);
            p != q && !rect.holds(x, y)
        })
        .count()
}

fn inside(rect: Rect, width: u32, height: u32) -> Result<()> {
    let fits = |at: u32, len: u32, of: u32| at.checked_add(len).is_some_and(|end| end <= of);
    if rect.width == 0
        || rect.height == 0
        || !fits(rect.x, rect.width, width)
        || !fits(rect.y, rect.height, height)
    {
        return Err(bad(format!(
            "a rectangle of {}x{} at {}, {} is not inside the picture of {width}x{height}",
            rect.width, rect.height, rect.x, rect.y
        )));
    }
    Ok(())
}

/// `rect` of the picture `original` written over with `rgba` (which fills it), every byte or pixel outside it kept;
/// the notes say what the file's form drops of the new pixels.
pub fn write_region(original: &[u8], rect: Rect, rgba: &[u8]) -> Result<Written> {
    if rgba.len() != rect.pixels() * 4 {
        return Err(bad("the new pixels do not fill the rectangle"));
    }
    match Own::of(original) {
        Some(Own::Dds) => dds_region(original, rect, rgba),
        Some(kind @ (Own::Tga | Own::Bmp | Own::Png)) => whole(kind, original, rect, rgba),
        Some(Own::Jpg) => Err(bad(
            "a JPG packs the whole picture at once: one part of it cannot be changed without changing the rest",
        )),
        Some(Own::Cur) => Err(bad("a cursor is one picture, not a sheet of them")),
        None => Err(bad(
            "the file is not a DDS, TGA, BMP or PNG the studio writes back",
        )),
    }
}

/// The picture `original` as an old client reads it, level 0: its width, height and RGBA.
pub fn read_level0(original: &[u8]) -> Result<(u32, u32, Vec<u8>)> {
    let kind =
        Own::of(original).ok_or_else(|| bad("the file is not a picture the studio reads"))?;
    if kind == Own::Dds {
        let (pixels, w, h, _) = dds_shape(original)?;
        let len = pixels.level_bytes(w, h);
        let level = (original.get(DDS_HEADER..DDS_HEADER + len))
            .ok_or_else(|| bad("the DDS is shorter than its first level"))?;
        return Ok((w, h, decode(pixels, w, h, level)?));
    }
    let image = client_image(kind, original)?;
    Ok((image.width, image.height, level0(&image)?))
}

fn client_image(kind: Own, original: &[u8]) -> Result<Image> {
    let mut image = read_image(original, kind.extension())?;
    if let Stored::Rgba(levels) = &mut image.stored
        && let Some(first) = levels.first_mut()
    {
        client_alpha(original, first);
    }
    Ok(image)
}

/// A TGA, BMP or PNG written again in its own form with `rect` changed.
fn whole(kind: Own, original: &[u8], rect: Rect, rgba: &[u8]) -> Result<Written> {
    let image = client_image(kind, original)?;
    let (w, h) = (image.width, image.height);
    inside(rect, w, h)?;
    let before = level0(&image)?;
    let mut now = before.clone();
    paste(&mut now, w, rect, rgba);
    let patched = Image {
        stored: Stored::Rgba(vec![now]),
        ..image
    };
    let written = write(original, &patched)?;
    let after = level0(&client_image(kind, &written.bytes)?)?;
    if changed_outside(&before, &after, w, rect) != 0 {
        return Err(bad(
            "written again, pixels outside the rectangle would read differently: nothing was changed",
        ));
    }
    Ok(written)
}

/// How a DDS stores its pixels, its size and how many levels it holds; a cube or volume texture is refused.
fn dds_shape(original: &[u8]) -> Result<(Pixels, u32, u32, u32)> {
    let header = original
        .get(..DDS_HEADER)
        .ok_or_else(|| bad("the DDS is shorter than its header"))?;
    let flags = u32_at(header, 8);
    if u32_at(header, 112) & 0x200 != 0 || (flags & 0x80_0000 != 0 && u32_at(header, 24) > 1) {
        return Err(bad("DDS cube and volume textures are not written here"));
    }
    let pixels = dds_pixels(header)?;
    let (w, h) = (u32_at(header, 16), u32_at(header, 12));
    // Every size reckoned from the header then fits.
    let fits = (u64::from(w) + 3)
        .checked_mul(u64::from(h) + 3)
        .and_then(|n| n.checked_mul(8))
        .is_some_and(|n| usize::try_from(n).is_ok());
    if w == 0 || h == 0 || !fits {
        return Err(bad(format!("a DDS of {w}x{h} is not written here")));
    }
    let levels = match flags & DDS_MIPMAPCOUNT {
        0 => 1,
        _ => u32_at(header, 28).max(1),
    }
    .min(full_mip_count(w, h));
    Ok((pixels, w, h, levels))
}

/// One level's bytes as RGBA; an uncompressed pixel without an alpha mask is opaque.
fn decode(pixels: Pixels, width: u32, height: u32, level: &[u8]) -> Result<Vec<u8>> {
    let (bytes, masks) = match pixels {
        Pixels::Blocks(format) => return decode_level(format, width, height, level),
        Pixels::Plain(bytes, masks) => (bytes, masks),
    };
    let mut out = Vec::with_capacity(level.len() / bytes * 4);
    for p in level.chunks_exact(bytes) {
        let v = (p.iter().enumerate()).fold(0u32, |v, (i, &b)| v | u32::from(b) << (8 * i));
        let channel = |m: u32| match m {
            0 => 255,
            _ => ((v & m) >> m.trailing_zeros()) as u8,
        };
        out.extend_from_slice(&masks.map(channel));
    }
    Ok(out)
}

fn dds_region(original: &[u8], rect: Rect, rgba: &[u8]) -> Result<Written> {
    let (pixels, w0, h0, levels) = dds_shape(original)?;
    inside(rect, w0, h0)?;
    let mut out = original.to_vec();
    let mut notes = match pixels {
        Pixels::Blocks(format) => losses(format, rgba),
        Pixels::Plain(_, [.., 0]) if rgba.as_chunks::<4>().0.iter().any(|p| p[3] != 255) => {
            vec!["This sheet keeps no transparency: the picture's is dropped.".to_owned()]
        }
        Pixels::Plain(..) => Vec::new(),
    };
    let mut at = DDS_HEADER;
    // The level above as it reads with the rectangle changed: the next level's pixels are filtered from it.
    let mut above: Option<(u32, u32, Vec<u8>)> = None;
    // Pixels of the smaller levels outside the icon's part of them that read differently afterwards.
    let mut beside = 0;
    for n in 0..levels {
        let (lw, lh) = level_size(w0, h0, n);
        let len = pixels.level_bytes(lw, lh);
        let level = (original.get(at..at + len))
            .ok_or_else(|| bad("the DDS is shorter than its levels"))?;
        let before = decode(pixels, lw, lh, level)?;
        let part = rect.at_level(n, lw, lh);
        let new = match &above {
            None => rgba.to_vec(),
            Some((aw, ah, a)) => crop(&box_filter_half(*aw, *ah, a).2, lw, part)?,
        };
        let mut now = before.clone();
        paste(&mut now, lw, part, &new);
        match pixels {
            Pixels::Blocks(format) => {
                let touched = blocks(part, lw, lh);
                let packed = encode_blocks(
                    format,
                    touched.width,
                    touched.height,
                    &crop(&now, lw, touched)?,
                )?;
                let size = format.block_bytes();
                let (across, part_across) =
                    (lw.div_ceil(4) as usize, touched.width.div_ceil(4) as usize);
                for (i, block) in packed.chunks_exact(size).enumerate() {
                    let (bx, by) = (
                        touched.x as usize / 4 + i % part_across,
                        touched.y as usize / 4 + i / part_across,
                    );
                    let to = at + (by * across + bx) * size;
                    out[to..to + size].copy_from_slice(block);
                }
                let after = decode(pixels, lw, lh, &out[at..at + len])?;
                let outside = changed_outside(&before, &after, lw, part);
                if n == 0 {
                    notes.extend(shared_note(outside));
                } else {
                    beside += outside;
                }
            }
            Pixels::Plain(bytes, masks) => {
                plain_rows(&mut out[at..at + len], lw, part, &new, bytes, masks)
            }
        }
        above = Some((lw, lh, now));
        at += len;
    }
    if levels > 1 {
        // In a small level an icon is a pixel or two, so its 4x4 blocks are its neighbours' too.
        let shared = match beside {
            0 => String::new(),
            n => format!(
                " There the icons share their 4x4 blocks: {n} pixels of the icons beside it were packed again with it."
            ),
        };
        notes.push(format!(
            "The sheet's {} smaller levels took the new picture too.{shared}",
            levels - 1
        ));
    }
    Ok(Written { bytes: out, notes })
}

/// The whole 4x4 blocks `part` touches, as a rectangle of the level (cut at the level's right and lower edge, as the
/// level's own last blocks are).
fn blocks(part: Rect, lw: u32, lh: u32) -> Rect {
    let (x, y) = (part.x / 4 * 4, part.y / 4 * 4);
    let right = ((part.x + part.width).div_ceil(4) * 4).min(lw);
    let bottom = ((part.y + part.height).div_ceil(4) * 4).min(lh);
    Rect {
        x,
        y,
        width: right - x,
        height: bottom - y,
    }
}

fn shared_note(pixels: usize) -> Option<String> {
    (pixels > 0).then(|| {
        format!(
            "The picture does not end on the sheet's 4x4 blocks: {pixels} pixels beside it were packed again and differ slightly."
        )
    })
}

/// `new`, which fills `part`, written into the uncompressed `level`: each channel at its mask's place, the bits no
/// mask covers as the file holds them.
fn plain_rows(level: &mut [u8], lw: u32, part: Rect, new: &[u8], bytes: usize, masks: [u32; 4]) {
    let covered = masks.iter().fold(0u32, |all, m| all | m);
    for (i, p) in new.as_chunks::<4>().0.iter().enumerate() {
        let (x, y) = (
            part.x as usize + i % part.width as usize,
            part.y as usize + i / part.width as usize,
        );
        let at = (y * lw as usize + x) * bytes;
        let old = (level[at..at + bytes].iter().enumerate())
            .fold(0u32, |v, (k, &b)| v | u32::from(b) << (8 * k));
        let v = masks
            .iter()
            .zip(p)
            .fold(old & !covered, |v, (&m, &c)| match m {
                0 => v,
                _ => v | u32::from(c) << m.trailing_zeros(),
            });
        level[at..at + bytes].copy_from_slice(&v.to_le_bytes()[..bytes]);
    }
}
