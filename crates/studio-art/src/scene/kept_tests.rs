//! Projects as an earlier studio wrote them, kept as files, and the numbers a step holds.
//!
//! `tests/fixtures/shmodel-v2` holds scene projects written by the layout 2 writer on 2026-12-23, before layout 3
//! and before the reader was changed (its `README.md` says how). They are never written again. Each test here reads
//! them with today's reader and holds it to what the layout 2 studio made of them: the same log, the same scene,
//! the same numbers given to objects, the same game file.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::path::PathBuf;

use studio_base::crypto::sha256;

use super::super::history::History;
use super::super::join::look;
use super::super::mesh::{Blobs, MeshStep};
use super::super::ops::{Axes, SceneOp};
use super::super::place::Place;
use super::super::prim::Prim;
use super::super::tests::{a_box, moved, scaled, turned};
use super::*;
use crate::edit::ops::{How, Op};

fn head(title: &str) -> Head {
    Head {
        title: title.into(),
        studio: "Data Studio, layout 2 writer (M7.2)".into(),
        at: 1_798_000_000_000,
        kept_of: None,
        named_from: None,
    }
}

fn edit(object: u32, op: Op) -> SceneOp {
    SceneOp::Mesh {
        object,
        step: MeshStep::Edit { op },
    }
}

/// Numbers with seventeen digits, small steps and large places: what a drag in the view sends.
pub(super) const HARD: [[f64; 4]; 3] = [
    [
        0.984_807_753_012_208,
        -0.173_648_177_666_930_33,
        1.000_000_000_000_000_2e-9,
        -1_234.567_890_123_456_7,
    ],
    [
        0.173_648_177_666_930_33,
        0.984_807_753_012_208,
        0.0,
        4.940_656_458_412_465e-5,
    ],
    [
        -3.330_669_073_875_469_6e-16,
        2.220_446_049_250_313e-16,
        1.000_000_000_000_000_2,
        0.300_000_000_000_000_04,
    ],
];

/// Three shapes placed with numbers that are hard to write down, a group, and one left out of the export.
pub(super) fn prims() -> History {
    let mut h = History::new();
    for op in [
        a_box([1.5, 0.25, 3.0]),
        SceneOp::AddPrimitive {
            prim: Prim::Cylinder {
                radius: 0.3,
                height: 1.7,
                sides: 12,
                ends: true,
            },
            name: Some("Grip".into()),
            parent: None,
        },
        SceneOp::AddPrimitive {
            prim: Prim::Sphere {
                radius: 0.45,
                around: 8,
                rings: 5,
            },
            name: None,
            parent: None,
        },
        moved(&[1], [0.1, -2.7, 1e-3]),
        turned(&[1], [33.3, -120.0, 0.1], Axes::Local),
        scaled(&[0], [0.7, 1.3, 1.000_000_1], Axes::World),
        SceneOp::Group {
            objects: vec![0, 1],
            name: "Sword".into(),
        },
        SceneOp::Place {
            object: 2,
            place: Place {
                moved: [-0.123_456_79, 4.2, 7e-5],
                turned: [0.0, 0.707_106_77, 0.0, 0.707_106_77],
                scaled: [1.0, 1.0, 1.0],
                pivot: [0.5, 0.0, -0.25],
            },
        },
        SceneOp::Export {
            objects: vec![2],
            exported: false,
        },
        moved(&[3], [1e-7, 16_777_215.0, -0.333_333_34]),
        moved(&[3], [0.0, -16_777_215.0, 0.0]),
    ] {
        h.step(op).unwrap();
    }
    h
}

/// Linked and independent copies, a mesh edited under both, an undo followed by another step (which, as layout 2
/// numbered things, gives the new object the number the undone one had), a collection, and a branch.
///
/// This is the log as the layout 2 studio wrote it, entry by entry. It is written out here and not made by today's
/// history, which would give the plane a number of its own and say so in the log.
pub(super) fn linked() -> Vec<Entry> {
    let (mut log, mut done) = (Vec::new(), 0usize);
    let step = |log: &mut Vec<Entry>, done: &mut usize, op: SceneOp| {
        log.push(Entry::Step {
            keep: *done,
            step: Step::Op { op },
        });
        *done += 1;
    };
    let go = |log: &mut Vec<Entry>, done: &mut usize, n: usize| {
        *done = n;
        log.push(Entry::Done(n));
    };
    step(&mut log, &mut done, a_box([1.0; 3]));
    step(&mut log, &mut done, a_box([2.0; 3]));
    go(&mut log, &mut done, 1);
    step(
        &mut log,
        &mut done,
        SceneOp::AddPrimitive {
            prim: Prim::Plane {
                size: [2.0, 2.0],
                squares: [2, 1],
            },
            name: Some("Flat".into()),
            parent: None,
        },
    );
    for op in [
        SceneOp::Duplicate {
            objects: vec![0],
            linked: true,
        },
        edit(
            0,
            Op::Transform {
                points: vec![0, 1, 2, 3],
                m: HARD,
                how: How::Turn,
            },
        ),
        SceneOp::Independent { objects: vec![2] },
        edit(
            2,
            Op::Extrude {
                faces: vec![0],
                by: [0.0, 0.4, 0.0],
            },
        ),
        SceneOp::CollectionAdd {
            name: "Blades".into(),
        },
        SceneOp::CollectionPut {
            collection: 0,
            objects: vec![0, 2],
            inside: true,
        },
        SceneOp::Hide {
            objects: vec![1],
            hidden: true,
        },
    ] {
        step(&mut log, &mut done, op);
    }
    go(&mut log, &mut done, 8);
    go(&mut log, &mut done, 7);
    go(&mut log, &mut done, 8);
    step(
        &mut log,
        &mut done,
        SceneOp::Rename {
            object: 2,
            name: "Tip".into(),
        },
    );
    step(
        &mut log,
        &mut done,
        SceneOp::Lock {
            objects: vec![0],
            locked: true,
        },
    );
    log
}

/// Checkpoints: made, one let go, one gone back to, steps undone past them.
pub(super) fn checkpoints() -> History {
    let mut h = History::new();
    h.step(a_box([1.0; 3])).unwrap();
    h.checkpoint("One box", 1_798_000_000_100).unwrap();
    h.step(moved(&[0], [1.0, 2.0, 3.0])).unwrap();
    h.step(a_box([0.5; 3])).unwrap();
    h.step(moved(&[1], [0.0, 0.0, 4.0])).unwrap();
    h.undo().unwrap();
    h.checkpoint("Two boxes", 1_798_000_000_200).unwrap();
    h.step(SceneOp::Remove { objects: vec![0] }).unwrap();
    h.checkpoint("Let go", 1_798_000_000_300).unwrap();
    h.drop_checkpoint(2).unwrap();
    h.restore(1).unwrap();
    h.step(a_box([0.25; 3])).unwrap();
    h.restore(0).unwrap();
    h.undo().unwrap();
    h
}

/// A mesh edited with numbers of every width a step holds.
pub(super) fn numbers() -> History {
    let mut h = History::new();
    h.step(a_box([1.0, 2.0, 3.0])).unwrap();
    for op in [
        Op::Transform {
            points: vec![0, 1, 2, 3, 4, 5, 6, 7],
            m: HARD,
            how: How::Turn,
        },
        Op::Uv {
            corners: vec![[0, 0], [0, 1], [1, 2]],
            m: [
                [
                    0.999_999_999_999_999_9,
                    1.000_000_000_000_000_2e-17,
                    0.062_5,
                ],
                [
                    -1.000_000_000_000_000_2e-17,
                    1.000_000_000_000_000_2,
                    -0.031_25,
                ],
            ],
        },
        Op::Cut {
            edges: vec![[0, 1]],
            at: 0.333_333_34,
        },
        Op::Extrude {
            faces: vec![1],
            by: [1.175_494_4e-30, -0.1, 3.402_823e30],
        },
    ] {
        h.step(edit(0, op)).unwrap();
    }
    h.step(edit(
        0,
        Op::Transform {
            points: vec![0, 1],
            m: [
                [1.0, 0.0, 0.0, 0.1],
                [0.0, 1.0, 0.0, 0.2],
                [0.0, 0.0, 1.0, -0.300_000_000_000_000_04],
            ],
            how: How::Move,
        },
    ))
    .unwrap();
    h
}

/// A fixture's name and the log the layout 2 studio had of it.
pub(super) type Made = (&'static str, fn() -> Vec<Entry>);

pub(super) const MADE: [Made; 4] = [
    ("scene-prims", || prims().log().to_vec()),
    ("scene-linked", linked),
    ("scene-checkpoints", || checkpoints().log().to_vec()),
    ("scene-numbers", || numbers().log().to_vec()),
];

fn folder() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/shmodel-v2")
}

fn new_file(name: &str, bytes: &[u8]) {
    use std::io::Write;
    let path = folder().join(name);
    let mut file = (std::fs::OpenOptions::new().write(true).create_new(true))
        .open(&path)
        .unwrap_or_else(|e| {
            panic!(
                "{}: {e} (a fixture is written once and never again)",
                path.display()
            )
        });
    file.write_all(bytes).unwrap();
}

/// Run once, by the writer the fixtures are named for: `cargo test -p studio-art -- --ignored fixtures_are_written`.
/// It refuses to write over a file that is there.
#[test]
#[ignore = "writes the fixtures; they are written once"]
fn the_layout_2_fixtures_are_written() {
    assert_eq!(VERSION, 2, "the fixtures are what the layout 2 writer made");
    std::fs::create_dir_all(folder()).unwrap();
    for (name, make) in MADE {
        let h = History::from_log(make(), Blobs::new()).unwrap();
        let bytes = whole(&head(name), &h).unwrap();
        new_file(&format!("{name}.shmodel"), &bytes);
        if let Some(out) = look(h.scene()).unwrap().bytes {
            new_file(&format!("{name}.out"), &out);
        }
    }
    // An end that is no whole record: a studio that stopped while it wrote a step.
    let mut h = prims();
    let whole_before = whole(&head("scene-torn"), &h).unwrap();
    h.step(moved(&[2], [9.0, 9.0, 9.0])).unwrap();
    let after = whole(&head("scene-torn"), &h).unwrap();
    let cut = whole_before.len() + (after.len() - whole_before.len()) / 2;
    new_file("scene-torn.shmodel", &after[..cut]);
    new_file(
        "scene-torn.out",
        &look(prims().scene()).unwrap().bytes.unwrap(),
    );
}

fn lcg(seed: &mut u64) -> u64 {
    *seed = (seed.wrapping_mul(6_364_136_223_846_793_005)).wrapping_add(1_442_695_040_888_963_407);
    *seed
}

/// Numbers of full width at many sizes, the same every run.
fn many(n: usize) -> Vec<f64> {
    let mut seed = 0x05EE_D0FA_5CEE;
    (0..n)
        .map(|k| {
            let unit = (lcg(&mut seed) >> 11) as f64 / (1u64 << 53) as f64;
            let size = 10f64.powi((k % 41) as i32 - 20);
            if k % 3 == 0 {
                -unit * size
            } else {
                unit * size
            }
        })
        .collect()
}

#[test]
fn every_number_of_a_step_reads_back_to_the_bit() {
    let all = many(24_000);
    let mut wrong = Vec::new();
    for rows in all.as_chunks::<12>().0 {
        let mut m = [[0f64; 4]; 3];
        rows.iter()
            .enumerate()
            .for_each(|(k, v)| m[k / 4][k % 4] = *v);
        let step = Step::Op {
            op: edit(
                0,
                Op::Transform {
                    points: vec![0],
                    m,
                    how: How::Move,
                },
            ),
        };
        let text = serde_json::to_vec(&step).unwrap();
        let back: Step = serde_json::from_slice(&text).unwrap();
        let Step::Op {
            op:
                SceneOp::Mesh {
                    step:
                        MeshStep::Edit {
                            op: Op::Transform { m: read, .. },
                        },
                    ..
                },
        } = back
        else {
            panic!("another step came back");
        };
        for (was, is) in m.iter().flatten().zip(read.iter().flatten()) {
            if was.to_bits() != is.to_bits() {
                wrong.push((*was, *is));
            }
        }
    }
    assert!(
        wrong.is_empty(),
        "{} of {} numbers came back as another number; the first: {:e} read as {:e}",
        wrong.len(),
        all.len(),
        wrong[0].0,
        wrong[0].1
    );
}

/// Every project file in the folder the variable names, read and made again: one line each of what it holds and
/// the SHA-256 of what it exports. For projects a real studio wrote, which are not in this repository; run before
/// and after a change of the reader and compare the lines.
#[test]
#[ignore = "reads the folder SHMODEL_REAL names"]
fn real_projects_read_and_export_as_they_did() {
    let Some(dir) = std::env::var_os("SHMODEL_REAL") else {
        panic!("SHMODEL_REAL names no folder");
    };
    let mut files: Vec<PathBuf> = (std::fs::read_dir(&dir).unwrap())
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|e| e == "shmodel"))
        .collect();
    files.sort();
    let hex = |b: &[u8]| crate::edit::project::hex(&sha256(b))[..16].to_owned();
    for path in files {
        let bytes = std::fs::read(&path).unwrap();
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        let line = match read(&bytes) {
            Err(e) => format!("REFUSED {e}"),
            Ok(r) => {
                let unread = r.unread.as_ref().map_or("whole".to_owned(), |u| {
                    format!("unread from record {} ({} bytes)", u.record, u.bytes)
                });
                let (entries, layout) = (r.log.len(), r.layout);
                match History::from_log(r.log, r.blobs) {
                    Err(e) => format!("layout {layout}, {entries} entries, {unread}; NOT MADE {e}"),
                    Ok(h) => {
                        let (words, done) = h.steps();
                        let scene = format!("{:?}", h.scene());
                        let out = match look(h.scene()) {
                            Ok(l) => match l.bytes {
                                Some(b) => format!("exports {} bytes {}", b.len(), hex(&b)),
                                None => format!("no export: {}", l.seen.stops.join(" | ")),
                            },
                            Err(e) => format!("no look: {e}"),
                        };
                        format!(
                            "layout {layout}, {entries} entries, {unread}; {done} of {} steps; scene {}; {out}",
                            words.len(),
                            hex(scene.as_bytes())
                        )
                    }
                }
            }
        };
        println!(
            "REAL {name} | {} bytes {} | {line}",
            bytes.len(),
            hex(&bytes)
        );
    }
}

const KEPT: [(&[u8], &[u8]); 4] = [
    (
        include_bytes!("../../tests/fixtures/shmodel-v2/scene-prims.shmodel"),
        include_bytes!("../../tests/fixtures/shmodel-v2/scene-prims.out"),
    ),
    (
        include_bytes!("../../tests/fixtures/shmodel-v2/scene-linked.shmodel"),
        include_bytes!("../../tests/fixtures/shmodel-v2/scene-linked.out"),
    ),
    (
        include_bytes!("../../tests/fixtures/shmodel-v2/scene-checkpoints.shmodel"),
        include_bytes!("../../tests/fixtures/shmodel-v2/scene-checkpoints.out"),
    ),
    (
        include_bytes!("../../tests/fixtures/shmodel-v2/scene-numbers.shmodel"),
        include_bytes!("../../tests/fixtures/shmodel-v2/scene-numbers.out"),
    ),
];
const TORN: (&[u8], &[u8]) = (
    include_bytes!("../../tests/fixtures/shmodel-v2/scene-torn.shmodel"),
    include_bytes!("../../tests/fixtures/shmodel-v2/scene-torn.out"),
);

fn listed(h: &History) -> Vec<(u32, String, u64, usize)> {
    h.checkpoints()
        .map(|(id, c)| (id, c.name.clone(), c.at, c.steps))
        .collect()
}

fn exported(h: &History) -> Vec<u8> {
    look(h.scene()).unwrap().bytes.unwrap().to_vec()
}

#[test]
fn a_layout_2_project_reads_as_the_history_its_studio_had_and_exports_the_same_file() {
    for ((name, make), (file, out)) in MADE.iter().zip(KEPT) {
        assert_eq!(file[8..12], 2u32.to_le_bytes(), "{name}");
        let read = read(file).unwrap();
        assert_eq!((read.layout, read.good), (2, file.len()), "{name}");
        assert!(read.unread.is_none(), "{name}");
        // Entry for entry and number for number, to the bit: an entry compares its numbers exactly.
        assert_eq!(read.log, make(), "{name}");
        let h = History::from_log(read.log.clone(), read.blobs.clone()).unwrap();
        assert_eq!(exported(&h), out, "{name}");
        // Made as far as it can be made, it is all of it, and nothing stopped.
        let through = History::from_log_through(read.log, read.blobs);
        assert!(through.stop.is_none(), "{name}");
        assert_eq!(through.history.scene(), h.scene(), "{name}");
        assert_eq!(through.history.steps(), h.steps(), "{name}");
        assert_eq!(listed(&through.history), listed(&h), "{name}");
    }
    // Where today's history numbers things as layout 2 did, it is the very history the fixture's studio had.
    for (at, was) in [(0, prims()), (2, checkpoints()), (3, numbers())] {
        let read = read(KEPT[at].0).unwrap();
        let h = History::from_log(read.log, read.blobs).unwrap();
        assert_eq!(h.scene(), was.scene());
        assert_eq!(h.steps(), was.steps());
        assert_eq!(listed(&h), listed(&was));
    }
}

#[test]
fn a_layout_2_project_keeps_the_numbers_its_studio_gave_also_where_one_was_given_twice() {
    let read = read(KEPT[1].0).unwrap();
    let h = History::from_log(read.log, read.blobs).unwrap();
    // The second box was undone and the plane made after it: layout 2 gave the plane the box's number, and the
    // steps after it name the plane by that number.
    let scene = h.scene();
    assert_eq!(scene.object(1).unwrap().name, "Flat");
    assert_eq!(scene.object(2).unwrap().name, "Tip");
    // Hiding it was undone and dropped by the step made after.
    assert!(!scene.object(1).unwrap().hidden && scene.object(0).unwrap().locked);
    assert_eq!(scene.order, [0, 1, 2]);
}

#[test]
fn a_layout_2_project_with_an_end_cut_off_reads_up_to_it() {
    let read = read(TORN.0).unwrap();
    let unread = read.unread.clone().unwrap();
    assert!(unread.cut && read.good < TORN.0.len());
    assert_eq!(unread.at as usize, read.good);
    assert_eq!(read.log, prims().log());
    let h = History::from_log(read.log, read.blobs).unwrap();
    assert_eq!(exported(&h), TORN.1);
}

#[test]
fn a_project_reopened_and_saved_over_and_over_is_the_same_log_and_the_same_game_file() {
    for ((name, _), (file, out)) in MADE.iter().zip(KEPT) {
        let opened = read(file).unwrap();
        let mut h = History::from_log(opened.log, opened.blobs).unwrap();
        let first = whole(&head(name), &h).unwrap();
        assert_eq!(first[8..12], VERSION.to_le_bytes(), "{name}");
        // What today's studio writes of a layout 2 project is its records as they were, under the new number.
        assert_eq!(first[12..], file[12..], "{name}");
        for round in 0..6 {
            let bytes = whole(&head(name), &h).unwrap();
            assert_eq!(bytes, first, "{name}, round {round}");
            let again = read(&bytes).unwrap();
            h = History::from_log(again.log, again.blobs).unwrap();
            assert_eq!(exported(&h), out, "{name}, round {round}");
            // Every state of the history is made again from the steps as read: back to the start and forward.
            let (_, done) = h.steps();
            h.go(0).unwrap();
            h.go(done).unwrap();
            assert_eq!(
                exported(&h),
                out,
                "{name}, round {round}, after undo and redo"
            );
            // What going back and forward added to the log is not carried into the next round.
            let again = read(&bytes).unwrap();
            h = History::from_log(again.log, again.blobs).unwrap();
        }
    }
}
