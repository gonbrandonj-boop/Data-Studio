//! An old client's clips (`.ANI`), read as the game client reads them, into an [`Animation`], so
//! the viewer plays it and a row's parts are posed by it as any clip poses them. Nothing here writes.
//!
//! `ANI_V2` (from Episode 6) sets the key offset to 1, no signature to 2. `ANI_V8`
//! (two Episode 6 vehicle clips) is a signature the original game.exe does not recognise: it reads such a file from its
//! first byte and finds no bones, so it is refused here in words.

use crate::error::{FormatError, Result};
use crate::model::Animation;
use crate::model::anim::{FRAMES_PER_SECOND, RotationKey, Track, TranslationKey};
use crate::model::math::{IDENTITY, Mat4, multiply};

#[cfg(test)]
mod real_tests;
#[cfg(test)]
pub(super) mod tests;

/// The signature of the two clips no client reads.
pub const V8: &[u8] = b"ANI_V8";

/// The largest file the client reads.
const MAX_FILE: usize = 32 * 1024 * 1024;
/// The most keys a clip holds, rotations and positions together.
const MAX_KEYS: u32 = 1_000_000;
/// The most bytes a clip's header takes: the signature, the first and last frames, the bone count.
pub const HEAD: usize = 6 + 4 + 4 + 2;

fn invalid(words: &str) -> FormatError {
    FormatError::invalid(words)
}

/// The client's `Reader`: little-endian; a short read is "Truncated character asset".
struct Reader<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl Reader<'_> {
    /// `Need`.
    fn need(&self, size: usize) -> Result<()> {
        if size > self.bytes.len() - self.at {
            return Err(invalid("Truncated character asset"));
        }
        Ok(())
    }

    fn take<const N: usize>(&mut self) -> Result<[u8; N]> {
        self.need(N)?;
        let mut out = [0u8; N];
        out.copy_from_slice(&self.bytes[self.at..self.at + N]);
        self.at += N;
        Ok(out)
    }

    fn u32(&mut self) -> Result<u32> {
        self.take().map(u32::from_le_bytes)
    }

    fn i32(&mut self) -> Result<i32> {
        self.take().map(i32::from_le_bytes)
    }

    fn f32(&mut self) -> Result<f32> {
        self.take().map(f32::from_le_bytes)
    }

    /// `Count`: a count above `limit`, or whose items would not fit the bytes left, is refused.
    fn count(&mut self, limit: u32, width: usize) -> Result<u32> {
        let value = self.u32()?;
        let remaining = self.bytes.len() - self.at;
        if value > limit || u64::from(value) * width as u64 > remaining as u64 {
            return Err(FormatError::invalid(format!(
                "Invalid character asset count/extent at byte {}: count={value}, limit={limit}, width={width}, \
                 remaining={remaining}",
                self.at - 4
            )));
        }
        Ok(value)
    }

    /// `RawMatrix`: sixteen floats, unchecked (EP6.4 ships NaN and zero rows).
    fn matrix(&mut self) -> Result<Mat4> {
        let mut m = [0f32; 16];
        for v in &mut m {
            *v = self.f32()?;
        }
        Ok(m)
    }
}

/// `OriginalInverse`: the inverse, or the identity when
/// the determinant is 0 or its reciprocal is not finite (the constructor's identity, 00584BF0, is then kept).
pub(crate) fn original_inverse(m: &Mat4) -> Mat4 {
    let a = |r: usize, c: usize| m[r * 4 + c];
    let s0 = a(0, 0) * a(1, 1) - a(1, 0) * a(0, 1);
    let s1 = a(0, 0) * a(1, 2) - a(1, 0) * a(0, 2);
    let s2 = a(0, 0) * a(1, 3) - a(1, 0) * a(0, 3);
    let s3 = a(0, 1) * a(1, 2) - a(1, 1) * a(0, 2);
    let s4 = a(0, 1) * a(1, 3) - a(1, 1) * a(0, 3);
    let s5 = a(0, 2) * a(1, 3) - a(1, 2) * a(0, 3);
    let c5 = a(2, 2) * a(3, 3) - a(3, 2) * a(2, 3);
    let c4 = a(2, 1) * a(3, 3) - a(3, 1) * a(2, 3);
    let c3 = a(2, 1) * a(3, 2) - a(3, 1) * a(2, 2);
    let c2 = a(2, 0) * a(3, 3) - a(3, 0) * a(2, 3);
    let c1 = a(2, 0) * a(3, 2) - a(3, 0) * a(2, 2);
    let c0 = a(2, 0) * a(3, 1) - a(3, 0) * a(2, 1);
    let det = s0 * c5 - s1 * c4 + s2 * c3 + s3 * c2 - s4 * c1 + s5 * c0;
    let inv = 1.0 / det;
    if det == 0.0 || !inv.is_finite() {
        return IDENTITY;
    }
    [
        (a(1, 1) * c5 - a(1, 2) * c4 + a(1, 3) * c3) * inv,
        (-a(0, 1) * c5 + a(0, 2) * c4 - a(0, 3) * c3) * inv,
        (a(3, 1) * s5 - a(3, 2) * s4 + a(3, 3) * s3) * inv,
        (-a(2, 1) * s5 + a(2, 2) * s4 - a(2, 3) * s3) * inv,
        (-a(1, 0) * c5 + a(1, 2) * c2 - a(1, 3) * c1) * inv,
        (a(0, 0) * c5 - a(0, 2) * c2 + a(0, 3) * c1) * inv,
        (-a(3, 0) * s5 + a(3, 2) * s2 - a(3, 3) * s1) * inv,
        (a(2, 0) * s5 - a(2, 2) * s2 + a(2, 3) * s1) * inv,
        (a(1, 0) * c4 - a(1, 1) * c2 + a(1, 3) * c0) * inv,
        (-a(0, 0) * c4 + a(0, 1) * c2 - a(0, 3) * c0) * inv,
        (a(3, 0) * s4 - a(3, 1) * s2 + a(3, 3) * s0) * inv,
        (-a(2, 0) * s4 + a(2, 1) * s2 - a(2, 3) * s0) * inv,
        (-a(1, 0) * c3 + a(1, 1) * c1 - a(1, 2) * c0) * inv,
        (a(0, 0) * c3 - a(0, 1) * c1 + a(0, 2) * c0) * inv,
        (-a(3, 0) * s3 + a(3, 1) * s1 - a(3, 2) * s0) * inv,
        (a(2, 0) * s3 - a(2, 1) * s1 + a(2, 2) * s0) * inv,
    ]
}

/// The next key frame: strictly above `previous`, signed (005858CD stores keys unchecked, a key past the
/// end frame is never reached).
fn frame(r: &mut Reader<'_>, previous: Option<i32>) -> Result<i32> {
    let at = r.i32()?;
    if previous.is_some_and(|p| at <= p) {
        return Err(invalid("ANI key frames must increase"));
    }
    Ok(at)
}

/// The header of a clip of `size` bytes whose first bytes `r` holds: its key offset, first and last frames and bone
/// count, `r` left at the first bone. Refused as the client refuses them.
fn header(r: &mut Reader<'_>, size: usize) -> Result<(u32, i32, u32, u16)> {
    if size > MAX_FILE {
        return Err(invalid("Character asset exceeds 32 MiB"));
    }
    if r.bytes.starts_with(V8) {
        return Err(invalid(
            "ANI_V8: the original game does not recognise this signature: it reads the file from its first byte and \
             finds no bones, so no client plays this clip",
        ));
    }
    // 005856AA: an optional "ANI_V2" signature, else reading restarts at 0.
    let key_offset = if r.bytes.starts_with(b"ANI_V2") {
        r.at = 6;
        1
    } else {
        2
    };
    // 0058570A: start frame, end frame, bone count.
    let first_frame = r.i32()?;
    let last_frame = r.u32()?;
    if last_frame > 1_000_000 {
        return Err(invalid("Excessive ANI frame range"));
    }
    let count = u16::from_le_bytes(r.take()?);
    if count == 0 || count > 256 {
        return Err(invalid("Invalid ANI skeleton size"));
    }
    // `Need`, held to the whole file.
    if usize::from(count) * 76 > size.saturating_sub(r.at) {
        return Err(invalid("Truncated character asset"));
    }
    Ok((key_offset, first_frame, last_frame, count))
}

/// The bone count of a clip of `size` bytes, from its first [`HEAD`] bytes (all of it when shorter): refused as
/// [`read`] refuses its header.
pub fn bones(head: &[u8], size: usize) -> Result<usize> {
    let (.., count) = header(&mut Reader { bytes: head, at: 0 }, size)?;
    Ok(usize::from(count))
}

/// Reads a clip. Refused: what the client refuses, in its words; an `ANI_V8` file, flagged.
pub fn read(bytes: &[u8]) -> Result<Animation> {
    let mut r = Reader { bytes, at: 0 };
    let (key_offset, first_frame, last_frame, count) = header(&mut r, bytes.len())?;
    let mut total: u32 = 0;
    let mut tracks: Vec<Track> = Vec::with_capacity(usize::from(count));
    for i in 0..usize::from(count) {
        // 0058580A: any parent at or below -1 is a root; otherwise it must be an earlier bone.
        let parent = match usize::try_from(r.i32()?) {
            Ok(p) if p >= i => return Err(invalid("ANI bone parent is not an earlier bone")),
            Ok(p) => Some(p),
            Err(_) => None,
        };
        let bind = r.matrix()?;
        // 005857FB..00585829: the bind times the parent's inverse; a root keeps its bind.
        let local_bind = match parent {
            Some(p) => multiply(&bind, &original_inverse(&tracks[p].bind)),
            None => bind,
        };
        let rotation_count = r.count(MAX_KEYS - total, 20)?;
        total += rotation_count;
        let mut rotations = Vec::with_capacity(rotation_count as usize);
        let mut previous = None;
        for _ in 0..rotation_count {
            let at = frame(&mut r, previous)?;
            previous = Some(at);
            let q = [r.f32()?, r.f32()?, r.f32()?, r.f32()?];
            // A zero quaternion is the identity; any other is normalised.
            let length = q.iter().map(|v| v * v).sum::<f32>();
            let rotation = if length < 1e-12 {
                [0.0, 0.0, 0.0, 1.0]
            } else {
                q.map(|v| v / length.sqrt())
            };
            rotations.push(RotationKey {
                frame: at,
                rotation,
            });
        }
        let position_count = r.count(MAX_KEYS - total, 16)?;
        total += position_count;
        let mut translations = Vec::with_capacity(position_count as usize);
        let mut previous = None;
        for _ in 0..position_count {
            let at = frame(&mut r, previous)?;
            previous = Some(at);
            translations.push(TranslationKey {
                frame: at,
                value: [r.f32()?, r.f32()?, r.f32()?],
            });
        }
        tracks.push(Track {
            joint: i,
            parent,
            bind,
            local_bind,
            rotations,
            translations,
        });
    }
    // 005859E4 closes the file after the last bone; trailing bytes are ignored.
    Ok(Animation {
        fps: FRAMES_PER_SECOND,
        duration_seconds: last_frame as f32 / FRAMES_PER_SECOND,
        first_frame,
        last_frame,
        key_offset,
        tracks,
    })
}

/// The form a clip is in, in words: its signature and key offset.
pub fn layout(animation: &Animation) -> &'static str {
    if animation.key_offset == 1 {
        "ANI_V2 (key offset 1)"
    } else {
        "no signature (key offset 2)"
    }
}
