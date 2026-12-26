//! The starting shapes ([`super`]): their sizes, counts, winding, normals and pictures, each read back from the file
//! made of it.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use super::*;
use crate::edit::file::{counts, take};

fn at(mesh: &EditMesh, face: &Face) -> Vec<V3> {
    (face.corners.iter())
        .map(|c| mesh.points[&c.point].at.map(f64::from))
        .collect()
}

/// The box around every point of the mesh: its least and its most along each axis.
fn bounds(mesh: &EditMesh) -> ([f32; 3], [f32; 3]) {
    let mut b = ([f32::MAX; 3], [f32::MIN; 3]);
    for p in mesh.points.values() {
        for k in 0..3 {
            b.0[k] = b.0[k].min(p.at[k]);
            b.1[k] = b.1[k].max(p.at[k]);
        }
    }
    b
}

/// What holds for every shape: its file is read by the game's reader and holds what the mesh has; every face is
/// wound the way its normals point; every normal has length 1 and every UV lies in the picture; made twice it is
/// the same bytes. Answers (points, faces, triangles, the file's vertices).
fn sound(prim: Prim) -> (usize, usize, usize, usize) {
    let made = make(&prim).unwrap();
    let mesh = made.mesh.clone().unwrap();
    let file = counts(Kind::Item, &made.bytes).unwrap();
    assert_eq!(file.triangles, mesh.triangles(), "{prim:?}");
    assert_eq!((file.frames, file.bones), (0, 0));
    for (id, face) in &mesh.faces {
        let n = looks(&at(&mesh, face));
        for c in &face.corners {
            let dot: f64 = (0..3).map(|k| n[k] * f64::from(c.normal[k])).sum();
            assert!(dot > 0.0, "{prim:?}: face {id} is wound against its normal");
            let length = c.normal.iter().map(|v| v * v).sum::<f32>().sqrt();
            assert!(
                (length - 1.0).abs() < 1e-5,
                "{prim:?}: a normal of length {length}"
            );
            assert!(
                c.uv.iter().all(|v| (0.0..=1.0).contains(v)),
                "{prim:?}: {:?}",
                c.uv
            );
            assert!(c.vertex != NO_PLACE && (c.vertex as usize) < file.vertices);
        }
        assert!(face.place != NO_PLACE);
    }
    // Read back from its file it is the same shape: the same points, faces of three corners in the same places.
    let again = take(Kind::Item, &made.bytes).unwrap();
    assert_eq!(again.points.len(), mesh.points.len(), "{prim:?}");
    assert_eq!(again.triangles(), mesh.triangles());
    assert_eq!(bounds(&again), bounds(&mesh));
    assert_eq!(
        make(&prim).unwrap().bytes,
        made.bytes,
        "the same numbers, the same file"
    );
    assert_eq!(made.from, prim.words());
    (
        mesh.points.len(),
        mesh.faces.len(),
        file.triangles,
        file.vertices,
    )
}

#[test]
fn a_plane_lies_flat_looks_up_and_takes_the_whole_picture() {
    let prim = Prim::Plane {
        size: [4.0, 2.0],
        squares: [3, 2],
    };
    assert_eq!(sound(prim), (12, 6, 12, 12));
    let mesh = make(&prim).unwrap().mesh.unwrap();
    assert_eq!(bounds(&mesh), ([-2.0, 0.0, -1.0], [2.0, 0.0, 1.0]));
    for face in mesh.faces.values() {
        assert!(face.corners.iter().all(|c| c.normal == [0.0, 1.0, 0.0]));
        assert_eq!(face.corners.len(), 4);
    }
    // The picture's left is the plane's -X and its top the plane's far side (+Z).
    let uv_at = |x: f32, z: f32| {
        (mesh.faces.values().flat_map(|f| &f.corners))
            .find(|c| mesh.points[&c.point].at == [x, 0.0, z])
            .unwrap()
            .uv
    };
    assert_eq!(uv_at(-2.0, 1.0), [0.0, 0.0]);
    assert_eq!(uv_at(2.0, -1.0), [1.0, 1.0]);
    assert_eq!(
        sound(Prim::Plane {
            size: [1.0, 1.0],
            squares: [1, 1]
        }),
        (4, 1, 2, 4)
    );
}

#[test]
fn a_box_has_eight_points_six_sides_looking_out_and_the_picture_on_each() {
    let prim = Prim::Box {
        size: [2.0, 4.0, 6.0],
    };
    assert_eq!(sound(prim), (8, 6, 12, 24));
    let mesh = make(&prim).unwrap().mesh.unwrap();
    assert_eq!(bounds(&mesh), ([-1.0, -2.0, -3.0], [1.0, 2.0, 3.0]));
    let mut seen = Vec::new();
    for face in mesh.faces.values() {
        let n = face.corners[0].normal;
        assert!(face.corners.iter().all(|c| c.normal == n));
        // The side lies where its normal points: every corner at the box's edge along that axis.
        let axis = (0..3).find(|&k| n[k] != 0.0).unwrap();
        for c in &face.corners {
            assert_eq!(
                mesh.points[&c.point].at[axis],
                n[axis] * prim_half(prim)[axis]
            );
        }
        let mut uvs: Vec<[u32; 2]> = face
            .corners
            .iter()
            .map(|c| c.uv.map(f32::to_bits))
            .collect();
        uvs.sort_unstable();
        uvs.dedup();
        assert_eq!(uvs.len(), 4, "each side takes the picture's four corners");
        seen.push(n.map(|v| v as i32));
    }
    seen.sort_unstable();
    assert_eq!(
        seen,
        [
            [-1, 0, 0],
            [0, -1, 0],
            [0, 0, -1],
            [0, 0, 1],
            [0, 1, 0],
            [1, 0, 0]
        ]
    );
}

fn prim_half(prim: Prim) -> [f32; 3] {
    match prim {
        Prim::Box { size } => size.map(|s| s / 2.0),
        _ => unreachable!(),
    }
}

#[test]
fn a_cylinder_stands_on_y_with_sides_looking_out_and_ends_looking_up_and_down() {
    let prim = Prim::Cylinder {
        radius: 1.5,
        height: 4.0,
        sides: 8,
        ends: true,
    };
    // 4n - 4 triangles and 4n + 2 vertices.
    assert_eq!(sound(prim), (16, 10, 28, 34));
    let mesh = make(&prim).unwrap().mesh.unwrap();
    let (least, most) = bounds(&mesh);
    assert_eq!((least[1], most[1]), (-2.0, 2.0));
    assert!((most[0] - 1.5).abs() < 1e-6 && (least[2] + 1.5).abs() < 1e-6);
    for p in mesh.points.values() {
        let far = (p.at[0] * p.at[0] + p.at[2] * p.at[2]).sqrt();
        assert!((far - 1.5).abs() < 1e-5);
    }
    let (mut sides, mut ends) = (0, Vec::new());
    for face in mesh.faces.values() {
        if face.corners.len() == 8 {
            ends.push(face.corners[0].normal[1]);
            assert!(
                face.corners
                    .iter()
                    .all(|c| c.normal[0] == 0.0 && c.normal[2] == 0.0)
            );
            continue;
        }
        sides += 1;
        for c in &face.corners {
            let p = mesh.points[&c.point].at;
            // A side's normal points straight away from the axis.
            assert!(c.normal[1] == 0.0);
            assert!(
                (c.normal[0] * 1.5 - p[0]).abs() < 1e-5 && (c.normal[2] * 1.5 - p[2]).abs() < 1e-5
            );
            // The top of the picture is the top of the cylinder.
            assert_eq!(c.uv[1], if p[1] > 0.0 { 0.0 } else { 1.0 });
        }
    }
    ends.sort_by(f32::total_cmp);
    assert_eq!((sides, ends), (8, vec![-1.0, 1.0]));
    // Open: no ends, 2n triangles and 2n + 2 vertices (the seam's two points twice).
    let open = Prim::Cylinder {
        radius: 1.0,
        height: 1.0,
        sides: 3,
        ends: false,
    };
    assert_eq!(sound(open), (6, 3, 6, 8));
}

#[test]
fn a_sphere_is_round_looks_out_everywhere_and_wraps_the_picture_once() {
    let prim = Prim::Sphere {
        radius: 2.0,
        around: 8,
        rings: 4,
    };
    // a(r-1) + 2 points, a(r-2) + 2a faces, 2a(r-1) triangles, (a+1)(r-1) + 2a vertices.
    assert_eq!(sound(prim), (26, 32, 48, 43));
    let mesh = make(&prim).unwrap().mesh.unwrap();
    for p in mesh.points.values() {
        let far = p.at.iter().map(|v| v * v).sum::<f32>().sqrt();
        assert!((far - 2.0).abs() < 1e-5);
    }
    for face in mesh.faces.values() {
        for c in &face.corners {
            let p = mesh.points[&c.point].at;
            for k in 0..3 {
                assert!(
                    (c.normal[k] * 2.0 - p[k]).abs() < 1e-5,
                    "a normal points from the middle"
                );
            }
        }
    }
    assert_eq!(bounds(&mesh).1[1], 2.0);
    // The least: three around and two rings, six triangles.
    assert_eq!(
        sound(Prim::Sphere {
            radius: 1.0,
            around: 3,
            rings: 2
        }),
        (5, 6, 6, 10)
    );
    // The most a sphere is cut into still fits the file.
    let most = Prim::Sphere {
        radius: 1.0,
        around: MOST_AROUND,
        rings: MOST_RINGS,
    };
    let (_, _, triangles, vertices) = sound(most);
    assert!(triangles == 2 * 128 * 63 && vertices <= crate::edit::file::MOST_VERTICES);
}

#[test]
fn numbers_no_shape_can_be_made_of_are_refused_in_words() {
    let refused = |prim: Prim| {
        let said = make(&prim).unwrap_err().to_string();
        assert!(said.ends_with("Nothing was made"), "{said}");
        said
    };
    assert!(
        refused(Prim::Box {
            size: [1.0, 0.0, 1.0]
        })
        .starts_with("A box's height")
    );
    assert!(
        refused(Prim::Box {
            size: [-1.0, 1.0, 1.0]
        })
        .starts_with("A box's width")
    );
    assert!(
        refused(Prim::Box {
            size: [1.0, 1.0, f32::NAN]
        })
        .starts_with("A box's depth")
    );
    assert!(
        refused(Prim::Box {
            size: [1.0, 1.0, f32::INFINITY]
        })
        .contains("depth")
    );
    assert!(
        refused(Prim::Box {
            size: [2e5, 1.0, 1.0]
        })
        .contains("width")
    );
    assert!(
        refused(Prim::Plane {
            size: [1.0, 1.0],
            squares: [0, 1]
        })
        .contains("across")
    );
    assert!(
        refused(Prim::Plane {
            size: [1.0, 1.0],
            squares: [1, 129]
        })
        .contains("along")
    );
    let cylinder = |sides| Prim::Cylinder {
        radius: 1.0,
        height: 1.0,
        sides,
        ends: true,
    };
    assert!(refused(cylinder(2)).contains("from 3 to 128"));
    assert!(refused(cylinder(129)).contains("sides"));
    let sphere = |around, rings| Prim::Sphere {
        radius: 1.0,
        around,
        rings,
    };
    assert!(refused(sphere(2, 4)).contains("around"));
    assert!(refused(sphere(8, 1)).contains("rings"));
    assert!(
        refused(Prim::Sphere {
            radius: 0.0,
            around: 8,
            rings: 4
        })
        .contains("radius")
    );
    // A shape is written down as its kind and its numbers.
    let kept = serde_json::to_string(&cylinder(6)).unwrap();
    assert_eq!(
        kept,
        r#"{"shape":"cylinder","radius":1.0,"height":1.0,"sides":6,"ends":true}"#
    );
    assert_eq!(serde_json::from_str::<Prim>(&kept).unwrap(), cylinder(6));
    assert_eq!(
        cylinder(6).words(),
        "Cylinder of radius 1 and height 1, 6 sides, closed"
    );
}

/// Real: the item meshes of a client at hand (`SHAIYA_CORPUS_DIR`, a folder holding `data.sah`; not set, the test
/// says so and counts nothing) are wound the way the shapes here are: a face's own normal agrees with the normals
/// stored at its corners.
#[test]
fn the_real_clients_item_meshes_are_wound_the_way_these_shapes_are() {
    use crate::file_name::decode_ansi;
    use crate::sah::{Saf, Sah};
    let Some(dir) = std::env::var_os("SHAIYA_CORPUS_DIR").map(std::path::PathBuf::from) else {
        eprintln!("SKIPPED: SHAIYA_CORPUS_DIR is not set, no real mesh was counted");
        return;
    };
    let index = Sah::read(&dir.join("data.sah")).unwrap();
    let saf = Saf::open(&dir.join("data.saf")).unwrap();
    let (mut with, mut against, mut unread) = (0u32, 0u32, 0u32);
    for (path, entry) in index.files() {
        if !decode_ansi(&path).to_ascii_lowercase().ends_with(".3do") {
            continue;
        }
        let Ok(mesh) = saf
            .read(entry.offset, entry.size)
            .map_err(|_| ())
            .and_then(|bytes| take(Kind::Item, &bytes).map_err(|_| ()))
        else {
            unread += 1;
            continue;
        };
        let mut agree = 0f64;
        for face in mesh.faces.values() {
            let n = looks(&at(&mesh, face));
            for c in &face.corners {
                let dot: f64 = (0..3).map(|k| n[k] * f64::from(c.normal[k])).sum();
                if dot.is_finite() {
                    agree += dot;
                }
            }
        }
        if agree >= 0.0 {
            with += 1
        } else {
            against += 1
        }
    }
    eprintln!(
        "item meshes wound with their normals: {with}; against: {against}; not read: {unread}"
    );
    assert!(
        with + against > 0,
        "the client holds no item mesh that was read"
    );
    assert!(with > against * 20, "{with} with, {against} against");
}
