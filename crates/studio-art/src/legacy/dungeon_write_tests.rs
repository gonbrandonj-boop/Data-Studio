//! A small dungeon made here: written back byte for byte, and each builder edit made on it.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::collections::HashMap;

use super::*;

fn vertex(p: [f32; 3], n: [f32; 3]) -> Vertex {
    let mut v = [0u32; 11];
    (0..3).for_each(|k| (v[k], v[3 + k]) = (p[k].to_bits(), n[k].to_bits()));
    v[6] = 0xFFFF_FFFF;
    v
}

/// A one-triangle object on texture `texture`, lightmap 0, its corner at `at`.
fn object(texture: u32, at: [f32; 3]) -> Object {
    let [x, y, z] = at;
    Object {
        texture,
        meshes: vec![Mesh {
            lightmap: 0,
            vertices: vec![
                vertex([x, y, z], [1.0, 0.0, 0.0]),
                vertex([x + 2.0, y, z], [1.0, 0.0, 0.0]),
                vertex([x, y, z + 4.0], [1.0, 0.0, 0.0]),
            ],
            indices: vec![0, 1, 2],
        }],
        solid: None,
    }
}

fn name(text: &[u8]) -> Vec<u8> {
    let mut raw = vec![0u8; NAME];
    raw[..text.len()].copy_from_slice(text);
    // Bytes after the NUL, which the client never reads, come back too.
    raw[200] = 0x55;
    raw
}

fn leaf(objects: Vec<Object>) -> Node {
    Node {
        points: [[1.0; 3], [0.0; 3], [10.0; 3], [0.0; 3], [10.0; 3]],
        objects,
        collision: Some(Collision {
            positions: vec![[0.0; 3], [1.0, 0.0, 0.0], [0.0, 0.0, 1.0]],
            indices: vec![0, 1, 2],
        }),
        children: (0..8).map(|_| (0, None)).collect(),
    }
}

/// A root holding nothing, with one child (flag 2: any non-zero names one) of two objects.
fn sample() -> Doc {
    let mut root = leaf(Vec::new());
    root.points[3] = [99999.0; 3];
    root.points[4] = [-99999.0; 3];
    root.collision = None;
    root.children[3] = (
        2,
        Some(leaf(vec![
            object(0, [1.0, 0.0, 1.0]),
            object(1, [5.0, 0.0, 5.0]),
        ])),
    );
    Doc {
        bounds: [[0.0; 3], [10.0; 3]],
        names: vec![name(b"floor.dds"), name(b"wall.dds")],
        lightmaps: 1,
        root: (1, Some(root)),
    }
}

fn corner(doc: &Doc, node: usize, object: usize) -> [f32; 3] {
    let p = doc.pieces();
    p.iter()
        .find(|p| p.node == node && p.object == object)
        .unwrap()
        .min
}

#[test]
fn a_dungeon_is_written_back_byte_for_byte() {
    let bytes = sample().write().unwrap();
    let doc = Doc::parse(&bytes).unwrap();
    assert_eq!(doc, sample());
    assert_eq!(doc.write().unwrap(), bytes);
    assert_eq!(doc.texture_names(), ["floor.dds", "wall.dds"]);
    let pieces = doc.pieces();
    assert_eq!(pieces.len(), 2);
    assert_eq!(
        (pieces[1].node, pieces[1].object, pieces[1].lightmap),
        (1, 1, Some(0))
    );
}

#[test]
fn a_piece_moves_and_the_boxes_grow_to_hold_it() {
    let mut doc = sample();
    doc.move_piece(1, 0, [20.0, 0.0, 0.0]).unwrap();
    assert_eq!(corner(&doc, 1, 0), [21.0, 0.0, 1.0]);
    let child = doc.root.1.as_ref().unwrap().children[3].1.as_ref().unwrap();
    assert_eq!(child.points[4][0], 23.0);
    assert_eq!(doc.root.1.as_ref().unwrap().points[2][0], 23.0);
    assert_eq!(doc.bounds[1][0], 23.0);
    // The root's own box stays empty: nothing of its own moved.
    assert_eq!(doc.root.1.as_ref().unwrap().points[4], [-99999.0; 3]);
    Doc::parse(&doc.write().unwrap()).unwrap();
}

#[test]
fn a_piece_turns_a_quarter_about_the_middle_of_its_box() {
    let mut doc = sample();
    doc.turn_piece(1, 0, 1).unwrap();
    // A 2 by 4 triangle turned: 4 wide in x and 2 deep in z, about the same middle (2, 3).
    let p = &doc.pieces()[0];
    assert_eq!((p.min, p.max), ([0.0, 0.0, 2.0], [4.0, 0.0, 4.0]));
    let v = doc.root.1.as_ref().unwrap().children[3]
        .1
        .as_ref()
        .unwrap()
        .objects[0]
        .meshes[0]
        .vertices[0];
    assert_eq!([f32::from_bits(v[3]), f32::from_bits(v[5])], [0.0, 1.0]);
    doc.turn_piece(1, 0, -1).unwrap();
    assert_eq!(doc.pieces()[0].min, [1.0, 0.0, 1.0]);
    Doc::parse(&doc.write().unwrap()).unwrap();
}

#[test]
fn a_piece_is_deleted_and_its_node_keeps_its_collision() {
    let mut doc = sample();
    doc.delete_piece(1, 0).unwrap();
    let pieces = doc.pieces();
    assert_eq!(
        (pieces.len(), pieces[0].object, pieces[0].texture.as_str()),
        (1, 0, "wall.dds")
    );
    let child = doc.root.1.as_ref().unwrap().children[3].1.as_ref().unwrap();
    assert!(child.collision.is_some());
    Doc::parse(&doc.write().unwrap()).unwrap();
}

#[test]
fn a_piece_of_this_dungeon_is_placed_in_the_root_with_its_lightmap() {
    let mut doc = sample();
    let words = doc
        .place_piece(
            None,
            Source {
                node: 1,
                object: 1,
                mesh: Some(0),
            },
            [8.0, 2.0, 8.0],
            (0, false),
            &HashMap::new(),
        )
        .unwrap();
    assert_eq!(words, "Placed as node 0 object 0.");
    let p = &doc.pieces()[0];
    assert_eq!(
        (p.node, p.object, p.min, p.lightmap, p.texture.as_str()),
        (0, 0, [8.0, 2.0, 8.0], Some(0), "wall.dds")
    );
    // The root's own box now holds it.
    assert_eq!(doc.root.1.as_ref().unwrap().points[3], [8.0, 2.0, 8.0]);
    assert_eq!(doc.names.len(), 2);
    Doc::parse(&doc.write().unwrap()).unwrap();
}

#[test]
fn a_piece_of_another_dungeon_brings_its_texture_and_its_lightmap_and_can_be_solid() {
    let mut other = sample();
    other.names[1] = name(b"stairs.dds");
    let mut doc = sample();
    let src = Source {
        node: 1,
        object: 1,
        mesh: None,
    };
    // Its lightmap 0 is not brought: the piece has none.
    let words = doc
        .place_piece(
            Some(&other),
            src,
            [0.0, 0.0, 0.0],
            (2, true),
            &HashMap::new(),
        )
        .unwrap();
    assert!(
        words.contains("1 of its meshes without a lightmap"),
        "{words}"
    );
    assert_eq!(doc.texture_names(), ["floor.dds", "wall.dds", "stairs.dds"]);
    let p = &doc.pieces()[0];
    assert_eq!(
        (p.texture.as_str(), p.lightmap, p.min),
        ("stairs.dds", None, [0.0; 3])
    );
    let c = doc.root.1.as_ref().unwrap().collision.as_ref().unwrap();
    assert_eq!(
        (c.positions.len(), c.indices.as_slice()),
        (3, &[0, 1, 2][..])
    );
    // A texture of the same name is used, not added again.
    let floor = Source {
        node: 1,
        object: 0,
        mesh: None,
    };
    assert_eq!(other.piece_lightmaps(floor).unwrap(), [0]);
    let n = doc.add_lightmap().unwrap();
    assert_eq!((n, doc.lightmap_count()), (1, 2));
    let words = doc
        .place_piece(
            Some(&other),
            floor,
            [0.0; 3],
            (0, true),
            &HashMap::from([(0, n)]),
        )
        .unwrap();
    assert!(words.contains("with its lightmap brought"), "{words}");
    assert_eq!(doc.pieces()[1].lightmap, Some(1));
    assert_eq!(doc.texture_names().len(), 3);
    let c = doc.root.1.as_ref().unwrap().collision.as_ref().unwrap();
    assert_eq!(&c.indices[3..], &[3, 4, 5]);
    Doc::parse(&doc.write().unwrap()).unwrap();
}

#[test]
fn edits_that_cannot_be_written_are_refused_with_words() {
    let mut doc = sample();
    let words = |e: crate::error::FormatError| e.to_string();
    assert!(
        words(doc.move_piece(1, 0, [f32::NAN, 0.0, 0.0]).unwrap_err()).contains("numbers only")
    );
    assert!(words(doc.turn_piece(1, 5, 1).unwrap_err()).contains("no piece node 1 object 5"));
    assert!(words(doc.delete_piece(9, 0).unwrap_err()).contains("no piece node 9"));
    let src = Source {
        node: 1,
        object: 0,
        mesh: Some(3),
    };
    assert!(
        words(
            doc.place_piece(None, src, [0.0; 3], (0, false), &HashMap::new())
                .unwrap_err()
        )
        .contains("no mesh 3")
    );
    // A place the client's reader refuses (beyond 1,000,000) is never written.
    doc.move_piece(1, 0, [2_000_000.0, 0.0, 0.0]).unwrap();
    assert!(doc.write().is_err());
    let mut empty = sample();
    empty.root = (0, None);
    assert!(
        words(
            empty
                .place_piece(
                    Some(&sample()),
                    Source {
                        node: 1,
                        object: 0,
                        mesh: None
                    },
                    [0.0; 3],
                    (0, false),
                    &HashMap::new()
                )
                .unwrap_err()
        )
        .contains("no octree")
    );
    assert_eq!(empty.write().unwrap().len(), 24 + 4 + 2 * NAME + 8);
}

#[test]
fn the_lightmap_count_grows_to_the_most_the_client_reads() {
    let mut doc = sample();
    doc.lightmaps = -3;
    assert_eq!(doc.add_lightmap().unwrap(), 0);
    doc.lightmaps = 1024;
    assert!(doc.add_lightmap().is_err());
}

fn child(doc: &Doc) -> &Node {
    doc.root.1.as_ref().unwrap().children[3].1.as_ref().unwrap()
}

/// The collision's triangles, corner by corner.
fn hits(n: &Node) -> Vec<[[f32; 3]; 3]> {
    let c = n.collision.as_ref().unwrap();
    c.indices
        .chunks(3)
        .map(|t| [0, 1, 2].map(|k| c.positions[usize::from(t[k])]))
        .collect()
}

/// `sample` with the child's collision: one triangle in piece 0's box, one in piece 1's.
fn apart() -> Doc {
    let mut doc = sample();
    let n = doc.root.1.as_mut().unwrap().children[3].1.as_mut().unwrap();
    n.collision = Some(Collision {
        positions: vec![
            [1.0, 0.0, 1.0],
            [3.0, 0.0, 1.0],
            [1.0, 0.0, 5.0],
            [5.0, 0.0, 5.0],
            [7.0, 0.0, 5.0],
            [5.0, 0.0, 9.0],
        ],
        indices: vec![0, 1, 2, 3, 4, 5],
    });
    doc
}

#[test]
fn a_piece_whose_collision_is_its_own_takes_it_along() {
    let mut doc = apart();
    let words = doc.move_piece(1, 0, [0.0, 2.0, 0.0]).unwrap();
    assert!(words.contains("its collision was moved with it"), "{words}");
    assert_eq!(
        hits(child(&doc)),
        [
            [[1.0, 2.0, 1.0], [3.0, 2.0, 1.0], [1.0, 2.0, 5.0]],
            [[5.0, 0.0, 5.0], [7.0, 0.0, 5.0], [5.0, 0.0, 9.0]],
        ]
    );
    doc.turn_piece(1, 0, 1).unwrap();
    // The render triangle and its collision turn about the same middle (2, 3).
    assert_eq!(
        hits(child(&doc))[0],
        [[4.0, 2.0, 2.0], [4.0, 2.0, 4.0], [0.0, 2.0, 2.0]]
    );
    let words = doc.delete_piece(1, 0).unwrap();
    assert!(
        words.contains("its collision was taken out with it"),
        "{words}"
    );
    let c = child(&doc).collision.as_ref().unwrap();
    assert_eq!(
        (c.positions.len(), c.indices.as_slice()),
        (3, &[0, 1, 2][..])
    );
    assert_eq!(
        hits(child(&doc)),
        [[[5.0, 0.0, 5.0], [7.0, 0.0, 5.0], [5.0, 0.0, 9.0]]]
    );
    Doc::parse(&doc.write().unwrap()).unwrap();
}

#[test]
fn a_piece_without_collision_leaves_the_node_s_as_it_is() {
    let mut doc = sample();
    let before = child(&doc).collision.clone();
    let words = doc.move_piece(1, 1, [1.0, 0.0, 0.0]).unwrap();
    assert!(words.contains("no collision of its own"), "{words}");
    assert_eq!(child(&doc).collision, before);
}

#[test]
fn collision_shared_with_a_neighbour_rebuilds_only_the_piece_s_share() {
    let mut doc = apart();
    let n = doc.root.1.as_mut().unwrap().children[3].1.as_mut().unwrap();
    // A third triangle reaching from piece 0 into piece 1: neither piece's collision is told apart now.
    let c = n.collision.as_mut().unwrap();
    c.positions
        .extend([[9.0, 0.0, 9.0], [50.0, 0.0, 50.0], [60.0, 0.0, 50.0]]);
    c.indices.extend([1, 3, 6]);
    // A wall of no piece: it must never be lost.
    c.indices.extend([6, 7, 8]);
    // Piece 2, above piece 0, holds no collision triangle whole: it is not solid.
    n.objects.push(object(0, [1.0, 5.0, 1.0]));
    let words = doc.move_piece(1, 0, [0.0, 0.0, 10.0]).unwrap();
    assert!(
        words.contains("only its share of node 1's collision"),
        "{words}"
    );
    let solid: Vec<_> = child(&doc).objects.iter().map(|o| o.solid).collect();
    assert_eq!(solid, [Some(true), Some(true), Some(false)]);
    let reaching = [[3.0, 0.0, 1.0], [5.0, 0.0, 5.0], [9.0, 0.0, 9.0]];
    let wall = [[9.0, 0.0, 9.0], [50.0, 0.0, 50.0], [60.0, 0.0, 50.0]];
    // Piece 0's share gives way to its triangle where it is drawn now; the rest stays where it was.
    assert_eq!(
        hits(child(&doc)),
        [
            [[5.0, 0.0, 5.0], [7.0, 0.0, 5.0], [5.0, 0.0, 9.0]],
            reaching,
            wall,
            [[1.0, 0.0, 11.0], [3.0, 0.0, 11.0], [1.0, 0.0, 15.0]],
        ]
    );
    // Judged once: piece 1 taken out takes only its share.
    doc.delete_piece(1, 1).unwrap();
    assert_eq!(
        hits(child(&doc)),
        [
            reaching,
            wall,
            [[1.0, 0.0, 11.0], [3.0, 0.0, 11.0], [1.0, 0.0, 15.0]]
        ]
    );
    Doc::parse(&doc.write().unwrap()).unwrap();
}
