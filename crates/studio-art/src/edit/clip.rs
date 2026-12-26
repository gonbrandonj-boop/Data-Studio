//! Steps on a clip (`.ANI`): a part of it kept, its length changed, a part of it made longer or shorter
//! ([`span`]), one bone's key at one frame turned or moved.
//!
//! A clip holds, for each bone, rotation keys and position keys at whole frames, and the game finds a bone's pose at
//! a frame from the keys around it. A step here never trusts "the keys moved, the motion is the same": after it
//! moves or keeps keys, every whole frame is posed as the game would pose it, before and after, and a bone that
//! differs anywhere has its keys made anew ([`super::clip_fit`]). What a step did to how many bones is said in its
//! notes, and so is a frame the file's form cannot pose as before.
//!
//! A step is a value that is written down and made again ([`ClipOp`]): the same steps on the same clip give the
//! same clip.

use serde::{Deserialize, Serialize};

use super::clip_fit::{Back, same_place, same_turn, settled, spaced, unit};
use super::refuse;
use crate::error::Result;
use crate::model::Animation;
use crate::model::anim::{
    FRAMES_PER_SECOND, RotationKey, Track, TranslationKey, rotation_at, translation_at,
};

/// The most keys a clip file holds, all bones together (the reader's own limit, `legacy/ani.rs`).
pub const MOST_KEYS: usize = 1_000_000;
/// The longest clip the game's reader reads (`legacy/ani.rs`): its last frame.
pub const MOST_LAST_FRAME: u32 = 1_000_000;
/// One step on a clip.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "camelCase")]
pub enum ClipOp {
    /// The frames `first` to `last` are the clip from now on; `first` becomes frame 0.
    Trim { first: u32, last: u32 },
    /// The same motion over `last` frames instead of the clip's own.
    Retime { last: u32 },
    /// The frames `first` to `last` are `frames` frames apart afterwards; what comes after them moves along.
    /// `lossy`: made also where keys merge or a bone is not posed as before ([`span`]).
    Span {
        first: u32,
        last: u32,
        frames: u32,
        #[serde(default)]
        lossy: bool,
    },
    /// The bone `bone` at `frame`: turned by `turned` degrees about X, then Y, then Z of the bone it hangs on, and
    /// moved by `moved`. It has a key there afterwards.
    Key {
        bone: usize,
        frame: u32,
        turned: [f32; 3],
        moved: [f32; 3],
    },
}

/// A clip after a step, the step in words and what it did that is worth knowing.
#[derive(Debug, Clone, PartialEq)]
pub struct Made {
    pub clip: Animation,
    pub words: String,
    pub notes: Vec<String>,
}

fn seconds(frames: u32) -> String {
    let s = frames as f32 / FRAMES_PER_SECOND;
    format!("{}", (s * 100.0).round() / 100.0)
}

/// Rotation `first`, then rotation `second`, as one (`XMQuaternionMultiply(first, second)`): its matrix is the
/// first's times the second's, for the row vectors the client's matrices turn.
pub fn then(first: [f32; 4], second: [f32; 4]) -> [f32; 4] {
    let ([x1, y1, z1, w1], [x2, y2, z2, w2]) = (first, second);
    [
        w2 * x1 + x2 * w1 + y2 * z1 - z2 * y1,
        w2 * y1 - x2 * z1 + y2 * w1 + z2 * x1,
        w2 * z1 + x2 * y1 - y2 * x1 + z2 * w1,
        w2 * w1 - x2 * x1 - y2 * y1 - z2 * z1,
    ]
}

/// A turn by `degrees` about X, then Y, then Z.
fn turn(degrees: [f32; 3]) -> [f32; 4] {
    let about = |axis: usize| {
        let half = degrees[axis].to_radians() / 2.0;
        let mut q = [0.0, 0.0, 0.0, half.cos()];
        q[axis] = half.sin();
        q
    };
    then(then(about(0), about(1)), about(2))
}

/// What a step's keys came to, all bones together.
#[derive(Debug, Clone, Copy, Default)]
struct Tally {
    bones: usize,
    signed: bool,
    last: u32,
    /// Bones whose keys were made anew.
    anew: usize,
    /// Bones the game still poses otherwise on some whole frame, the most frames for one, the earliest such frame.
    off: usize,
    most_off: usize,
    first_off: Option<u32>,
}

impl Tally {
    /// What is worth knowing of it.
    fn notes(&self) -> Vec<String> {
        let (of, mut notes) = (self.bones, Vec::new());
        const WHY: &str = "their own keys, moved, would not pose them as before.";
        match (self.anew, self.signed) {
            (0, _) => {}
            (n, true) => notes.push(format!(
                "{n} of {of} bones are written with a key on every frame: {WHY}"
            )),
            (n, false) => notes.push(format!(
                "{n} of {of} bones had their keys set anew on every second frame, as the game's own clips without a \
                 signature hold them: {WHY}"
            )),
        }
        let frames = self.last + 1;
        match (self.off, self.signed) {
            (0, _) if self.anew > 0 => {
                notes.push("The game poses every bone as before on every whole frame.".to_owned());
            }
            (0, _) => {}
            (n, true) => notes.push(format!(
                "{n} of {of} bones are not posed exactly as before: one of them on {} of the clip's {frames} \
                 frames, the first of them frame {}.",
                self.most_off,
                self.first_off.unwrap_or(0)
            )),
            (n, false) => notes.push(format!(
                "On a frame between two keys a bone is posed halfway between them. {n} of {of} bones are not posed \
                 there as they were before: one of them on {} of the clip's {frames} frames.",
                self.most_off
            )),
        }
        notes
    }
}

/// The clip with `last` as its end and every bone's keys from `keys`, each settled ([`settled`]).
fn rebuilt(
    old: &Animation,
    last: u32,
    back: Back,
    keys: impl Fn(&Track) -> (Vec<RotationKey>, Vec<TranslationKey>),
) -> Result<(Animation, Tally)> {
    let frames = last as usize + 1;
    if old.tracks.len().saturating_mul(frames).saturating_mul(2) > MOST_KEYS * 8 {
        return Err(refuse(format!(
            "A clip of {} bones over {frames} frames is more than is made here: nothing was changed.",
            old.tracks.len()
        )));
    }
    let mut tally = Tally {
        bones: old.tracks.len(),
        signed: old.key_offset == 1,
        last,
        ..Tally::default()
    };
    let mut tracks = Vec::with_capacity(old.tracks.len());
    for was in &old.tracks {
        let (rotations, translations) = keys(was);
        let kept = Track {
            rotations,
            translations,
            ..was.clone()
        };
        let (track, fit) = settled(old, was, kept, last, back);
        tally.anew += usize::from(fit.anew);
        tally.off += usize::from(fit.off > 0);
        tally.most_off = tally.most_off.max(fit.off);
        tally.first_off = match (tally.first_off, fit.first_off) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (a, b) => a.or(b),
        };
        tracks.push(track);
    }
    let total: usize = tracks
        .iter()
        .map(|t| t.rotations.len() + t.translations.len())
        .sum();
    if total > MOST_KEYS {
        return Err(refuse(format!(
            "The clip would hold {total} keys, and a clip file holds at most {MOST_KEYS}: nothing was changed."
        )));
    }
    let clip = Animation {
        last_frame: last,
        duration_seconds: last as f32 / old.fps,
        tracks,
        ..old.clone()
    };
    Ok((clip, tally))
}

/// A clip without a signature holds a bone's keys two frames apart or more: one ending at frame 1 could hold one
/// pose only.
fn too_short(old: &Animation, last: u32) -> Result<()> {
    if old.key_offset != 1 && last < 2 {
        return Err(refuse(
            "A clip without a signature holds its keys two frames apart or more: it is made three frames long or \
             longer (its last frame 2 or more). Nothing was changed.",
        ));
    }
    Ok(())
}

fn trimmed(old: &Animation, first: u32, last: u32) -> Result<Made> {
    if first >= last || last > old.last_frame {
        return Err(refuse(format!(
            "A clip is trimmed to frames that are in it, the first before the last: this one runs from 0 to {}. \
             Nothing was changed.",
            old.last_frame
        )));
    }
    if first == 0 && last == old.last_frame {
        return Err(refuse(
            "Those are the clip's own first and last frame: nothing was changed.",
        ));
    }
    let (length, offset) = (last - first, old.key_offset);
    too_short(old, length)?;
    let back = move |frame: u32| (frame + first) as f32;
    let (a, b) = (first as i32, last as i32);
    let (clip, tally) = rebuilt(old, length, &back, |was| {
        // The keys between the two ends, and a key at each end holding the pose the clip had there.
        let mut rotations: Vec<RotationKey> = Vec::new();
        for (frame, at) in [(0, first), (length as i32, last)] {
            if let Some(rotation) = rotation_at(was, old.last_frame, offset, at as f32) {
                rotations.push(RotationKey {
                    frame,
                    rotation: unit(rotation),
                });
            }
        }
        rotations.extend(
            (was.rotations.iter())
                .filter(|k| k.frame > a && k.frame < b)
                .map(|k| RotationKey {
                    frame: k.frame - a,
                    ..*k
                }),
        );
        rotations.sort_by_key(|k| k.frame);
        let mut translations: Vec<TranslationKey> = Vec::new();
        for (frame, at) in [(0, first), (length as i32, last)] {
            if let Some(value) = translation_at(was, offset, at as f32) {
                translations.push(TranslationKey { frame, value });
            }
        }
        translations.extend(
            (was.translations.iter())
                .filter(|k| k.frame > a && k.frame < b)
                .map(|k| TranslationKey {
                    frame: k.frame - a,
                    ..*k
                }),
        );
        translations.sort_by_key(|k| k.frame);
        (rotations, translations)
    })?;
    Ok(Made {
        words: format!(
            "Trimmed to frames {first} to {last}: {} frames, {} s",
            length + 1,
            seconds(length)
        ),
        notes: tally.notes(),
        clip,
    })
}

fn retimed(old: &Animation, last: u32) -> Result<Made> {
    if old.last_frame == 0 {
        return Err(refuse(
            "This clip is one frame: there is no motion to spread over another length. Nothing was changed.",
        ));
    }
    if last == 0 || last == old.last_frame {
        return Err(refuse(format!(
            "A clip is retimed to another last frame than its own ({}), and to 1 or more: nothing was changed.",
            old.last_frame
        )));
    }
    // Said before a pose is worked out for every frame of a length the game's reader would not read.
    if last > MOST_LAST_FRAME {
        return Err(refuse(format!(
            "A clip's last frame is {MOST_LAST_FRAME} at most: nothing was changed."
        )));
    }
    too_short(old, last)?;
    let by = f64::from(last) / f64::from(old.last_frame);
    let back = move |frame: u32| (f64::from(frame) / by) as f32;
    let moved = |frame: i32| (f64::from(frame) * by).round() as i32;
    let (clip, tally) = rebuilt(old, last, &back, |was| {
        // Each key at its place in the new length; of two that land on one frame the later stays.
        let mut rotations: Vec<RotationKey> = Vec::new();
        for k in &was.rotations {
            let frame = moved(k.frame);
            if rotations.last().is_some_and(|l| l.frame == frame) {
                rotations.pop();
            }
            rotations.push(RotationKey { frame, ..*k });
        }
        let mut translations: Vec<TranslationKey> = Vec::new();
        for k in &was.translations {
            let frame = moved(k.frame);
            if translations.last().is_some_and(|l| l.frame == frame) {
                translations.pop();
            }
            translations.push(TranslationKey { frame, ..*k });
        }
        (rotations, translations)
    })?;
    Ok(Made {
        words: format!(
            "Retimed from {} to {} frames ({} s to {} s)",
            old.last_frame + 1,
            last + 1,
            seconds(old.last_frame),
            seconds(last)
        ),
        notes: tally.notes(),
        clip,
    })
}

/// `keys` with `key` at its frame, in place of one that was there.
fn with_key<K: Copy>(keys: &[K], key: K, frame_of: impl Fn(&K) -> i32) -> Vec<K> {
    let mut out: Vec<K> = (keys.iter().copied())
        .filter(|k| frame_of(k) != frame_of(&key))
        .collect();
    let at = out.partition_point(|k| frame_of(k) < frame_of(&key));
    out.insert(at, key);
    out
}

fn keyed(
    old: &Animation,
    bone: usize,
    frame: u32,
    turned: [f32; 3],
    moved: [f32; 3],
) -> Result<Made> {
    let Some(was) = old.tracks.get(bone) else {
        return Err(refuse(format!(
            "Bone {bone} is not in this clip: it has {} bones, numbered from 0. Nothing was changed.",
            old.tracks.len()
        )));
    };
    if frame > old.last_frame {
        return Err(refuse(format!(
            "Frame {frame} is past the clip's last frame, {}: nothing was changed.",
            old.last_frame
        )));
    }
    if (turned.iter().chain(&moved)).any(|v| !v.is_finite()) {
        return Err(refuse(
            "A turn and a move are numbers: nothing was changed.",
        ));
    }
    let (turns, moves) = (turned != [0.0; 3], moved != [0.0; 3]);
    if !turns && !moves {
        return Err(refuse(
            "Neither a turn nor a move was given: nothing was changed.",
        ));
    }
    let offset = old.key_offset;
    let mut track = was.clone();
    let (mut asked_turn, mut asked_place) = (None, None);
    if turns {
        let Some(now) = rotation_at(was, old.last_frame, offset, frame as f32) else {
            return Err(refuse(format!(
                "Bone {bone} has no rotation key in this clip: it keeps the turn of the clip's start pose, which \
                 the file holds as a matrix and not as a key. A first rotation key is not made here. Nothing was \
                 changed."
            )));
        };
        let q = then(now, turn(turned));
        let size = q.iter().map(|v| v * v).sum::<f32>().sqrt();
        if !size.is_finite() || size == 0.0 {
            return Err(refuse(format!(
                "Bone {bone} has no rotation the game draws at frame {frame}: nothing was changed."
            )));
        }
        let key = RotationKey {
            frame: frame as i32,
            rotation: q.map(|v| v / size),
        };
        asked_turn = Some(key.rotation);
        track.rotations = with_key(&was.rotations, key, |k| k.frame);
    }
    if moves {
        // A bone with no position key stands where its start pose has it.
        let now = translation_at(was, offset, frame as f32).unwrap_or([
            was.local_bind[12],
            was.local_bind[13],
            was.local_bind[14],
        ]);
        let key = TranslationKey {
            frame: frame as i32,
            value: [now[0] + moved[0], now[1] + moved[1], now[2] + moved[2]],
        };
        if key.value.iter().any(|v| !v.is_finite()) {
            return Err(refuse(format!(
                "Bone {bone} moved that far has no place the game draws at frame {frame}: nothing was changed."
            )));
        }
        asked_place = Some(key.value);
        track.translations = with_key(&was.translations, key, |k| k.frame);
    }
    if offset != 1 {
        // A key right beside another of the bone would not be found by the game as the key before a frame.
        let beside = |frames: Vec<i32>| {
            let at = frame as i32;
            (!spaced(frames.iter().copied()))
                .then(|| frames.into_iter().find(|f| f.abs_diff(at) == 1))
                .flatten()
        };
        let turned_beside =
            asked_turn.and_then(|_| beside(track.rotations.iter().map(|k| k.frame).collect()));
        let moved_beside =
            asked_place.and_then(|_| beside(track.translations.iter().map(|k| k.frame).collect()));
        let near = turned_beside.or(moved_beside);
        if let Some(near) = near {
            return Err(refuse(format!(
                "Bone {bone} has a key on frame {near}, right beside frame {frame}: in a clip without a signature a \
                 bone's keys are two frames apart or more. Set the key on frame {near} instead. Nothing was changed."
            )));
        }
    }
    // What was asked for is what the game shows at that frame, or the step is not made.
    let seen = match (
        asked_turn,
        rotation_at(&track, old.last_frame, offset, frame as f32),
    ) {
        (Some(q), Some(shown)) => same_turn(q, shown),
        _ => true,
    } && match (asked_place, translation_at(&track, offset, frame as f32)) {
        (Some(v), Some(shown)) => same_place(v, shown),
        _ => true,
    };
    if !seen {
        return Err(refuse(format!(
            "A key at frame {frame} of bone {bone} would not be what the game shows there. Nothing was changed."
        )));
    }
    let total: usize = (old.tracks.iter())
        .map(|t| t.rotations.len() + t.translations.len())
        .sum();
    if total + 2 > MOST_KEYS {
        return Err(refuse(format!(
            "A clip file holds at most {MOST_KEYS} keys, and this one is full: nothing was changed."
        )));
    }
    // Which whole frames of the bone the key changed: a key changes the way to it from the keys beside it.
    let changed: Vec<u32> = (0..=old.last_frame)
        .filter(|&f| {
            let at = f as f32;
            let turn_same = match (
                rotation_at(was, old.last_frame, offset, at),
                rotation_at(&track, old.last_frame, offset, at),
            ) {
                (Some(a), Some(b)) => same_turn(a, b),
                (a, b) => a.is_none() == b.is_none(),
            };
            let place = |t: &Track| {
                translation_at(t, offset, at).unwrap_or([
                    t.local_bind[12],
                    t.local_bind[13],
                    t.local_bind[14],
                ])
            };
            !turn_same || !same_place(place(was), place(&track))
        })
        .collect();
    let three = |v: [f32; 3]| format!("{}, {}, {}", v[0], v[1], v[2]);
    let mut what = Vec::new();
    if turns {
        what.push(format!("turned {} degrees about X, Y, Z", three(turned)));
    }
    if moves {
        what.push(format!("moved by {}", three(moved)));
    }
    let span = match (changed.first(), changed.last()) {
        (Some(a), Some(b)) if a == b => format!("Its frame {a} changed."),
        (Some(a), Some(b)) => format!("Its frames {a} to {b} changed."),
        _ => "No whole frame of it changed.".to_owned(),
    };
    let mut clip = old.clone();
    clip.tracks[bone] = track;
    Ok(Made {
        clip,
        words: format!("Bone {bone} at frame {frame} {}", what.join(" and ")),
        notes: vec![span],
    })
}

/// `op` made on `clip`. Refused, with the reason in words, nothing is made.
pub fn apply(clip: &Animation, op: &ClipOp) -> Result<Made> {
    match *op {
        ClipOp::Trim { first, last } => trimmed(clip, first, last),
        ClipOp::Retime { last } => retimed(clip, last),
        ClipOp::Span {
            first,
            last,
            frames,
            lossy,
        } => span::made(clip, first, last, frames, lossy),
        ClipOp::Key {
            bone,
            frame,
            turned,
            moved,
        } => keyed(clip, bone, frame, turned, moved),
    }
}

#[path = "clip_span.rs"]
pub mod span;

#[cfg(test)]
#[path = "clip_tests.rs"]
mod tests;
