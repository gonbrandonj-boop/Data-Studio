//! A model's pictures packed into one, as a static model names one picture: each distinct picture (repeated as often
//! as its part's UVs tile it, at most [`MOST_TILES`] each way) is a cell of the atlas, with [`PADDING`] pixels of its
//! edge colour around it, packed in shelves into the smallest power of two that fits, at most [`LARGEST_SIDE`] a side.
//! When the cells do not fit, every picture is halved until they do. Each part's UVs are moved into its cell.

use studio_formats::model::texture_ref::EmbeddedImage;
use studio_formats::texture::codec::box_filter_half;

/// The widest side of a picture the importer takes, as a `.glb`'s base colour.
pub const LARGEST_SIDE: u32 = 2048;
/// The edge colour around each cell, so that filtering and mipmaps do not bleed the next cell in.
pub const PADDING: u32 = 4;
/// The most times a part's UVs may repeat its picture each way.
pub const MOST_TILES: u32 = 4;
/// UVs this close to a whole number count as on it.
const NEAR: f32 = 1e-4;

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
        if count > MOST_TILES as f32 {
            return Err(format!(
                "The part {name} repeats its picture {count} times {way} (its UVs run from {low} to {high}); at most {MOST_TILES} can be baked into one picture"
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

/// The pieces' pictures as one, and their UVs moved into it. A single picture is kept as it is.
pub fn pack(pieces: &[Piece]) -> Result<Atlas, Vec<String>> {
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
    let pixels = |i: &EmbeddedImage| i.width as usize * i.height as usize * 4;
    if let Some(bad) = images.iter().find(|i| i.rgba.len() != pixels(i)) {
        return Err(vec![format!(
            "A picture of {} x {} holds {} bytes, not {}",
            bad.width,
            bad.height,
            bad.rgba.len(),
            pixels(bad)
        )]);
    }
    if let Some(bad) = images.iter().find(|i| i.width == 0 || i.height == 0) {
        return Err(vec![format!(
            "A picture of {} x {} has no pixel",
            bad.width, bad.height
        )]);
    }
    let spans: Vec<Result<Span, String>> = pieces.iter().map(|p| span(p.name, p.uvs)).collect();
    let refused: Vec<String> = spans
        .iter()
        .filter_map(|s| s.as_ref().err().cloned())
        .collect();
    let spans: Vec<Span> = spans.into_iter().filter_map(Result::ok).collect();
    if !refused.is_empty() {
        return Err(refused);
    }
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

    // shortcut: pictures shrink by halves only (the box filter the mipmaps use), which may shrink more than needed.
    let mut scaled: Vec<EmbeddedImage> = images
        .iter()
        .map(|i| EmbeddedImage {
            width: i.width,
            height: i.height,
            rgba: i.rgba.clone(),
        })
        .collect();
    let mut halvings = 0;
    let (size, at) = loop {
        let sizes: Vec<[u32; 2]> = cells
            .iter()
            .map(|c| {
                let i = &scaled[c.image];
                [
                    i.width * c.tiles[0] + 2 * PADDING,
                    i.height * c.tiles[1] + 2 * PADDING,
                ]
            })
            .collect();
        if let Some(found) = fit(&sizes) {
            break found;
        }
        if scaled.iter().all(|i| i.width == 1 && i.height == 1) {
            return Err(vec![format!(
                "The {} pictures do not fit one {LARGEST_SIDE} x {LARGEST_SIDE} picture",
                cells.len()
            )]);
        }
        for i in &mut scaled {
            let (width, height, rgba) = box_filter_half(i.width, i.height, &i.rgba);
            *i = EmbeddedImage {
                width,
                height,
                rgba,
            };
        }
        halvings += 1;
    };

    let [width, height] = size;
    let mut rgba = vec![0u8; width as usize * height as usize * 4];
    for (cell, [x0, y0]) in cells.iter().zip(&at) {
        let image = &scaled[cell.image];
        let (w, h) = (image.width, image.height);
        let (inner_w, inner_h) = (w * cell.tiles[0], h * cell.tiles[1]);
        for y in 0..inner_h + 2 * PADDING {
            // The padding repeats the edge; inside, the picture repeats.
            let sy = y.saturating_sub(PADDING).min(inner_h - 1) % h;
            for x in 0..inner_w + 2 * PADDING {
                let sx = x.saturating_sub(PADDING).min(inner_w - 1) % w;
                let from = (sy as usize * w as usize + sx as usize) * 4;
                let to = ((y0 + y) as usize * width as usize + (x0 + x) as usize) * 4;
                rgba[to..to + 4].copy_from_slice(&image.rgba[from..from + 4]);
            }
        }
    }

    let uvs = pieces
        .iter()
        .zip(&spans)
        .zip(&cell_of)
        .map(|((piece, s), &c)| {
            let image = &scaled[cells[c].image];
            let corner = at[c].map(|v| (v + PADDING) as f32);
            let (side, whole) = ([image.width, image.height], [width, height]);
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
    if halvings > 0 {
        notes.push(format!(
            "To fit the game's largest picture, {LARGEST_SIDE} x {LARGEST_SIDE}, every picture was scaled to 1/{} of its size",
            1u32 << halvings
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
#[path = "model_atlas_tests.rs"]
mod tests;
