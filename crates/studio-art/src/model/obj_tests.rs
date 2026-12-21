#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::path::PathBuf;

use super::*;

fn fixtures() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/obj")
}

fn fixture(name: &str) -> Vec<u8> {
    std::fs::read(fixtures().join(name)).unwrap()
}

fn decode_fixture(name: &str) -> Result<ObjModel> {
    decode(&fixture(name), &mut |path: &str| {
        std::fs::read(fixtures().join(path))
    })
}

fn error(bytes: &[u8]) -> String {
    match parse(bytes) {
        Ok(_) => panic!("refused"),
        Err(e) => e.to_string(),
    }
}

#[test]
fn a_quad_is_two_triangles_in_the_clients_space_with_its_picture() {
    let made = decode_fixture("quad.obj").unwrap();
    assert_eq!(made.parts.len(), 1);
    let part = &made.parts[0];
    assert_eq!(part.name, "quad/stone");
    assert_eq!(part.picture, "stone.png times the colour 0.8 0.8 0.8");
    assert_eq!((part.image.width, part.image.height), (4, 4));
    // The picture's [200, 100, 7] times the .mtl's Kd 0.8.
    assert_eq!(&part.image.rgba[..4], &[160, 80, 6, 255]);
    let mesh = &part.mesh;
    assert_eq!(mesh.positions.len(), 12);
    // Fanned from corner 0, each triangle turned back for the client's winding.
    assert_eq!(mesh.indices, vec![0, 2, 1, 0, 3, 2]);
    // Z turned over: the +Z normal faces -Z.
    assert_eq!(&mesh.normals[..3], &[0.0, 0.0, -1.0]);
    // The picture's bottom row (vt 0) is the last row.
    assert_eq!(&mesh.uvs[..2], &[0.0, 1.0]);
    assert_eq!(&mesh.uvs[4..6], &[1.0, 0.0]);
    assert!(made.notes.is_empty(), "{:?}", made.notes);
}

#[test]
fn negative_indices_and_groups_make_parts_with_normals_from_their_faces() {
    let made = decode_fixture("negative.obj").unwrap();
    let names: Vec<_> = made.parts.iter().map(|p| p.name.as_str()).collect();
    assert_eq!(names, ["first", "second"]);
    let (first, second) = (&made.parts[0].mesh, &made.parts[1].mesh);
    assert_eq!(
        first.positions,
        vec![0.0, 0.0, -0.0, 1.0, 0.0, -0.0, 0.0, 1.0, -0.0]
    );
    assert_eq!(first.indices, vec![0, 2, 1]);
    // Wound counter-clockwise about +Z in the file: its normal, turned over, is -Z.
    for n in first.normals.as_chunks::<3>().0 {
        assert_eq!(n, &[0.0, 0.0, -1.0]);
    }
    assert_eq!(
        (second.positions.len() / 3, second.indices.len() / 3),
        (4, 2)
    );
    assert_eq!(&second.positions[..3], &[0.0, 0.0, -1.0]);
    assert!(second.uvs.iter().all(|&x| x == 0.0 || x == 1.0));
    assert_eq!(made.parts[0].picture, "white");
}

#[test]
fn a_missing_mtl_is_said_and_its_parts_are_white() {
    let made = decode_fixture("missing_mtl.obj").unwrap();
    assert!(
        made.notes.iter().any(|n| n.contains("gone.mtl")),
        "{:?}",
        made.notes
    );
    let part = &made.parts[0];
    assert_eq!(part.picture, "white");
    assert_eq!(part.image.rgba, vec![255, 255, 255, 255]);
}

#[test]
fn a_malformed_line_is_refused_with_its_number() {
    let why = error(&fixture("malformed.obj"));
    assert!(why.contains("line 3") && why.contains("\"two\""), "{why}");
}

#[test]
fn indices_outside_what_was_given_are_refused() {
    let base = "v 0 0 0\nv 1 0 0\nv 0 1 0\n";
    for (face, bad) in [
        ("f 1 2 4", "vertex 4"),
        ("f 1 2 -4", "vertex -4"),
        ("f 0 1 2", "vertex 0"),
        ("f 1/1 2 3", "texture coordinate 1"),
        ("f 1//1 2 3", "normal 1"),
    ] {
        let why = error(format!("{base}{face}\n").as_bytes());
        assert!(why.contains("line 4") && why.contains(bad), "{face}: {why}");
    }
    assert!(error(b"v 0 0 0\nf 1 1\n").contains("line 2"));
    assert!(error(b"v 0 0\n").contains("line 1"));
    assert!(error(b"v 0 0 0\nv 1 0 0\nv 0 1 0\nf 1/2/3/4 2 3\n").contains("line 4"));
    assert!(error(b"v 0 0 0\n").contains("no face"));
}

#[test]
fn the_mtl_reads_colours_options_and_names_with_spaces() {
    let m = parse_mtl(b"newmtl a\nKd 2 0.5 0\nnewmtl b\nmap_Kd -s 1 1 1 tex.png\nnewmtl c\nmap_Kd my tex\\x.png\n").unwrap();
    assert_eq!(m["a"].colour, Some([1.0, 0.5, 0.0]));
    assert_eq!(m["b"].map.as_deref(), Some("tex.png"));
    assert_eq!(m["c"].map.as_deref(), Some("my tex/x.png"));
    assert!(parse_mtl(b"Kd 1 1 1\n").is_err());
}

#[test]
fn only_files_beside_the_obj_are_read() {
    assert_eq!(beside("tex/a.png").unwrap(), "tex/a.png");
    for bad in [
        "../a.png",
        "a/../../b.png",
        "/etc/a.png",
        "C:/a.png",
        "C:\\a.png",
        "",
    ] {
        assert!(beside(bad).is_err(), "{bad}");
    }
    let obj = b"mtllib ../up.mtl\nv 0 0 0\nv 1 0 0\nv 0 1 0\nf 1 2 3\n";
    assert!(
        decode(obj, &mut |_: &str| -> std::io::Result<Vec<u8>> {
            panic!("read outside")
        })
        .is_err()
    );
}

#[test]
fn a_concave_face_is_cut_by_its_ears_not_fanned() {
    // An arrowhead whose reflex corner is its last: a fan from its first would cover the notch.
    let arrow = [
        [0.0, 0.0, 0.0],
        [1.0, 3.0, 0.0],
        [2.0, 0.0, 0.0],
        [1.0, 1.0, 0.0],
    ];
    let cut = ears(&arrow);
    assert_eq!(cut.len(), 2);
    let area = |[a, b, c]: [usize; 3]| {
        let (p, q, r) = (arrow[a], arrow[b], arrow[c]);
        ((q[0] - p[0]) * (r[1] - p[1]) - (q[1] - p[1]) * (r[0] - p[0])) / 2.0
    };
    // Both triangles turn the polygon's way, and together cover its area (2), not more.
    let polygon: f32 = -2.0;
    assert!(cut.iter().all(|t| area(*t) < 0.0), "{cut:?}");
    assert!(
        (cut.iter().map(|t| area(*t)).sum::<f32>() - polygon).abs() < 1e-6,
        "{cut:?}"
    );
    // The same on another plane, and through an .obj: an L of six corners is four triangles inside it.
    let l = b"v 0 0 0\nv 0 0 2\nv 0 1 2\nv 0 1 1\nv 0 2 1\nv 0 2 0\nf 1 2 3 4 5 6\n";
    let parsed = parse(l).unwrap();
    let indices = &parsed.parts[0].indices;
    assert_eq!(indices.len(), 12);
    let corner = |i: u32| {
        let p = &parsed.parts[0].positions[i as usize * 3..][..3];
        [p[1], p[2]]
    };
    for t in indices.chunks(3) {
        let [a, b, c] = [corner(t[0]), corner(t[1]), corner(t[2])];
        let middle = [(a[0] + b[0] + c[0]) / 3.0, (a[1] + b[1] + c[1]) / 3.0];
        // The L leaves out the square above y 1 and past z 1.
        assert!(
            !(middle[0] > 1.0 && middle[1] > 1.0),
            "{t:?} lies in the notch"
        );
    }
    // A convex polygon is still a fan from its first corner.
    let square = [
        [0.0, 0.0, 0.0],
        [1.0, 0.0, 0.0],
        [1.0, 1.0, 0.0],
        [0.0, 1.0, 0.0],
    ];
    assert_eq!(ears(&square), [[0, 1, 2], [0, 2, 3]]);
}

#[test]
fn an_obj_as_a_glb_is_the_model_the_obj_reader_gives() {
    use crate::model::glb::{GlbKind, decode as decode_glb};
    for name in ["quad.obj", "negative.obj"] {
        let direct = decode_fixture(name).unwrap();
        let mut open = |path: &str| std::fs::read(fixtures().join(path));
        let (glb, notes) = to_glb(&fixture(name), &mut open).unwrap();
        assert_eq!(notes, direct.notes);
        let through = decode_glb(&glb, GlbKind::Static).unwrap();
        assert_eq!(through.parts.len(), direct.parts.len(), "{name}");
        for (is, wanted) in through.parts.iter().zip(&direct.parts) {
            // The same vertices in the same order: positions, normals, UVs and triangles, in the client's space.
            for (a, b) in [
                (&is.mesh.positions, &wanted.mesh.positions),
                (&is.mesh.normals, &wanted.mesh.normals),
                (&is.mesh.uvs, &wanted.mesh.uvs),
            ] {
                assert_eq!(a.len(), b.len(), "{name}");
                assert!(
                    a.iter().zip(b).all(|(x, y)| (x - y).abs() < 1e-6),
                    "{name}: {a:?} {b:?}"
                );
            }
            assert_eq!(is.mesh.indices, wanted.mesh.indices, "{name}");
            assert_eq!(*is.image, *wanted.image, "{name}");
        }
    }
    // A file with no face has nothing to give.
    let mut none = |_: &str| Err(std::io::Error::from(ErrorKind::NotFound));
    assert!(to_glb(b"v 0 0 0\n", &mut none).is_err());
}
