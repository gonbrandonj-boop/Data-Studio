//! An `.fbx` the studio writes is read back, by the reader every other `.fbx` goes through, as the model it was
//! written from: the same triangles on the same pictures, and every vertex where its bones take it at every frame.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::io::{Error, ErrorKind};
use std::path::Path;

use serde_json::{Value, json};

use super::{angles, turn_matrix, write};
use crate::model::anim::sample_frame;
use crate::model::fbx::tests::{near, triangles};
use crate::model::glb::read::read_glb;
use crate::model::glb::tests::{glb, model};
use crate::model::glb::{GlbClip, GlbKind, GlbModel, decode};
use crate::model::skin::skin_mesh;
use crate::model::{fbx, obj};

/// `whole` as an `.fbx` and back as a `.glb`'s model; what the `.fbx` was said to lose, and its text.
fn there_and_back(whole: &[u8], kind: GlbKind) -> (GlbModel, Vec<String>, String) {
    let made = write(whole, "thing").unwrap();
    assert_eq!(made.files[0].0, "thing.fbx");
    let mut open = |name: &str| match made.files.iter().find(|(n, _)| n == name) {
        Some((_, bytes)) => Ok(bytes.clone()),
        None => Err(Error::from(ErrorKind::NotFound)),
    };
    let back = fbx::to_glb(&made.files[0].1, &mut open).unwrap();
    assert!(
        !back
            .notes
            .iter()
            .any(|n| n.contains("left out") || n.contains("is not beside")),
        "{:?}",
        back.notes
    );
    let text = String::from_utf8(made.files[0].1.clone()).unwrap();
    (decode(&back.glb, kind).unwrap(), made.lost, text)
}

/// The `.glb` of the two quads of `two.obj`, each of its own material and picture.
pub(crate) fn two_quads() -> Vec<u8> {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/obj");
    let mut open = |name: &str| std::fs::read(folder.join(name));
    let source = std::fs::read(folder.join("two.obj")).unwrap();
    obj::to_glb(&source, &mut open).unwrap().0
}

/// `whole` with its JSON changed by `change`.
fn changed(whole: &[u8], change: impl FnOnce(&mut Value)) -> Vec<u8> {
    let doc = read_glb(whole).unwrap();
    let mut gltf = doc.gltf.clone();
    change(&mut gltf);
    glb(gltf, doc.bin)
}

#[test]
fn a_mesh_of_two_materials_comes_back_with_its_triangles_and_pictures() {
    let whole = two_quads();
    let was = decode(&whole, GlbKind::Static).unwrap();
    let (is, lost, text) = there_and_back(&whole, GlbKind::Static);
    assert!(lost.is_empty(), "{lost:?}");
    assert_eq!(is.parts.len(), 2);
    for (a, b) in is.parts.iter().zip(&was.parts) {
        assert_eq!(triangles(&a.mesh), triangles(&b.mesh));
        // A corner two triangles share is one vertex again, though the file says its normal at each of them.
        assert_eq!(a.mesh.positions.len(), b.mesh.positions.len());
        assert_eq!(a.image, b.image);
        assert_eq!(a.alpha, b.alpha);
        // A normal a corner, as it was.
        assert!(
            a.mesh
                .normals
                .chunks(3)
                .all(|n| near(n, &b.mesh.normals[..3]))
        );
    }
    // The file says what space it is in, and names its pictures beside it.
    assert!(text.starts_with("; FBX 7.4.0 project file"));
    assert!(text.contains("P: \"UnitScaleFactor\", \"double\", \"Number\", \"\",100"));
    assert!(text.contains("RelativeFilename: \"thing_0.png\""), "{text}");
}

#[test]
fn a_cut_out_picture_stays_cut_out() {
    let whole = changed(&two_quads(), |gltf| {
        gltf["materials"][1]["alphaMode"] = json!("MASK");
        gltf["materials"][1]["alphaCutoff"] = json!(0.01);
    });
    let was = decode(&whole, GlbKind::Static).unwrap();
    assert_eq!([was.parts[0].alpha, was.parts[1].alpha], [1, 0]);
    let (is, _, _) = there_and_back(&whole, GlbKind::Static);
    assert_eq!([is.parts[0].alpha, is.parts[1].alpha], [1, 0]);
    // At the game's own level, as an .fbx names none: the picture is not cut any further on the way back.
    let made = write(&whole, "thing").unwrap();
    let mut open = |name: &str| {
        let found = made.files.iter().find(|(n, _)| n == name);
        found
            .map(|(_, bytes)| bytes.clone())
            .ok_or_else(|| Error::from(ErrorKind::NotFound))
    };
    let back = fbx::to_glb(&made.files[0].1, &mut open).unwrap();
    let gltf = read_glb(&back.glb).unwrap().gltf.clone();
    let cuts: Vec<_> = (gltf["materials"].as_array().unwrap().iter())
        .map(|m| m.get("alphaCutoff").and_then(Value::as_f64))
        .collect();
    assert_eq!(cuts, [None, Some(0.01)]);
}

/// A vertex no triangle names is written, and said: read back by its faces, the mesh is without it.
#[test]
fn a_vertex_no_triangle_uses_is_said() {
    let whole = changed(&two_quads(), |gltf| {
        // The first quad loses its second triangle, and with it the one corner only that triangle had.
        let indices = gltf["meshes"][0]["primitives"][0]["indices"]
            .as_u64()
            .unwrap() as usize;
        let count = gltf["accessors"][indices]["count"].as_u64().unwrap();
        gltf["accessors"][indices]["count"] = json!(count - 3);
    });
    let (is, lost, _) = there_and_back(&whole, GlbKind::Static);
    assert_eq!(lost.len(), 1, "{lost:?}");
    assert!(
        lost[0].starts_with("1 vertex no triangle uses: the .fbx holds it"),
        "{lost:?}"
    );
    let was = decode(&whole, GlbKind::Static).unwrap();
    assert_eq!(
        is.parts[0].mesh.positions.len() + 3,
        was.parts[0].mesh.positions.len()
    );
    let said = crate::model::glb::to_obj::write(&whole, "thing")
        .unwrap()
        .lost;
    assert!(
        said.iter()
            .any(|l| l.starts_with("1 vertex no triangle uses: the .obj")),
        "{said:?}"
    );
}

/// The skinned triangle of the `.glb` tests, its lower bone also turning far between two keys a second apart.
fn walking() -> Vec<u8> {
    let (mut gltf, mut bin) = model("walk");
    let half = std::f32::consts::FRAC_1_SQRT_2;
    // No turn, then 170 degrees about a line between the axes: more than any three angles blend to on a straight path.
    let (s, c) = 85f32.to_radians().sin_cos();
    let turns = [0.0, 0.0, 0.0, 1.0, s * half, 0.0, s * half, c];
    let at = bin.len();
    bin.extend(turns.iter().flat_map(|v| v.to_le_bytes()));
    let views = gltf["bufferViews"].as_array_mut().unwrap();
    views.push(json!({ "buffer": 0, "byteOffset": at, "byteLength": 32 }));
    let view = views.len() - 1;
    let accessors = gltf["accessors"].as_array_mut().unwrap();
    accessors
        .push(json!({ "bufferView": view, "count": 2, "type": "VEC4", "componentType": 5126 }));
    let output = accessors.len() - 1;
    let animation = &mut gltf["animations"][0];
    animation["samplers"]
        .as_array_mut()
        .unwrap()
        .push(json!({ "input": 6, "output": output }));
    animation["channels"]
        .as_array_mut()
        .unwrap()
        .push(json!({ "sampler": 1, "target": { "node": 0, "path": "rotation" } }));
    glb(gltf, &bin)
}

#[test]
fn a_skinned_model_plays_from_its_fbx_as_it_played() {
    let whole = walking();
    let was = decode(&whole, GlbKind::Entity).unwrap();
    let (is, _, text) = there_and_back(&whole, GlbKind::Entity);
    assert!(text.contains("\"LimbNode\""));
    assert!(text.contains("Pose::BindPose"));
    assert_eq!(is.bones.len(), was.bones.len());
    assert_eq!(is.clips.len(), 1);
    assert_eq!(is.clips[0].name, "walk");
    let (clip, old) = (&is.clips[0].animation, &was.clips[0].animation);
    assert_eq!(clip.last_frame, old.last_frame);
    assert_eq!(clip.last_frame, 30);
    let (part, before) = (&is.parts[0], &was.parts[0]);
    assert_eq!(part.mesh.indices, before.mesh.indices);
    assert_eq!(part.mesh.positions.len(), before.mesh.positions.len());
    for frame in 0..=clip.last_frame {
        let frame = frame as f32;
        let now = skin_mesh(&part.mesh, &part.palette, &sample_frame(clip, frame)).unwrap();
        let then = skin_mesh(&before.mesh, &before.palette, &sample_frame(old, frame)).unwrap();
        assert!(
            near(&now.positions, &then.positions),
            "frame {frame}: {:?} is not {:?}",
            now.positions,
            then.positions
        );
        assert!(near(&now.normals, &then.normals), "frame {frame}");
    }
    // The clip does move it: the check above is no comparison of two models standing still.
    let first = skin_mesh(&part.mesh, &part.palette, &sample_frame(clip, 0.0)).unwrap();
    let middle = skin_mesh(&part.mesh, &part.palette, &sample_frame(clip, 15.0)).unwrap();
    assert!(!near(&first.positions, &middle.positions));
}

#[test]
fn three_angles_are_the_turn_they_were_made_of_and_follow_one_another() {
    let turn = |x: f64, y: f64, z: f64| {
        // About X, then Y, then Z, as an .fbx node turns.
        let (x, y, z) = (x.to_radians(), y.to_radians(), z.to_radians());
        let about = |axis: usize, a: f64| {
            let mut q = [0.0, 0.0, 0.0, (a / 2.0).cos()];
            q[axis] = (a / 2.0).sin();
            q
        };
        let times = |a: [f64; 4], b: [f64; 4]| {
            [
                a[3] * b[0] + a[0] * b[3] + a[1] * b[2] - a[2] * b[1],
                a[3] * b[1] - a[0] * b[2] + a[1] * b[3] + a[2] * b[0],
                a[3] * b[2] + a[0] * b[1] - a[1] * b[0] + a[2] * b[3],
                a[3] * b[3] - a[0] * b[0] - a[1] * b[1] - a[2] * b[2],
            ]
        };
        times(about(2, z), times(about(1, y), about(0, x)))
    };
    let same = |a: [f64; 4], b: [f64; 4]| {
        let (a, b) = (turn_matrix(a), turn_matrix(b));
        a.iter()
            .flatten()
            .zip(b.iter().flatten())
            .all(|(x, y)| (x - y).abs() < 1e-9)
    };
    for given in [
        [0.0, 0.0, 0.0],
        [30.0, -45.0, 60.0],
        [170.0, 80.0, -170.0],
        [10.0, 90.0, 20.0],
        [-35.0, -90.0, 5.0],
        [200.0, 130.0, -75.0],
    ] {
        let q = turn(given[0], given[1], given[2]);
        let found = angles(q, [0.0; 3]);
        assert!(
            same(turn(found[0], found[1], found[2]), q),
            "{given:?} came back as {found:?}"
        );
    }
    // Twice round about Z in steps of 20 degrees: the angle goes on, and never jumps back by a whole turn.
    let mut last = [0.0; 3];
    for step in 1..=36 {
        let wanted = f64::from(step) * 20.0;
        last = angles(turn(0.0, 0.0, wanted), last);
        assert!(
            (last[2] - wanted).abs() < 1e-6 && last[0].abs() < 1e-6,
            "{wanted}: {last:?}"
        );
    }
}

#[test]
fn what_an_fbx_cannot_hold_is_refused_or_said() {
    let refusal = |whole: &[u8]| match write(whole, "thing") {
        Ok(_) => panic!("written"),
        Err(e) => e.to_string(),
    };
    let curved = changed(&walking(), |gltf| {
        gltf["animations"][0]["samplers"][0]["interpolation"] = json!("CUBICSPLINE");
    });
    assert!(refusal(&curved).contains("CUBICSPLINE keys is not written"));
    let placed = changed(&walking(), |gltf| {
        gltf["nodes"][1] =
            json!({ "name": "bone1", "matrix": [1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 0, 2, 0, 1] });
    });
    assert!(refusal(&placed).contains("placed by a matrix"));
    assert!(
        refusal(b"not a model").starts_with("GLB"),
        "{}",
        refusal(b"not a model")
    );

    // What only the studio's own .glb keeps is said to be left behind.
    let marked = changed(&walking(), |gltf| {
        gltf["animations"][0]["extras"] = json!({ "STUDIO_bind": [] });
        gltf["meshes"][0]["extras"] = json!({ "STUDIO_game_winding": true });
        gltf["materials"][0]["pbrMetallicRoughness"]["baseColorFactor"] = json!([1, 0, 1, 0.25]);
    });
    let lost = write(&marked, "thing").unwrap().lost;
    assert_eq!(lost.len(), 3, "{lost:?}");
    assert!(
        lost[0].contains("start pose")
            && lost[1].contains("game's own order")
            && lost[2].contains("see-through")
    );
    // A name cannot break out of its quotes.
    let named = changed(&walking(), |gltf| {
        gltf["nodes"][0]["name"] = json!("a\"\n\tC: \"OO\",1,2")
    });
    let text = String::from_utf8(write(&named, "thing").unwrap().files[0].1.clone()).unwrap();
    assert!(
        text.contains("\"Model::a\tC OO,1,2\"") || text.contains("\"Model::aC OO,1,2\""),
        "{text}"
    );
}

/// [`walking`] with a second clip: "walk" turns the lower bone and moves the upper; "run" moves the lower bone, which
/// rests away from the origin.
fn two_takes() -> Vec<u8> {
    let doc_bytes = walking();
    let doc = read_glb(&doc_bytes).unwrap();
    let (mut gltf, mut bin) = (doc.gltf.clone(), doc.bin.to_vec());
    let at = bin.len();
    bin.extend(
        [7.0f32, 8.0, 9.0, 7.5, 8.5, 9.5]
            .iter()
            .flat_map(|v| v.to_le_bytes()),
    );
    let views = gltf["bufferViews"].as_array_mut().unwrap();
    views.push(json!({ "buffer": 0, "byteOffset": at, "byteLength": 24 }));
    let view = views.len() - 1;
    let accessors = gltf["accessors"].as_array_mut().unwrap();
    accessors
        .push(json!({ "bufferView": view, "count": 2, "type": "VEC3", "componentType": 5126 }));
    let output = accessors.len() - 1;
    gltf["nodes"][0]["translation"] = json!([0.5, 0.25, -0.125]);
    gltf["animations"].as_array_mut().unwrap().push(json!({
        "name": "run",
        "channels": [{ "sampler": 0, "target": { "node": 0, "path": "translation" } }],
        "samplers": [{ "input": 6, "output": output }]
    }));
    glb(gltf, &bin)
}

/// Every bone of `now` at `frame` is where `then` has it at `frame + later`.
fn same_pose(now: &GlbClip, then: &GlbClip, frame: u32, later: u32) {
    let a = sample_frame(&now.animation, frame as f32);
    let b = sample_frame(&then.animation, (frame + later) as f32);
    for (bone, (x, y)) in a.joints.iter().zip(&b.joints).enumerate() {
        assert!(
            near(&x.global, &y.global),
            "{} frame {frame} bone {bone}: {:?} is not {:?}",
            then.name,
            x.global,
            y.global
        );
    }
}

/// A take that does not key a property another take keys leaves it as the file has it. (The library, asked for it,
/// hands out the next bone's curve of that name: here the upper bone's movement to the lower bone.)
#[test]
fn a_bone_one_clip_moves_and_another_leaves_stays_at_rest_in_the_other() {
    let whole = two_takes();
    let was = decode(&whole, GlbKind::Entity).unwrap();
    let (is, _, _) = there_and_back(&whole, GlbKind::Entity);
    assert_eq!(is.clips.len(), 2);
    for (now, then) in is.clips.iter().zip(&was.clips) {
        assert_eq!(now.name, then.name);
        assert_eq!(now.animation.last_frame, then.animation.last_frame);
        for frame in 0..=then.animation.last_frame {
            same_pose(now, then, frame, 0);
        }
    }
}

/// A take that starts half a second into its curves, as a modelling program's takes of one long timeline do, is
/// that part of them, moved to start at 0.
#[test]
fn a_take_that_starts_late_is_cut_to_its_own_time() {
    let whole = two_takes();
    let was = decode(&whole, GlbKind::Entity).unwrap();
    let made = write(&whole, "thing").unwrap();
    let text = String::from_utf8(made.files[0].1.clone()).unwrap();
    // Frame 15 of 30 a second, in an .fbx's own time; the first take written is "walk".
    let start = "P: \"LocalStart\", \"KTime\", \"Time\", \"\",0";
    assert_eq!(text.matches(start).count(), 2);
    let late = text.replacen(
        start,
        "P: \"LocalStart\", \"KTime\", \"Time\", \"\",23093079000",
        1,
    );
    let mut open = |_: &str| Err(Error::from(ErrorKind::NotFound));
    let back = fbx::to_glb(late.as_bytes(), &mut open).unwrap();
    let is = decode(&back.glb, GlbKind::Entity).unwrap();
    assert_eq!(
        (is.clips[0].name.as_str(), is.clips[0].animation.last_frame),
        ("walk", 15)
    );
    assert_eq!(
        (is.clips[1].name.as_str(), is.clips[1].animation.last_frame),
        ("run", 30)
    );
    for frame in 0..=15 {
        same_pose(&is.clips[0], &was.clips[0], frame, 15);
    }
    for frame in 0..=30 {
        same_pose(&is.clips[1], &was.clips[1], frame, 0);
    }
}
