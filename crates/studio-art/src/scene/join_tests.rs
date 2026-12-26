//! What the game gets of a scene ([`super`]).
#![allow(clippy::unwrap_used, clippy::expect_used)]

use super::super::mesh::{Blobs, keep_blob};
use super::super::ops::{Axes, SceneOp, apply};
use super::super::prim::{Prim, looks};
use super::super::refs::Reference;
use super::super::tests::*;
use super::*;
use crate::edit::file::{counts, take};

const ITEM_WITH_A_FRAME: &[u8] = include_bytes!("../../tests/fixtures/shmodel-v1/item-edits.out");
const CHARACTER: &[u8] = include_bytes!("../../tests/fixtures/shmodel-v1/character-weights.out");

fn file(scene: &Scene) -> (Seen, Vec<u8>) {
    let look = look(scene).unwrap();
    assert_eq!(look.seen.stops, Vec::<String>::new());
    (look.seen, look.bytes.unwrap().to_vec())
}

fn stopped(scene: &Scene) -> Seen {
    let look = look(scene).unwrap();
    assert!(look.bytes.is_none() && !look.seen.stops.is_empty());
    look.seen
}

/// Every face of the file looks the way its normals point, and every normal has length 1. Answers the points,
/// sorted and rounded to a thousandth.
fn sound(bytes: &[u8]) -> Vec<[i64; 3]> {
    let mesh = take(Kind::Item, bytes).unwrap();
    for (id, face) in &mesh.faces {
        let at: Vec<[f64; 3]> = (face.corners.iter())
            .map(|c| mesh.points[&c.point].at.map(f64::from))
            .collect();
        let n = looks(&at);
        for c in &face.corners {
            let dot: f64 = (0..3).map(|k| n[k] * f64::from(c.normal[k])).sum();
            assert!(dot > 0.0, "face {id} is wound against its normal");
            let length = c.normal.iter().map(|v| v * v).sum::<f32>().sqrt();
            assert!((length - 1.0).abs() < 1e-4);
        }
    }
    let mut out: Vec<[i64; 3]> = (mesh.points.values())
        .map(|p| p.at.map(|v| (f64::from(v) * 1000.0).round() as i64))
        .collect();
    out.sort_unstable();
    out.dedup();
    out
}

fn points_of(scene: &Scene, ids: &[ObjectId]) -> Vec<[i64; 3]> {
    let mut out: Vec<[i64; 3]> = ids.iter().flat_map(|id| in_scene(scene, *id)).collect();
    out.sort_unstable();
    out.dedup();
    out
}

fn with_file(kind: Kind, bytes: &[u8], name: &str) -> (Scene, Blobs) {
    let mut blobs = Blobs::new();
    let blob = keep_blob(&mut blobs, bytes.to_vec());
    let op = SceneOp::AddFile {
        kind,
        name: name.into(),
        from: format!("{name}.file"),
        blob,
    };
    (apply(&Scene::default(), &op, &blobs).unwrap().scene, blobs)
}

#[test]
fn one_object_where_its_mesh_was_made_is_exported_as_that_meshs_own_file() {
    let scene = built(vec![a_box([1.0, 2.0, 3.0])]);
    let (seen, bytes) = file(&scene);
    assert!(seen.own);
    assert_eq!(&bytes, &**scene.meshes[&0].bytes);
    assert_eq!(
        (seen.kind, seen.vertices, seen.triangles),
        (Some(Kind::Item), 24, 12)
    );
    assert_eq!(seen.parts.len(), 1);
    assert_eq!(seen.parts[0].fate, Fate::Joined);
    // A file brought in is the same: its bytes, untouched.
    let (scene, _) = with_file(Kind::Item, ITEM_WITH_A_FRAME, "Square");
    let (seen, bytes) = file(&scene);
    assert!(seen.own && bytes == ITEM_WITH_A_FRAME);
    assert_eq!(seen.frames, 1);
    let (scene, _) = with_file(Kind::Character, CHARACTER, "Body");
    let (seen, bytes) = file(&scene);
    assert!(seen.own && bytes == CHARACTER);
    assert_eq!(seen.kind, Some(Kind::Character));
    assert!(seen.bones > 0);
}

#[test]
fn an_objects_place_is_baked_into_its_points_and_its_normals() {
    let scene = built(vec![
        a_box([2.0, 4.0, 6.0]),
        moved(&[0], [10.0, 0.0, 0.0]),
        turned(&[0], [0.0, 90.0, 0.0], Axes::Local),
        scaled(&[0], [1.0, 0.5, 1.0], Axes::Local),
    ]);
    let (seen, bytes) = file(&scene);
    assert!(!seen.own);
    assert_eq!((seen.vertices, seen.triangles), (24, 12));
    let points = sound(&bytes);
    assert_eq!(points, points_of(&scene, &[0]));
    // Turned a quarter about Y, its length of 6 lies along X; halved, its height is 2.
    assert_eq!(points.first().unwrap(), &[7000, -1000, -1000]);
    assert_eq!(points.last().unwrap(), &[13000, 1000, 1000]);
    // Its vertex frames go with it.
    let (framed, blobs) = with_file(Kind::Item, ITEM_WITH_A_FRAME, "Square");
    let was = take(Kind::Item, ITEM_WITH_A_FRAME).unwrap();
    let there = apply(&framed, &moved(&[0], [0.0, 5.0, 0.0]), &blobs)
        .unwrap()
        .scene;
    let (seen, bytes) = file(&there);
    assert_eq!(seen.frames, 1);
    let now = take(Kind::Item, &bytes).unwrap();
    assert_eq!(now.frame_keys, was.frame_keys);
    for (id, p) in &was.points {
        assert_eq!(now.points[id].at[1], p.at[1] + 5.0);
        assert_eq!(now.points[id].frames[0][1], p.frames[0][1] + 5.0);
        assert_eq!(now.points[id].frames[0][0], p.frames[0][0]);
    }
}

#[test]
fn a_mirrored_object_is_wound_the_other_way_round_and_still_looks_outward() {
    let prim = SceneOp::AddPrimitive {
        prim: Prim::Cylinder {
            radius: 1.0,
            height: 3.0,
            sides: 8,
            ends: true,
        },
        name: None,
        parent: None,
    };
    let scene = built(vec![
        prim,
        moved(&[0], [4.0, 0.0, 0.0]),
        scaled(&[0], [-1.0, 1.0, 2.0], Axes::Local),
    ]);
    let (seen, bytes) = file(&scene);
    assert!(seen.parts[0].mirrored);
    assert_eq!(seen.notes.len(), 1);
    assert!(seen.notes[0].starts_with("1 mirrored object"));
    assert_eq!(sound(&bytes), points_of(&scene, &[0]));
    // Outward: a side's normal points away from the cylinder's axis, which stands at x = 4.
    let mesh = take(Kind::Item, &bytes).unwrap();
    for face in mesh.faces.values() {
        for c in &face.corners {
            let p = mesh.points[&c.point].at;
            if c.normal[1].abs() < 0.5 {
                assert!(c.normal[0] * (p[0] - 4.0) + c.normal[2] * p[2] > 0.0);
            } else {
                assert!(
                    c.normal[1] * p[1] > 0.0,
                    "an end looks away from the middle"
                );
            }
        }
    }
    // The picture is carried as it is: the same UVs, and the seam is still two vertices at one place.
    let own = scene.meshes[&0].source().unwrap();
    let uvs = |m: &crate::edit::EditMesh| {
        let mut all: Vec<[u32; 2]> = (m.faces.values().flat_map(|f| &f.corners))
            .map(|c| c.uv.map(f32::to_bits))
            .collect();
        all.sort_unstable();
        all.dedup();
        all
    };
    assert_eq!(uvs(&mesh), uvs(&own));
    assert_eq!(
        seen.vertices,
        counts(Kind::Item, &scene.meshes[&0].bytes)
            .unwrap()
            .vertices
    );
}

#[test]
fn every_object_is_listed_with_what_becomes_of_it_and_the_export_is_the_same_twice() {
    let scene = built(vec![
        a_box([1.0; 3]),
        a_box([1.0; 3]),
        a_box([1.0; 3]),
        SceneOp::AddGroup {
            name: "Hilt".into(),
            parent: None,
        },
        SceneOp::Reparent {
            objects: vec![1, 2],
            parent: Some(3),
            keep: true,
        },
        moved(&[3], [0.0, 5.0, 0.0]),
        moved(&[1], [3.0, 0.0, 0.0]),
        SceneOp::Hide {
            objects: vec![1],
            hidden: true,
        },
        SceneOp::Export {
            objects: vec![2],
            exported: false,
        },
    ]);
    let (seen, bytes) = file(&scene);
    let fates: Vec<(&str, Fate, bool)> = (seen.parts.iter())
        .map(|p| (p.name.as_str(), p.fate, p.hidden))
        .collect();
    assert_eq!(
        fates,
        [
            ("Box", Fate::Joined, false),
            ("Hilt", Fate::NoMesh, false),
            ("Box 2", Fate::Joined, true),
            ("Box 3", Fate::LeftOut, false),
        ]
    );
    assert_eq!(
        seen.notes,
        ["1 hidden object is exported all the same: hiding is of the view only."]
    );
    assert_eq!((seen.vertices, seen.triangles), (48, 24));
    assert!(!seen.own);
    // The hidden one is in the file, under its parent's place; the one left out is not.
    assert_eq!(sound(&bytes), points_of(&scene, &[0, 1]));
    assert_eq!(file(&scene).1, bytes, "the same scene, the same file");
    assert_eq!(
        file(&built(vec![
            a_box([1.0; 3]),
            a_box([1.0; 3]),
            a_box([1.0; 3]),
            SceneOp::AddGroup {
                name: "Hilt".into(),
                parent: None
            },
            SceneOp::Reparent {
                objects: vec![1, 2],
                parent: Some(3),
                keep: true
            },
            moved(&[3], [0.0, 5.0, 0.0]),
            moved(&[1], [3.0, 0.0, 0.0]),
            SceneOp::Hide {
                objects: vec![1],
                hidden: true
            },
            SceneOp::Export {
                objects: vec![2],
                exported: false
            },
        ]))
        .1,
        bytes,
        "the same steps, the same file"
    );
    // Joined by a step first and exported alone, it is the same file as exported joined.
    let merged = step(
        &scene,
        SceneOp::Hide {
            objects: vec![1],
            hidden: false,
        },
    );
    let merged = step(
        &merged,
        SceneOp::Reparent {
            objects: vec![1],
            parent: None,
            keep: true,
        },
    );
    let merged = step(
        &merged,
        SceneOp::Merge {
            objects: vec![0, 1],
        },
    );
    let (seen, joined) = file(&merged);
    assert!(seen.own);
    assert_eq!(joined, bytes);
}

#[test]
fn what_cannot_be_one_file_is_said_before_anything_is_written() {
    // Nothing marked for export.
    let none = built(vec![
        a_box([1.0; 3]),
        SceneOp::Export {
            objects: vec![0],
            exported: false,
        },
    ]);
    assert!(stopped(&none).stops[0].starts_with("No object with a mesh is marked for export"));
    assert!(stopped(&Scene::default()).parts.is_empty());
    // Two pictures.
    let picture = |path: &str, sum: &str| SceneOp::RefAdd {
        reference: Reference {
            path: path.into(),
            sha256: sum.repeat(32),
            size: 1,
        },
    };
    let two = built(vec![
        a_box([1.0; 3]),
        a_box([1.0; 3]),
        picture("a.dds", "aa"),
        picture("b.dds", "bb"),
        SceneOp::Picture {
            objects: vec![0],
            picture: Some(0),
        },
        SceneOp::Picture {
            objects: vec![1],
            picture: Some(1),
        },
    ]);
    let seen = stopped(&two);
    assert!(seen.stops[0].starts_with("The exported objects are drawn with 2 pictures"));
    assert_eq!(seen.picture, None);
    // One picture for all, or for some: that is the file's picture.
    let one = step(
        &two,
        SceneOp::Picture {
            objects: vec![1],
            picture: None,
        },
    );
    let (seen, _) = file(&one);
    assert_eq!(seen.picture, Some(0));
    assert!(seen.notes[0].starts_with("Some exported objects name no picture"));
    // Vertex frames that differ.
    let (framed, blobs) = with_file(Kind::Item, ITEM_WITH_A_FRAME, "Square");
    let mixed = apply(&framed, &a_box([1.0; 3]), &blobs).unwrap().scene;
    let seen = stopped(&mixed);
    assert!(
        seen.stops[0].contains("do not have the same vertex frames (0 and 1)"),
        "{:?}",
        seen.stops
    );
    let square = counts(Kind::Item, ITEM_WITH_A_FRAME).unwrap().triangles;
    assert_eq!(
        seen.triangles,
        square + 12,
        "the triangles that were asked for are still counted"
    );
    // A character mesh: alone and where it was made, or not at all.
    let (body, blobs) = with_file(Kind::Character, CHARACTER, "Body");
    let off = apply(&body, &moved(&[0], [1.0, 0.0, 0.0]), &blobs)
        .unwrap()
        .scene;
    assert!(
        stopped(&off).stops[0].starts_with("\"Body\" is a character mesh: it is exported alone")
    );
    let and_box = apply(&body, &a_box([1.0; 3]), &blobs).unwrap().scene;
    assert!(
        stopped(&and_box).stops[0].starts_with("Item meshes and character meshes are two kinds")
    );
    let twice = apply(
        &body,
        &SceneOp::Duplicate {
            objects: vec![0],
            linked: true,
        },
        &blobs,
    )
    .unwrap()
    .scene;
    assert!(stopped(&twice).stops[0].contains("exported alone"));
    let merge = apply(
        &twice,
        &SceneOp::Merge {
            objects: vec![0, 1],
        },
        &blobs,
    )
    .unwrap_err()
    .to_string();
    assert!(
        merge.contains("is a character mesh") && merge.ends_with("Nothing was made"),
        "{merge}"
    );
}

#[test]
fn a_file_over_what_the_client_reads_is_refused_with_its_counts() {
    let sphere = SceneOp::AddPrimitive {
        prim: Prim::Sphere {
            radius: 1.0,
            around: 128,
            rings: 64,
        },
        name: None,
        parent: None,
    };
    let mut scene = built(vec![sphere]);
    for n in 1..8 {
        scene = step(
            &scene,
            SceneOp::Duplicate {
                objects: vec![0],
                linked: true,
            },
        );
        scene = step(&scene, moved(&[n], [3.0 * n as f32, 0.0, 0.0]));
    }
    let seen = stopped(&scene);
    assert_eq!(seen.parts.len(), 8);
    assert!(
        seen.stops[0].starts_with(
            "The mesh would have 67064 vertices: the file numbers them with 16 bits, 65536"
        ),
        "{:?}",
        seen.stops
    );
    assert_eq!(seen.triangles, 8 * 16128);
    // One fewer fits.
    let fits = step(
        &scene,
        SceneOp::Export {
            objects: vec![7],
            exported: false,
        },
    );
    let (seen, bytes) = file(&fits);
    assert_eq!((seen.vertices, seen.triangles), (58681, 7 * 16128));
    assert_eq!(counts(Kind::Item, &bytes).unwrap().vertices, 58681);
}
