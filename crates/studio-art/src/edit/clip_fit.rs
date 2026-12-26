//! Keys that make the game pose a bone as it posed it before a step.
//!
//! The game finds a bone's pose at a frame from the keys around it ([`rotation_at`], [`translation_at`]), by rules
//! that are not "the way from one key to the next" in every place: a rotation's last two keys are timed by the
//! clip's end, and a clip without a signature looks for its key two frames back, which is the key at or before the
//! frame only where a bone's keys are two frames apart or more ([`spaced`]). So keys that a step moved are never
//! trusted: every whole frame is posed as the game would pose it, before and after, and a bone that differs
//! anywhere, or whose keys would sit on neighbouring frames, gets its keys anew.
//!
//! How they are made anew follows the game's own clips. In the clips of an Episode 6 client read for this on
//! 2026-12-23, the rotation keys of an `ANI_V2` clip are one frame apart (2,492,162 of 2,492,517 gaps), and those
//! of a clip without a signature never are: two frames (3,823,058 gaps), four (616), six or more (149), none odd.
//! So a signed clip is given a key on every frame, which poses every whole frame as before; one without a
//! signature is given a key on every second frame and on its last, and is posed halfway between two keys on the
//! frames between, as its kind always is. Where that is not how a bone was posed before, it is counted and said.

use crate::model::Animation;
use crate::model::anim::{
    RotationKey, Track, TranslationKey, clamp_frame, rotation_at, translation_at,
};

/// Two rotations this near are one: the most one of their four numbers differs by, both at length 1 and on the
/// same side. About a hundredth of a degree; 1 less their dot product would take a fifth of a degree for nothing.
const SAME_TURN: f32 = 1e-4;
/// Two positions this near are one, for a position of size 1 or less; larger ones in proportion.
const SAME_PLACE: f32 = 1e-4;

pub(super) fn same_turn(a: [f32; 4], b: [f32; 4]) -> bool {
    let dot = a[0] * b[0] + a[1] * b[1] + a[2] * b[2] + a[3] * b[3];
    let size = |q: [f32; 4]| q.iter().map(|v| v * v).sum::<f32>().sqrt();
    let (la, lb) = (size(a), size(b));
    // Rotations that are not numbers are the same when both are not: the client draws neither.
    if !dot.is_finite() {
        return a.iter().any(|v| !v.is_finite()) && b.iter().any(|v| !v.is_finite());
    }
    if (la - lb).abs() > 1e-4 * la.max(1.0) {
        return false;
    }
    // A rotation and its negative are one turn.
    let side = if dot < 0.0 { -1.0 } else { 1.0 };
    let (la, lb) = (la.max(f32::MIN_POSITIVE), lb.max(f32::MIN_POSITIVE));
    (a.iter().zip(&b)).all(|(x, y)| (x / la - side * y / lb).abs() <= SAME_TURN)
}

/// `q` at length 1, as the game's reader makes every rotation key it reads (`legacy/ani.rs`): a pose found between
/// two keys is not of length 1 to the last bit, and a key is written as it will be read. The reader takes a
/// rotation of no length for no turn at all.
pub(super) fn unit(q: [f32; 4]) -> [f32; 4] {
    let size = q.iter().map(|v| v * v).sum::<f32>().sqrt();
    if size == 0.0 {
        return [0.0, 0.0, 0.0, 1.0];
    }
    q.map(|v| v / size)
}

pub(super) fn same_place(a: [f32; 3], b: [f32; 3]) -> bool {
    (a.iter().zip(&b)).all(|(x, y)| {
        (x - y).abs() <= SAME_PLACE * x.abs().max(1.0) || (!x.is_finite() && !y.is_finite())
    })
}

/// Where a frame of the new clip is in the old one.
pub(super) type Back<'a> = &'a dyn Fn(u32) -> f32;

/// What became of one bone's keys.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(super) struct Fit {
    /// Its keys were made anew, the ones the step moved not posing it as before.
    pub anew: bool,
    /// The whole frames it is still not posed on as before, and the first of them.
    pub off: usize,
    pub first_off: Option<u32>,
}

/// One kind of key of a bone: its rotations or its positions.
trait Channel {
    type Pose: Copy;
    fn at(track: &Track, last: u32, offset: u32, frame: f32) -> Option<Self::Pose>;
    fn same(a: Self::Pose, b: Self::Pose) -> bool;
    fn set(track: &mut Track, keys: &[(usize, Self::Pose)]);
}

struct Turns;
struct Places;

impl Channel for Turns {
    type Pose = [f32; 4];
    fn at(track: &Track, last: u32, offset: u32, frame: f32) -> Option<[f32; 4]> {
        rotation_at(track, last, offset, frame)
    }
    fn same(a: [f32; 4], b: [f32; 4]) -> bool {
        same_turn(a, b)
    }
    fn set(track: &mut Track, keys: &[(usize, [f32; 4])]) {
        track.rotations = (keys.iter())
            .map(|&(frame, rotation)| RotationKey {
                frame: frame as i32,
                rotation: unit(rotation),
            })
            .collect();
    }
}

impl Channel for Places {
    type Pose = [f32; 3];
    fn at(track: &Track, _last: u32, offset: u32, frame: f32) -> Option<[f32; 3]> {
        translation_at(track, offset, frame)
    }
    fn same(a: [f32; 3], b: [f32; 3]) -> bool {
        same_place(a, b)
    }
    fn set(track: &mut Track, keys: &[(usize, [f32; 3])]) {
        track.translations = (keys.iter())
            .map(|&(frame, value)| TranslationKey {
                frame: frame as i32,
                value,
            })
            .collect();
    }
}

/// The whole frames of a clip ending at `last` on which the game poses `track` otherwise than `poses`.
fn off<C: Channel>(track: &Track, last: u32, offset: u32, poses: &[Option<C::Pose>]) -> Vec<u32> {
    (0..=last)
        .filter(
            |&f| match (C::at(track, last, offset, f as f32), poses[f as usize]) {
                (Some(a), Some(b)) => !C::same(a, b),
                (a, b) => a.is_some() != b.is_some(),
            },
        )
        .collect()
}

/// The frames a clip without a signature ending at `last` holds its keys on: every second one from the first, and
/// the last, which is three frames after the one before it in a clip of an even number of frames.
fn every_second(last: usize) -> Vec<usize> {
    let mut frames: Vec<usize> = (0..last).step_by(2).filter(|f| f + 1 != last).collect();
    frames.push(last);
    frames
}

/// A bone's keys of one kind are two frames apart or more: only then does a clip without a signature pose the
/// bone between the key at or before a frame and the next ([`crate::model::anim`]'s key search).
pub(super) fn spaced(frames: impl Iterator<Item = i32>) -> bool {
    let frames: Vec<i32> = frames.collect();
    (frames.windows(2)).all(|w| i64::from(w[1]) - i64::from(w[0]) >= 2)
}

/// `track`'s keys of one kind made anew from `poses`, and the frames it is then still posed otherwise on.
fn anew<C: Channel>(
    track: &mut Track,
    last: u32,
    offset: u32,
    poses: &[Option<C::Pose>],
) -> Vec<u32> {
    let Some(poses) = poses.iter().copied().collect::<Option<Vec<C::Pose>>>() else {
        // A bone with no key of this kind before the step has none after it: `kept` held none either.
        return Vec::new();
    };
    let frames: Vec<usize> = match offset {
        1 => (0..poses.len()).collect(),
        _ => every_second(last as usize),
    };
    let keys: Vec<(usize, C::Pose)> = frames.iter().map(|&f| (f, poses[f])).collect();
    C::set(track, &keys);
    let asked: Vec<Option<C::Pose>> = poses.into_iter().map(Some).collect();
    off::<C>(track, last, offset, &asked)
}

/// `kept`, the keys a step gave a bone of `old`, where they are as far apart as the clip's kind needs and the game
/// poses every whole frame of the new clip (ending at `last`) as it posed `was` at the frame `back` names; else
/// those keys made anew.
pub(super) fn settled(
    old: &Animation,
    was: &Track,
    kept: Track,
    last: u32,
    back: Back,
) -> (Track, Fit) {
    let offset = old.key_offset;
    let at = |frame: u32| clamp_frame(back(frame), old.last_frame);
    let turns: Vec<Option<[f32; 4]>> = (0..=last)
        .map(|f| rotation_at(was, old.last_frame, offset, at(f)))
        .collect();
    let places: Vec<Option<[f32; 3]>> = (0..=last)
        .map(|f| translation_at(was, offset, at(f)))
        .collect();
    let mut track = kept;
    let mut fit = Fit::default();
    let mut missed: Vec<u32> = Vec::new();
    let apart = |frames: &mut dyn Iterator<Item = i32>| offset == 1 || spaced(frames);
    if !apart(&mut track.rotations.iter().map(|k| k.frame))
        || !off::<Turns>(&track, last, offset, &turns).is_empty()
    {
        fit.anew = true;
        missed.extend(anew::<Turns>(&mut track, last, offset, &turns));
    }
    if !apart(&mut track.translations.iter().map(|k| k.frame))
        || !off::<Places>(&track, last, offset, &places).is_empty()
    {
        fit.anew = true;
        missed.extend(anew::<Places>(&mut track, last, offset, &places));
    }
    missed.sort_unstable();
    missed.dedup();
    fit.off = missed.len();
    fit.first_off = missed.first().copied();
    (track, fit)
}
