//! Two fixtures that tell a safe change of a mesh's joins from an unsafe one ([`super`]).
//!
//! [`sleeve`] is a character mesh whose bone weights are a straight-line law of where a point lies; [`flag`] is an
//! item mesh whose vertex frames are each a straight-line picture of the mesh at rest (sheared, scaled and moved, so
//! no two frames agree). A point an edit makes between others obeys the same law only when it took its weights and
//! its place in every frame from the right points by the right shares: one that copied an end point, kept the
//! place it has at rest, or lost a frame does not. The meshes the other test files use are lifted whole in their one
//! frame and weigh by their ids, which any blend of any points passes.
//!
//! [`unsafe_changes`] names every point and corner that breaks a law. The tests prove that it names each kind of
//! unsafe change made by hand, that every tool that changes joins makes none on either fixture, and that what cannot
//! be carried at all is refused with the mesh left as it was.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use super::*;
use crate::edit::file::{bake, take};
use crate::edit::ops::{KnifeAt, Op};
use crate::edit::stack_bool::{How, boolean};
use crate::edit::tests::{body_444, square};
use crate::scene::prim::{Prim, make};

const W: u32 = 4;
const UP: [f32; 3] = [0.0, 0.0, 1.0];

/// The point at column `i`, row `j` of the sheet.
fn p(i: u32, j: u32) -> PointId {
    j * (W + 1) + i
}

/// The face whose lowest corner is at column `i`, row `j`.
fn f(i: u32, j: u32) -> FaceId {
    j * W + i
}

/// The picture of a corner at `at`: the sheet over the picture once, and 10 to the right for the faces from column 2
/// on, so the line X = 2 is a seam.
fn uv_of(at: [f32; 3], right: bool) -> [f32; 2] {
    [at[0] / 4.0 + if right { 10.0 } else { 0.0 }, at[1] / 4.0]
}

/// Four by four squares of size 1 in X and Y, with the square at column 1, row 1 left out: a hole to fill and to
/// bridge, whose right side lies on the seam.
fn sheet(kind: Kind) -> EditMesh {
    let mut mesh = EditMesh::new(kind);
    for j in 0..=W {
        for i in 0..=W {
            let at = [i as f32, j as f32, 0.0];
            let (skin, frames) = (None, Vec::new());
            mesh.add_point(Point { at, skin, frames }).unwrap();
        }
    }
    for j in 0..W {
        for i in 0..W {
            let corners = [(i, j), (i + 1, j), (i + 1, j + 1), (i, j + 1)]
                .iter()
                .map(|&(a, b)| Corner {
                    point: p(a, b),
                    uv: uv_of([a as f32, b as f32, 0.0], i >= 2),
                    normal: UP,
                    frame_normals: Vec::new(),
                    vertex: 0,
                })
                .collect();
            mesh.add_face(Face { corners, place: 0 }).unwrap();
        }
    }
    let hole = vec![f(1, 1)];
    Op::Delete { faces: hole }.on(&mut mesh).unwrap();
    mesh
}

/// How much a point at `at` follows bone 0 and bone 1: a straight line over the sheet.
fn weights_at(at: [f32; 3]) -> [f32; 2] {
    let one = (at[0] + at[1]) / 8.0;
    [1.0 - one, one]
}

/// The skinned fixture: the sheet as a character's mesh of two bones.
fn sleeve() -> EditMesh {
    let mut mesh = sheet(Kind::Character);
    mesh.bones = 2;
    for point in mesh.points.values_mut() {
        let w = weights_at(point.at);
        point.skin = Some(Skin {
            bones: [0, 1, 0],
            weights: [w[0], w[1], 0.0],
        });
    }
    mesh.check().unwrap();
    mesh
}

/// Each vertex frame of the flag: what the rest position is multiplied by, and what is added.
const FRAMES: [([[f32; 3]; 3], [f32; 3]); 3] = [
    (
        [[1.0, 0.25, 0.0], [0.0, 1.0, 0.5], [0.5, 0.0, 1.0]],
        [0.0, 0.0, 0.25],
    ),
    (
        [[0.75, 0.0, 0.0], [0.125, 1.25, 0.0], [0.0, 0.5, 1.0]],
        [1.0, -0.5, 0.0],
    ),
    (
        [[1.0, 0.0, 0.25], [0.0, 0.875, 0.0], [-0.25, 0.5, 1.0]],
        [0.0, 0.25, -1.0],
    ),
];

/// Where a point that rests at `at` is in frame `k`.
fn frame_at(k: usize, at: [f32; 3]) -> [f32; 3] {
    let (m, add) = FRAMES[k];
    [0, 1, 2].map(|r| m[r][0] * at[0] + m[r][1] * at[1] + m[r][2] * at[2] + add[r])
}

/// The way the flat sheet looks in frame `k`.
fn frame_up(k: usize) -> [f32; 3] {
    let (m, _) = FRAMES[k];
    let (x, y) = ([m[0][0], m[1][0], m[2][0]], [m[0][1], m[1][1], m[2][1]]);
    let n = [
        x[1] * y[2] - x[2] * y[1],
        x[2] * y[0] - x[0] * y[2],
        x[0] * y[1] - x[1] * y[0],
    ];
    let long = n.iter().map(|v| v * v).sum::<f32>().sqrt();
    n.map(|v| v / long)
}

/// The vertex-animated fixture: the sheet as an item's mesh of three frames.
fn flag() -> EditMesh {
    let mut mesh = sheet(Kind::Item);
    mesh.frame_keys = vec![4, 9, 15];
    mesh.span = 16;
    for point in mesh.points.values_mut() {
        point.frames = (0..FRAMES.len()).map(|k| frame_at(k, point.at)).collect();
    }
    for corner in mesh.faces.values_mut().flat_map(|face| &mut face.corners) {
        corner.frame_normals = (0..FRAMES.len()).map(frame_up).collect();
    }
    mesh.check().unwrap();
    mesh
}

/// Which laws a change is held to, beside what every change must keep.
#[derive(Debug, Clone, Copy)]
struct Laws {
    /// A point that is new or moved lies in every frame where the frame's picture puts its rest position.
    frames: bool,
    /// A new point's weights are those of where it lies.
    weights: bool,
    /// A corner's picture is that of where it lies, on its face's side of the seam.
    uvs: bool,
    /// A corner looks in every frame the way the flat sheet does there.
    frame_normals: bool,
}

const EVERY: Laws = Laws {
    frames: true,
    weights: true,
    uvs: true,
    frame_normals: true,
};

/// A face made where there was none takes its pictures from its neighbours, which a seam splits.
const NO_UVS: Laws = Laws {
    uvs: false,
    ..EVERY
};

/// Only what every change must keep: used where a tool moves points by a number, which no frame's picture follows.
const KEPT: Laws = Laws {
    frames: false,
    weights: false,
    uvs: false,
    frame_normals: false,
};

fn near(a: &[f32], b: &[f32]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(x, y)| (x - y).abs() < 1e-4)
}

/// How much of each of the two bones a skin follows; `None` when it names another bone with a weight.
fn by_bone(skin: &Skin) -> Option<[f32; 2]> {
    let mut sum = [0f32; 2];
    for k in 0..3 {
        if skin.weights[k] != 0.0 {
            *sum.get_mut(usize::from(skin.bones[k]))? += skin.weights[k];
        }
    }
    Some(sum)
}

/// What the change of `before` into `after` did that is unsafe, a line each; none when it is safe.
fn unsafe_changes(before: &EditMesh, after: &EditMesh, laws: Laws) -> Vec<String> {
    let mut said = Vec::new();
    if let Err(e) = after.check() {
        said.push(format!("the mesh does not hold together: {e}"));
    }
    if (after.kind, after.bones) != (before.kind, before.bones) {
        said.push("the kind of mesh or its bones changed".to_owned());
    }
    if (&after.frame_keys, after.span) != (&before.frame_keys, before.span) {
        said.push("the keys of the vertex frames changed".to_owned());
    }
    let frames = after.frame_keys.len();
    for (id, point) in &after.points {
        let old = before.points.get(id);
        let stayed = old.is_some_and(|o| o.at == point.at);
        if point.frames.len() != frames {
            let has = point.frames.len();
            said.push(format!("point {id} has {has} of {frames} frames"));
        } else if stayed {
            if old.is_some_and(|o| o.frames != point.frames) {
                said.push(format!("point {id} did not move, and its frames did"));
            }
        } else if laws.frames {
            for (k, at) in point.frames.iter().enumerate() {
                if !near(at, &frame_at(k, point.at)) {
                    said.push(format!("point {id} does not follow frame {k}: {at:?}"));
                }
            }
        }
        match (&point.skin, after.kind) {
            (None, Kind::Character) => said.push(format!("point {id} follows no bone")),
            (Some(_), Kind::Item) => said.push(format!("point {id} of an item follows bones")),
            (None, Kind::Item) => {}
            (Some(skin), Kind::Character) => {
                let sum: f32 = skin.weights.iter().sum();
                if (sum - 1.0).abs() > 1e-4 || skin.weights.iter().any(|w| w.is_nan() || *w < 0.0) {
                    said.push(format!("point {id} weighs {:?}", skin.weights));
                }
                let Some(now) = by_bone(skin) else {
                    said.push(format!("point {id} follows a bone the mesh has not"));
                    continue;
                };
                let was = old.and_then(|o| o.skin.as_ref()).and_then(by_bone);
                let lawful = near(&now, &weights_at(point.at));
                if stayed && was.is_some_and(|was| !near(&now, &was)) {
                    said.push(format!("point {id} did not move, and its weights changed"));
                } else if old.is_none() && laws.weights && !lawful {
                    said.push(format!(
                        "point {id} is new, and its weights {now:?} are not those of where it lies"
                    ));
                } else if !stayed && laws.weights && !lawful && was.is_some_and(|w| !near(&now, &w))
                {
                    // A point that was moved keeps its weights, or takes those of where it lies now.
                    said.push(format!(
                        "point {id} moved, and its weights are of neither place"
                    ));
                }
            }
        }
    }
    for (id, face) in &after.faces {
        let points: Vec<&Point> = (face.corners.iter())
            .filter_map(|c| after.points.get(&c.point))
            .collect();
        let middle = points.iter().map(|p| p.at[0]).sum::<f32>() / points.len().max(1) as f32;
        for (n, corner) in face.corners.iter().enumerate() {
            let unit =
                |v: &[f32; 3]| (v.iter().map(|x| x * x).sum::<f32>().sqrt() - 1.0).abs() < 1e-4;
            if !unit(&corner.normal) || !corner.frame_normals.iter().all(unit) {
                said.push(format!("corner {n} of face {id} has a normal that is none"));
            }
            if corner.frame_normals.len() != frames {
                let has = corner.frame_normals.len();
                said.push(format!(
                    "corner {n} of face {id} has {has} of {frames} frame normals"
                ));
            } else if laws.frame_normals {
                for (k, normal) in corner.frame_normals.iter().enumerate() {
                    if !near(normal, &frame_up(k)) {
                        said.push(format!(
                            "corner {n} of face {id} looks another way in frame {k}"
                        ));
                    }
                }
            }
            let Some(point) = after.points.get(&corner.point) else {
                continue;
            };
            if laws.uvs && !near(&corner.uv, &uv_of(point.at, middle > 2.0)) {
                let uv = corner.uv;
                said.push(format!(
                    "corner {n} of face {id} has the picture of another place: {uv:?}"
                ));
            }
        }
    }
    said
}

/// Every tool that changes the joins of a mesh, on the sheet, with the laws its result is held to.
fn tools() -> Vec<(&'static str, Op, Laws)> {
    let hole = [p(1, 1), p(2, 1), p(2, 2), p(1, 2)];
    let around: Vec<[PointId; 2]> = (0..4).map(|n| [hole[n], hole[(n + 1) % 4]]).collect();
    let (faces, edges) = (vec![f(2, 3), f(3, 3)], vec![[p(3, 3), p(3, 4)]]);
    let on = |point| KnifeAt::Point { point };
    let spot = |a, b, t| KnifeAt::Edge { edge: [a, b], t };
    vec![
        (
            "cut an edge",
            Op::Cut {
                edges: vec![[p(3, 3), p(4, 3)]],
                at: 0.25,
            },
            EVERY,
        ),
        (
            "subdivide",
            Op::Subdivide {
                faces: faces.clone(),
                cuts: 2,
            },
            EVERY,
        ),
        (
            "loop cut",
            Op::LoopCut {
                edge: [p(0, 3), p(0, 4)],
                cuts: 2,
                at: 0.5,
            },
            EVERY,
        ),
        (
            "loop cut off the middle",
            Op::LoopCut {
                edge: [p(0, 3), p(0, 4)],
                cuts: 1,
                at: 0.2,
            },
            EVERY,
        ),
        (
            "knife",
            Op::Knife {
                path: vec![on(p(3, 0)), spot(p(4, 1), p(3, 1), 0.25)],
            },
            EVERY,
        ),
        (
            "knife through two faces",
            Op::Knife {
                path: vec![on(p(3, 0)), spot(p(4, 1), p(3, 1), 0.75), on(p(4, 2))],
            },
            EVERY,
        ),
        (
            "slide",
            Op::Slide {
                rails: vec![[p(3, 3), p(3, 4)]],
                at: 0.25,
            },
            EVERY,
        ),
        (
            "bevel",
            Op::Bevel {
                edges: vec![[p(3, 2), p(3, 3)]],
                width: 0.25,
                segments: 2,
            },
            EVERY,
        ),
        (
            "inset",
            Op::Inset {
                faces: vec![f(3, 3)],
                by: 0.25,
                depth: 0.0,
                each: false,
            },
            EVERY,
        ),
        (
            "inset two as one",
            Op::Inset {
                faces: faces.clone(),
                by: 0.25,
                depth: 0.0,
                each: false,
            },
            EVERY,
        ),
        (
            "inset each",
            Op::Inset {
                faces: faces.clone(),
                by: 0.125,
                depth: 0.0,
                each: true,
            },
            EVERY,
        ),
        (
            "fill",
            Op::Fill {
                edges: around.clone(),
            },
            NO_UVS,
        ),
        (
            "face through points",
            Op::Face {
                points: hole.to_vec(),
            },
            NO_UVS,
        ),
        (
            "bridge",
            Op::Bridge {
                edges: vec![[p(1, 1), p(1, 2)], [p(2, 1), p(2, 2)]],
                twist: 0,
            },
            NO_UVS,
        ),
        (
            "dissolve a point",
            Op::DissolvePoints {
                points: vec![p(3, 3)],
            },
            EVERY,
        ),
        (
            "dissolve an edge",
            Op::DissolveEdges {
                edges: edges.clone(),
            },
            EVERY,
        ),
        (
            "dissolve faces",
            Op::DissolveFaces {
                faces: faces.clone(),
            },
            EVERY,
        ),
        (
            "split",
            Op::Split {
                faces: vec![f(3, 3)],
            },
            EVERY,
        ),
        (
            "weld to the middle",
            Op::Weld {
                points: vec![p(3, 4), p(4, 4)],
                mixed: true,
                centre: true,
            },
            // Each corner keeps its own picture, which opens a seam: see `a_weld_that_opens_a_seam_is_said`.
            NO_UVS,
        ),
        (
            "extrude",
            Op::Extrude {
                faces: vec![f(3, 3)],
                by: [0.0, 0.0, 0.5],
            },
            KEPT,
        ),
        ("hard edge", Op::Edges { edges, hard: true }, EVERY),
        ("flip", Op::Flip { faces }, KEPT),
    ]
}

/// The tool on a copy of the fixture, made twice to the same mesh.
fn used(mesh: &EditMesh, name: &str, op: &Op) -> EditMesh {
    let (mut one, mut two) = (mesh.clone(), mesh.clone());
    if let Err(e) = op.on(&mut one) {
        panic!("{name} was refused on the fixture: {e}");
    }
    op.on(&mut two).unwrap();
    assert_eq!(one, two, "{name}: the same edit gives the same mesh");
    one
}

#[test]
fn the_fixtures_obey_their_own_laws() {
    for mesh in [sleeve(), flag()] {
        assert_eq!(unsafe_changes(&mesh, &mesh, EVERY), Vec::<String>::new());
        assert_eq!((mesh.points.len(), mesh.faces.len()), (25, 15));
    }
    // No two frames agree, and none is the mesh at rest: a point that kept its rest place is seen in each.
    for k in 0..FRAMES.len() {
        let at = [3.0, 3.5, 0.0];
        assert!(!near(&frame_at(k, at), &at));
        assert!(!near(
            &frame_at(k, at),
            &frame_at((k + 1) % FRAMES.len(), at)
        ));
    }
}

/// The one line `change` makes [`unsafe_changes`] say of the mesh a loop cut gave, which has new points.
fn named(fixture: &EditMesh, change: impl FnOnce(&mut EditMesh, PointId, PointId)) -> String {
    let op = Op::LoopCut {
        edge: [p(0, 3), p(0, 4)],
        cuts: 1,
        at: 0.5,
    };
    let mut after = used(fixture, "loop cut", &op);
    assert_eq!(unsafe_changes(fixture, &after, EVERY), Vec::<String>::new());
    let new = *(after.points.keys())
        .find(|id| !fixture.points.contains_key(id))
        .unwrap();
    change(&mut after, new, p(0, 0));
    let said = unsafe_changes(fixture, &after, EVERY);
    assert!(!said.is_empty(), "an unsafe change went unseen");
    said.join(" | ")
}

#[test]
fn each_unsafe_change_of_a_skinned_mesh_is_named() {
    let mesh = sleeve();
    fn skin(m: &mut EditMesh, id: PointId) -> &mut Skin {
        m.points.get_mut(&id).unwrap().skin.as_mut().unwrap()
    }
    let said = named(&mesh, |m, new, _| {
        m.points.get_mut(&new).unwrap().skin = None
    });
    assert!(said.contains("follows no bone"), "{said}");
    let said = named(&mesh, |m, new, _| skin(m, new).weights[0] -= 0.125);
    assert!(said.contains("weighs"), "{said}");
    let said = named(&mesh, |m, new, _| skin(m, new).bones[1] = 7);
    assert!(said.contains("a bone the mesh has not"), "{said}");
    // The weights of the point at one end of the edge the new point was made on, instead of both by their shares.
    let end = mesh.points[&p(0, 3)].skin.unwrap();
    let said = named(&mesh, |m, new, _| *skin(m, new) = end);
    assert!(said.contains("is new, and its weights"), "{said}");
    let said = named(&mesh, |m, _, old| skin(m, old).weights = [0.5, 0.5, 0.0]);
    assert!(
        said.contains("did not move, and its weights changed"),
        "{said}"
    );
    let said = named(&mesh, |m, _, _| m.bones = 3);
    assert!(said.contains("its bones changed"), "{said}");
}

#[test]
fn each_unsafe_change_of_a_vertex_animated_mesh_is_named() {
    let mesh = flag();
    fn point(m: &mut EditMesh, id: PointId) -> &mut Point {
        m.points.get_mut(&id).unwrap()
    }
    fn corner(m: &mut EditMesh, new: PointId) -> &mut Corner {
        (m.faces.values_mut().flat_map(|face| &mut face.corners))
            .find(|c| c.point == new)
            .unwrap()
    }
    let said = named(&mesh, |m, new, _| point(m, new).frames.truncate(2));
    assert!(said.contains("has 2 of 3 frames"), "{said}");
    // Left where it lies at rest.
    let said = named(&mesh, |m, new, _| {
        let at = point(m, new).at;
        point(m, new).frames[1] = at;
    });
    assert!(said.contains("does not follow frame 1"), "{said}");
    // The frames of the point at one end of its edge, instead of both by their shares.
    let end = mesh.points[&p(0, 3)].frames.clone();
    let said = named(&mesh, |m, new, _| point(m, new).frames = end);
    assert!(said.contains("does not follow frame 0"), "{said}");
    let said = named(&mesh, |m, _, old| point(m, old).frames[2][0] += 0.5);
    assert!(said.contains("did not move, and its frames did"), "{said}");
    let said = named(&mesh, |m, new, _| corner(m, new).frame_normals.truncate(2));
    assert!(said.contains("has 2 of 3 frame normals"), "{said}");
    let said = named(&mesh, |m, new, _| corner(m, new).frame_normals[0] = UP);
    assert!(said.contains("looks another way in frame 0"), "{said}");
    let said = named(&mesh, |m, new, _| corner(m, new).uv[0] += 0.125);
    assert!(said.contains("has the picture of another place"), "{said}");
    let said = named(&mesh, |m, _, _| m.frame_keys[2] = 14);
    assert!(said.contains("keys of the vertex frames changed"), "{said}");
}

#[test]
fn every_tool_that_changes_joins_is_safe_on_the_skinned_fixture() {
    let mesh = sleeve();
    for (name, op, laws) in tools() {
        let after = used(&mesh, name, &op);
        assert_eq!(
            unsafe_changes(&mesh, &after, laws),
            Vec::<String>::new(),
            "{name}"
        );
        // Written as the game's file and read back: every point still follows bones that add up.
        let mut written = after.clone();
        let baked = bake(&mut written, &body_444()).unwrap_or_else(|e| panic!("{name}: {e}"));
        let read = take(Kind::Character, &baked.bytes).unwrap();
        assert_eq!(read.triangles(), after.triangles(), "{name}");
        for (id, point) in &read.points {
            let sum: f32 = point.skin.unwrap().weights.iter().sum();
            assert!((sum - 1.0).abs() < 1e-4, "{name}: point {id} weighs {sum}");
        }
    }
}

#[test]
fn every_tool_that_changes_joins_is_safe_on_the_vertex_animated_fixture() {
    let mesh = flag();
    for (name, op, laws) in tools() {
        let after = used(&mesh, name, &op);
        assert_eq!(
            unsafe_changes(&mesh, &after, laws),
            Vec::<String>::new(),
            "{name}"
        );
        // Written as the game's file and read back: the frames are there, and where the laws hold every point of the
        // file follows each.
        let mut written = after.clone();
        let baked = bake(&mut written, &square()).unwrap_or_else(|e| panic!("{name}: {e}"));
        let read = take(Kind::Item, &baked.bytes).unwrap();
        assert_eq!(read.triangles(), after.triangles(), "{name}");
        assert_eq!(read.frame_keys, mesh.frame_keys, "{name}");
        for (id, point) in &read.points {
            assert_eq!(point.frames.len(), FRAMES.len(), "{name}: point {id}");
            for (k, at) in point.frames.iter().enumerate() {
                assert!(
                    !laws.frames || near(at, &frame_at(k, point.at)),
                    "{name}: point {id}, frame {k}"
                );
            }
        }
    }
}

#[test]
fn a_mirrored_copy_follows_the_bones_and_the_frames_of_what_it_copies() {
    // Mirrored in the plane X = 4, the sheet's right side: a copy of a point lies as far beyond it.
    let across = |at: [f32; 3]| [8.0 - at[0], at[1], at[2]];
    for mesh in [sleeve(), flag()] {
        let faces = mesh.faces.keys().copied().collect();
        let op = Op::Mirror {
            faces,
            axis: 0,
            at: 4.0,
            copy: true,
            weld: 0.0,
        };
        let after = used(&mesh, "mirror", &op);
        // The points on the plane are shared by both halves. In a frame they do not lie on it, so the mirror puts
        // them there, or the halves would part in that frame: the frames of points that did not move change. The
        // check names each, and so does the tool itself, in what it says of its result.
        let mut said = mesh.clone();
        let notes = op.on(&mut said).unwrap().notes.join(" | ");
        let moved: Vec<String> = [p(4, 1), p(4, 2), p(4, 3), p(4, 4)]
            .iter()
            .map(|id| format!("point {id} did not move, and its frames did"))
            .collect();
        if mesh.frame_keys.is_empty() {
            assert_eq!(unsafe_changes(&mesh, &after, KEPT), Vec::<String>::new());
            assert!(!notes.contains("vertex frame"), "{notes}");
        } else {
            assert_eq!(unsafe_changes(&mesh, &after, KEPT), moved);
            let words = "Points 9, 14, 19 and 24 lay farther from the plane in a vertex frame, and now lies on it \
                         there too";
            assert!(notes.contains(words), "{notes}");
        }
        let new: Vec<&Point> = (after.points.iter())
            .filter(|(id, _)| !mesh.points.contains_key(*id))
            .map(|(_, point)| point)
            .collect();
        assert!(new.len() >= 20, "{}", new.len());
        for point in new {
            let from = across(point.at);
            if let Some(skin) = &point.skin {
                assert!(
                    near(&by_bone(skin).unwrap(), &weights_at(from)),
                    "{:?}",
                    point.at
                );
            }
            for (k, at) in point.frames.iter().enumerate() {
                assert!(
                    near(at, &across(frame_at(k, from))),
                    "{:?} in frame {k}",
                    point.at
                );
            }
        }
    }
}

#[test]
fn a_slide_opens_no_seam_and_closes_none() {
    let uvs = |mesh: &EditMesh, point: PointId| -> Vec<(FaceId, [f32; 2])> {
        (mesh.faces.iter())
            .flat_map(|(id, face)| face.corners.iter().map(move |c| (*id, c)))
            .filter(|(_, c)| c.point == point)
            .map(|(id, c)| (id, c.uv))
            .collect()
    };
    for mesh in [sleeve(), flag()] {
        // Away from the seam: the two faces behind the point do not hold its rail, and shared its picture. All four
        // corners still share one, that of where the point lies now.
        let rails = vec![[p(3, 3), p(3, 4)]];
        let after = used(&mesh, "slide", &Op::Slide { rails, at: 0.25 });
        let all = uvs(&after, p(3, 3));
        assert_eq!(all.len(), 4);
        assert!(all.iter().all(|(_, uv)| *uv == [10.75, 0.8125]), "{all:?}");
        // Off the seam, into the right half: the faces of the left half are across the seam from the rail and keep
        // their own picture, the faces of the right half take that of where the point lies now. The seam stays.
        let rails = vec![[p(2, 3), p(3, 3)]];
        let after = used(&mesh, "slide", &Op::Slide { rails, at: 0.25 });
        assert_eq!(after.points[&p(2, 3)].at, [2.25, 3.0, 0.0]);
        for (face, uv) in uvs(&after, p(2, 3)) {
            let right = [f(2, 2), f(2, 3)].contains(&face);
            let want = if right { [10.5625, 0.75] } else { [0.5, 0.75] };
            assert_eq!(uv, want, "face {face}");
        }
        assert_eq!(unsafe_changes(&mesh, &after, NO_UVS), Vec::<String>::new());
    }
}

/// A weld joins points and leaves every corner the picture it had, so two faces that shared an edge's picture may
/// not share it any more. The fixture's law sees it; the review a user is shown after the step counts it.
#[test]
fn a_weld_that_opens_a_seam_is_said() {
    let mesh = flag();
    let points = vec![p(3, 4), p(4, 4)];
    let op = Op::Weld {
        points,
        mixed: true,
        centre: true,
    };
    let after = used(&mesh, "weld", &op);
    let seen = unsafe_changes(&mesh, &after, EVERY).join(" | ");
    assert!(seen.contains("has the picture of another place"), "{seen}");
    let said = crate::edit::check::review(&mesh, &after);
    assert_eq!(said.after.uv_seams, said.before.uv_seams + 1);
    let line = format!(
        "Points on a UV seam: {} before, {} now",
        said.before.uv_seams, said.after.uv_seams
    );
    assert!(said.lines.contains(&line), "{:?}", said.lines);
}

/// Points welded at their middle follow the bones as the middle does: the weights of all of them, not those of the
/// first alone. Welded at the first, the point is the first as it was, and the step says whose weights went.
#[test]
fn a_weld_at_the_middle_mixes_the_bone_weights_and_a_weld_at_the_first_says_whose_went() {
    let mesh = sleeve();
    let points = vec![p(1, 4), p(4, 4), p(4, 3)];
    let op = Op::Weld {
        points: points.clone(),
        mixed: true,
        centre: true,
    };
    let after = used(&mesh, "weld", &op);
    let kept = &after.points[&p(1, 4)];
    assert_eq!(kept.at, [3.0, 3.6666667, 0.0]);
    let skin = kept.skin.as_ref().unwrap();
    let want = weights_at(kept.at);
    // The stronger bone is said first.
    assert_eq!(skin.bones[..2], [1, 0]);
    for k in 0..2 {
        let bone = usize::from(skin.bones[k]);
        assert!((skin.weights[k] - want[bone]).abs() < 1e-6, "{skin:?}");
    }
    assert!((skin.weights.iter().sum::<f32>() - 1.0).abs() < 1e-6);

    let mut first = mesh.clone();
    let made = Op::Weld {
        points,
        mixed: false,
        centre: false,
    }
    .on(&mut first)
    .unwrap();
    assert_eq!(first.points[&p(1, 4)], mesh.points[&p(1, 4)]);
    assert_eq!(
        made.notes,
        [
            "Points 19 and 24 followed the bones otherwise than point 21, whose weights the welded point has."
        ]
    );
    // Points that follow the bones alike say nothing.
    let mut alike = mesh.clone();
    let made = Op::Weld {
        points: vec![p(1, 3), p(0, 4)],
        mixed: false,
        centre: false,
    }
    .on(&mut alike)
    .unwrap();
    assert_eq!(made.notes, Vec::<String>::new());
}

/// So for vertex frames: welded at the first, points that moved otherwise in a frame are named.
/// A weld at the middle as a studio before M7.3 wrote it has no `mixed`: it is made again with the first point's
/// weights, as it was made then, and says whose went. Asked now, the same weld mixes them.
#[test]
fn a_weld_an_earlier_studio_wrote_keeps_the_weights_it_kept_then() {
    let old: Op = serde_json::from_str(r#"{"op":"weld","points":[3,4],"centre":true}"#).unwrap();
    let then = Op::Weld {
        points: vec![3, 4],
        centre: true,
        mixed: false,
    };
    assert_eq!(old, then);
    let now = old.clone().as_asked_now();
    assert_eq!(
        now,
        Op::Weld {
            points: vec![3, 4],
            centre: true,
            mixed: true,
        }
    );
    // At the first there is nothing to mix, asked now or then.
    let first = Op::Weld {
        points: vec![3, 4],
        centre: false,
        mixed: false,
    };
    assert_eq!(first.clone().as_asked_now(), first);
    let mut mesh = EditMesh::new(Kind::Character);
    for (x, bone) in [(0.0, 0u8), (1.0, 0), (2.0, 0), (0.0, 1), (1.0, 2)] {
        let skin = Some(Skin {
            bones: [bone, 0, 0],
            weights: [1.0, 0.0, 0.0],
        });
        let at = [x, f32::from(bone), 0.0];
        let frames = Vec::new();
        mesh.add_point(Point { at, skin, frames }).unwrap();
    }
    for points in [[0, 1, 3], [1, 4, 3], [1, 2, 4]] {
        let corners = (points.iter())
            .map(|&point| Corner {
                point,
                uv: [0.0; 2],
                normal: [0.0, 0.0, 1.0],
                frame_normals: Vec::new(),
                vertex: 0,
            })
            .collect();
        mesh.add_face(Face { corners, place: 0 }).unwrap();
    }
    let weights = |mesh: &EditMesh| mesh.points[&3].skin.unwrap();
    let (mut as_then, mut as_now) = (mesh.clone(), mesh.clone());
    let said = old.on(&mut as_then).unwrap();
    assert_eq!(as_then.points[&3].at, [0.5, 1.5, 0.0]);
    assert_eq!(weights(&as_then), weights(&mesh));
    assert_eq!(
        said.notes,
        ["Point 4 followed the bones otherwise than point 3, whose weights the welded point has."]
    );
    let said = now.on(&mut as_now).unwrap();
    assert_eq!(as_now.points[&3].at, [0.5, 1.5, 0.0]);
    let mixed = weights(&as_now);
    assert_eq!((mixed.bones, mixed.weights), ([1, 2, 0], [0.5, 0.5, 0.0]));
    assert!(said.notes.is_empty(), "{:?}", said.notes);
}

/// A bone named in two places pulls by both together: two points that follow one bone by the same weight in all
/// follow alike, however the weight is written.
#[test]
fn a_weld_at_the_first_tells_weights_apart_by_bone_and_not_by_how_they_are_written() {
    let point = |bones: [u8; 3], weights: [f32; 3], x: f32| Point {
        at: [x, 0.0, 0.0],
        skin: Some(Skin { bones, weights }),
        frames: Vec::new(),
    };
    let welded = |first: Point, second: Point| {
        let mut mesh = EditMesh::new(Kind::Character);
        mesh.add_point(first).unwrap();
        mesh.add_point(second).unwrap();
        for at in [[0.0, 1.0, 0.0], [1.0, 1.0, 0.0]] {
            let (skin, frames) = (None, Vec::new());
            mesh.add_point(Point { at, skin, frames }).unwrap();
        }
        for points in [[0, 1, 2], [1, 3, 2]] {
            let corners = (points.iter())
                .map(|&point| Corner {
                    point,
                    uv: [0.0; 2],
                    normal: [0.0, 0.0, 1.0],
                    frame_normals: Vec::new(),
                    vertex: 0,
                })
                .collect();
            mesh.add_face(Face { corners, place: 0 }).unwrap();
        }
        let weld = Op::Weld {
            points: vec![0, 1],
            centre: false,
            mixed: false,
        };
        weld.on(&mut mesh).unwrap().notes
    };
    let whole = point([5, 0, 0], [1.0, 0.0, 0.0], 0.0);
    let halves = point([5, 5, 0], [0.5, 0.5, 0.0], 1.0);
    assert!(welded(whole.clone(), halves).is_empty());
    let less = point([5, 5, 0], [0.2, 0.1, 0.0], 1.0);
    assert_eq!(welded(whole, less).len(), 1);
}

#[test]
fn a_weld_at_the_first_says_whose_vertex_frames_went() {
    let mut mesh = flag();
    let made = Op::Weld {
        points: vec![p(3, 4), p(4, 4)],
        mixed: false,
        centre: false,
    }
    .on(&mut mesh)
    .unwrap();
    assert_eq!(
        made.notes,
        [
            "Point 24 moved otherwise in the vertex frames than point 23, whose frames the welded point has."
        ]
    );
}

#[test]
fn what_cannot_be_carried_is_refused_by_name_and_changes_nothing() {
    let other = (*make(&Prim::Box { size: [2.0; 3] }).unwrap().mesh.unwrap()).clone();
    for (mesh, words) in [
        (sleeve(), "bone weights (25 points)"),
        (flag(), "3 vertex frames"),
    ] {
        let mut tried = mesh.clone();
        let said = boolean(&mut tried, &other, How::Difference)
            .unwrap_err()
            .to_string();
        assert!(
            said.contains(words) && said.contains("cannot be carried"),
            "{said}"
        );
        assert_eq!(tried, mesh, "a refusal changes nothing");
    }
}
