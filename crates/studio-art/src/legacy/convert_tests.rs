//! A character mesh in the other layout and a mesh scaled, on synthetic files built to the client's layouts.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use super::super::mesh;
use super::super::tests::W;
use super::*;

const IDENTITY: [f32; 16] = [
    1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0,
];
const CORNERS: [[f32; 3]; 3] = [[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 2.0, 0.0]];
/// Bytes after the triangles, which the client does not read.
const TAIL: &[u8] = b"after";

/// A one-triangle character mesh of two bones: `lead` its leading word, `weights` each vertex's stored weights (one for
/// 333, three for 444), every vertex on bones 1 and 0.
fn character(lead: i32, prefix: usize, weights: &[[f32; 3]; 3], three: bool) -> Vec<u8> {
    let mut w = W::default();
    w.i32(lead).raw(&vec![0xAB; prefix]);
    w.u32(2).f(&IDENTITY).f(&IDENTITY).u32(3);
    for (p, ws) in CORNERS.iter().zip(weights) {
        w.f(p).f(if three { ws } else { &ws[..1] });
        w.u32(0x0000_0001).f(&[0.0, 0.0, -1.0, 0.5, 1.0]);
    }
    w.u32(1).u16s(&[0, 1, 2]).raw(TAIL);
    w.0
}

fn cloth() -> Vec<u8> {
    cloak(444, &[&[0.5, 0.25, 0.25]; 3])
}

/// A one-triangle cloak cloth: `lead` its leading word, `weights` each vertex's stored weights.
fn cloak(lead: i32, weights: &[&[f32]; 3]) -> Vec<u8> {
    let mut w = W::default();
    w.i32(lead).u32(3);
    for (p, ws) in CORNERS.iter().zip(weights) {
        w.f(p).f(ws).u32(0).f(&[0.0, 1.0, 0.0, 0.0, 0.0]);
    }
    w.u32(1).u16s(&[0, 2, 1]);
    w.0
}

fn item() -> Vec<u8> {
    let mut w = W::default();
    w.u32(4).raw(b"bow\0").u32(3);
    for p in CORNERS {
        w.f(&p).f(&[0.0, 1.0, 0.0, 0.5, 0.5]);
    }
    w.u32(1).u16s(&[0, 1, 2]).i32(30).u32(1).i32(0);
    for p in CORNERS {
        w.f(&p).f(&[0.0, 1.0, 0.0]);
    }
    w.0
}

const ONE: [[f32; 3]; 3] = [[0.75, 0.0, 0.0], [1.0, 0.0, 0.0], [0.5, 0.0, 0.0]];

fn floats(bytes: &[u8], at: usize, n: usize) -> Vec<f32> {
    (0..n)
        .map(|i| f32::from_le_bytes(bytes[at + 4 * i..at + 4 * i + 4].try_into().unwrap()))
        .collect()
}

#[test]
fn scale_1_1_1_gives_the_same_bytes() {
    for (reader, file) in [
        (Reader::Character, character(333, 0, &ONE, false)),
        (Reader::Character, character(444, 0, &ONE, true)),
        (Reader::Character, character(4, 4, &ONE, false)),
        (Reader::Cloth, cloth()),
        (Reader::Item, item()),
    ] {
        let scaled = scale(reader, &file, [1.0, 1.0, 1.0]).unwrap();
        assert_eq!(scaled.bytes, file, "{reader:?}");
    }
}

#[test]
fn a_333_mesh_becomes_444_and_back_byte_for_byte() {
    // Leading with 0, as every 333 file of the four clients does.
    let file = character(0, 0, &ONE, false);
    let four = layout(Reader::Character, &file, 444).unwrap();
    assert!(four.changed.is_empty() && four.notes.is_empty(), "{four:?}");
    assert_eq!(four.bytes.len(), file.len() + 3 * 8);
    // The second weight as the client reads it, the third 0; the bytes after the triangles kept.
    let first = 4 + 4 + 128 + 4;
    assert_eq!(floats(&four.bytes, first + 12, 3), vec![0.75, 0.25, 0.0]);
    assert!(four.bytes.ends_with(TAIL));
    let read = mesh::character(&four.bytes).unwrap().0;
    assert_eq!(
        read.meshes[0].skin,
        mesh::character(&file).unwrap().0.meshes[0].skin
    );
    let back = layout(Reader::Character, &four.bytes, 333).unwrap();
    assert!(back.changed.is_empty());
    assert_eq!(back.bytes, file);
}

#[test]
fn a_weight_off_by_the_rounding_of_a_float_is_no_change() {
    // A .glb stores the larger weight first: 0.1 comes back as one minus (one minus 0.1), a step beside 0.1.
    let (w, off) = (0.1f32, 1.0f32 - (1.0 - 0.1f32));
    assert_ne!(w.to_bits(), off.to_bits());
    let weights = [
        [1.0 - w, w, 0.0],
        [0.75, 0.25, -0.0],
        [0.5, 0.5 + 1e-4, 0.0],
    ];
    let file = character(444, 0, &weights, true);
    let three = layout(Reader::Character, &file, 333).unwrap();
    assert_eq!(three.changed, vec![2]);
    let nan = [[0.5, f32::NAN, 0.0], [1.0, 0.0, 0.0], [1.0, 0.0, 0.0]];
    let three = layout(Reader::Character, &character(444, 0, &nan, true), 333);
    assert!(three.is_err() || three.unwrap().changed == [0]);
}

#[test]
fn a_444_mesh_becomes_333_naming_the_vertices_whose_weights_change() {
    // Vertex 0's weights are what 333 reads; vertex 1 has a third weight; vertex 2 a second that is not 1 - first.
    let weights = [[0.75, 0.25, 0.0], [0.5, 0.25, 0.25], [0.5, 0.4, 0.0]];
    let file = character(444, 0, &weights, true);
    let three = layout(Reader::Character, &file, 333).unwrap();
    assert_eq!(three.changed, vec![1, 2]);
    assert!(
        three.notes[0].starts_with("2 of 3 vertices change")
            && three.notes[0].ends_with("Vertices 1, 2.")
    );
    let again = layout(Reader::Character, &three.bytes, 444).unwrap();
    // Back in 444, only the changed vertices' second and third weights differ.
    let first = 4 + 4 + 128 + 4;
    let differ: Vec<usize> = (0..file.len())
        .filter(|&i| file[i] != again.bytes[i])
        .collect();
    assert!(!differ.is_empty());
    assert!(differ.iter().all(|&i| {
        [1, 2]
            .iter()
            .any(|v| (first + v * 48 + 16..first + v * 48 + 24).contains(&i))
    }));
}

#[test]
fn a_cloak_goes_to_the_other_layout_and_back() {
    let mut file = cloak(0, &[&[0.75], &[1.0], &[0.1]]);
    file.extend_from_slice(TAIL);
    let four = layout(Reader::Cloth, &file, 444).unwrap();
    assert!(four.changed.is_empty() && four.notes.is_empty(), "{four:?}");
    assert_eq!(floats(&four.bytes, 8 + 12, 3), vec![0.75, 0.25, 0.0]);
    assert_eq!(layout(Reader::Cloth, &four.bytes, 333).unwrap().bytes, file);
    // Vertices 1 and 2 have weights a 333 vertex does not store: they alone are named.
    let file = cloak(
        444,
        &[&[0.75, 0.25, 0.0], &[0.5, 0.25, 0.25], &[0.5, 0.4, 0.0]],
    );
    let three = layout(Reader::Cloth, &file, 333).unwrap();
    assert_eq!(three.bytes, cloak(0, &[&[0.75], &[0.5], &[0.5]]));
    assert_eq!(three.changed, vec![1, 2]);
    assert!(three.notes[0].starts_with("2 of 3 vertices change"));
    assert!(three.notes[1].contains("does not use a cloak's weights"));
}

#[test]
fn a_cloak_of_another_layout_a_cut_one_or_another_mesh_is_refused() {
    let said = |reader, bytes: &[u8], to| layout(reader, bytes, to).unwrap_err().to_string();
    // The client reads another version's vertices without weights; what it would draw of them is not settled.
    let other = cloak(500, &[&[]; 3]);
    assert!(said(Reader::Cloth, &other, 444).contains("layout 500: only 333 and 444"));
    assert!(said(Reader::Cloth, &cloth(), 444).contains("layout 444 already"));
    assert!(said(Reader::Item, &item(), 444).contains("Only a character mesh or a cloak"));
    let file = cloth();
    for n in 0..file.len() {
        assert!(layout(Reader::Cloth, &file[..n], 333).is_err(), "{n}");
    }
    let mut many = file;
    many[4..8].copy_from_slice(&i32::MAX.to_le_bytes());
    assert!(said(Reader::Cloth, &many, 333).contains("vertex count does not fit"));
}

#[test]
fn a_header_before_a_333_mesh_is_not_kept_in_444_and_the_words_say_so() {
    let file = character(6, 6, &ONE, false);
    let four = layout(Reader::Character, &file, 444).unwrap();
    assert!(
        four.notes[0].starts_with("The 6-byte header"),
        "{:?}",
        four.notes
    );
    assert_eq!(&four.bytes[..4], &444i32.to_le_bytes());
    let back = layout(Reader::Character, &four.bytes, 333).unwrap();
    assert_eq!(back.bytes[4..], file[10..]);
    // A file leading with 333 comes back leading with 0, as the clients' 333 files do; the rest is its bytes.
    let file = character(333, 0, &ONE, false);
    let four = layout(Reader::Character, &file, 444).unwrap();
    assert!(four.notes.is_empty());
    let back = layout(Reader::Character, &four.bytes, 333).unwrap();
    assert_eq!(
        (&back.bytes[..4], &back.bytes[4..]),
        (&[0u8; 4][..], &file[4..])
    );
}

#[test]
fn a_mesh_in_its_own_layout_or_one_the_client_refuses_is_refused() {
    let file = character(444, 0, &ONE, true);
    assert!(
        layout(Reader::Character, &file, 444)
            .unwrap_err()
            .to_string()
            .contains("layout 444 already")
    );
    assert!(layout(Reader::Character, &file, 555).is_err());
    let mut broken = file.clone();
    broken[0..4].copy_from_slice(&555i32.to_le_bytes());
    assert!(
        layout(Reader::Character, &broken, 333)
            .unwrap_err()
            .to_string()
            .contains("Unsupported 3DC vertex layout")
    );
}

#[test]
fn a_444_vertex_whose_second_bone_becomes_read_in_333_is_refused_by_the_clients_words() {
    // Weights 1, 0, 0 with bone bytes 1 and 9: in 444 the second slot's weight is 0, so bone 9 is never read. In 333
    // the second weight is 1 - 1 = 0 as well; a first weight of 0.5 would make it read, and bone 9 is not there.
    let mut file = character(444, 0, &[[0.5, 0.0, 0.0]; 3], true);
    let first = 4 + 4 + 128 + 4;
    file[first + 24..first + 28].copy_from_slice(&0x0000_0901u32.to_le_bytes());
    let made = layout(Reader::Character, &file, 333)
        .unwrap_err()
        .to_string();
    assert!(
        made.contains("would not be read by the client (Invalid character vertex bone index)"),
        "{made}"
    );
}

#[test]
fn scaling_moves_every_position_and_turns_normals_for_uneven_factors() {
    let file = character(333, 0, &ONE, false);
    let scaled = scale(Reader::Character, &file, [2.0, 3.0, 4.0]).unwrap();
    let first = 4 + 4 + 128 + 4;
    assert_eq!(floats(&scaled.bytes, first + 40, 3), vec![2.0, 0.0, 0.0]);
    assert_eq!(floats(&scaled.bytes, first + 80, 3), vec![0.0, 6.0, 0.0]);
    // A normal along z stays along z, of length 1.
    assert_eq!(floats(&scaled.bytes, first + 20, 3), vec![0.0, 0.0, -1.0]);
    assert!(scaled.notes[0].starts_with("The bones are not scaled"));
    // An item's frames move with it.
    let item = scale(Reader::Item, &item(), [2.0, 2.0, 2.0]).unwrap();
    let frame = item.bytes.len() - 3 * 24;
    assert_eq!(
        floats(&item.bytes, frame + 24, 6),
        vec![2.0, 0.0, 0.0, 0.0, 1.0, 0.0]
    );
    let cloth = scale(Reader::Cloth, &cloth(), [1.0, 0.5, 1.0]).unwrap();
    assert_eq!(floats(&cloth.bytes, 8 + 2 * 48, 3), vec![0.0, 1.0, 0.0]);
}

#[test]
fn a_factor_of_nothing_a_mirror_or_another_kind_of_file_is_refused() {
    let file = character(333, 0, &ONE, false);
    for factors in [[0.0, 1.0, 1.0], [-1.0, 1.0, 1.0], [f32::NAN, 1.0, 1.0]] {
        assert!(
            scale(Reader::Character, &file, factors)
                .unwrap_err()
                .to_string()
                .contains("above 0")
        );
    }
    assert!(scale(Reader::Static, &file, [2.0; 3]).is_err());
}
