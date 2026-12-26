//! A part of a clip retimed ([`super`]): each case is checked by posing every whole frame as the game does.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use super::super::tests::{keys_of, pos, rot, same_motion, sparse, track, written};
use super::*;

/// Where a frame of the clip afterwards is in the clip before, worked out here and not by the step.
fn back_of(first: u32, last: u32, frames: u32) -> impl Fn(u32) -> f32 {
    move |f: u32| {
        if f <= first {
            f as f32
        } else if f >= first + frames {
            (f - frames + (last - first)) as f32
        } else {
            first as f32 + (f - first) as f32 * (last - first) as f32 / frames as f32
        }
    }
}

fn span(first: u32, last: u32, frames: u32, lossy: bool) -> ClipOp {
    ClipOp::Span {
        first,
        last,
        frames,
        lossy,
    }
}

/// One bone of a signed clip, a key of both kinds on every frame, made up here.
fn dense_signed(last: u32) -> Animation {
    let rotations = (0..=last as i32)
        .map(|f| rot(f, (f % 3) as usize, f as f32 * 7.0))
        .collect();
    let translations = (0..=last as i32)
        .map(|f| pos(f, [f as f32, (f * f) as f32 * 0.1, -(f as f32)]))
        .collect();
    Animation {
        fps: 30.0,
        duration_seconds: last as f32 / 30.0,
        first_frame: 0,
        last_frame: last,
        key_offset: 1,
        tracks: vec![track(0, rotations, translations)],
    }
}

#[test]
fn a_part_made_twice_as_long_keeps_every_key_and_the_rest_of_the_clip_is_as_it_was() {
    let old = sparse(1);
    // Frames 10 to 20, ten apart, made twenty apart: the clip is ten frames longer.
    let made = apply(&old, &span(10, 20, 20, false)).unwrap();
    assert_eq!(made.clip.last_frame, 40);
    assert_eq!(
        made.words,
        "Frames 10 to 20 made 20 frames apart instead of 10 (they end at frame 30): 41 frames, 1.33 s"
    );
    same_motion(&old, &made.clip, back_of(10, 20, 20));
    same_motion(&old, &written(&made.clip), back_of(10, 20, 20));
    // The root: its keys at 0, 10, 20, 30 are at 0, 10, 30, 40 with the turns they had, to the bit.
    let (was, now) = (&old.tracks[0], &made.clip.tracks[0]);
    let frames: Vec<i32> = now.rotations.iter().map(|k| k.frame).collect();
    assert_eq!(frames, [0, 10, 30, 40]);
    for (a, b) in was.rotations.iter().zip(&now.rotations) {
        assert_eq!(a.rotation.map(f32::to_bits), b.rotation.map(f32::to_bits));
    }
    // Its position keys at 0, 12, 30: the one in the part at 14, and an end key at 10 and at 30 holding the place it
    // had there, so the frames before the part are posed as before.
    let frames: Vec<i32> = now.translations.iter().map(|k| k.frame).collect();
    assert_eq!(frames, [0, 10, 14, 30, 40]);
    assert_eq!(now.translations[2].value, was.translations[1].value);
    assert_eq!(now.translations[4].value, was.translations[2].value);
    // The bone with no key has none.
    assert_eq!(
        keys_of(&Animation {
            tracks: vec![made.clip.tracks[2].clone()],
            ..made.clip.clone()
        }),
        0
    );

    // What was counted before it was made is what it did.
    let seen = span::seen(&old, 10, 20, 20).unwrap();
    assert_eq!((seen.last_frame, seen.end, seen.bones), (40, 30, 3));
    // Before frame 10: root 1 + 1, second bone 2 + 1. In the part: root 2 + 1, second bone 1. After: root 1 + 1,
    // second bone 1 + 1.
    assert_eq!(
        (seen.keys_before, seen.keys_inside, seen.keys_after),
        (5, 4, 4)
    );
    assert_eq!((seen.keyed_at_first, seen.keyed_at_last), (1, 1));
    assert_eq!((seen.rounded, seen.merged, seen.merged_bones), (0, 0, 0));
    assert_eq!((seen.anew, seen.off, seen.lossy.as_deref()), (0, 0, None));
    // Root: position ends at 10 and 20. Second bone: rotation ends at 10 and 20, position ends at 10 and 20.
    assert_eq!(seen.ends_set, 6);
    assert!(made.notes[0].contains("6 keys were set at the part's ends"));
}

#[test]
fn a_length_that_is_no_multiple_puts_keys_on_the_nearer_frame_and_the_motion_is_still_the_same() {
    let old = dense_signed(12);
    // Frames 3 to 9, six apart, made nine apart: a key every one and a half frames.
    let seen = span::seen(&old, 3, 9, 9).unwrap();
    assert_eq!((seen.last_frame, seen.end), (15, 12));
    assert_eq!(
        (seen.keys_before, seen.keys_inside, seen.keys_after),
        (6, 14, 6)
    );
    // Of the five keys of each kind strictly in the part, those at 4, 6 and 8 fall between two frames.
    assert_eq!((seen.rounded, seen.merged), (6, 0));
    assert_eq!((seen.anew, seen.off), (1, 0));
    assert_eq!(seen.lossy, None);
    let made = apply(&old, &span(3, 9, 9, false)).unwrap();
    same_motion(&old, &made.clip, back_of(3, 9, 9));
    same_motion(&old, &written(&made.clip), back_of(3, 9, 9));
    assert!(
        made.notes
            .iter()
            .any(|n| n.contains("a key on every frame")),
        "{:?}",
        made.notes
    );
    // The same step on the same clip gives the same clip.
    assert_eq!(apply(&old, &span(3, 9, 9, false)).unwrap(), made);
}

#[test]
fn a_part_made_shorter_merges_keys_only_when_asked_to_go_ahead() {
    let old = dense_signed(12);
    // Frames 2 to 10, eight apart, made two apart: nine keys of each kind onto three frames.
    let seen = span::seen(&old, 2, 10, 2).unwrap();
    assert_eq!((seen.last_frame, seen.end), (6, 4));
    assert_eq!((seen.merged, seen.merged_bones), (12, 1));
    let why = seen.lossy.clone().unwrap();
    assert!(
        why.starts_with("12 keys of 1 of 1 bones land on a frame"),
        "{why}"
    );
    let refused = apply(&old, &span(2, 10, 2, false)).unwrap_err().to_string();
    assert!(
        refused.starts_with("Not made without being asked to go ahead: 12 keys")
            && refused.ends_with("Nothing was changed."),
        "{refused}"
    );
    let made = apply(&old, &span(2, 10, 2, true)).unwrap();
    assert_eq!(made.clip.last_frame, 6);
    // Every whole frame shows the motion at its place in the old clip, the ends of the part exactly.
    same_motion(&old, &made.clip, back_of(2, 10, 2));
    let (was, now) = (&old.tracks[0], &made.clip.tracks[0]);
    let at = |t: &Track, frame: i32| {
        t.translations
            .iter()
            .find(|k| k.frame == frame)
            .unwrap()
            .value
    };
    assert_eq!(at(now, 2), at(was, 2));
    assert_eq!(at(now, 4), at(was, 10));
    assert_eq!(at(now, 6), at(was, 12));
    assert!(made.notes[0].contains("12 merged into another on its frame"));
}

#[test]
fn a_clip_without_a_signature_keeps_its_keys_two_frames_apart() {
    let old = sparse(2);
    // One frame apart: each end holds a key, and they would be neighbours. Not something to go ahead with.
    for lossy in [false, true] {
        let said = apply(&old, &span(10, 20, 1, lossy))
            .unwrap_err()
            .to_string();
        assert!(said.contains("two frames apart or more"), "{said}");
    }
    assert!(span::seen(&old, 10, 20, 1).is_err());
    // Even ends and twice the length: every key is two frames from the next, none is made anew.
    let seen = span::seen(&old, 10, 20, 20).unwrap();
    assert_eq!((seen.anew, seen.off, seen.merged), (0, 0, 0));
    let made = apply(&old, &span(10, 20, 20, false)).unwrap();
    same_motion(&old, &made.clip, back_of(10, 20, 20));
    for t in &made.clip.tracks {
        assert!(spaced(t.rotations.iter().map(|k| k.frame)));
        assert!(spaced(t.translations.iter().map(|k| k.frame)));
    }
    // An end on an odd frame beside a key: the bone's keys cannot stay, and where the game then poses it otherwise
    // the step waits to be asked.
    let seen = span::seen(&old, 11, 20, 18).unwrap();
    assert!(seen.anew > 0, "{seen:?}");
    let made = apply(&old, &span(11, 20, 18, true)).unwrap();
    for t in &made.clip.tracks {
        assert!(spaced(t.rotations.iter().map(|k| k.frame)));
        assert!(spaced(t.translations.iter().map(|k| k.frame)));
    }
    assert_eq!(
        apply(&old, &span(11, 20, 18, false)).is_err(),
        seen.lossy.is_some()
    );
}

#[test]
fn what_is_no_part_or_no_change_is_refused_in_words_and_the_step_is_written_down() {
    let old = sparse(1);
    let said = |op: ClipOp| apply(&old, &op).unwrap_err().to_string();
    assert!(said(span(20, 10, 5, false)).contains("the first before the last"));
    assert!(said(span(10, 10, 5, false)).contains("the first before the last"));
    assert!(said(span(10, 31, 5, false)).contains("runs from 0 to 30"));
    assert!(said(span(10, 20, 10, false)).contains("10 frames apart already"));
    assert!(said(span(10, 20, 0, false)).contains("1 frame or more"));
    assert!(said(span(0, 30, MOST_LAST_FRAME + 1, false)).contains("at most"));
    // The whole clip is a part too: the same motion over another length.
    let whole = apply(&old, &span(0, 30, 60, false)).unwrap();
    same_motion(&old, &whole.clip, |f| f as f32 / 2.0);

    let op = span(3, 9, 4, true);
    let kept = serde_json::to_string(&op).unwrap();
    assert_eq!(
        kept,
        r#"{"op":"span","first":3,"last":9,"frames":4,"lossy":true}"#
    );
    assert_eq!(serde_json::from_str::<ClipOp>(&kept).unwrap(), op);
    // Written without the word, it does not go ahead.
    let plain: ClipOp =
        serde_json::from_str(r#"{"op":"span","first":3,"last":9,"frames":4}"#).unwrap();
    assert_eq!(plain, span(3, 9, 4, false));
    let seen = serde_json::to_value(span::seen(&old, 10, 20, 20).unwrap()).unwrap();
    assert_eq!(seen["lastFrame"], 40);
    assert_eq!(seen["keysInside"], 4);
    assert!(seen["lossy"].is_null());
}
