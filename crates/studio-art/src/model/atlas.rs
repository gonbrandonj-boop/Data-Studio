//! A model's pictures packed into one, as a static model or an item names one picture: each distinct picture (repeated
//! as often as its part's UVs tile it) is a cell of the atlas, with [`PADDING`] pixels around it copied from the
//! picture's opposite edge (so a repeated picture stays seamless), packed in shelves into the smallest power of two that
//! fits, at most [`LARGEST_SIDE`] a side. When the cells do not fit, every picture is scaled by the largest one factor
//! that lets them fit (found by bisection), never by less than one pixel a repeat. Each part's UVs are moved into its
//! cell.

use super::texture_ref::EmbeddedImage;

/// The widest side of a picture the importer takes, as a `.glb`'s base colour.
pub const LARGEST_SIDE: u32 = 2048;
/// The pixels around each cell, so that filtering and mipmaps do not bleed the next cell in.
pub const PADDING: u32 = 4;
/// UVs this close to a whole number count as on it.
const NEAR: f32 = 1e-4;
/// The most repeats one way: one pixel each, inside the padding of the largest picture.
const MOST_REPEATS: u32 = LARGEST_SIDE - 2 * PADDING;
/// Bisection steps on the scale: far finer than one pixel of a 2048 picture.
const STEPS: u32 = 32;

/// One part: its name, its UVs (two per vertex, the picture's top row at 0) and its picture.
pub struct Piece<'a> {
    pub name: &'a str,
    pub uvs: &'a [f32],
    pub image: &'a EmbeddedImage,
}

#[derive(Debug)]
pub struct Atlas {
    pub image: EmbeddedImage,
    /// Each piece's UVs in the atlas, in the pieces' order.
    pub uvs: Vec<Vec<f32>>,
    pub notes: Vec<String>,
}

/// Where a piece's UVs start (whole pictures) and how many pictures they span, across and down.
struct Span {
    start: [f32; 2],
    tiles: [u32; 2],
}

/// The span of `uvs`, or why it cannot be baked.
fn span(name: &str, uvs: &[f32]) -> Result<Span, String> {
    let mut start = [0.0; 2];
    let mut tiles = [1; 2];
    for (axis, way) in ["across", "down"].into_iter().enumerate() {
        let values = uvs.iter().skip(axis).step_by(2);
        if values.clone().any(|v| !v.is_finite()) {
            return Err(format!(
                "The part {name} has a texture coordinate that is not a number"
            ));
        }
        let low = values.clone().copied().fold(f32::INFINITY, f32::min);
        let high = values.copied().fold(f32::NEG_INFINITY, f32::max);
        if low > high {
            continue;
        }
        let (first, last) = ((low + NEAR).floor(), (high - NEAR).ceil());
        let count = (last - first).max(1.0);
        if count > MOST_REPEATS as f32 {
            return Err(format!(
                "The part {name} repeats its picture {count} times {way} (its UVs run from {low} to {high}): in one \
                 {LARGEST_SIDE} x {LARGEST_SIDE} picture each repeat would be smaller than 1 pixel"
            ));
        }
        start[axis] = first;
        tiles[axis] = count as u32;
    }
    Ok(Span { start, tiles })
}

/// A cell: which picture, repeated how many times across and down.
#[derive(Clone, Copy, PartialEq)]
struct Cell {
    image: usize,
    tiles: [u32; 2],
}

/// Where each cell goes in a `width` x `height` atlas, in shelves of the tallest first; `None` when they do not fit.
fn shelves(sizes: &[[u32; 2]], width: u32, height: u32) -> Option<Vec<[u32; 2]>> {
    let mut order: Vec<usize> = (0..sizes.len()).collect();
    order.sort_by_key(|&i| std::cmp::Reverse(sizes[i][1]));
    let mut at = vec![[0; 2]; sizes.len()];
    let (mut x, mut y, mut row) = (0, 0, 0);
    for i in order {
        let [w, h] = sizes[i];
        if x + w > width {
            (x, y, row) = (0, y + row, 0);
        }
        if x + w > width || y + h > height {
            return None;
        }
        at[i] = [x, y];
        x += w;
        row = row.max(h);
    }
    Some(at)
}

/// The smallest power-of-two atlas that holds `sizes`, and where each goes.
fn fit(sizes: &[[u32; 2]]) -> Option<([u32; 2], Vec<[u32; 2]>)> {
    let sides: Vec<u32> = (0..=LARGEST_SIDE.trailing_zeros())
        .map(|k| 1 << k)
        .collect();
    let mut tries: Vec<[u32; 2]> = sides
        .iter()
        .flat_map(|&w| sides.iter().map(move |&h| [w, h]))
        .collect();
    tries.sort_by_key(|[w, h]| (u64::from(*w) * u64::from(*h), (*w).max(*h)));
    tries
        .into_iter()
        .find_map(|[w, h]| shelves(sizes, w, h).map(|at| ([w, h], at)))
}

/// The size of one repeat of `image` at `scale`: never under one pixel.
fn repeat(image: &EmbeddedImage, scale: f64) -> [u32; 2] {
    let side = |s: u32| ((f64::from(s) * scale).floor() as u32).clamp(1, s);
    [side(image.width), side(image.height)]
}

/// Each cell's size, padding included, with its pictures at `scale`.
fn cell_sizes(cells: &[Cell], images: &[&EmbeddedImage], scale: f64) -> Vec<[u32; 2]> {
    cells
        .iter()
        .map(|c| {
            let [w, h] = repeat(images[c.image], scale);
            [w * c.tiles[0] + 2 * PADDING, h * c.tiles[1] + 2 * PADDING]
        })
        .collect()
}

/// The largest scale, at most 1, at which the cells fit, the atlas and where each cell goes; `None` when they do not
/// fit even with every repeat one pixel.
fn best_fit(cells: &[Cell], images: &[&EmbeddedImage]) -> Option<(f64, [u32; 2], Vec<[u32; 2]>)> {
    if let Some((size, at)) = fit(&cell_sizes(cells, images, 1.0)) {
        return Some((1.0, size, at));
    }
    let (mut low, mut high) = (0.0, 1.0);
    let mut found = fit(&cell_sizes(cells, images, low))?;
    for _ in 0..STEPS {
        let middle = (low + high) / 2.0;
        match fit(&cell_sizes(cells, images, middle)) {
            Some(f) => (low, found) = (middle, f),
            None => high = middle,
        }
    }
    Some((low, found.0, found.1))
}

/// `image` as `width` x `height`: each pixel the mean of the pixels it covers.
fn resampled(image: &EmbeddedImage, width: u32, height: u32) -> Vec<u8> {
    let (w, h) = (image.width as usize, image.height as usize);
    let (nw, nh) = (width as usize, height as usize);
    let range = |i: usize, from: usize, to: usize| {
        let first = i * from / to;
        (first, ((i + 1) * from / to).max(first + 1))
    };
    let mut out = vec![0u8; nw * nh * 4];
    for y in 0..nh {
        let (y0, y1) = range(y, h, nh);
        for x in 0..nw {
            let (x0, x1) = range(x, w, nw);
            let mut sum = [0u64; 4];
            for sy in y0..y1 {
                for sx in x0..x1 {
                    let at = (sy * w + sx) * 4;
                    (0..4).for_each(|c| sum[c] += u64::from(image.rgba[at + c]));
                }
            }
            let n = ((y1 - y0) * (x1 - x0)) as u64;
            for c in 0..4 {
                out[(y * nw + x) * 4 + c] = ((sum[c] + n / 2) / n) as u8;
            }
        }
    }
    out
}

/// The distinct pictures of `pieces`, and which one each piece draws.
fn distinct<'a>(pieces: &[Piece<'a>]) -> (Vec<&'a EmbeddedImage>, Vec<usize>) {
    let mut images: Vec<&EmbeddedImage> = Vec::new();
    let mut which = Vec::with_capacity(pieces.len());
    for piece in pieces {
        let found = images
            .iter()
            .position(|i| std::ptr::eq(*i, piece.image) || *i == piece.image);
        which.push(found.unwrap_or_else(|| {
            images.push(piece.image);
            images.len() - 1
        }));
    }
    (images, which)
}

/// Why one of `images` cannot be packed, if one cannot.
fn bad_picture(images: &[&EmbeddedImage]) -> Option<String> {
    let pixels = |i: &EmbeddedImage| i.width as usize * i.height as usize * 4;
    if let Some(bad) = images.iter().find(|i| i.width == 0 || i.height == 0) {
        return Some(format!(
            "A picture of {} x {} has no pixel",
            bad.width, bad.height
        ));
    }
    let bad = images.iter().find(|i| i.rgba.len() != pixels(i))?;
    Some(format!(
        "A picture of {} x {} holds {} bytes, not {}",
        bad.width,
        bad.height,
        bad.rgba.len(),
        pixels(bad)
    ))
}

/// The pieces' pictures as one, and their UVs moved into it. A single picture is kept as it is (the game repeats it).
pub fn pack(pieces: &[Piece]) -> Result<Atlas, Vec<String>> {
    let (images, which) = distinct(pieces);
    let Some(first) = images.first() else {
        return Err(vec!["The model has no part".to_owned()]);
    };
    if images.len() == 1 {
        return Ok(Atlas {
            image: EmbeddedImage {
                width: first.width,
                height: first.height,
                rgba: first.rgba.clone(),
            },
            uvs: pieces.iter().map(|p| p.uvs.to_vec()).collect(),
            notes: Vec::new(),
        });
    }
    if let Some(bad) = bad_picture(&images) {
        return Err(vec![bad]);
    }
    let spans: Vec<Result<Span, String>> = pieces.iter().map(|p| span(p.name, p.uvs)).collect();
    let refused: Vec<String> = spans
        .iter()
        .filter_map(|s| s.as_ref().err().cloned())
        .collect();
    if !refused.is_empty() {
        return Err(refused);
    }
    let spans: Vec<Span> = spans.into_iter().filter_map(Result::ok).collect();
    let mut cells: Vec<Cell> = Vec::new();
    let mut cell_of = Vec::with_capacity(pieces.len());
    for (image, s) in which.iter().zip(&spans) {
        let cell = Cell {
            image: *image,
            tiles: s.tiles,
        };
        let found = cells.iter().position(|c| *c == cell);
        cell_of.push(found.unwrap_or_else(|| {
            cells.push(cell);
            cells.len() - 1
        }));
    }

    let Some((scale, [width, height], at)) = best_fit(&cells, &images) else {
        return Err(vec![format!(
            "The {} pictures, with their repeats, do not fit one {LARGEST_SIDE} x {LARGEST_SIDE} picture: a repeat \
             would end up smaller than 1 pixel",
            cells.len()
        )]);
    };
    let repeats: Vec<[u32; 2]> = images.iter().map(|i| repeat(i, scale)).collect();
    let scaled: Vec<Vec<u8>> = images
        .iter()
        .zip(&repeats)
        .map(|(i, [w, h])| match [i.width, i.height] == [*w, *h] {
            true => i.rgba.clone(),
            false => resampled(i, *w, *h),
        })
        .collect();

    let mut rgba = vec![0u8; width as usize * height as usize * 4];
    for (cell, [x0, y0]) in cells.iter().zip(&at) {
        let [w, h] = repeats[cell.image];
        let source = &scaled[cell.image];
        let (inner_w, inner_h) = (w * cell.tiles[0], h * cell.tiles[1]);
        for y in 0..inner_h + 2 * PADDING {
            // The padding wraps round to the opposite edge, as the picture repeats.
            let sy = (i64::from(y) - i64::from(PADDING)).rem_euclid(i64::from(h)) as usize;
            for x in 0..inner_w + 2 * PADDING {
                let sx = (i64::from(x) - i64::from(PADDING)).rem_euclid(i64::from(w)) as usize;
                let from = (sy * w as usize + sx) * 4;
                let to = ((y0 + y) as usize * width as usize + (x0 + x) as usize) * 4;
                rgba[to..to + 4].copy_from_slice(&source[from..from + 4]);
            }
        }
    }

    let uvs = pieces
        .iter()
        .zip(&spans)
        .zip(&cell_of)
        .map(|((piece, s), &c)| {
            let side = repeats[cells[c].image];
            let corner = at[c].map(|v| (v + PADDING) as f32);
            let whole = [width, height];
            piece
                .uvs
                .iter()
                .enumerate()
                .map(|(k, v)| {
                    let axis = k % 2;
                    (corner[axis] + (v - s.start[axis]) * side[axis] as f32) / whole[axis] as f32
                })
                .collect()
        })
        .collect();

    let mut notes = vec![format!(
        "The parts' {} pictures are packed into one of {width} x {height}",
        cells.len()
    )];
    if scale < 1.0 {
        notes.push(format!(
            "To fit the game's largest picture, {LARGEST_SIDE} x {LARGEST_SIDE}, every picture was scaled to {:.1}% of \
             its size",
            scale * 100.0
        ));
    }
    let tiny = images
        .iter()
        .zip(&repeats)
        .filter(|(i, r)| **r == [1, 1] && (i.width, i.height) != (1, 1))
        .count();
    if tiny > 0 {
        notes.push(format!(
            "{tiny} pictures are repeated so often that each repeat is 1 pixel, their mean colour"
        ));
    }
    Ok(Atlas {
        image: EmbeddedImage {
            width,
            height,
            rgba,
        },
        uvs,
        notes,
    })
}

#[cfg(test)]
#[path = "atlas_tests.rs"]
mod tests;
