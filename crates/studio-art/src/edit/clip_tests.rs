//! Steps on clips made here ([`super`]): each is checked by posing every whole frame as the game does.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use super::*;
use crate::legacy::{ani, ani_write};
use crate::model::anim::sample_frame;
use crate::model::math::{IDENTITY, multiply, rotation_quaternion};

pub(super) fn about(axis: usize, degrees: f32) -> [f32; 4] {
    let mut d = [0.0; 3];
    d[axis] = degrees;
    turn(d)
}

pub(super) fn rot(frame: i32, axis: usize, degrees: f32) -> RotationKey {
    RotationKey {
        frame,
        rotation: about(axis, degrees),
    }
}

pub(super) fn pos(frame: i32, value: [f32; 3]) -> TranslationKey {
    TranslationKey { frame, value }
}

pub(super) fn track(
    joint: usize,
    rotations: Vec<RotationKey>,
    translations: Vec<TranslationKey>,
) -> Track {
    Track {
        joint,
        parent: joint.checked_sub(1),
        bind: IDENTITY,
        local_bind: IDENTITY,
        rotations,
        translations,
    }
}

/// Three bones over 30 frames: a root with a few keys of both kinds, a bone whose keys start before frame 0 and
/// end before the clip does, and a bone with no key at all.
pub(super) fn sparse(key_offset: u32) -> Animation {
    Animation {
        fps: 30.0,
        duration_seconds: 1.0,
        first_frame: -1,
        last_frame: 30,
        key_offset,
        tracks: vec![
            track(
                0,
                vec![
                    rot(0, 1, 0.0),
                    rot(10, 1, 40.0),
                    rot(20, 0, 70.0),
                    rot(30, 2, 15.0),
                ],
                vec![
                    pos(0, [0.0, 0.0, 0.0]),
                    pos(12, [1.0, 2.0, 3.0]),
                    pos(30, [4.0, 0.0, -2.0]),
                ],
            ),
            track(
                1,
                vec![
                    rot(-1, 0, 5.0),
                    rot(7, 2, 80.0),
                    rot(19, 1, -30.0),
                    rot(26, 0, 100.0),
                ],
                vec![pos(-1, [0.5, 0.0, 0.0]), pos(26, [0.5, 3.0, 0.0])],
            ),
            track(2, Vec::new(), Vec::new()),
        ],
    }
}

/// One bone with a key of both kinds on every frame.
pub(super) fn dense(last: u32) -> Animation {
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
        key_offset: 2,
        tracks: vec![track(0, rotations, translations)],
    }
}

fn close(a: &[f32], b: &[f32]) -> bool {
    a.iter().zip(b).all(|(x, y)| (x - y).abs() <= 2e-3)
}

/// The whole frames of `new`, each with a bone, that are not posed as `old` poses them at `back(frame)`.
pub(super) fn off(
    old: &Animation,
    new: &Animation,
    back: impl Fn(u32) -> f32,
) -> Vec<(u32, usize)> {
    let mut out = Vec::new();
    for frame in 0..=new.last_frame {
        let (a, b) = (
            sample_frame(new, frame as f32),
            sample_frame(old, back(frame)),
        );
        for (bone, (x, y)) in a.joints.iter().zip(&b.joints).enumerate() {
            if !close(&x.local, &y.local) {
                out.push((frame, bone));
            }
        }
    }
    out
}

/// Every whole frame of `new` poses each bone as `old` poses it at `back(frame)`.
pub(super) fn same_motion(old: &Animation, new: &Animation, back: impl Fn(u32) -> f32) {
    let off = off(old, new, back);
    assert!(
        off.is_empty(),
        "(frame, bone) posed otherwise: {:?}",
        &off[..off.len().min(6)]
    );
}

pub(super) fn keys_of(clip: &Animation) -> usize {
    (clip.tracks.iter())
        .map(|t| t.rotations.len() + t.translations.len())
        .sum()
}

pub(super) fn written(clip: &Animation) -> Animation {
    ani::read(&ani_write::write(clip).unwrap()).unwrap()
}

#[test]
fn one_turn_then_another_is_the_first_matrix_times_the_second() {
    let (a, b) = (about(0, 35.0), about(2, -80.0));
    let both = rotation_quaternion(then(a, b));
    assert!(close(
        &both,
        &multiply(&rotation_quaternion(a), &rotation_quaternion(b))
    ));
    // X, then Y, then Z.
    let all = rotation_quaternion(turn([10.0, 20.0, 30.0]));
    let by_hand = multiply(
        &multiply(
            &rotation_quaternion(about(0, 10.0)),
            &rotation_quaternion(about(1, 20.0)),
        ),
        &rotation_quaternion(about(2, 30.0)),
    );
    assert!(close(&all, &by_hand));
}

/// One bone of a clip without a signature as the game's own hold them: a key of both kinds on every second frame.
fn second(last: u32) -> Animation {
    let frames = || (0..=last as i32).step_by(2);
    Animation {
        fps: 30.0,
        duration_seconds: last as f32 / 30.0,
        first_frame: 0,
        last_frame: last,
        key_offset: 2,
        tracks: vec![track(
            0,
            frames()
                .map(|f| rot(f, (f % 3) as usize, f as f32 * 7.0))
                .collect(),
            frames()
                .map(|f| pos(f, [f as f32, (f * f) as f32 * 0.1, -(f as f32)]))
                .collect(),
        )],
    }
}

fn frames_of(clip: &Animation, bone: usize) -> (Vec<i32>, Vec<i32>) {
    let t = &clip.tracks[bone];
    (
        t.rotations.iter().map(|k| k.frame).collect(),
        t.translations.iter().map(|k| k.frame).collect(),
    )
}

/// What every clip made here holds: no key after its end (one before its start is kept, as the game's own clips
/// have them), keys in order, and two frames apart or more without a signature.
fn well_made(clip: &Animation) {
    for bone in 0..clip.tracks.len() {
        let (turns, places) = frames_of(clip, bone);
        for frames in [turns, places] {
            assert!(
                frames.iter().all(|&f| f <= clip.last_frame as i32),
                "{frames:?}"
            );
            let least = if clip.key_offset == 1 { 1 } else { 2 };
            assert!(
                frames.windows(2).all(|w| w[1] - w[0] >= least),
                "{frames:?}"
            );
        }
    }
    let read = written(clip);
    assert_eq!(read.last_frame, clip.last_frame);
    same_motion(clip, &read, |f| f as f32);
}

#[test]
fn a_trimmed_signed_clip_poses_every_frame_it_kept_as_before() {
    let old = sparse(1);
    for (first, last) in [(0, 22), (4, 30), (8, 15), (11, 12), (25, 29)] {
        let made = apply(&old, &ClipOp::Trim { first, last }).unwrap();
        assert_eq!(made.clip.last_frame, last - first);
        assert!((made.clip.duration_seconds - (last - first) as f32 / 30.0).abs() < 1e-6);
        assert_eq!(made.clip.key_offset, 1);
        same_motion(&old, &made.clip, |f| (f + first) as f32);
        assert!(
            made.notes.iter().all(|n| !n.contains("not posed")),
            "{:?}",
            made.notes
        );
        assert!(
            made.clip.tracks[2].rotations.is_empty(),
            "a bone without keys has none still"
        );
        well_made(&made.clip);
    }
    // Bone 1's last rotation key is before the clip's end, so the game times its last two by the end: trimmed
    // from the front, its own keys alone would pose it otherwise, and it is written frame by frame.
    let made = apply(&old, &ClipOp::Trim { first: 4, last: 30 }).unwrap();
    assert_eq!(made.words, "Trimmed to frames 4 to 30: 27 frames, 0.87 s");
    assert!(
        made.notes[0].contains("of 3 bones are written with a key on every frame"),
        "{:?}",
        made.notes
    );
    assert_eq!(
        made.notes[1],
        "The game poses every bone as before on every whole frame."
    );
    assert_eq!(made.clip.tracks[1].rotations.len(), 27);
    // A clip that has a key on every frame keeps its own.
    let old = Animation {
        key_offset: 1,
        ..dense(24)
    };
    let made = apply(&old, &ClipOp::Trim { first: 5, last: 17 }).unwrap();
    assert!(made.notes.is_empty(), "{:?}", made.notes);
    assert_eq!(made.clip.tracks[0].rotations.len(), 13);
    assert_eq!(
        made.clip.tracks[0].rotations[3].rotation,
        old.tracks[0].rotations[8].rotation
    );
    same_motion(&old, &made.clip, |f| (f + 5) as f32);
}

#[test]
fn a_clip_without_a_signature_cut_on_its_keys_keeps_them_and_is_posed_as_before() {
    let old = second(30);
    let made = apply(&old, &ClipOp::Trim { first: 6, last: 20 }).unwrap();
    assert!(made.notes.is_empty(), "{:?}", made.notes);
    assert_eq!(
        frames_of(&made.clip, 0).0,
        (0..=14).step_by(2).collect::<Vec<_>>()
    );
    assert_eq!(
        made.clip.tracks[0].rotations[2].rotation,
        old.tracks[0].rotations[5].rotation
    );
    same_motion(&old, &made.clip, |f| (f + 6) as f32);
    well_made(&made.clip);
}

#[test]
fn a_clip_without_a_signature_cut_between_its_keys_is_keyed_anew_on_every_second_frame_and_says_so()
{
    // Cut from an odd frame, the keys kept would sit beside the one at the new start.
    let old = second(30);
    let made = apply(&old, &ClipOp::Trim { first: 5, last: 20 }).unwrap();
    // 16 frames, an even number: the last key is three frames after the one before it.
    assert_eq!(frames_of(&made.clip, 0).0, vec![0, 2, 4, 6, 8, 10, 12, 15]);
    assert_eq!(frames_of(&made.clip, 0).1, vec![0, 2, 4, 6, 8, 10, 12, 15]);
    assert!(
        made.notes[0].starts_with("1 of 1 bones had their keys set anew on every second frame"),
        "{:?}",
        made.notes
    );
    // Where a key is, the bone is posed as before; between two keys it may not be, and that is counted.
    let missed = off(&old, &made.clip, |f| (f + 5) as f32);
    assert!(!missed.is_empty());
    assert!(
        missed
            .iter()
            .all(|&(frame, _)| frame % 2 == 1 || frame == 14),
        "{missed:?}"
    );
    let count = format!("one of them on {} of the clip's 16 frames", missed.len());
    assert!(
        made.notes[1].starts_with("On a frame between two keys") && made.notes[1].contains(&count),
        "{:?}",
        made.notes
    );
    well_made(&made.clip);
    // The same holds for the clip of scattered keys, whatever the cut.
    let old = sparse(2);
    for (first, last) in [(0, 22), (4, 30), (8, 15), (11, 13), (25, 29)] {
        let made = apply(&old, &ClipOp::Trim { first, last }).unwrap();
        let missed = off(&old, &made.clip, |f| (f + first) as f32);
        let said = made
            .notes
            .iter()
            .any(|n| n.contains("are not posed there as they were before"));
        assert_eq!(
            said,
            !missed.is_empty(),
            "{first} to {last}: {:?}",
            made.notes
        );
        assert!(made.clip.tracks[2].rotations.is_empty());
        well_made(&made.clip);
    }
    // Three frames is the shortest there is.
    let refused = apply(
        &old,
        &ClipOp::Trim {
            first: 11,
            last: 12,
        },
    )
    .unwrap_err()
    .to_string();
    assert!(refused.contains("three frames long or longer"), "{refused}");
    assert!(apply(&old, &ClipOp::Retime { last: 1 }).is_err());
}

#[test]
fn a_retimed_clip_is_the_same_motion_over_another_length() {
    // A signed clip poses every whole frame as before at any length.
    let old = sparse(1);
    for last in [60, 45, 15, 7, 1] {
        let made = apply(&old, &ClipOp::Retime { last }).unwrap();
        assert_eq!(made.clip.last_frame, last);
        let by = last as f32 / 30.0;
        same_motion(&old, &made.clip, |f| f as f32 / by);
        well_made(&made.clip);
    }
    // A signed clip with a key on every frame: twice as long its keys fall on every second frame and are kept;
    // at a length where they fall between frames it is written frame by frame, and it is said.
    let old = Animation {
        key_offset: 1,
        ..dense(12)
    };
    let twice = apply(&old, &ClipOp::Retime { last: 24 }).unwrap();
    assert!(twice.notes.is_empty(), "{:?}", twice.notes);
    assert_eq!(twice.clip.tracks[0].rotations.len(), 13);
    assert_eq!(twice.words, "Retimed from 13 to 25 frames (0.4 s to 0.8 s)");
    let odd = apply(&old, &ClipOp::Retime { last: 17 }).unwrap();
    assert_eq!(odd.clip.tracks[0].rotations.len(), 18);
    assert!(
        odd.notes[0].starts_with("1 of 1 bones are written with a key on every frame"),
        "{:?}",
        odd.notes
    );

    // Without a signature: where the keys land on whole frames two apart or more they are kept, and the motion
    // is the same on every frame.
    let old = second(30);
    for (last, gap) in [(60, 4), (45, 3)] {
        let made = apply(&old, &ClipOp::Retime { last }).unwrap();
        assert!(made.notes.is_empty(), "{last}: {:?}", made.notes);
        assert_eq!(keys_of(&made.clip), keys_of(&old));
        assert!(
            frames_of(&made.clip, 0)
                .0
                .windows(2)
                .all(|w| w[1] - w[0] == gap)
        );
        let by = last as f32 / 30.0;
        same_motion(&old, &made.clip, |f| f as f32 / by);
        well_made(&made.clip);
    }
    // Shorter, they would land on neighbouring frames: keyed anew on every second frame, and what is posed
    // otherwise between the keys is counted.
    for last in [20, 15, 7, 2] {
        let made = apply(&old, &ClipOp::Retime { last }).unwrap();
        assert!(
            made.notes[0].contains("set anew on every second frame"),
            "{last}: {:?}",
            made.notes
        );
        let by = last as f32 / 30.0;
        let missed = off(&old, &made.clip, |f| f as f32 / by);
        let said = made
            .notes
            .iter()
            .any(|n| n.contains("are not posed there as they were before"));
        assert_eq!(said, !missed.is_empty(), "{last}: {:?}", made.notes);
        // On its keys it is posed as before.
        let keyed = frames_of(&made.clip, 0).0;
        assert!(
            missed
                .iter()
                .all(|&(frame, _)| !keyed.contains(&(frame as i32))),
            "{last}: {missed:?} {keyed:?}"
        );
        well_made(&made.clip);
    }
}

#[test]
fn a_key_turns_and_moves_one_bone_at_one_frame() {
    let old = sparse(2);
    let op = ClipOp::Key {
        bone: 1,
        frame: 12,
        turned: [0.0, 90.0, 0.0],
        moved: [0.0, 0.0, 2.0],
    };
    let made = apply(&old, &op).unwrap();
    let (was, now) = (&old.tracks[1], &made.clip.tracks[1]);
    let before = rotation_at(was, 30, 2, 12.0).unwrap();
    let after = rotation_at(now, 30, 2, 12.0).unwrap();
    assert!(same_turn(after, then(before, about(1, 90.0))));
    let place = translation_at(was, 2, 12.0).unwrap();
    let placed = translation_at(now, 2, 12.0).unwrap();
    assert!(same_place(placed, [place[0], place[1], place[2] + 2.0]));
    assert!(now.rotations.iter().any(|k| k.frame == 12));
    assert!(now.translations.iter().any(|k| k.frame == 12));
    assert_eq!(now.rotations.len(), was.rotations.len() + 1);
    // The other bones are as they were, and so is this one outside the keys beside the new one.
    assert_eq!(made.clip.tracks[0], old.tracks[0]);
    assert_eq!(made.clip.tracks[2], old.tracks[2]);
    for frame in [0.0, 3.0, 7.0] {
        assert!(same_turn(
            rotation_at(now, 30, 2, frame).unwrap(),
            rotation_at(was, 30, 2, frame).unwrap()
        ));
    }
    assert_eq!(
        made.words,
        "Bone 1 at frame 12 turned 0, 90, 0 degrees about X, Y, Z and moved by 0, 0, 2"
    );
    assert!(made.notes[0].starts_with("Its frames "), "{:?}", made.notes);
    same_motion(&made.clip, &written(&made.clip), |f| f as f32);

    // On a frame that has a key, that key is changed and none is added.
    let on = ClipOp::Key {
        bone: 0,
        frame: 10,
        turned: [15.0, 0.0, 0.0],
        moved: [0.0; 3],
    };
    let made = apply(&old, &on).unwrap();
    assert_eq!(made.clip.tracks[0].rotations.len(), 4);
    assert_eq!(made.clip.tracks[0].translations, old.tracks[0].translations);
    // A bone without a position key gets its first one from where its start pose has it.
    let first = ClipOp::Key {
        bone: 2,
        frame: 3,
        turned: [0.0; 3],
        moved: [1.0, 0.0, 0.0],
    };
    let made = apply(&old, &first).unwrap();
    assert_eq!(
        made.clip.tracks[2].translations,
        vec![pos(3, [1.0, 0.0, 0.0])]
    );
}

#[test]
fn what_cannot_be_made_is_refused_in_words() {
    let old = sparse(2);
    let key = |bone, frame, turned, moved| ClipOp::Key {
        bone,
        frame,
        turned,
        moved,
    };
    for (op, says) in [
        (
            ClipOp::Trim { first: 5, last: 5 },
            "the first before the last",
        ),
        (ClipOp::Trim { first: 5, last: 31 }, "runs from 0 to 30"),
        (
            ClipOp::Trim { first: 0, last: 30 },
            "own first and last frame",
        ),
        (ClipOp::Retime { last: 0 }, "to 1 or more"),
        (
            ClipOp::Retime { last: 1_000_001 },
            "last frame is 1000000 at most",
        ),
        (
            ClipOp::Retime { last: 30 },
            "another last frame than its own",
        ),
        (
            key(3, 0, [1.0, 0.0, 0.0], [0.0; 3]),
            "Bone 3 is not in this clip",
        ),
        (
            key(0, 31, [1.0, 0.0, 0.0], [0.0; 3]),
            "past the clip's last frame",
        ),
        (key(0, 3, [0.0; 3], [0.0; 3]), "Neither a turn nor a move"),
        (key(0, 3, [f32::NAN, 0.0, 0.0], [0.0; 3]), "are numbers"),
        (key(2, 3, [1.0, 0.0, 0.0], [0.0; 3]), "has no rotation key"),
    ] {
        let refused = apply(&old, &op).unwrap_err().to_string();
        assert!(refused.contains(says), "{refused}");
        assert!(refused.contains("othing was changed"), "{refused}");
    }
    // Without a signature a bone's keys are two frames apart or more: beside one, the key is refused and the
    // frame that has the key is named. A signed clip takes a key on any frame.
    let beside = apply(&old, &key(0, 29, [0.0, 30.0, 0.0], [0.0; 3]))
        .unwrap_err()
        .to_string();
    assert!(
        beside.contains("has a key on frame 30, right beside frame 29"),
        "{beside}"
    );
    assert!(
        beside.contains("Set the key on frame 30 instead"),
        "{beside}"
    );
    let beside = apply(&old, &key(0, 13, [0.0; 3], [1.0, 0.0, 0.0]))
        .unwrap_err()
        .to_string();
    assert!(
        beside.contains("has a key on frame 12, right beside frame 13"),
        "{beside}"
    );
    // Its rotation keys are not beside frame 13: a turn alone is taken there.
    assert!(apply(&old, &key(0, 13, [0.0, 30.0, 0.0], [0.0; 3])).is_ok());
    let made = apply(&sparse(1), &key(0, 29, [0.0, 30.0, 0.0], [0.0; 3])).unwrap();
    assert_eq!(made.notes, vec!["Its frames 21 to 29 changed.".to_owned()]);
    let one = Animation {
        last_frame: 0,
        ..sparse(2)
    };
    assert!(apply(&one, &ClipOp::Retime { last: 9 }).is_err());
    // A move that leaves the bone at no place that is a number is not written as a key.
    let mut far = sparse(2);
    far.tracks[0].translations[1].value = [f32::MAX, 0.0, 0.0];
    let nowhere = apply(&far, &key(0, 12, [0.0; 3], [f32::MAX, 0.0, 0.0]))
        .unwrap_err()
        .to_string();
    assert!(
        nowhere.contains("has no place the game draws") && nowhere.contains("othing was changed"),
        "{nowhere}"
    );
    // A turn of a tenth of a degree is a turn: it is not taken for the pose the bone had.
    let slight = apply(&old, &key(0, 10, [0.0, 0.1, 0.0], [0.0; 3])).unwrap();
    assert!(
        !slight.notes.iter().any(|n| n.contains("No whole frame")),
        "{:?}",
        slight.notes
    );
    assert!(!same_turn(about(1, 40.0), about(1, 40.1)));
    assert!(same_turn(about(1, 40.0), about(1, 40.0).map(|v| -v)));
    // Key frames at the ends of what a file can say are compared without overflow.
    assert!(spaced([i32::MIN, i32::MAX].into_iter()));
    assert!(!spaced([i32::MAX - 1, i32::MAX].into_iter()));
}

#[test]
fn a_step_is_written_down_and_made_again_the_same() {
    let ops = [
        ClipOp::Trim { first: 2, last: 28 },
        ClipOp::Retime { last: 40 },
        ClipOp::Key {
            bone: 0,
            frame: 9,
            turned: [0.0, 0.0, 45.0],
            moved: [0.5, 0.0, 0.0],
        },
    ];
    let json = serde_json::to_string(&ops[0]).unwrap();
    assert_eq!(json, r#"{"op":"trim","first":2,"last":28}"#);
    let run = |ops: &[ClipOp]| {
        ops.iter()
            .fold(sparse(1), |clip, op| apply(&clip, op).unwrap().clip)
    };
    let again: Vec<ClipOp> = ops
        .iter()
        .map(|op| serde_json::from_str(&serde_json::to_string(op).unwrap()).unwrap())
        .collect();
    assert_eq!(run(&ops), run(&again));
}

#[test]
fn a_pose_found_between_two_near_keys_is_written_as_the_reader_reads_it() {
    // Two rotations this near are joined by a straight line, not an arc: the pose between them is a little short
    // of length 1, and the reader makes every key it reads length 1.
    for offset in [1, 2] {
        let old = Animation {
            fps: 30.0,
            duration_seconds: 1.0,
            first_frame: 0,
            last_frame: 30,
            key_offset: offset,
            tracks: vec![track(0, vec![rot(0, 1, 0.0), rot(30, 1, 0.4)], Vec::new())],
        };
        let between = rotation_at(&old.tracks[0], 30, offset, 15.0).unwrap();
        let size = between.iter().map(|v| v * v).sum::<f32>().sqrt();
        assert!(size < 1.0 - 1e-6, "{size}");
        for op in [
            ClipOp::Trim {
                first: 15,
                last: 25,
            },
            ClipOp::Retime { last: 7 },
        ] {
            let made = apply(&old, &op).unwrap();
            for key in &made.clip.tracks[0].rotations {
                let size = key.rotation.iter().map(|v| v * v).sum::<f32>().sqrt();
                assert!((size - 1.0).abs() < 1e-6, "{size}");
            }
            same_motion(&made.clip, &written(&made.clip), |f| f as f32);
        }
    }
}
