//! Tests of [`super::reshape`] on a made item mesh with no symmetry: three corners at different places, each with
//! its own normal and UV, and one vertex frame.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use super::*;
use crate::legacy::mesh;

const NAME: &[u8] = b"bow\0";
/// Position, normal, UV: no two alike, none symmetric.
const VERTICES: [[f32; 8]; 3] = [
    [1.0, 2.0, 3.0, 1.0, 0.0, 0.0, 0.25, 0.75],
    [-4.0, 0.5, 6.0, 0.0, 1.0, 0.0, 0.1, 0.2],
    [0.0, -7.0, 0.125, 0.0, 0.0, 1.0, 0.9, 0.4],
];
const FRAME: [[f32; 6]; 3] = [
    [1.5, 2.0, 3.0, 1.0, 0.0, 0.0],
    [-4.0, 1.5, 6.0, 0.0, 1.0, 0.0],
    [0.0, -7.0, 1.125, 0.0, 0.0, 1.0],
];
const FIRST: usize = 4 + NAME.len() + 4;
const TRIANGLES: usize = FIRST + 3 * 32;
const FRAMES: usize = TRIANGLES + 4 + 6 + 4 + 4 + 4;

fn item() -> Vec<u8> {
    let mut out = Vec::new();
    let floats = |out: &mut Vec<u8>, v: &[f32]| v.iter().for_each(|f| out.extend(f.to_le_bytes()));
    out.extend((NAME.len() as u32).to_le_bytes());
    out.extend(NAME);
    out.extend(3u32.to_le_bytes());
    VERTICES.iter().for_each(|v| floats(&mut out, v));
    out.extend(1u32.to_le_bytes());
    [0u16, 1, 2]
        .iter()
        .for_each(|i| out.extend(i.to_le_bytes()));
    out.extend(30i32.to_le_bytes());
    out.extend(1u32.to_le_bytes());
    out.extend(0i32.to_le_bytes());
    FRAME.iter().for_each(|v| floats(&mut out, v));
    assert_eq!(out.len(), FRAMES + 3 * 24);
    out
}

fn floats(bytes: &[u8], at: usize, n: usize) -> Vec<f32> {
    (0..n)
        .map(|i| f32::from_le_bytes(bytes[at + 4 * i..at + 4 * i + 4].try_into().unwrap()))
        .collect()
}

fn near(a: &[f32], b: &[f32], most: f32) {
    assert_eq!(a.len(), b.len());
    for (x, y) in a.iter().zip(b) {
        assert!((x - y).abs() <= most, "{a:?} is not {b:?} within {most}");
    }
}

/// Asserts that `b` differs from `a` in the floats that start at `starts`, in each of them, and nowhere else.
fn only(a: &[u8], b: &[u8], starts: &[usize]) {
    assert_eq!(a.len(), b.len());
    for i in (0..a.len()).filter(|&i| a[i] != b[i]) {
        assert!(
            starts.iter().any(|&s| (s..s + 4).contains(&i)),
            "byte {i} changed"
        );
    }
    for &s in starts {
        assert_ne!(a[s..s + 4], b[s..s + 4], "the float at {s} did not change");
    }
}

#[test]
fn an_edit_of_nothing_gives_the_same_bytes() {
    let file = item();
    let made = reshape(&file, &Reshape::default()).unwrap();
    assert_eq!(made.bytes, file);
    assert!(made.notes.is_empty(), "{:?}", made.notes);
}

#[test]
fn a_move_writes_only_the_axes_it_names_of_the_vertices_and_their_frames() {
    let file = item();
    let edit = Reshape {
        moved: [0.0, 2.5, 0.0],
        ..Reshape::default()
    };
    let made = reshape(&file, &edit).unwrap();
    // Only the y of each of the three positions and of the three frame positions.
    let y = |start: usize, stride: usize| (0..3).map(move |v| start + v * stride + 4);
    let expected: Vec<usize> = y(FIRST, 32).chain(y(FRAMES, 24)).collect();
    only(&file, &made.bytes, &expected);
    assert_eq!(floats(&made.bytes, FIRST, 3), vec![1.0, 4.5, 3.0]);
    assert_eq!(floats(&made.bytes, FRAMES + 24, 3), vec![-4.0, 4.0, 6.0]);
    assert_eq!(
        made.notes,
        vec!["3 vertices moved, and its one vertex frame with them.".to_owned()]
    );
    // The client's reader gives the moved mesh, with the same triangles and UVs.
    let (was, now) = (
        mesh::item(&file).unwrap().0,
        mesh::item(&made.bytes).unwrap().0,
    );
    assert_eq!(now.meshes[0].indices, was.meshes[0].indices);
    assert_eq!(now.meshes[0].uvs, was.meshes[0].uvs);
    assert_eq!(now.meshes[0].normals, was.meshes[0].normals);
}

#[test]
fn a_quarter_turn_about_z_puts_x_on_y_and_turns_the_normals_and_the_frames_with_it() {
    let file = item();
    let edit = Reshape {
        turned: [0.0, 0.0, 90.0],
        ..Reshape::default()
    };
    let made = reshape(&file, &edit).unwrap();
    // (x, y, z) becomes (-y, x, z).
    near(
        &floats(&made.bytes, FIRST, 6),
        &[-2.0, 1.0, 3.0, 0.0, 1.0, 0.0],
        1e-6,
    );
    near(
        &floats(&made.bytes, FIRST + 32, 6),
        &[-0.5, -4.0, 6.0, -1.0, 0.0, 0.0],
        1e-6,
    );
    near(
        &floats(&made.bytes, FRAMES, 6),
        &[-2.0, 1.5, 3.0, 0.0, 1.0, 0.0],
        1e-6,
    );
    // Name, UVs, triangles, the span and the frame's key: not a byte.
    let kept =
        |from: usize, to: usize| assert_eq!(made.bytes[from..to], file[from..to], "{from}..{to}");
    kept(0, FIRST);
    (0..3).for_each(|v| kept(FIRST + v * 32 + 24, FIRST + v * 32 + 32));
    kept(TRIANGLES, FRAMES);
    assert_eq!(
        made.notes,
        vec!["3 vertices turned, and its one vertex frame with them.".to_owned()]
    );
}

#[test]
fn turns_go_about_x_then_y_then_z_and_the_move_comes_last() {
    let file = item();
    // About X a quarter: (x, y, z) -> (x, -z, y). Then about Y a quarter: (x, y, z) -> (z, y, -x).
    let edit = Reshape {
        turned: [90.0, 90.0, 0.0],
        moved: [10.0, 0.0, 0.0],
        ..Reshape::default()
    };
    let made = reshape(&file, &edit).unwrap();
    near(
        &floats(&made.bytes, FIRST, 3),
        &[2.0 + 10.0, -3.0, -1.0],
        1e-5,
    );
}

#[test]
fn a_turn_and_the_turn_back_give_the_mesh_again_within_a_millionth() {
    let file = item();
    let there = reshape(
        &file,
        &Reshape {
            turned: [0.0, 0.0, 37.0],
            moved: [1.0, -2.0, 3.0],
            ..Reshape::default()
        },
    )
    .unwrap();
    let moved_back = reshape(
        &there.bytes,
        &Reshape {
            moved: [-1.0, 2.0, -3.0],
            ..Reshape::default()
        },
    )
    .unwrap();
    let back = reshape(
        &moved_back.bytes,
        &Reshape {
            turned: [0.0, 0.0, -37.0],
            ..Reshape::default()
        },
    )
    .unwrap();
    for v in 0..3 {
        near(
            &floats(&back.bytes, FIRST + v * 32, 6),
            &VERTICES[v][..6],
            2e-6,
        );
        near(&floats(&back.bytes, FRAMES + v * 24, 6), &FRAME[v], 2e-6);
        // A normal stays of length 1.
        let n = floats(&there.bytes, FIRST + v * 32 + 12, 3);
        assert!((n.iter().map(|c| c * c).sum::<f32>() - 1.0).abs() < 1e-6);
    }
}

#[test]
fn uvs_flip_then_scale_then_move_and_nothing_else_is_written() {
    let file = item();
    let edit = Reshape {
        flip_v: true,
        uv_scaled: [2.0, 1.0],
        uv_moved: [0.5, 0.0],
        ..Reshape::default()
    };
    let made = reshape(&file, &edit).unwrap();
    assert_eq!(
        floats(&made.bytes, FIRST + 24, 2),
        vec![0.25 * 2.0 + 0.5, 1.0 - 0.75]
    );
    assert_eq!(
        floats(&made.bytes, FIRST + 32 + 24, 2),
        vec![0.1 * 2.0 + 0.5, 1.0 - 0.2]
    );
    let uvs: Vec<usize> = (0..3)
        .flat_map(|v| [FIRST + v * 32 + 24, FIRST + v * 32 + 28])
        .collect();
    only(&file, &made.bytes, &uvs);
    assert_eq!(
        made.notes,
        vec!["The UVs of 3 vertices changed.".to_owned()]
    );
    // Flipped twice is the file again, to the byte.
    let v_only = Reshape {
        flip_v: true,
        ..Reshape::default()
    };
    let twice = reshape(&reshape(&file, &v_only).unwrap().bytes, &v_only).unwrap();
    assert_eq!(floats(&twice.bytes, FIRST + 28, 1), vec![0.75]);
    // One axis alone leaves the other's bytes.
    let u = reshape(
        &file,
        &Reshape {
            uv_moved: [0.25, 0.0],
            ..Reshape::default()
        },
    )
    .unwrap();
    only(
        &file,
        &u.bytes,
        &(0..3).map(|v| FIRST + v * 32 + 24).collect::<Vec<_>>(),
    );
}

#[test]
fn what_cannot_be_made_is_refused_and_a_value_that_is_no_number_is_left() {
    let file = item();
    let said = |edit: Reshape| reshape(&file, &edit).unwrap_err().to_string();
    assert!(
        said(Reshape {
            moved: [f32::NAN, 0.0, 0.0],
            ..Reshape::default()
        })
        .contains("must be a number")
    );
    assert!(
        said(Reshape {
            turned: [f32::INFINITY, 0.0, 0.0],
            ..Reshape::default()
        })
        .contains("must be a number")
    );
    assert!(
        said(Reshape {
            uv_scaled: [0.0, 1.0],
            ..Reshape::default()
        })
        .contains("UV scale of 0")
    );
    // A position already at the largest number, moved on: too large for the file.
    let mut far = file.clone();
    far[FIRST..FIRST + 4].copy_from_slice(&f32::MAX.to_le_bytes());
    let over = reshape(
        &far,
        &Reshape {
            moved: [f32::MAX, 0.0, 0.0],
            ..Reshape::default()
        },
    );
    assert!(
        over.unwrap_err()
            .to_string()
            .contains("too large for the file")
    );
    // A cut file is refused where the client's reader refuses it (one cut after its triangles is a mesh with no frames).
    let moved = Reshape {
        moved: [1.0, 0.0, 0.0],
        ..Reshape::default()
    };
    let mut refused = 0;
    for n in 0..file.len() {
        let cut = &file[..n];
        assert_eq!(reshape(cut, &moved).is_ok(), mesh::item(cut).is_ok(), "{n}");
        refused += usize::from(mesh::item(cut).is_err());
    }
    assert!(
        refused >= file.len() - 8,
        "{refused} of {} cuts refused",
        file.len()
    );
    // A stored NaN stays the same bits, and its vertex with it; the others move.
    let mut odd = file.clone();
    let nan = f32::from_bits(0x7fc0_1234);
    odd[FIRST + 32..FIRST + 36].copy_from_slice(&nan.to_le_bytes());
    if let Ok(made) = reshape(
        &odd,
        &Reshape {
            moved: [1.0, 1.0, 1.0],
            ..Reshape::default()
        },
    ) {
        assert_eq!(
            made.bytes[FIRST + 32..FIRST + 64],
            odd[FIRST + 32..FIRST + 64]
        );
        assert_eq!(floats(&made.bytes, FIRST, 3), vec![2.0, 3.0, 4.0]);
        assert!(
            made.notes
                .iter()
                .any(|n| n.contains("no numbers and were left")),
            "{:?}",
            made.notes
        );
    }
}

#[test]
fn an_item_mesh_is_counted_in_the_files_own_order() {
    let counts = item_counts(&item()).unwrap();
    assert_eq!(
        counts,
        ItemCounts {
            vertices: 3,
            triangles: 1,
            frames: 1
        }
    );
    // An edit keeps every count: nothing is added, removed or reordered.
    let edit = Reshape {
        turned: [0.0, 90.0, 0.0],
        moved: [1.0, 0.0, 0.0],
        flip_v: true,
        ..Reshape::default()
    };
    assert_eq!(
        item_counts(&reshape(&item(), &edit).unwrap().bytes).unwrap(),
        counts
    );
    // A mesh with no frames after its triangles has none.
    assert_eq!(item_counts(&item()[..FRAMES - 12]).unwrap().frames, 0);
    assert!(item_counts(&item()[..FIRST + 10]).is_err());
}
