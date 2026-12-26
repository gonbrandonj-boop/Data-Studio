//! A part of a clip made longer or shorter in time, the rest of it as it was ([`ClipOp::Span`]).
//!
//! The frames `first` to `last` take another number of frames; what comes before stays on its frames and what comes
//! after moves along, so the clip is longer or shorter by the difference. Every bone gets a key at both ends of the
//! part, holding the pose it had there, wherever it has keys of that kind and none on that frame: without it, a
//! bone on its way between a key before the part and one inside it would be posed otherwise before the part too.
//!
//! What cannot be kept is counted before anything is made ([`seen`]), and the step says the same numbers:
//!
//! - a key of the part whose place in the new length lies between two frames goes to the nearer one (`rounded`);
//! - of several keys of one bone that land on one frame, one stays (`merged`). At an end of the part it is the
//!   end's own key; elsewhere the later one;
//! - a bone its moved keys would not pose as before gets its keys anew over the whole clip, as every step on a clip
//!   does ([`super::super::clip_fit`]): `anew`, and `off` where the game still poses it otherwise on a whole frame.
//!
//! A step that merges keys, or leaves a bone posed otherwise, is made only when asked to go ahead (`lossy`). A clip
//! without a signature holds a bone's keys two frames apart or more: a part of it is made two frames long or
//! longer, which is refused otherwise and cannot be asked for.

use std::cell::RefCell;

use serde::Serialize;

use super::*;

/// What retiming a part of a clip does, counted before it is made.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SpanSeen {
    /// The clip's last frame afterwards, and the frame the part ends on afterwards.
    pub last_frame: u32,
    pub end: u32,
    pub bones: usize,
    /// The keys, rotations and positions of every bone together: before the part, in it (its ends too), after it.
    pub keys_before: usize,
    pub keys_inside: usize,
    pub keys_after: usize,
    /// Bones with a key on the part's first frame, and on its last.
    pub keyed_at_first: usize,
    pub keyed_at_last: usize,
    /// Keys set at the part's ends, holding the pose a bone had there.
    pub ends_set: usize,
    pub rounded: usize,
    pub merged: usize,
    pub merged_bones: usize,
    /// Bones whose keys are made anew over the whole clip, and bones the game then still poses otherwise somewhere.
    pub anew: usize,
    pub off: usize,
    /// What the step says once made: how the bones' keys came out.
    pub notes: Vec<String>,
    /// Why the step is made only when asked to go ahead; `None`: nothing a key held is lost.
    pub lossy: Option<String>,
}

#[derive(Debug, Clone, Copy)]
struct Plan {
    first: i32,
    last: i32,
    /// The frame the part ends on afterwards, and how far what comes after it moves.
    end: i32,
    by: f64,
}

impl Plan {
    /// Where the frame `k` of the old clip is afterwards, and whether that is the nearer of two frames.
    fn place(&self, k: i32) -> (i32, bool) {
        if k <= self.first {
            return (k, false);
        }
        if k >= self.last {
            return (k - self.last + self.end, false);
        }
        let exact = f64::from(self.first) + f64::from(k - self.first) * self.by;
        let near = exact.round();
        let frame = (near as i32).clamp(self.first, self.end);
        (frame, (exact - near).abs() > 1e-9)
    }

    /// Where the frame `frame` of the new clip is in the old one.
    fn back(&self, frame: u32) -> f32 {
        let f = frame as i32;
        if f <= self.first {
            return f as f32;
        }
        if f >= self.end {
            return (f - self.end + self.last) as f32;
        }
        (f64::from(self.first) + f64::from(f - self.first) / self.by) as f32
    }
}

fn plan(old: &Animation, first: u32, last: u32, frames: u32) -> Result<(Plan, u32)> {
    if first >= last || last > old.last_frame {
        return Err(refuse(format!(
            "A part of a clip runs between two frames that are in it, the first before the last: this clip runs \
             from 0 to {}. Nothing was changed.",
            old.last_frame
        )));
    }
    let length = last - first;
    if frames == 0 {
        return Err(refuse(
            "A part is made 1 frame or more from its first frame to its last: on one frame it would be no motion. \
             Trim it away instead. Nothing was changed.",
        ));
    }
    if frames == length {
        return Err(refuse(format!(
            "Frames {first} to {last} are {length} frames apart already: nothing was changed."
        )));
    }
    if old.key_offset != 1 && frames < 2 {
        return Err(refuse(
            "A clip without a signature holds a bone's keys two frames apart or more, and each end of the part holds \
             a key: the part is made 2 frames or more from its first frame to its last. Nothing was changed.",
        ));
    }
    let new_last = u64::from(old.last_frame - length) + u64::from(frames);
    if new_last > u64::from(MOST_LAST_FRAME) {
        return Err(refuse(format!(
            "A clip's last frame is {MOST_LAST_FRAME} at most: nothing was changed."
        )));
    }
    let new_last = new_last as u32;
    too_short(old, new_last)?;
    let plan = Plan {
        first: first as i32,
        last: last as i32,
        end: (first + frames) as i32,
        by: f64::from(frames) / f64::from(length),
    };
    Ok((plan, new_last))
}

/// What was counted while one clip's keys were moved.
#[derive(Debug, Default)]
struct Count {
    before: usize,
    inside: usize,
    after: usize,
    at_first: usize,
    at_last: usize,
    ends_set: usize,
    rounded: usize,
    merged: usize,
    merged_bones: usize,
}

/// One kind of a bone's keys moved to where the plan has them. `ends`: the pose the bone had at the part's first and
/// last frame, where it has keys of this kind. Answers the keys and whether any was merged.
fn moved<K: Copy>(
    keys: &[K],
    p: &Plan,
    frame_of: impl Fn(&K) -> i32,
    at: impl Fn(&K, i32) -> K,
    ends: [Option<K>; 2],
    count: &mut Count,
) -> (Vec<K>, bool) {
    // (frame afterwards, the key is an end's own, the key).
    let mut placed: Vec<(i32, bool, K)> = Vec::with_capacity(keys.len() + 2);
    for k in keys {
        let was = frame_of(k);
        let (frame, rounded) = p.place(was);
        match was {
            f if f < p.first => count.before += 1,
            f if f > p.last => count.after += 1,
            _ => count.inside += 1,
        }
        count.rounded += usize::from(rounded);
        placed.push((frame, was == p.first || was == p.last, at(k, frame)));
    }
    for (end, pose) in [p.first, p.end].into_iter().zip(ends) {
        let own = placed.iter().any(|(frame, own, _)| *own && *frame == end);
        if let (false, Some(pose)) = (own, pose) {
            placed.push((end, true, pose));
            count.ends_set += 1;
        }
    }
    // Of the keys on one frame an end's own stays, else the later one.
    placed.sort_by_key(|(frame, _, _)| *frame);
    let mut out: Vec<(i32, bool, K)> = Vec::with_capacity(placed.len());
    let mut merged = 0;
    for key in placed {
        match out.last_mut() {
            Some(last) if last.0 == key.0 => {
                merged += 1;
                if key.1 || !last.1 {
                    *last = key;
                }
            }
            _ => out.push(key),
        }
    }
    count.merged += merged;
    (out.into_iter().map(|(_, _, k)| k).collect(), merged > 0)
}

fn spanned(old: &Animation, first: u32, last: u32, frames: u32) -> Result<(Animation, SpanSeen)> {
    let (p, new_last) = plan(old, first, last, frames)?;
    let offset = old.key_offset;
    let count = RefCell::new(Count::default());
    let back = move |frame: u32| p.back(frame);
    let (clip, tally) = rebuilt(old, new_last, &back, |was| {
        let mut count = count.borrow_mut();
        let keyed = |at: i32| {
            was.rotations.iter().any(|k| k.frame == at)
                || was.translations.iter().any(|k| k.frame == at)
        };
        count.at_first += usize::from(keyed(p.first));
        count.at_last += usize::from(keyed(p.last));
        let turn_at = |at: i32, frame: i32| {
            rotation_at(was, old.last_frame, offset, at as f32).map(|rotation| RotationKey {
                frame,
                rotation: unit(rotation),
            })
        };
        let place_at = |at: i32, frame: i32| {
            translation_at(was, offset, at as f32).map(|value| TranslationKey { frame, value })
        };
        let (rotations, a) = moved(
            &was.rotations,
            &p,
            |k| k.frame,
            |k, frame| RotationKey { frame, ..*k },
            [turn_at(p.first, p.first), turn_at(p.last, p.end)],
            &mut count,
        );
        let (translations, b) = moved(
            &was.translations,
            &p,
            |k| k.frame,
            |k, frame| TranslationKey { frame, ..*k },
            [place_at(p.first, p.first), place_at(p.last, p.end)],
            &mut count,
        );
        count.merged_bones += usize::from(a || b);
        (rotations, translations)
    })?;
    let count = count.into_inner();
    let mut lossy = Vec::new();
    if count.merged > 0 {
        lossy.push(format!(
            "{} of {} of {} bones land on a frame another key of the bone lands on, and one key a frame stays",
            some(count.merged, "key", "keys"),
            count.merged_bones,
            tally.bones
        ));
    }
    if tally.off > 0 {
        lossy.push(format!(
            "the game would not pose {} of {} bones as before on every whole frame (one of them on {} frames)",
            tally.off, tally.bones, tally.most_off
        ));
    }
    let seen = SpanSeen {
        last_frame: new_last,
        end: p.end as u32,
        bones: tally.bones,
        keys_before: count.before,
        keys_inside: count.inside,
        keys_after: count.after,
        keyed_at_first: count.at_first,
        keyed_at_last: count.at_last,
        ends_set: count.ends_set,
        rounded: count.rounded,
        merged: count.merged,
        merged_bones: count.merged_bones,
        anew: tally.anew,
        off: tally.off,
        notes: tally.notes(),
        lossy: (!lossy.is_empty()).then(|| lossy.join("; ")),
    };
    Ok((clip, seen))
}

fn some(n: usize, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

/// What making the frames `first` to `last` of `old` `frames` frames apart would do. Refused for the reasons the
/// step itself is refused for; nothing is made.
pub fn seen(old: &Animation, first: u32, last: u32, frames: u32) -> Result<SpanSeen> {
    spanned(old, first, last, frames).map(|(_, seen)| seen)
}

pub(super) fn made(
    old: &Animation,
    first: u32,
    last: u32,
    frames: u32,
    lossy: bool,
) -> Result<Made> {
    let (clip, seen) = spanned(old, first, last, frames)?;
    if let (false, Some(why)) = (lossy, &seen.lossy) {
        return Err(refuse(format!(
            "Not made without being asked to go ahead: {why}. Nothing was changed."
        )));
    }
    let mut notes = vec![format!(
        "{} before the part and {} after it are as they were{}. {} in the part: {} went to the nearer of two \
         frames, {} merged into another on its frame. {} set at the part's ends.",
        some(seen.keys_before, "key", "keys"),
        some(seen.keys_after, "key", "keys"),
        if seen.anew > 0 {
            ", in the bones whose keys were not made anew"
        } else {
            ""
        },
        some(seen.keys_inside, "key", "keys"),
        seen.rounded,
        seen.merged,
        some(seen.ends_set, "key was", "keys were"),
    )];
    notes.extend(seen.notes);
    Ok(Made {
        words: format!(
            "Frames {first} to {last} made {} frames apart instead of {} (they end at frame {}): {} frames, {} s",
            frames,
            last - first,
            seen.end,
            seen.last_frame + 1,
            seconds(seen.last_frame)
        ),
        notes,
        clip,
    })
}

#[cfg(test)]
#[path = "clip_span_tests.rs"]
mod tests;
