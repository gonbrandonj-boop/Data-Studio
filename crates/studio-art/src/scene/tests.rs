//! What the tests of a scene share: scenes built by steps, and where an object's points lie in the scene.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use super::mesh::Blobs;
use super::ops::{Axes, Change, SceneOp, apply, asked};
use super::place::point;
use super::prim::Prim;
use super::*;

pub(super) fn step(scene: &Scene, op: SceneOp) -> Scene {
    apply(scene, &op, &Blobs::new()).unwrap().scene
}

pub(super) fn refused(scene: &Scene, op: SceneOp) -> String {
    // As a step that is made new: asked first, then made.
    let said = (asked(scene, &op).and_then(|()| apply(scene, &op, &Blobs::new()).map(|_| ())))
        .unwrap_err()
        .to_string();
    assert!(said.contains("Nothing was"), "{said}");
    said
}

pub(super) fn built(ops: Vec<SceneOp>) -> Scene {
    ops.into_iter().fold(Scene::default(), |s, op| step(&s, op))
}

pub(super) fn a_box(size: [f32; 3]) -> SceneOp {
    SceneOp::AddPrimitive {
        prim: Prim::Box { size },
        name: None,
        parent: None,
    }
}

pub(super) fn moved(objects: &[ObjectId], by: [f32; 3]) -> SceneOp {
    SceneOp::Transform {
        objects: objects.to_vec(),
        change: Change::Move { by },
        axes: Axes::World,
    }
}

pub(super) fn turned(objects: &[ObjectId], degrees: [f32; 3], axes: Axes) -> SceneOp {
    SceneOp::Transform {
        objects: objects.to_vec(),
        change: Change::Turn { degrees },
        axes,
    }
}

pub(super) fn scaled(objects: &[ObjectId], by: [f32; 3], axes: Axes) -> SceneOp {
    SceneOp::Transform {
        objects: objects.to_vec(),
        change: Change::Scale { by },
        axes,
    }
}

/// Where the points of the object's mesh lie in the scene, sorted, rounded to a thousandth.
pub(super) fn in_scene(scene: &Scene, id: ObjectId) -> Vec<[i64; 3]> {
    let pose = scene.world(id).unwrap();
    let mesh = scene.mesh(scene.object(id).unwrap().mesh.unwrap()).unwrap();
    let mut out: Vec<[i64; 3]> = (mesh.source().unwrap().points.values())
        .map(|p| point(&pose, p.at.map(f64::from)).map(|v| (v * 1000.0).round() as i64))
        .collect();
    out.sort_unstable();
    out
}

pub(super) fn triangles(scene: &Scene, id: ObjectId) -> usize {
    let mesh = scene.mesh(scene.object(id).unwrap().mesh.unwrap()).unwrap();
    crate::edit::file::counts(mesh.kind, &mesh.bytes)
        .unwrap()
        .triangles
}

#[test]
fn a_scene_starts_empty_and_lists_what_hangs_on_what() {
    let empty = Scene::default();
    assert!(empty.objects.is_empty() && empty.meshes.is_empty() && empty.order.is_empty());
    empty.check().unwrap();
    let scene = built(vec![
        a_box([1.0; 3]),
        a_box([1.0; 3]),
        SceneOp::AddGroup {
            name: "Hilt".into(),
            parent: None,
        },
        SceneOp::Reparent {
            objects: vec![0],
            parent: Some(2),
            keep: true,
        },
    ]);
    assert_eq!(scene.children(None), [1, 2]);
    assert_eq!(scene.children(Some(2)), [0]);
    assert_eq!(scene.tree(), [(1, 0), (2, 0), (0, 1)]);
    assert_eq!(scene.with_all_under(2), [2, 0]);
    assert!(scene.is_under(0, 2) && !scene.is_under(2, 0) && !scene.is_under(1, 2));
    assert_eq!(scene.users(0), [0]);
    assert!(
        scene
            .object(9)
            .unwrap_err()
            .to_string()
            .contains("no longer in the scene")
    );
}
