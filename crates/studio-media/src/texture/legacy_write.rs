//! Pictures written back in their own form: a replacement keeps the kind and the shape
//! of the file it replaces, known by the file's bytes as the old client reads it (D3DX, by content: 10 to 19 of each
//! client's `.dds` files are BMP or TGA).
//!
//! - DDS: DXT1 (BC1 with one bit of alpha: a block holding a pixel under 128 is written in three-colour mode, that pixel
//!   transparent), DXT2/DXT3 (BC2: the colour half of a BC3 block, which both read in four-colour mode only, and the
//!   alpha as explicit 4-bit values), DXT4/DXT5 (BC3), and 24/32-bit by the header's byte masks. The header is kept
//!   byte for byte; width, height, mip count and pitch or linear size follow a new size only. The file's mip count is
//!   kept (a full chain stays full at a new size), the levels a picture lacks made with the client's filter
//!   ([`rgba_chain`]); blocks of the file's format the picture holds are kept as they are, and bytes after the levels
//!   stay.
//! - TGA types 2 and 10 of 24 or 32 bits: the header, ID, row order and the bytes after the pixels kept (a TGA 2.0
//!   footer's offsets follow pixels that grew or shrank), RLE rows packed the way the file packs them ([`rle_row`]).
//! - BMP, uncompressed 24 or 32-bit (a 32-bit pixel's unused high byte as the file holds it): the headers, row order
//!   and the bytes after the pixels kept.
//! - JPG (written at quality [`JPG_QUALITY`]) and PNG.
//!
//! [`write_form`] writes a picture in another form, the one the user chose.

use super::codec::{decode_level, encode_level, rgba_chain};
use super::import::{Image, Stored};
use super::ktx2::{TexFormat, check_size, full_mip_count, level_size};
use crate::error::{FormatError, Result};

/// The quality a JPG is written at: its own is not in the file.
pub const JPG_QUALITY: u8 = 90;

pub(super) const DDS_HEADER: usize = 128;
pub(super) const DDS_MIPMAPCOUNT: u32 = 0x2_0000;
const TGA_FOOTER: &[u8] = b"TRUEVISION-XFILE.\0";

fn bad(message: impl Into<String>) -> FormatError {
    FormatError::Invalid(format!("picture: {}", message.into()))
}

pub(super) fn u16_at(b: &[u8], at: usize) -> u16 {
    u16::from_le_bytes([b[at], b[at + 1]])
}

pub(super) fn u32_at(b: &[u8], at: usize) -> u32 {
    u32::from_le_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]])
}

fn put_u16(b: &mut [u8], at: usize, v: u16) {
    b[at..at + 2].copy_from_slice(&v.to_le_bytes());
}

fn put_u32(b: &mut [u8], at: usize, v: u32) {
    b[at..at + 4].copy_from_slice(&v.to_le_bytes());
}

/// A picture kind the studio writes back.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Own {
    Dds,
    Tga,
    Bmp,
    Jpg,
    Png,
    /// A Windows cursor ([`crate::legacy::cursor`]).
    Cur,
}

impl Own {
    /// The kind of `bytes`: DDS by its magic (or by the magic with its first byte zeroed, as 9 of the samples' files
    /// have it), BMP, JPG and PNG by theirs, a cursor by its whole first picture, and a TGA of a type and depth
    /// written here by its header.
    pub fn of(bytes: &[u8]) -> Option<Self> {
        if bytes.starts_with(b"DDS ") || bytes.starts_with(b"\0DS ") {
            return Some(Self::Dds);
        }
        if bytes.starts_with(b"BM") {
            return Some(Self::Bmp);
        }
        if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
            return Some(Self::Jpg);
        }
        if bytes.starts_with(b"\x89PNG") {
            return Some(Self::Png);
        }
        if crate::legacy::cursor::read(bytes).is_ok() {
            return Some(Self::Cur);
        }
        let tga = bytes.len() >= 18
            && bytes[1] == 0
            && matches!(bytes[2], 2 | 10)
            && matches!(bytes[16], 24 | 32)
            && u16_at(bytes, 12) > 0
            && u16_at(bytes, 14) > 0;
        tga.then_some(Self::Tga)
    }

    pub fn extension(self) -> &'static str {
        match self {
            Self::Dds => "dds",
            Self::Tga => "tga",
            Self::Bmp => "bmp",
            Self::Jpg => "jpg",
            Self::Png => "png",
            Self::Cur => "cur",
        }
    }

    pub fn from_extension(extension: &str) -> Option<Self> {
        match extension.to_ascii_lowercase().as_str() {
            "dds" => Some(Self::Dds),
            "tga" => Some(Self::Tga),
            "bmp" => Some(Self::Bmp),
            "jpg" | "jpeg" => Some(Self::Jpg),
            "png" => Some(Self::Png),
            _ => None,
        }
    }
}

/// A picture written in its own form, and what changed on the way.
#[derive(Debug, Clone)]
pub struct Written {
    pub bytes: Vec<u8>,
    pub notes: Vec<String>,
}

/// `image` written as a file of `original`'s own kind and shape.
pub fn write(original: &[u8], image: &Image) -> Result<Written> {
    write_with(original, image, None)
}

/// [`write`], a cursor with its hotspot set (`Some`) or kept. Only a cursor has a hotspot.
pub fn write_with(original: &[u8], image: &Image, hotspot: Option<(u16, u16)>) -> Result<Written> {
    let kind = Own::of(original).ok_or_else(|| {
        bad("the file it replaces is not a DDS, TGA, BMP, JPG, PNG or cursor the studio writes back")
    })?;
    match kind {
        Own::Cur => {
            let rgba = level0(image)?;
            let (bytes, notes) =
                crate::legacy::cursor::write(original, image.width, image.height, &rgba, hotspot)?;
            Ok(Written { bytes, notes })
        }
        _ if hotspot.is_some() => Err(bad("only a cursor has a hotspot")),
        _ => write_as(kind, original, image),
    }
}

/// `Ok` when `original` is written back here, else why not (a TGA or BMP of another kind, a DDS of another format, a
/// cube map, not a picture of these kinds): its kind and shape are written with a 4x4 picture, which meets every check a
/// replacement meets.
pub fn writable(original: &[u8]) -> Result<()> {
    // Told apart from "not a picture": these are read, and why they are never written is theirs to say.
    if original.starts_with(b"GIF8") {
        return Err(bad(
            "a GIF is read by its first frame only, so writing it back would drop the rest of an animation: the studio never writes one. Save as… makes a PNG, DDS, TGA, BMP or JPG of the frame shown",
        ));
    }
    if super::ktx2_file::is(original) {
        return Err(bad(
            "a KTX2 texture is read to look at: the studio writes none. Save as… makes a PNG, DDS, TGA, BMP or JPG of it",
        ));
    }
    if Own::of(original) == Some(Own::Cur) {
        return crate::legacy::cursor::writable(original);
    }
    let probe = Image {
        width: 4,
        height: 4,
        stored: Stored::Rgba(vec![vec![255; 64]]),
        kind: String::new(),
    };
    write(original, &probe).map(drop)
}

/// `image` as a new file of `kind` (Save as): a DDS is a DXT5 when the picture has transparency and a DXT1 when
/// it has none, with a full chain of mips; a TGA is uncompressed (type 2, bottom-up), 32-bit with transparency and
/// 24-bit without; a BMP is 24-bit, bottom-up.
pub fn write_new(kind: Own, image: &Image) -> Result<Written> {
    let alpha = has_alpha(&level0(image)?);
    let (w, h) = (image.width, image.height);
    let template = match (kind, alpha) {
        (Own::Dds, true) => dds_header(b"DXT5", w, h),
        (Own::Dds, false) => dds_header(b"DXT1", w, h),
        (Own::Tga, true) => empty_file(Form::Tga32),
        (Own::Tga, false) => empty_file(Form::Tga24),
        (Own::Bmp, _) => empty_file(Form::Bmp24),
        (Own::Jpg | Own::Png, _) => Vec::new(),
        (Own::Cur, _) => {
            return Err(bad(
                "a new cursor is not made here: save the picture as another kind",
            ));
        }
    };
    write_as(kind, &template, image)
}

/// The kind and pixel format of a picture, of those the game's client reads: a DDS, TGA or BMP for a scene texture
/// (no 16-bit pixels and no DDS of another codec, so no BC7), a PNG, JPG or BMP for an interface image.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Form {
    Dxt1,
    Dxt3,
    Dxt5,
    Dds32,
    Dds24,
    Tga32,
    Tga24,
    Bmp24,
    Png,
    Jpg,
}

/// The R, G, B and A masks of A8R8G8B8.
const ARGB: [u32; 4] = [0xFF_0000, 0xFF00, 0xFF, 0xFF00_0000];
const RGB: [u32; 4] = [0xFF_0000, 0xFF00, 0xFF, 0];

impl Form {
    pub const ALL: [Self; 10] = [
        Self::Dxt1,
        Self::Dxt3,
        Self::Dxt5,
        Self::Dds32,
        Self::Dds24,
        Self::Tga32,
        Self::Tga24,
        Self::Bmp24,
        Self::Png,
        Self::Jpg,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::Dxt1 => "DDS DXT1",
            Self::Dxt3 => "DDS DXT3",
            Self::Dxt5 => "DDS DXT5",
            Self::Dds32 => "DDS 32-bit",
            Self::Dds24 => "DDS 24-bit",
            Self::Tga32 => "TGA 32-bit",
            Self::Tga24 => "TGA 24-bit",
            Self::Bmp24 => "BMP 24-bit",
            Self::Png => "PNG",
            Self::Jpg => "JPG",
        }
    }

    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|f| f.name() == name)
    }

    pub fn kind(self) -> Own {
        match self {
            Self::Dxt1 | Self::Dxt3 | Self::Dxt5 | Self::Dds32 | Self::Dds24 => Own::Dds,
            Self::Tga32 | Self::Tga24 => Own::Tga,
            Self::Bmp24 => Own::Bmp,
            Self::Png => Own::Png,
            Self::Jpg => Own::Jpg,
        }
    }

    /// The block format of a DXT.
    pub fn blocks(self) -> Option<TexFormat> {
        match self {
            Self::Dxt1 => Some(TexFormat::Bc1),
            Self::Dxt3 => Some(TexFormat::Bc2),
            Self::Dxt5 => Some(TexFormat::Bc3),
            _ => None,
        }
    }

    /// The form of a file's bytes; `None` for one that is none of these (a cursor, a 32-bit BMP, other channel masks).
    pub fn of(bytes: &[u8]) -> Option<Self> {
        let deep = |at: usize| bytes.get(at).copied();
        match Own::of(bytes)? {
            Own::Dds => match dds_pixels(bytes.get(..DDS_HEADER)?).ok()? {
                Pixels::Blocks(format) => {
                    (Self::ALL.into_iter()).find(|f| f.blocks() == Some(format))
                }
                Pixels::Plain(4, ARGB) => Some(Self::Dds32),
                Pixels::Plain(3, RGB) => Some(Self::Dds24),
                Pixels::Plain(..) => None,
            },
            Own::Tga if deep(16) == Some(32) => Some(Self::Tga32),
            Own::Tga => Some(Self::Tga24),
            Own::Bmp => (deep(28) == Some(24)).then_some(Self::Bmp24),
            Own::Png => Some(Self::Png),
            Own::Jpg => Some(Self::Jpg),
            Own::Cur => None,
        }
    }
}

/// A TGA or BMP of `form` with no pixels, for [`write_as`] to fill.
fn empty_file(form: Form) -> Vec<u8> {
    if form == Form::Bmp24 {
        let mut t = vec![0u8; 54];
        t[..2].copy_from_slice(b"BM");
        put_u32(&mut t, 2, 54);
        put_u32(&mut t, 10, 54);
        put_u32(&mut t, 14, 40);
        put_u16(&mut t, 26, 1);
        put_u16(&mut t, 28, 24);
        return t;
    }
    let mut t = vec![0u8; 18];
    t[2] = 2;
    (t[16], t[17]) = if form == Form::Tga32 {
        (32, 8)
    } else {
        (24, 0)
    };
    t
}

pub(super) const WHOLE_BLOCKS: &str =
    "a compressed format needs a width and a height that are multiples of 4";

const ONE_BIT: &str = "DXT1 keeps one bit of transparency: pixels more than half transparent are cut out, the rest are opaque.";

/// What writing `rgba` as blocks of `format` drops.
pub(super) fn losses(format: TexFormat, rgba: &[u8]) -> Vec<String> {
    let mut notes =
        vec!["Compressing loses a little colour detail; changing back does not restore it.".into()];
    if format == TexFormat::Bc1 && has_alpha(rgba) {
        notes.push(ONE_BIT.to_owned());
    }
    notes.extend(coarse_alpha(format, rgba));
    notes
}

fn coarse_alpha(format: TexFormat, rgba: &[u8]) -> Option<String> {
    let between = |p: &[u8; 4]| !p[3].is_multiple_of(17);
    (format == TexFormat::Bc2 && rgba.as_chunks::<4>().0.iter().any(between))
        .then(|| "DXT3 keeps 16 steps of transparency: soft edges can show steps.".to_owned())
}

/// `image` written in the place of `original` as `form`: a DDS that replaces a DDS keeps its header but for the pixel
/// format, and so its mip count; any other holds the levels `image` has.
pub fn write_form(original: &[u8], image: &Image, form: Form) -> Result<Written> {
    let (w, h) = (image.width, image.height);
    check_size(TexFormat::Rgba8, w, h)?;
    if form.blocks().is_some() && (w % 4 != 0 || h % 4 != 0) {
        return Err(FormatError::Misfit(format!("picture: {WHOLE_BLOCKS}")));
    }
    let template = match form.kind() {
        Own::Dds => form_header(original, image, form)?,
        Own::Tga | Own::Bmp => empty_file(form),
        _ => Vec::new(),
    };
    let mut written = write_as(form.kind(), &template, image)?;
    let kept =
        matches!(&image.stored, Stored::Blocks { format, .. } if form.blocks() == Some(*format));
    if let (Some(format), false) = (form.blocks(), kept) {
        // The encoder's own notes hold the rest of `losses` (`dds_levels`).
        let rgba = level0(image)?;
        written
            .notes
            .splice(0..0, losses(format, &rgba).into_iter().take(1));
        written.notes.extend(coarse_alpha(format, &rgba));
    }
    let smaller = image.stored_levels().saturating_sub(1);
    if form.kind() != Own::Dds && smaller > 0 {
        written.notes.push(format!(
            "A {} holds no mipmaps: the {smaller} smaller copies shown from afar are dropped.",
            form.kind().extension().to_ascii_uppercase()
        ));
    }
    Ok(written)
}

/// The header of a DDS of `form`: `original`'s when it is a DDS, else a new one with the levels `image` holds.
fn form_header(original: &[u8], image: &Image, form: Form) -> Result<Vec<u8>> {
    let mut h = if Own::of(original) == Some(Own::Dds) {
        original
            .get(..DDS_HEADER)
            .ok_or_else(|| bad("the DDS is shorter than its header"))?
            .to_vec()
    } else {
        let mut h = dds_header(b"DXT1", image.width, image.height);
        put_u32(&mut h, 28, image.stored_levels() as u32);
        h
    };
    let (height, width) = (u32_at(&h, 12), u32_at(&h, 16));
    check_size(TexFormat::Rgba8, width, height)?;
    let (layout, pitch, pixel, masks) = match (form.blocks(), form) {
        (Some(format), _) => (0x8_0000, format.level_bytes(width, height), [4, 0], [0; 4]),
        (None, Form::Dds24) => (0x8, width as usize * 3, [0x40, 24], RGB),
        _ => (0x8, width as usize * 4, [0x41, 32], ARGB),
    };
    let flags = u32_at(&h, 8) & !0x8_0008 | layout;
    put_u32(&mut h, 8, flags);
    put_u32(&mut h, 20, pitch as u32);
    put_u32(&mut h, 80, pixel[0]);
    h[84..88].copy_from_slice(match form {
        Form::Dxt1 => b"DXT1",
        Form::Dxt3 => b"DXT3",
        Form::Dxt5 => b"DXT5",
        _ => &[0; 4],
    });
    put_u32(&mut h, 88, pixel[1]);
    for (n, mask) in masks.into_iter().enumerate() {
        put_u32(&mut h, 92 + 4 * n, mask);
    }
    Ok(h)
}

fn write_as(kind: Own, original: &[u8], image: &Image) -> Result<Written> {
    if image.width == 0 || image.height == 0 {
        return Err(bad("the picture is empty"));
    }
    let mut notes = Vec::new();
    let bytes = match kind {
        Own::Dds => dds(original, image, &mut notes)?,
        Own::Tga => tga(original, image, &mut notes)?,
        Own::Bmp => bmp(original, image, &mut notes)?,
        Own::Jpg | Own::Png => compressed(kind, original, image, &mut notes)?,
        Own::Cur => return write_with(original, image, None),
    };
    Ok(Written { bytes, notes })
}

/// Level 0 of `image` as RGBA.
pub fn level0(image: &Image) -> Result<Vec<u8>> {
    match &image.stored {
        Stored::Rgba(levels) => levels.first().cloned(),
        Stored::Blocks { format, levels } => levels
            .first()
            .map(|l| decode_level(*format, image.width, image.height, l))
            .transpose()?,
    }
    .ok_or_else(|| bad("the picture holds no pixels"))
}

fn has_alpha(rgba: &[u8]) -> bool {
    rgba.as_chunks::<4>().0.iter().any(|p| p[3] != 255)
}

fn resized(notes: &mut Vec<String>, was: (u32, u32), now: (u32, u32)) {
    if was != now && was.0 > 0 && was.1 > 0 {
        notes.push(format!(
            "The picture is now {}x{}; the file it replaces was {}x{}.",
            now.0, now.1, was.0, was.1
        ));
    }
}

fn no_alpha(notes: &mut Vec<String>, rgba: &[u8], what: &str) {
    if has_alpha(rgba) {
        notes.push(format!(
            "{what} keeps no transparency: the picture's is dropped."
        ));
    }
}

/// How a DDS stores its pixels.
#[derive(Clone, Copy)]
pub(super) enum Pixels {
    Blocks(TexFormat),
    /// Uncompressed: bytes a pixel and the R, G, B and A masks (A 0 when it has none).
    Plain(usize, [u32; 4]),
}

impl Pixels {
    pub(super) fn level_bytes(self, width: u32, height: u32) -> usize {
        match self {
            Self::Blocks(format) => format.level_bytes(width, height),
            Self::Plain(bytes, _) => width as usize * height as usize * bytes,
        }
    }
}

/// A DDS header of `fourcc` holding a full chain at `width` x `height`, as Save as writes it.
fn dds_header(fourcc: &[u8; 4], width: u32, height: u32) -> Vec<u8> {
    let mut h = vec![0u8; DDS_HEADER];
    h[..4].copy_from_slice(b"DDS ");
    put_u32(&mut h, 4, 124);
    put_u32(&mut h, 8, 0x1007 | DDS_MIPMAPCOUNT | 0x8_0000);
    put_u32(&mut h, 12, height);
    put_u32(&mut h, 16, width);
    let format = if fourcc == b"DXT1" {
        TexFormat::Bc1
    } else {
        TexFormat::Bc3
    };
    put_u32(&mut h, 20, format.level_bytes(width, height) as u32);
    put_u32(&mut h, 28, full_mip_count(width, height));
    put_u32(&mut h, 76, 32);
    put_u32(&mut h, 80, 4);
    h[84..88].copy_from_slice(fourcc);
    put_u32(&mut h, 108, 0x40_1008);
    h
}

pub(super) fn dds_pixels(header: &[u8]) -> Result<Pixels> {
    let flags = u32_at(header, 80);
    if flags & 0x4 != 0 {
        return match &header[84..88] {
            b"DXT1" => Ok(Pixels::Blocks(TexFormat::Bc1)),
            b"DXT2" | b"DXT3" => Ok(Pixels::Blocks(TexFormat::Bc2)),
            b"DXT4" | b"DXT5" => Ok(Pixels::Blocks(TexFormat::Bc3)),
            other => Err(bad(format!(
                "a DDS of {} is not written here (DXT1, DXT3, DXT5 or 24/32-bit are)",
                String::from_utf8_lossy(other)
            ))),
        };
    }
    let bits = u32_at(header, 88);
    // As the studio reads it (`import::read_dds`): alpha only in a 32-bit file that says it has some.
    let alpha = if bits == 32 && flags & 0x3 != 0 {
        u32_at(header, 104)
    } else {
        0
    };
    let masks = [
        u32_at(header, 92),
        u32_at(header, 96),
        u32_at(header, 100),
        alpha,
    ];
    let byte = |m: u32| {
        m == 0 || (m >> m.trailing_zeros() == 0xFF && m.trailing_zeros().is_multiple_of(8))
    };
    if !matches!(bits, 24 | 32) || !masks.iter().all(|&m| byte(m)) {
        return Err(bad(format!(
            "{bits}-bit DDS files with these channel masks are not written here (8 bits a channel are)"
        )));
    }
    Ok(Pixels::Plain(bits as usize / 8, masks))
}

fn dds(original: &[u8], image: &Image, notes: &mut Vec<String>) -> Result<Vec<u8>> {
    let header = original
        .get(..DDS_HEADER)
        .ok_or_else(|| bad("the DDS is shorter than its header"))?;
    let flags = u32_at(header, 8);
    if u32_at(header, 112) & 0x200 != 0 || (flags & 0x80_0000 != 0 && u32_at(header, 24) > 1) {
        return Err(bad("DDS cube and volume textures are not written here"));
    }
    let pixels = dds_pixels(header)?;
    let (w0, h0) = (u32_at(header, 16), u32_at(header, 12));
    // Every size reckoned from the header below then fits, in a debug build as in a release one.
    (u64::from(w0) + 3)
        .checked_mul(u64::from(h0) + 3)
        .and_then(|n| n.checked_mul(8))
        .filter(|&n| usize::try_from(n).is_ok())
        .ok_or_else(|| bad(format!("a DDS of {w0}x{h0} is too large to write here")))?;
    let full0 = full_mip_count(w0.max(1), h0.max(1));
    let mip_field = u32_at(header, 28);
    let stored = if flags & DDS_MIPMAPCOUNT != 0 {
        mip_field.max(1)
    } else {
        1
    }
    .min(full0);
    let (w, h) = (image.width, image.height);
    let full = full_mip_count(w, h);
    let count = if stored == full0 && stored > 1 {
        full
    } else {
        stored.min(full)
    };
    let old_len: usize = (0..stored)
        .map(|n| {
            let (lw, lh) = level_size(w0.max(1), h0.max(1), n);
            pixels.level_bytes(lw, lh)
        })
        .sum();
    let tail = original.get(DDS_HEADER + old_len..).unwrap_or_default();
    let mut out = header.to_vec();
    if (w, h, count) != (w0, h0, stored) {
        resized(notes, (w0, h0), (w, h));
        put_u32(&mut out, 12, h);
        put_u32(&mut out, 16, w);
        if flags & DDS_MIPMAPCOUNT != 0 && mip_field != 0 {
            put_u32(&mut out, 28, count);
        }
        if u32_at(header, 20) != 0 {
            let pitch = match pixels {
                Pixels::Blocks(format) => format.level_bytes(w, h) as u32,
                Pixels::Plain(bytes, _) => w * bytes as u32,
            };
            put_u32(&mut out, 20, pitch);
        }
    }
    for level in dds_levels(pixels, image, count as usize, notes)? {
        out.extend_from_slice(&level);
    }
    out.extend_from_slice(tail);
    Ok(out)
}

/// The first `count` levels of `image` in `pixels`: the picture's own blocks when they are of that format, the rest
/// encoded from its RGBA chain.
fn dds_levels(
    pixels: Pixels,
    image: &Image,
    count: usize,
    notes: &mut Vec<String>,
) -> Result<Vec<Vec<u8>>> {
    let (w, h) = (image.width, image.height);
    let mut out: Vec<Vec<u8>> = match (&image.stored, pixels) {
        (Stored::Blocks { format, levels }, Pixels::Blocks(f)) if *format == f => {
            levels.iter().take(count).cloned().collect()
        }
        _ => Vec::new(),
    };
    if out.len() == count {
        return Ok(out);
    }
    let mut stored: Vec<Vec<u8>> = match &image.stored {
        Stored::Rgba(levels) => levels.clone(),
        Stored::Blocks { format, levels } => (0..levels.len())
            .map(|n| {
                let (lw, lh) = level_size(w, h, n as u32);
                decode_level(*format, lw, lh, &levels[n])
            })
            .collect::<Result<_>>()?,
    };
    stored.truncate(full_mip_count(w, h) as usize);
    match pixels {
        Pixels::Blocks(TexFormat::Bc1) if has_alpha(&stored[0]) => notes.push(ONE_BIT.to_owned()),
        Pixels::Plain(_, [.., 0]) => no_alpha(notes, &stored[0], "This DDS"),
        _ => {}
    }
    let chain = if count <= stored.len() {
        stored
    } else {
        rgba_chain(w, h, stored)?
    };
    for (n, rgba) in chain.iter().enumerate().take(count).skip(out.len()) {
        let (lw, lh) = level_size(w, h, n as u32);
        out.push(match pixels {
            Pixels::Blocks(format) => encode_blocks(format, lw, lh, rgba)?,
            Pixels::Plain(bytes, masks) => plain(rgba, bytes, masks),
        });
    }
    Ok(out)
}

/// [`encode_level`], a BC1 with its one bit of transparency and a BC2 too.
pub(super) fn encode_blocks(
    format: TexFormat,
    width: u32,
    height: u32,
    rgba: &[u8],
) -> Result<Vec<u8>> {
    match format {
        TexFormat::Bc1 => bc1(width, height, rgba),
        TexFormat::Bc2 => bc2(width, height, rgba),
        _ => encode_level(format, width, height, rgba),
    }
}

/// Block (`bx`, `by`)'s 16 pixels, the last row and column repeated past the edge as the encoder pads them.
fn block_pixels(width: u32, height: u32, rgba: &[u8], bx: usize, by: usize) -> [[u8; 4]; 16] {
    let (w, h) = (width as usize, height as usize);
    std::array::from_fn(|i| {
        let (x, y) = ((bx * 4 + i % 4).min(w - 1), (by * 4 + i / 4).min(h - 1));
        let at = (y * w + x) * 4;
        [rgba[at], rgba[at + 1], rgba[at + 2], rgba[at + 3]]
    })
}

/// BC1 blocks: the encoder's four-colour blocks, and a three-colour block ([`three_colour`]) where a pixel is under 128
/// alpha or where the encoder's block would read as three-colour with a transparent pixel.
fn bc1(width: u32, height: u32, rgba: &[u8]) -> Result<Vec<u8>> {
    let mut blocks = encode_level(TexFormat::Bc1, width, height, rgba)?;
    let across = (width as usize).div_ceil(4);
    for (i, block) in blocks.as_chunks_mut::<8>().0.iter_mut().enumerate() {
        let px = block_pixels(width, height, rgba, i % across, i / across);
        let three = u16_at(block, 0) <= u16_at(block, 2);
        let transparent = (0..16).any(|p| (u32_at(block, 4) >> (2 * p)) & 3 == 3);
        if px.iter().any(|p| p[3] < 128) || (three && transparent) {
            block.copy_from_slice(&three_colour(&px));
        }
    }
    Ok(blocks)
}

fn rgb565(c: [u8; 3]) -> u16 {
    let q = |v: u8, max: u32| (u32::from(v) * max + 127) / 255;
    ((q(c[0], 31) << 11) | (q(c[1], 63) << 5) | q(c[2], 31)) as u16
}

/// A 5:6:5 colour as the decoder expands it (bcdec's `color_block`).
fn expand(c: u16) -> [i32; 3] {
    let (r, g, b) = (
        i32::from(c >> 11),
        i32::from((c >> 5) & 0x3F),
        i32::from(c & 0x1F),
    );
    [
        (r * 527 + 23) >> 6,
        (g * 259 + 33) >> 6,
        (b * 527 + 23) >> 6,
    ]
}

/// A three-colour BC1 block (first endpoint not above the second): a pixel under 128 alpha takes index 3, transparent
/// black; the others the nearest of the endpoints (the opaque pixels' least and greatest channels) and their midpoint.
fn three_colour(px: &[[u8; 4]; 16]) -> [u8; 8] {
    let (mut lo, mut hi) = ([255u8; 3], [0u8; 3]);
    for p in px.iter().filter(|p| p[3] >= 128) {
        for c in 0..3 {
            lo[c] = lo[c].min(p[c]);
            hi[c] = hi[c].max(p[c]);
        }
    }
    let (a, b) = (rgb565(lo), rgb565(hi));
    let (c0, c1) = (a.min(b), a.max(b));
    let (e0, e1) = (expand(c0), expand(c1));
    let palette = [e0, e1, std::array::from_fn(|c| (e0[c] + e1[c]) / 2)];
    let mut indices = 0u32;
    for (i, p) in px.iter().enumerate() {
        let index = if p[3] < 128 {
            3
        } else {
            let distance =
                |e: &[i32; 3]| (0..3).map(|c| (e[c] - i32::from(p[c])).pow(2)).sum::<i32>();
            (0..3).min_by_key(|&k| distance(&palette[k])).unwrap_or(0)
        };
        indices |= (index as u32) << (2 * i);
    }
    let mut block = [0u8; 8];
    put_u16(&mut block, 0, c0);
    put_u16(&mut block, 2, c1);
    put_u32(&mut block, 4, indices);
    block
}

/// BC2 blocks: each pixel's alpha in four bits (pixel 0 in the low bits of the first byte, as the decoder reads it),
/// then the colour half of the BC3 encoder's block.
fn bc2(width: u32, height: u32, rgba: &[u8]) -> Result<Vec<u8>> {
    let bc3 = encode_level(TexFormat::Bc3, width, height, rgba)?;
    let across = (width as usize).div_ceil(4);
    let mut out = Vec::with_capacity(bc3.len());
    for (i, block) in bc3.as_chunks::<16>().0.iter().enumerate() {
        let px = block_pixels(width, height, rgba, i % across, i / across);
        for row in px.as_chunks::<4>().0 {
            let bits = row.iter().enumerate().fold(0u16, |v, (j, p)| {
                v | ((u16::from(p[3]) * 15 + 127) / 255) << (4 * j)
            });
            out.extend_from_slice(&bits.to_le_bytes());
        }
        out.extend_from_slice(&block[8..]);
    }
    Ok(out)
}

/// Uncompressed pixels: each channel at its mask's place, the bits no mask covers 0.
fn plain(rgba: &[u8], bytes: usize, masks: [u32; 4]) -> Vec<u8> {
    let mut out = Vec::with_capacity(rgba.len() / 4 * bytes);
    for p in rgba.as_chunks::<4>().0 {
        let v = masks.iter().zip(p).fold(0u32, |v, (&m, &c)| {
            if m == 0 {
                v
            } else {
                v | u32::from(c) << m.trailing_zeros()
            }
        });
        out.extend_from_slice(&v.to_le_bytes()[..bytes]);
    }
    out
}

/// One row of pixels (`bpp` bytes each) as TGA RLE packets the way the samples' encoder packs them: packets end at the
/// row's end, but a pixel is compared with the one after it in the picture, the first of the row below (`next`) after
/// the row's last. Two or more equal pixels in the row are run packets of up to 128 (and what is left, one pixel too);
/// a pixel equal to the one after it starts a run, so it never joins a raw packet, and is a raw packet of one when the
/// row ends there. Raw packets hold at most 128 pixels.
fn rle_row(out: &mut Vec<u8>, row: &[u8], bpp: usize, next: Option<&[u8]>) {
    let px: Vec<&[u8]> = row.chunks_exact(bpp).collect();
    let n = px.len();
    let repeats = |i: usize| (if i + 1 < n { Some(px[i + 1]) } else { next }) == Some(px[i]);
    let mut i = 0;
    while i < n {
        let mut run = 1;
        while i + run < n && px[i + run] == px[i] {
            run += 1;
        }
        if run >= 2 {
            // A run longer than 128 goes in packets of 128 and what is left, one pixel too.
            for chunk in (0..run).step_by(128) {
                out.push(0x80 | ((run - chunk).min(128) - 1) as u8);
                out.extend_from_slice(px[i]);
            }
            i += run;
            continue;
        }
        let start = i;
        i += 1;
        while i < n && i - start < 128 && !repeats(i) {
            i += 1;
        }
        out.push((i - start - 1) as u8);
        for p in &px[start..i] {
            out.extend_from_slice(p);
        }
    }
}

/// Where a TGA's RLE pixels starting at `at` end, `count` pixels of `bpp` bytes on.
fn rle_end(bytes: &[u8], mut at: usize, count: usize, bpp: usize) -> Result<usize> {
    let mut seen = 0;
    while seen < count {
        let packet = *bytes
            .get(at)
            .ok_or_else(|| bad("the TGA is shorter than its pixels"))?;
        let n = usize::from(packet & 0x7F) + 1;
        at += 1 + if packet & 0x80 != 0 { bpp } else { n * bpp };
        seen += n;
    }
    Ok(at)
}

/// A TGA 2.0 footer's extension and developer area offsets, and the extension area's colour correction, postage stamp
/// and scan line offsets (at 482, 486 and 490 in it), follow pixels that ended at `end` and moved by `delta`; offsets
/// before `end` and zero offsets stay.
fn rebase_footer(tail: &mut [u8], end: usize, delta: i64) {
    if delta == 0 || tail.len() < 26 || !tail.ends_with(TGA_FOOTER) {
        return;
    }
    let footer = tail.len() - 26;
    let rebase = |tail: &mut [u8], at: usize| {
        let v = u32_at(tail, at);
        if v as usize >= end {
            put_u32(tail, at, (i64::from(v) + delta) as u32);
        }
    };
    let extension = u32_at(tail, footer) as usize;
    if extension >= end && extension - end + 495 <= footer {
        for at in [482, 486, 490] {
            rebase(tail, extension - end + at);
        }
    }
    rebase(tail, footer);
    rebase(tail, footer + 4);
}

/// Row `y` of `rgba` as `bpp`-byte pixels, blue, green, red (and alpha).
fn bgr_row(rgba: &[u8], width: usize, y: usize, bpp: usize) -> Vec<u8> {
    let mut out = Vec::with_capacity(width * bpp);
    for p in rgba[y * width * 4..(y + 1) * width * 4].as_chunks::<4>().0 {
        out.extend_from_slice(&[p[2], p[1], p[0], p[3]][..bpp]);
    }
    out
}

fn tga(original: &[u8], image: &Image, notes: &mut Vec<String>) -> Result<Vec<u8>> {
    let header = original
        .get(..18)
        .ok_or_else(|| bad("the TGA is shorter than its header"))?;
    let (kind, depth, descriptor) = (header[2], header[16], header[17]);
    if header[1] != 0
        || !matches!(kind, 2 | 10)
        || !matches!(depth, 24 | 32)
        || descriptor & 0x10 != 0
    {
        return Err(bad(format!(
            "a TGA of type {kind}, {depth}-bit, is not written here (types 2 and 10 of 24 or 32 bits, left to right, are)"
        )));
    }
    let start = 18 + usize::from(header[0]);
    let bpp = usize::from(depth / 8);
    let (w0, h0) = (u16_at(header, 12), u16_at(header, 14));
    let count = usize::from(w0) * usize::from(h0);
    let end = match kind {
        2 => start + count * bpp,
        _ => rle_end(original, start, count, bpp)?,
    };
    if end > original.len() {
        return Err(bad("the TGA is shorter than its pixels"));
    }
    let (w, h) = (image.width, image.height);
    let (Ok(w16), Ok(h16)) = (u16::try_from(w), u16::try_from(h)) else {
        return Err(bad("a TGA is at most 65535 pixels a side"));
    };
    let rgba = level0(image)?;
    if depth == 24 {
        no_alpha(notes, &rgba, "A 24-bit TGA");
    }
    let mut out = original[..start].to_vec();
    if (w16, h16) != (w0, h0) {
        resized(notes, (u32::from(w0), u32::from(h0)), (w, h));
        put_u16(&mut out, 12, w16);
        put_u16(&mut out, 14, h16);
    }
    let (w, h) = (w as usize, h as usize);
    let top_down = descriptor & 0x20 != 0;
    for row in 0..h {
        let y = if top_down { row } else { h - 1 - row };
        let line = bgr_row(&rgba, w, y, bpp);
        if kind == 2 {
            out.extend_from_slice(&line);
        } else {
            // The pixel after a row's last is the picture's next row down, whichever way the file runs.
            let next = (y + 1 < h).then(|| bgr_row(&rgba, w, y + 1, bpp));
            rle_row(&mut out, &line, bpp, next.as_deref().map(|r| &r[..bpp]));
        }
    }
    let mut tail = original[end..].to_vec();
    rebase_footer(&mut tail, end, out.len() as i64 - end as i64);
    out.extend_from_slice(&tail);
    Ok(out)
}

fn bmp(original: &[u8], image: &Image, notes: &mut Vec<String>) -> Result<Vec<u8>> {
    if original.len() < 54 {
        return Err(bad("the BMP is shorter than its headers"));
    }
    let offset = u32_at(original, 10) as usize;
    let (bits, compression) = (u16_at(original, 28), u32_at(original, 30));
    if compression != 0 || !matches!(bits, 24 | 32) {
        let what = match compression {
            0 => format!("{bits}-bit"),
            _ => format!("compressed (type {compression})"),
        };
        return Err(bad(format!(
            "{what} BMPs are not written here (uncompressed 24 and 32-bit ones are)"
        )));
    }
    if u32_at(original, 14) < 40 || offset < 54 {
        return Err(bad(
            "BMPs with a header shorter than 40 bytes, or pixels starting inside it, are not written here",
        ));
    }
    let bpp = usize::from(bits / 8);
    let stride = |w: usize| (w * bpp + 3) & !3;
    let (w0, h0) = (u32_at(original, 18) as i32, u32_at(original, 22) as i32);
    let old_len = stride(w0.unsigned_abs() as usize)
        .checked_mul(h0.unsigned_abs() as usize)
        .ok_or_else(|| bad(format!("a BMP of {w0}x{h0} is too large to write here")))?;
    let end = (offset.checked_add(old_len))
        .filter(|&end| end <= original.len())
        .ok_or_else(|| bad("the BMP is shorter than its pixels"))?;
    let (w, h) = (image.width as usize, image.height as usize);
    let (Ok(wi), Ok(hi)) = (i32::try_from(w), i32::try_from(h)) else {
        return Err(bad("the picture is too large for a BMP"));
    };
    let rgba = level0(image)?;
    // BI_RGB: a 32-bit pixel's high byte is not used. Most of the samples' files hold one value there (0 in EP4's,
    // 0xFF in EP8's), kept; a file holding more than one holds the picture's alpha there ([`super::legacy_read`]).
    let high = (bpp == 4)
        .then(|| {
            original
                .get(offset + 3..end)
                .unwrap_or_default()
                .iter()
                .step_by(4)
                .copied()
                .collect::<Vec<u8>>()
        })
        .and_then(|h| h.first().copied().filter(|&v| h.iter().all(|&b| b == v)));
    if bpp == 3 || high.is_some() {
        no_alpha(notes, &rgba, &format!("A {bits}-bit BMP"));
    }
    let bottom_up = h0 >= 0;
    let mut out = original[..offset].to_vec();
    let new_len = stride(w) * h;
    if (wi, hi) != (w0, h0.abs()) {
        resized(
            notes,
            (w0.unsigned_abs(), h0.unsigned_abs()),
            (wi as u32, hi as u32),
        );
        put_u32(&mut out, 18, wi as u32);
        put_u32(&mut out, 22, (if bottom_up { hi } else { -hi }) as u32);
        let size = i64::from(u32_at(original, 2)) + new_len as i64 - old_len as i64;
        put_u32(&mut out, 2, size as u32);
        if u32_at(original, 34) != 0 {
            put_u32(&mut out, 34, new_len as u32);
        }
    }
    for row in 0..h {
        let y = if bottom_up { h - 1 - row } else { row };
        let mut line = bgr_row(&rgba, w, y, bpp);
        if let Some(high) = high {
            line.iter_mut().skip(3).step_by(4).for_each(|a| *a = high);
        }
        out.extend_from_slice(&line);
        out.resize(out.len() + stride(w) - line.len(), 0);
    }
    out.extend_from_slice(&original[end..]);
    Ok(out)
}

/// A JPG or a PNG: a PNG the original holds as RGB stays RGB while the picture is opaque.
fn compressed(
    kind: Own,
    original: &[u8],
    image: &Image,
    notes: &mut Vec<String>,
) -> Result<Vec<u8>> {
    let rgba = level0(image)?;
    let alpha = has_alpha(&rgba);
    let picture = image::RgbaImage::from_raw(image.width, image.height, rgba)
        .map(image::DynamicImage::ImageRgba8)
        .ok_or_else(|| bad("the picture's pixels do not match its size"))?;
    let mut out = std::io::Cursor::new(Vec::new());
    let written = if kind == Own::Jpg {
        if alpha {
            notes.push("A JPG keeps no transparency: the picture's is dropped.".to_owned());
        }
        notes.push(format!(
            "A JPG loses detail: written at quality {JPG_QUALITY}."
        ));
        let encoder = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, JPG_QUALITY);
        picture.to_rgb8().write_with_encoder(encoder)
    } else if !alpha && original.get(25) == Some(&2) {
        picture
            .to_rgb8()
            .write_to(&mut out, image::ImageFormat::Png)
    } else {
        picture.write_to(&mut out, image::ImageFormat::Png)
    };
    written.map_err(|e| bad(format!("{} encoding failed: {e}", kind.extension())))?;
    Ok(out.into_inner())
}
