//! A clip (`.ANI`) written from the one its reader gives ([`ani::read`]), and read again by that reader before it is
//! given: what the client refuses is never made.

use super::ani;
use crate::error::{FormatError, Result};
use crate::model::Animation;
use crate::model::anim::{RotationKey, Track, TranslationKey};

fn refuse(message: impl Into<String>) -> FormatError {
    FormatError::invalid(message)
}

fn put_floats(out: &mut Vec<u8>, values: &[f32]) {
    values
        .iter()
        .for_each(|v| out.extend_from_slice(&v.to_le_bytes()));
}

/// A count past its limit is refused by the reader; one past 32 bits here.
fn put_count(out: &mut Vec<u8>, count: usize) -> Result<()> {
    let count = u32::try_from(count).map_err(|_| refuse("The clip has too many keys"))?;
    out.extend_from_slice(&count.to_le_bytes());
    Ok(())
}

/// `clip` as an `.ANI`: `ANI_V2` for key offset 1, no signature for 2. Each bone's own start pose is written (`bind`);
/// `local_bind` and the length in seconds follow from what is written, and a root's parent is -1.
pub fn write(clip: &Animation) -> Result<Vec<u8>> {
    let mut out = match clip.key_offset {
        1 => b"ANI_V2".to_vec(),
        2 => Vec::new(),
        other => {
            return Err(refuse(format!(
                "A clip's key offset is 1 or 2, not {other}"
            )));
        }
    };
    out.extend_from_slice(&clip.first_frame.to_le_bytes());
    out.extend_from_slice(&clip.last_frame.to_le_bytes());
    let bones = (u16::try_from(clip.tracks.len()).ok().filter(|&n| n <= 256))
        .ok_or_else(|| refuse("A clip holds at most 256 bones"))?;
    out.extend_from_slice(&bones.to_le_bytes());
    for (i, track) in clip.tracks.iter().enumerate() {
        if track.joint != i {
            return Err(refuse(format!(
                "Bone {} of the clip is at place {i}: the file numbers its bones by their place",
                track.joint
            )));
        }
        // The reader refuses a parent that is not an earlier bone.
        let parent = (track.parent.map(i32::try_from).transpose())
            .map_err(|_| refuse("ANI bone parent is not an earlier bone"))?;
        out.extend_from_slice(&parent.unwrap_or(-1).to_le_bytes());
        put_floats(&mut out, &track.bind);
        put_count(&mut out, track.rotations.len())?;
        for key in &track.rotations {
            out.extend_from_slice(&key.frame.to_le_bytes());
            put_floats(&mut out, &key.rotation);
        }
        put_count(&mut out, track.translations.len())?;
        for key in &track.translations {
            out.extend_from_slice(&key.frame.to_le_bytes());
            put_floats(&mut out, &key.value);
        }
    }
    checked(out, clip)
}

/// `out`, when the client reads it as `clip`: the same form, frames, bones and keys. Every number is the same to the bit
/// (a client's own clips hold some that are none), but for a rotation: the reader makes it length 1 again, which rounds
/// it.
fn checked(out: Vec<u8>, clip: &Animation) -> Result<Vec<u8>> {
    let made = ani::read(&out).map_err(|e| {
        refuse(format!(
            "The clip would not be read by the client ({e}): nothing was made"
        ))
    })?;
    // Without a signature, a first frame that spells one would be read as that form.
    let head = |a: &Animation| (a.key_offset, a.first_frame, a.last_frame, a.tracks.len());
    let bits = |a: &[f32], b: &[f32]| {
        a.iter()
            .map(|v| v.to_bits())
            .eq(b.iter().map(|v| v.to_bits()))
    };
    let near = |(a, b): (&f32, &f32)| (a - b).abs() <= 1e-6 || (a.is_nan() && b.is_nan());
    let turned = |a: &RotationKey, b: &RotationKey| {
        a.frame == b.frame && a.rotation.iter().zip(&b.rotation).all(near)
    };
    let moved =
        |a: &TranslationKey, b: &TranslationKey| a.frame == b.frame && bits(&a.value, &b.value);
    let track = |(a, b): (&Track, &Track)| {
        a.parent == b.parent
            && bits(&a.bind, &b.bind)
            && a.rotations.len() == b.rotations.len()
            && a.translations.len() == b.translations.len()
            && a.rotations
                .iter()
                .zip(&b.rotations)
                .all(|(a, b)| turned(a, b))
            && a.translations
                .iter()
                .zip(&b.translations)
                .all(|(a, b)| moved(a, b))
    };
    let same = head(&made) == head(clip) && made.tracks.iter().zip(&clip.tracks).all(track);
    if !same {
        return Err(refuse(
            "The clip would not be read by the client as it is: nothing was made",
        ));
    }
    Ok(out)
}

#[cfg(test)]
#[path = "ani_write_real_tests.rs"]
mod real_tests;
#[cfg(test)]
#[path = "ani_write_tests.rs"]
mod tests;
