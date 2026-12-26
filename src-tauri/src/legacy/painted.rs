//! A picture and the brush strokes made on it: no client, no lock, no file but the one it began on.
//!
//! The picture is level 0 of the file as an old client reads it ([`region::read_level0`]). A stroke is a rectangle of
//! it and the pixels that rectangle has after the stroke; the pixels it had before are kept beside them, so that an
//! undo puts back exactly what was there. What is written ([`Painted::baked`]) is the file the strokes began on with
//! only the parts that read differently now written over ([`region::write_region`]): in a DDS of 4x4 blocks every
//! block no stroke touched keeps its bytes, and a TGA, BMP or PNG is written again in its own form.

use std::sync::Arc;

use studio_formats::texture::legacy_write::Own;
use studio_formats::texture::region::{self, Rect};

use crate::error::{CommandError, CommandResult};

/// The most strokes a picture keeps.
pub(crate) const MOST_STROKES: usize = 200;
/// The most bytes of pixels the strokes of one picture keep, before and after together.
const MOST_KEPT: usize = 256 << 20;
/// The longest side of a picture that is painted here.
pub(crate) const MOST_SIDE: u32 = 4096;
/// The side of the squares the changed parts are found by: a whole number of 4x4 blocks in the first three levels.
const CELL: u32 = 16;

fn refuse(message: impl Into<String>) -> CommandError {
    CommandError::new("invalid_input", message)
}

#[derive(Debug, Clone)]
struct Stroke {
    rect: Rect,
    before: Vec<u8>,
    after: Vec<u8>,
}

impl Stroke {
    fn kept(&self) -> usize {
        self.before.len() + self.after.len()
    }

    /// The stroke as it is kept on disk: its rectangle (x, y, width, height) and the pixels it has afterwards.
    fn on_disk(&self) -> Vec<u8> {
        let Rect {
            x,
            y,
            width,
            height,
        } = self.rect;
        let mut out = Vec::with_capacity(16 + self.after.len());
        for n in [x, y, width, height] {
            out.extend_from_slice(&n.to_le_bytes());
        }
        out.extend_from_slice(&self.after);
        out
    }
}

/// A picture with its strokes.
#[derive(Debug, Clone)]
pub(crate) struct Painted {
    /// The file the strokes began on.
    original: Arc<Vec<u8>>,
    size: (u32, u32),
    /// That file's pixels.
    base: Arc<Vec<u8>>,
    /// The pixels with the strokes in effect.
    now: Vec<u8>,
    steps: Vec<Stroke>,
    done: usize,
}

/// What a bake gives: the file, what its form dropped of the strokes, and how many pixels read otherwise in it than
/// they were painted.
#[derive(Debug, Clone)]
pub(crate) struct Baked {
    pub bytes: Vec<u8>,
    pub notes: Vec<String>,
}

fn paste(rgba: &mut [u8], width: u32, rect: Rect, pixels: &[u8]) {
    let (w, rw) = (width as usize, rect.width as usize);
    for (i, row) in pixels.chunks_exact(rw * 4).enumerate() {
        let at = ((rect.y as usize + i) * w + rect.x as usize) * 4;
        rgba[at..at + rw * 4].copy_from_slice(row);
    }
}

/// The smallest rectangle inside `rect` that holds every pixel where `a` and `b`, both filling `rect`, differ.
fn tightened(rect: Rect, a: &[u8], b: &[u8]) -> Option<Rect> {
    let rw = rect.width as usize;
    let (mut x0, mut y0, mut x1, mut y1) = (u32::MAX, u32::MAX, 0u32, 0u32);
    for (i, (p, q)) in (a.as_chunks::<4>().0.iter())
        .zip(b.as_chunks::<4>().0)
        .enumerate()
    {
        if p != q {
            let (x, y) = ((i % rw) as u32, (i / rw) as u32);
            (x0, y0, x1, y1) = (x0.min(x), y0.min(y), x1.max(x), y1.max(y));
        }
    }
    (x0 != u32::MAX).then(|| Rect {
        x: rect.x + x0,
        y: rect.y + y0,
        width: x1 - x0 + 1,
        height: y1 - y0 + 1,
    })
}

/// What the writer of one part of a picture says of a sheet of icons, said of a painted picture.
fn of_a_picture(note: String) -> String {
    if note.starts_with("The sheet's ") {
        "The picture's smaller levels, which the game draws from far away, took the painted parts too.".to_owned()
    } else if note.starts_with("This sheet keeps no transparency") {
        "The picture's form keeps no transparency: what was painted into its alpha is dropped."
            .to_owned()
    } else {
        note
    }
}

impl Painted {
    /// The picture `bytes`, no stroke made. Refused: a file that is no picture, one larger than is painted here, and
    /// one whose form cannot take a changed part (a JPG, a cursor).
    pub(crate) fn of(bytes: Vec<u8>) -> CommandResult<Self> {
        let (w, h, base) = region::read_level0(&bytes)?;
        if w == 0 || h == 0 || w > MOST_SIDE || h > MOST_SIDE {
            return Err(refuse(format!(
                "The picture is {w}x{h}: one of up to {MOST_SIDE}x{MOST_SIDE} is painted here."
            )));
        }
        // Its own first pixel written over itself: what the writer refuses of this file is said now, before a stroke.
        let first = Rect {
            x: 0,
            y: 0,
            width: 1,
            height: 1,
        };
        region::write_region(&bytes, first, &base[..4])?;
        Ok(Self {
            original: Arc::new(bytes),
            size: (w, h),
            now: base.clone(),
            base: Arc::new(base),
            steps: Vec::new(),
            done: 0,
        })
    }

    pub(crate) fn size(&self) -> (u32, u32) {
        self.size
    }

    pub(crate) fn pixels(&self) -> &[u8] {
        &self.now
    }

    pub(crate) fn original(&self) -> &Arc<Vec<u8>> {
        &self.original
    }

    /// How many strokes there are, and how many of them are in effect.
    pub(crate) fn steps(&self) -> (usize, usize) {
        (self.steps.len(), self.done)
    }

    /// Every stroke as it is kept on disk, those undone too.
    pub(crate) fn strokes_on_disk(&self) -> Vec<Vec<u8>> {
        self.steps.iter().map(Stroke::on_disk).collect()
    }

    /// The stroke made last as it is kept on disk.
    pub(crate) fn last_on_disk(&self) -> Option<Vec<u8>> {
        self.steps.last().map(Stroke::on_disk)
    }

    /// A stroke kept on disk ([`Self::strokes_on_disk`]) made again. Refused as any stroke is, and when the bytes
    /// are no stroke.
    pub(crate) fn stroke_from_disk(&mut self, kept: &[u8]) -> CommandResult<Rect> {
        let Some((lead, rgba)) = kept.split_at_checked(16) else {
            return Err(refuse("The kept stroke is not whole: nothing was painted."));
        };
        let n = |i: usize| u32::from_le_bytes([lead[i], lead[i + 1], lead[i + 2], lead[i + 3]]);
        let rect = Rect {
            x: n(0),
            y: n(4),
            width: n(8),
            height: n(12),
        };
        // Its size is checked against the picture before its pixels are counted.
        let (w, h) = self.size;
        if rect.width > w || rect.height > h {
            return Err(refuse(
                "The kept stroke is larger than the picture: nothing was painted.",
            ));
        }
        self.stroke(rect, rgba)
    }

    /// The picture reads as the file it began on.
    pub(crate) fn untouched(&self) -> bool {
        self.now == *self.base
    }

    /// One stroke: `rect` of the picture has the pixels `rgba` from now on. The strokes undone before are gone. The
    /// stroke kept is the part of `rect` that changed. Refused, nothing changes: a rectangle outside the picture,
    /// pixels that do not fill it, one that changes nothing, and a stroke past what a picture keeps.
    pub(crate) fn stroke(&mut self, rect: Rect, rgba: &[u8]) -> CommandResult<Rect> {
        let (w, h) = self.size;
        let fits = |at: u32, len: u32, of: u32| at.checked_add(len).is_some_and(|end| end <= of);
        if rect.width == 0
            || rect.height == 0
            || !fits(rect.x, rect.width, w)
            || !fits(rect.y, rect.height, h)
        {
            return Err(refuse(format!(
                "A stroke of {}x{} at {}, {} is not inside the picture of {w}x{h}: nothing was painted.",
                rect.width, rect.height, rect.x, rect.y
            )));
        }
        if rgba.len() != rect.pixels() * 4 {
            return Err(refuse(
                "The stroke's pixels do not fill its rectangle: nothing was painted.",
            ));
        }
        let was = region::crop(&self.now, w, rect)?;
        let Some(tight) = tightened(rect, &was, rgba) else {
            return Err(refuse("The stroke changes no pixel: nothing was painted."));
        };
        let inner = Rect {
            x: tight.x - rect.x,
            y: tight.y - rect.y,
            ..tight
        };
        let stroke = Stroke {
            rect: tight,
            before: region::crop(&was, rect.width, inner)?,
            after: region::crop(rgba, rect.width, inner)?,
        };
        let kept: usize = self.steps[..self.done].iter().map(Stroke::kept).sum();
        if self.done >= MOST_STROKES {
            return Err(refuse(format!(
                "A picture keeps {MOST_STROKES} strokes: add them to the change list or save the picture, then \
                 start it over. Nothing was painted."
            )));
        }
        if kept + stroke.kept() > MOST_KEPT {
            return Err(refuse(format!(
                "The strokes of a picture keep at most {} MiB of pixels: add them to the change list or save the \
                 picture, then start it over. Nothing was painted.",
                MOST_KEPT >> 20
            )));
        }
        paste(&mut self.now, w, stroke.rect, &stroke.after);
        self.steps.truncate(self.done);
        self.steps.push(stroke);
        self.done += 1;
        Ok(tight)
    }

    /// The last stroke in effect is taken back: the part of the picture that changed, or `None` with none to undo.
    pub(crate) fn undo(&mut self) -> Option<Rect> {
        let stroke = self.steps.get(self.done.checked_sub(1)?)?;
        paste(&mut self.now, self.size.0, stroke.rect, &stroke.before);
        self.done -= 1;
        Some(stroke.rect)
    }

    /// The stroke undone last is made again.
    pub(crate) fn redo(&mut self) -> Option<Rect> {
        let stroke = self.steps.get(self.done)?;
        paste(&mut self.now, self.size.0, stroke.rect, &stroke.after);
        self.done += 1;
        Some(stroke.rect)
    }

    /// The parts of the picture that read otherwise than the file it began on: whole squares of [`CELL`], those
    /// beside each other in a row joined, and equal runs of rows below each other joined.
    fn changed_parts(&self) -> Vec<Rect> {
        let (w, h) = self.size;
        let row = |y: u32| {
            let at = (y * w * 4) as usize;
            at..at + (w * 4) as usize
        };
        let mut out: Vec<Rect> = Vec::new();
        for top in (0..h).step_by(CELL as usize) {
            let high = CELL.min(h - top);
            let mut runs: Vec<(u32, u32)> = Vec::new();
            for left in (0..w).step_by(CELL as usize) {
                let wide = CELL.min(w - left);
                let part = (left * 4) as usize..((left + wide) * 4) as usize;
                let differs = (top..top + high)
                    .any(|y| self.now[row(y)][part.clone()] != self.base[row(y)][part.clone()]);
                if !differs {
                    continue;
                }
                match runs.last_mut() {
                    Some((x, len)) if *x + *len == left => *len += wide,
                    _ => runs.push((left, wide)),
                }
            }
            for (x, width) in runs {
                match (out.iter_mut())
                    .find(|r| r.x == x && r.width == width && r.y + r.height == top)
                {
                    Some(above) => above.height += high,
                    None => out.push(Rect {
                        x,
                        y: top,
                        width,
                        height: high,
                    }),
                }
            }
        }
        out
    }

    /// The file the strokes began on with the changed parts written over. Nothing changed: that file, byte for byte.
    pub(crate) fn baked(&self) -> CommandResult<Baked> {
        let mut bytes = self.original.to_vec();
        let mut notes: Vec<String> = Vec::new();
        let parts = match Own::of(&bytes) {
            // A file written whole each time takes all its parts at once.
            Some(Own::Dds) | None => self.changed_parts(),
            Some(_) => match tightened(self.whole(), &self.base, &self.now) {
                Some(all) => vec![all],
                None => Vec::new(),
            },
        };
        for part in parts {
            let written =
                region::write_region(&bytes, part, &region::crop(&self.now, self.size.0, part)?)?;
            bytes = written.bytes;
            for note in written.notes.into_iter().map(of_a_picture) {
                if !notes.contains(&note) {
                    notes.push(note);
                }
            }
        }
        if !self.untouched() {
            let reads = region::read_level0(&bytes)?.2;
            let other = (reads.as_chunks::<4>().0.iter())
                .zip(self.now.as_chunks::<4>().0)
                .filter(|(a, b)| a != b)
                .count();
            if other > 0 {
                notes.push(format!(
                    "{other} pixels read a little differently in the file than they were painted: its form packs \
                     its pixels in small blocks, and the painted blocks were packed again. Every other block has \
                     the bytes it had."
                ));
            }
        }
        Ok(Baked { bytes, notes })
    }

    fn whole(&self) -> Rect {
        Rect {
            x: 0,
            y: 0,
            width: self.size.0,
            height: self.size.1,
        }
    }
}

#[cfg(test)]
#[path = "painted_tests.rs"]
pub(crate) mod tests;
