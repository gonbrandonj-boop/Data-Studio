//! A field's coverage textures: `world\Field\<map>\<map>_<rowZ><colX>_A<slot>.dds`, one a tile and a ground slot, whose
//! alpha says how much of that slot's detail texture is drawn (FORMAT_SPEC.md, "A field's coverage and light
//! textures"; read in an Episode 6 `Game.exe`: the names in `sub_5DAB30` 0x5dabb2, the draw in `sub_5D8180`).
//!
//! Read here: the alpha and the colour of the first level. Written here: the alpha only, and only in the 4 by 4
//! blocks a paint changed, on every level the file holds. The header, every colour block, every other block and
//! whatever follows the last level stay byte for byte, so a paint that changes nothing gives the file back as it was.

use crate::error::{FormatError, Result};

/// The ground slots the client draws: 0 to 7 (`sub_5DAB30` 0x5dab96).
pub const SLOTS: usize = 8;
/// A tile's side in game units: the map's extent / 1024 tiles a side (`sub_5C9700` 0x5c9722).
pub const TILE_UNITS: u32 = 1024;
/// An alpha under this is not drawn on a slot that is not the tile's first (`sub_5D8180` 0x5d83a8).
pub const DRAWN_FROM: u8 = 8;

const HEADER: usize = 128;
const BLOCK: usize = 16;
const SIDE: usize = 4;
const TEXELS: usize = SIDE * SIDE;
/// The largest side read: far past any the client ships (256).
const MOST_SIDE: u32 = 4096;
/// The most tiles a side a field has: the largest field is 2048 units, two tiles of 1024.
pub const MOST_TILES: u32 = 2;

fn refuse(why: String) -> FormatError {
    FormatError::Invalid(why)
}

/// How a block holds its alpha.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AlphaForm {
    /// Four bits a texel (DXT2, DXT3).
    Explicit,
    /// Two ends and three bits a texel between them (DXT4, DXT5).
    Interpolated,
}

/// A coverage texture's header, as far as painting needs it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Coverage {
    pub width: u32,
    pub height: u32,
    pub form: AlphaForm,
    /// The levels the file holds whole: the first, and each mip after it.
    pub levels: u32,
}

fn u32_at(bytes: &[u8], at: usize) -> u32 {
    let mut four = [0u8; 4];
    four.copy_from_slice(&bytes[at..at + 4]);
    u32::from_le_bytes(four)
}

/// The side of level `level` of a side of `side` texels.
fn side_at(side: u32, level: u32) -> usize {
    side.checked_shr(level).unwrap_or(0).max(1) as usize
}

/// The blocks across a side of `side` texels.
fn blocks(side: usize) -> usize {
    side.div_ceil(SIDE)
}

impl Coverage {
    fn dims(&self, level: u32) -> (usize, usize) {
        (side_at(self.width, level), side_at(self.height, level))
    }

    fn len(&self, level: u32) -> usize {
        let (w, h) = self.dims(level);
        blocks(w) * blocks(h) * BLOCK
    }

    /// Where level `level` begins in the file.
    fn start(&self, level: u32) -> usize {
        HEADER + (0..level).map(|l| self.len(l)).sum::<usize>()
    }
}

/// The header of the coverage texture `bytes`, refused when it is not a DXT2 to DXT5 picture with its first level whole.
pub fn read(bytes: &[u8]) -> Result<Coverage> {
    if bytes.len() < HEADER || &bytes[..4] != b"DDS " || u32_at(bytes, 4) != 124 {
        return Err(refuse("This is not a DDS picture".to_owned()));
    }
    let (height, width, mips) = (u32_at(bytes, 12), u32_at(bytes, 16), u32_at(bytes, 28));
    let form = match &bytes[84..88] {
        b"DXT2" | b"DXT3" => AlphaForm::Explicit,
        b"DXT4" | b"DXT5" => AlphaForm::Interpolated,
        other => {
            return Err(refuse(format!(
                "A coverage texture is DXT3 or DXT5; this picture is {}",
                String::from_utf8_lossy(other).trim_end_matches('\0')
            )));
        }
    };
    if width == 0 || height == 0 || width > MOST_SIDE || height > MOST_SIDE {
        return Err(refuse(format!(
            "A picture of {width} by {height} is not read as coverage"
        )));
    }
    let mut c = Coverage {
        width,
        height,
        form,
        levels: 1,
    };
    if bytes.len() < c.start(1) {
        return Err(refuse(format!(
            "The picture ends inside its first level ({} of {} bytes)",
            bytes.len(),
            c.start(1)
        )));
    }
    // A level the file does not hold whole is not one of its levels: it is left as the bytes it is.
    let most = 32 - width.max(height).leading_zeros();
    while c.levels < mips.min(most) && bytes.len() >= c.start(c.levels + 1) {
        c.levels += 1;
    }
    Ok(c)
}

/// The eight alphas two ends stand for.
fn ramp(a0: u8, a1: u8) -> [u8; 8] {
    let (x, y) = (u32::from(a0), u32::from(a1));
    let mut out = [a0, a1, 0, 0, 0, 0, 0, 255];
    if a0 > a1 {
        for i in 2..8u32 {
            out[i as usize] = (((8 - i) * x + (i - 1) * y + 3) / 7) as u8;
        }
    } else {
        for i in 2..6u32 {
            out[i as usize] = (((6 - i) * x + (i - 1) * y + 2) / 5) as u8;
        }
    }
    out
}

fn bits_of(block: &[u8]) -> u64 {
    (2..8).fold(0u64, |all, i| all | (u64::from(block[i]) << (8 * (i - 2))))
}

/// The 16 alphas of one block's first eight bytes, row by row.
fn unpack(form: AlphaForm, block: &[u8]) -> [u8; TEXELS] {
    let mut out = [0u8; TEXELS];
    match form {
        AlphaForm::Explicit => {
            for (i, a) in out.iter_mut().enumerate() {
                *a = ((block[i / 2] >> (4 * (i % 2))) & 15) * 17;
            }
        }
        AlphaForm::Interpolated => {
            let (ramp, bits) = (ramp(block[0], block[1]), bits_of(block));
            for (i, a) in out.iter_mut().enumerate() {
                *a = ramp[((bits >> (3 * i)) & 7) as usize];
            }
        }
    }
    out
}

/// The eight bytes two ends give `alphas`, and how far off they are (the sum of the squares).
fn fitted(a0: u8, a1: u8, alphas: &[u8; TEXELS]) -> ([u8; 8], u32) {
    let ramp = ramp(a0, a1);
    let (mut bits, mut off) = (0u64, 0u32);
    for (i, &a) in alphas.iter().enumerate() {
        let (best, gap) = (ramp.iter().enumerate())
            .map(|(k, &r)| (k, u32::from(r.abs_diff(a))))
            .min_by_key(|&(_, gap)| gap)
            .unwrap_or((0, 0));
        bits |= (best as u64) << (3 * i);
        off += gap * gap;
    }
    let mut out = [a0, a1, 0, 0, 0, 0, 0, 0];
    for (i, b) in out.iter_mut().enumerate().skip(2) {
        *b = (bits >> (8 * (i - 2))) as u8;
    }
    (out, off)
}

/// The eight bytes that hold `alphas` in `form`.
fn pack(form: AlphaForm, alphas: &[u8; TEXELS]) -> [u8; 8] {
    match form {
        AlphaForm::Explicit => {
            let mut out = [0u8; 8];
            for (i, &a) in alphas.iter().enumerate() {
                // To the nearest of the 16 steps: 153 is step 9 exactly.
                let step = ((u16::from(a) + 8) / 17) as u8;
                out[i / 2] |= step << (4 * (i % 2));
            }
            out
        }
        AlphaForm::Interpolated => {
            let (lo, hi) = alphas
                .iter()
                .fold((255u8, 0u8), |(lo, hi), &a| (lo.min(a), hi.max(a)));
            if lo == hi {
                return [hi, hi, 0, 0, 0, 0, 0, 0];
            }
            // Eight steps between the ends; or, when the block has texels of 0 or 255, six steps between the others
            // with 0 and 255 held exactly. The nearer of the two.
            let eight = fitted(hi, lo, alphas);
            let inner = (alphas.iter().filter(|&&a| a != 0 && a != 255)).fold(
                None,
                |ends: Option<(u8, u8)>, &a| match ends {
                    None => Some((a, a)),
                    Some((l, h)) => Some((l.min(a), h.max(a))),
                },
            );
            let six = match inner {
                _ if lo != 0 && hi != 255 => None,
                Some((l, h)) => Some(fitted(l, h, alphas)),
                None => Some(fitted(0, 255, alphas)),
            };
            match six {
                Some(six) if six.1 < eight.1 => six.0,
                _ => eight.0,
            }
        }
    }
}

/// The alpha of level `level` of `bytes`, row by row.
fn level_alpha(bytes: &[u8], c: &Coverage, level: u32) -> Vec<u8> {
    let (w, h) = c.dims(level);
    let (start, across) = (c.start(level), blocks(w));
    let mut out = vec![0u8; w * h];
    for (k, block) in bytes[start..start + c.len(level)]
        .as_chunks::<BLOCK>()
        .0
        .iter()
        .enumerate()
    {
        let (bx, bz) = (k % across * SIDE, k / across * SIDE);
        let alphas = unpack(c.form, block);
        for (i, &a) in alphas.iter().enumerate() {
            let (x, z) = (bx + i % SIDE, bz + i / SIDE);
            if x < w && z < h {
                out[z * w + x] = a;
            }
        }
    }
    out
}

/// The header and the first level's alpha of the coverage texture `bytes`, row by row from the tile's low z.
pub fn alpha(bytes: &[u8]) -> Result<(Coverage, Vec<u8>)> {
    let c = read(bytes)?;
    Ok((c, level_alpha(bytes, &c, 0)))
}

fn rgb565(v: u16) -> [u8; 3] {
    let (r, g, b) = (
        u32::from(v >> 11),
        u32::from((v >> 5) & 63),
        u32::from(v & 31),
    );
    [
        ((r * 255 + 15) / 31) as u8,
        ((g * 255 + 31) / 63) as u8,
        ((b * 255 + 15) / 31) as u8,
    ]
}

/// The first level of the coverage texture `bytes` as RGBA, row by row: the colour the game adds to the detail
/// texture (mid grey adds nothing), and the alpha it blends by.
pub fn rgba(bytes: &[u8]) -> Result<(Coverage, Vec<u8>)> {
    let c = read(bytes)?;
    let (w, h) = c.dims(0);
    let across = blocks(w);
    let mut out = vec![0u8; w * h * 4];
    for (k, block) in bytes[HEADER..HEADER + c.len(0)]
        .as_chunks::<BLOCK>()
        .0
        .iter()
        .enumerate()
    {
        let (bx, bz) = (k % across * SIDE, k / across * SIDE);
        let alphas = unpack(c.form, block);
        // A DXT2 to DXT5 colour block always has four colours: its two ends and the two thirds between.
        let ends = [
            rgb565(u16::from_le_bytes([block[8], block[9]])),
            rgb565(u16::from_le_bytes([block[10], block[11]])),
        ];
        let third = |a: u8, b: u8| ((2 * u32::from(a) + u32::from(b) + 1) / 3) as u8;
        let mix =
            |a: [u8; 3], b: [u8; 3]| [third(a[0], b[0]), third(a[1], b[1]), third(a[2], b[2])];
        let colours = [
            ends[0],
            ends[1],
            mix(ends[0], ends[1]),
            mix(ends[1], ends[0]),
        ];
        let picks = u32_at(block, 12);
        for (i, &a) in alphas.iter().enumerate() {
            let (x, z) = (bx + i % SIDE, bz + i / SIDE);
            if x < w && z < h {
                let at = (z * w + x) * 4;
                out[at..at + 3].copy_from_slice(&colours[((picks >> (2 * i)) & 3) as usize]);
                out[at + 3] = a;
            }
        }
    }
    Ok((c, out))
}

/// Writes the alphas `now` of level `level` into `out`, in the blocks that hold a texel marked in `changed`.
fn put_level(out: &mut [u8], c: &Coverage, level: u32, now: &[u8], changed: &[bool]) {
    let (w, h) = c.dims(level);
    let (start, across) = (c.start(level), blocks(w));
    for k in 0..across * blocks(h) {
        let (bx, bz) = (k % across * SIDE, k / across * SIDE);
        // A texel past the picture's edge is its nearest one inside, so a small level's one block is all picture.
        let at = |i: usize| (bz + i / SIDE).min(h - 1) * w + (bx + i % SIDE).min(w - 1);
        if !(0..TEXELS).any(|i| changed[at(i)]) {
            continue;
        }
        let mut alphas = [0u8; TEXELS];
        for (i, a) in alphas.iter_mut().enumerate() {
            *a = now[at(i)];
        }
        let block = start + k * BLOCK;
        out[block..block + 8].copy_from_slice(&pack(c.form, &alphas));
    }
}

/// The coverage texture `bytes` with `painted` as its first level's alpha (row by row, as [`alpha`] gives it). Only the
/// alpha of the blocks that hold a changed texel is written, on the first level and on each mip under it (a mip's
/// texel is the mean of the four it covers); every colour block, the header and all the rest are the bytes they were.
pub fn painted(bytes: &[u8], painted: &[u8]) -> Result<Vec<u8>> {
    let c = read(bytes)?;
    let (w, h) = c.dims(0);
    if painted.len() != w * h {
        return Err(refuse(format!(
            "{} alphas do not fill a coverage of {w} by {h}",
            painted.len()
        )));
    }
    let mut out = bytes.to_vec();
    let was = level_alpha(bytes, &c, 0);
    let mut changed: Vec<bool> = was.iter().zip(painted).map(|(a, b)| a != b).collect();
    let mut now = painted.to_vec();
    for level in 0..c.levels {
        if !changed.iter().any(|&c| c) {
            break;
        }
        put_level(&mut out, &c, level, &now, &changed);
        if level + 1 == c.levels {
            break;
        }
        // The next level: where a texel covers a changed one, the mean of what the level above holds now.
        let (above, (uw, uh), (w, h)) = (
            level_alpha(&out, &c, level),
            c.dims(level),
            c.dims(level + 1),
        );
        let mut next = level_alpha(&out, &c, level + 1);
        let mut next_changed = vec![false; w * h];
        for z in 0..h {
            for x in 0..w {
                let four = [(0, 0), (1, 0), (0, 1), (1, 1)]
                    .map(|(dx, dz)| (2 * z + dz).min(uh - 1) * uw + (2 * x + dx).min(uw - 1));
                if four.iter().any(|&k| changed[k]) {
                    let sum: u32 = four.iter().map(|&k| u32::from(above[k])).sum();
                    next[z * w + x] = ((sum + 2) / 4) as u8;
                    next_changed[z * w + x] = true;
                }
            }
        }
        (now, changed) = (next, next_changed);
    }
    Ok(out)
}

/// The file a tile's coverage of `slot` has: `<map>_<rowZ><colX>_A<slot>.dds` (`sub_5C9300` 0x5c93c0, `sub_5DAB30`
/// 0x5dabb2).
pub fn file_name(map: &str, row: u32, col: u32, slot: usize) -> String {
    format!("{map}_{row}{col}_A{slot}.dds")
}

/// The file a tile's light texture has: `<map>_<rowZ><colX>_L.dds` (`sub_5DAB30` 0x5dab5d).
pub fn light_name(map: &str, row: u32, col: u32) -> String {
    format!("{map}_{row}{col}_L.dds")
}

/// The folder a field's coverage is in, for the map file `wld` (`world\18.wld` gives `world\Field\18`), and the map's
/// name; `None` when `wld` is not a `.wld`.
pub fn folder_of(wld: &str) -> Option<(String, String)> {
    let path = wld.replace('/', "\\");
    let (dir, file) = match path.rsplit_once('\\') {
        Some((dir, file)) => (format!("{dir}\\"), file),
        None => (String::new(), path.as_str()),
    };
    let dot = file.len().checked_sub(4)?;
    let (map, ext) = (file.get(..dot)?, file.get(dot..)?);
    (ext.eq_ignore_ascii_case(".wld") && !map.is_empty())
        .then(|| (format!("{dir}Field\\{map}"), map.to_owned()))
}

/// One stroke of coverage paint: the alpha of slot `slot` over a box of texels, counted over the whole map from its
/// low x and z corner at `side` texels a tile, `w` across, row by row. An alpha of -1 leaves its texel.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Cover {
    pub slot: u8,
    pub side: u32,
    pub x: u32,
    pub z: u32,
    pub w: u32,
    pub alpha: Vec<i16>,
}

/// An alpha that leaves its texel as it is.
pub const KEEP: i16 = -1;

impl Cover {
    /// Refused when the box is empty or ragged, an alpha is not -1 to 255, or the slot is not one the client draws.
    pub fn check(&self) -> Result<()> {
        if usize::from(self.slot) >= SLOTS {
            return Err(refuse(format!(
                "The client draws ground slots 0 to 7: slot {} has no coverage",
                self.slot
            )));
        }
        if self.side == 0
            || self.w == 0
            || self.alpha.is_empty()
            || !self.alpha.len().is_multiple_of(self.w as usize)
        {
            return Err(refuse(format!(
                "A box of coverage {} texels wide cannot hold {} alphas",
                self.w,
                self.alpha.len()
            )));
        }
        let h = (self.alpha.len() / self.w as usize) as u64;
        let most = u64::from(MOST_TILES) * u64::from(self.side);
        if u64::from(self.x) + u64::from(self.w) > most || u64::from(self.z) + h > most {
            return Err(refuse(format!(
                "A box of coverage at {}, {} lies past the last tile a field can have",
                self.x, self.z
            )));
        }
        match self.alpha.iter().find(|a| !(KEEP..=255).contains(*a)) {
            Some(a) => Err(refuse(format!("{a} is not an alpha (0 to 255)"))),
            None => Ok(()),
        }
    }

    /// The tiles (row along z, column along x) the stroke sets a texel on: a tile its box only crosses with texels
    /// left as they are is not one. A stroke that was checked ([`Self::check`]).
    pub fn tiles(&self) -> Vec<(u32, u32)> {
        let (w, side) = (self.w.max(1) as usize, self.side.max(1) as usize);
        let mut tiles = Vec::new();
        for (i, &a) in self.alpha.iter().enumerate() {
            if a == KEEP {
                continue;
            }
            let tile = (
                ((self.z as usize + i / w) / side) as u32,
                ((self.x as usize + i % w) / side) as u32,
            );
            if !tiles.contains(&tile) {
                tiles.push(tile);
            }
        }
        tiles.sort_unstable();
        tiles
    }

    /// Lays the stroke on the alpha `plane` of tile (`row`, `col`), a square of `self.side`. Whether a texel changed.
    pub fn lay(&self, plane: &mut [u8], (row, col): (u32, u32)) -> bool {
        let side = self.side as usize;
        let (x0, z0) = (col as usize * side, row as usize * side);
        let mut any = false;
        for (i, &a) in self.alpha.iter().enumerate() {
            let (x, z) = (
                self.x as usize + i % self.w as usize,
                self.z as usize + i / self.w as usize,
            );
            if a == KEEP || x < x0 || z < z0 || x >= x0 + side || z >= z0 + side {
                continue;
            }
            let k = (z - z0) * side + (x - x0);
            if let Some(texel) = plane.get_mut(k) {
                any |= *texel != a as u8;
                *texel = a as u8;
            }
        }
        any
    }
}

#[cfg(test)]
#[path = "coverage_real_tests.rs"]
mod real_tests;
#[cfg(test)]
#[path = "coverage_tests.rs"]
mod tests;
