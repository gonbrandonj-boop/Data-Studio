//! `.fbx` files written here as text, as a modelling program lays them out (Z up, centimetres), read through ufbx and
//! the `.glb` reader, and held to numbers worked out by hand: where a point lands, which way a face looks, where a
//! picture's corner is, and where a bone carries a vertex at three moments of a clip.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::io::{Error, ErrorKind};

use super::to_glb;
use crate::model::anim::sample_frame;
use crate::model::glb::{GlbKind, GlbModel, decode};
use crate::model::skin_mesh;
use crate::texture::codec::encode_png;

/// One second in an FBX file's time.
const SECOND: i64 = 46_186_158_000;

/// The start of a text FBX: version 7.4, Z up, -Y to the front (as Blender and 3ds Max have it), `unit` centimetres a unit.
fn header(unit: f64) -> String {
    format!(
        r#"; FBX 7.4.0 project file
FBXHeaderExtension:  {{
	FBXHeaderVersion: 1003
	FBXVersion: 7400
	Creator: "a test"
}}
GlobalSettings:  {{
	Version: 1000
	Properties70:  {{
		P: "UpAxis", "int", "Integer", "",2
		P: "UpAxisSign", "int", "Integer", "",1
		P: "FrontAxis", "int", "Integer", "",1
		P: "FrontAxisSign", "int", "Integer", "",-1
		P: "CoordAxis", "int", "Integer", "",0
		P: "CoordAxisSign", "int", "Integer", "",1
		P: "UnitScaleFactor", "double", "Number", "",{unit}
	}}
}}
"#
    )
}

fn list<T: std::fmt::Display>(values: &[T]) -> String {
    let words: Vec<String> = values.iter().map(T::to_string).collect();
    format!("*{} {{\n\t\t\ta: {}\n\t\t}}", values.len(), words.join(","))
}

/// A mesh's geometry: polygons of `corners` (the last corner of each negative, less one, as the format ends a polygon),
/// a normal and a UV a corner, a material a polygon.
fn geometry(
    id: u32,
    points: &[f64],
    corners: &[i32],
    normals: &[f64],
    uvs: &[f64],
    materials: &[i32],
) -> String {
    let uv_index: Vec<usize> = (0..uvs.len() / 2).collect();
    format!(
        r#"	Geometry: {id}, "Geometry::Shape", "Mesh" {{
		Vertices: {}
		PolygonVertexIndex: {}
		GeometryVersion: 124
		LayerElementNormal: 0 {{
			Version: 101
			Name: ""
			MappingInformationType: "ByPolygonVertex"
			ReferenceInformationType: "Direct"
			Normals: {}
		}}
		LayerElementUV: 0 {{
			Version: 101
			Name: "UVMap"
			MappingInformationType: "ByPolygonVertex"
			ReferenceInformationType: "IndexToDirect"
			UV: {}
			UVIndex: {}
		}}
		LayerElementMaterial: 0 {{
			Version: 101
			Name: ""
			MappingInformationType: "ByPolygon"
			ReferenceInformationType: "IndexToDirect"
			Materials: {}
		}}
		Layer: 0 {{
			Version: 100
			LayerElement:  {{
				Type: "LayerElementNormal"
				TypedIndex: 0
			}}
			LayerElement:  {{
				Type: "LayerElementUV"
				TypedIndex: 0
			}}
			LayerElement:  {{
				Type: "LayerElementMaterial"
				TypedIndex: 0
			}}
		}}
	}}
"#,
        list(points),
        list(corners),
        list(normals),
        list(uvs),
        list(&uv_index),
        list(materials),
    )
}

/// A node: `kind` is `Mesh`, `Null` or `LimbNode`.
fn model(id: u32, name: &str, kind: &str, at: [f64; 3]) -> String {
    format!(
        r#"	Model: {id}, "Model::{name}", "{kind}" {{
		Version: 232
		Properties70:  {{
			P: "Lcl Translation", "Lcl Translation", "", "A",{},{},{}
		}}
	}}
"#,
        at[0], at[1], at[2]
    )
}

fn connect(child: u32, parent: u32) -> String {
    format!("\tC: \"OO\",{child},{parent}\n")
}

fn connect_to(child: u32, parent: u32, property: &str) -> String {
    format!("\tC: \"OP\",{child},{parent}, \"{property}\"\n")
}

fn file(unit: f64, objects: &str, connections: &str) -> Vec<u8> {
    format!(
        "{}Objects:  {{\n{objects}}}\nConnections:  {{\n{connections}}}\n",
        header(unit)
    )
    .into_bytes()
}

/// A 2 by 2 picture with a different colour in each corner; the top left is red.
pub(crate) fn picture() -> Vec<u8> {
    let rgba = [
        [255, 0, 0, 255],
        [0, 255, 0, 255],
        [0, 0, 255, 255],
        [255, 255, 0, 255],
    ];
    encode_png(2, 2, &rgba.concat()).unwrap()
}

/// Two triangles of a wall and one apart from it, in centimetres, the wall drawn with a picture named by a path of
/// another computer and the other in plain red. The node stands 50 up.
pub(crate) fn wall() -> Vec<u8> {
    let points = [
        0.0, 0.0, 0.0, 200.0, 0.0, 0.0, 200.0, 0.0, 100.0, 0.0, 0.0, 100.0, // the wall
        0.0, 300.0, 0.0, 100.0, 300.0, 0.0, 0.0, 300.0, 50.0, // the one apart
    ];
    let corners = [0, 1, -3, 0, 2, -4, 4, 5, -7];
    let normals = [0.0, -1.0, 0.0].repeat(9);
    let uvs = [
        0.0, 0.0, 1.0, 0.0, 1.0, 1.0, 0.0, 0.0, 1.0, 1.0, 0.0, 1.0, 0.25, 0.25, 0.75, 0.25, 0.25,
        0.75,
    ];
    let objects = [
        geometry(100, &points, &corners, &normals, &uvs, &[0, 0, 1]),
        model(200, "Wall", "Mesh", [0.0, 0.0, 50.0]),
        r#"	Material: 300, "Material::Painted", "" {
		Version: 102
		ShadingModel: "phong"
		Properties70:  {
			P: "DiffuseColor", "Color", "", "A",0.8,0.8,0.8
		}
	}
	Material: 301, "Material::Red", "" {
		Version: 102
		ShadingModel: "phong"
		Properties70:  {
			P: "DiffuseColor", "Color", "", "A",1,0,0
		}
	}
	Texture: 400, "Texture::paint", "" {
		Type: "TextureVideoClip"
		Version: 202
		TextureName: "Texture::paint"
		FileName: "C:\art\wall\paint.png"
		RelativeFilename: "..\wall\paint.png"
	}
"#
        .to_owned(),
    ]
    .concat();
    let connections = [
        connect(200, 0),
        connect(100, 200),
        connect(300, 200),
        connect(301, 200),
        connect_to(400, 300, "DiffuseColor"),
    ]
    .concat();
    file(1.0, &objects, &connections)
}

/// Reads `fbx` with the picture `paint.png` beside it; what was asked for beside it too.
fn read(fbx: &[u8], kind: GlbKind) -> (GlbModel, Vec<String>, Vec<String>) {
    let mut asked = Vec::new();
    let mut open = |name: &str| {
        asked.push(name.to_owned());
        match name {
            "paint.png" => Ok(picture()),
            _ => Err(Error::from(ErrorKind::NotFound)),
        }
    };
    let made = to_glb(fbx, &mut open).unwrap();
    (decode(&made.glb, kind).unwrap(), made.notes, asked)
}

pub(crate) fn near(is: &[f32], wanted: &[f32]) -> bool {
    is.len() == wanted.len() && is.iter().zip(wanted).all(|(a, b)| (a - b).abs() < 1e-4)
}

/// Each triangle of `mesh` as its three corners' position and UV, in the order drawn; sorted, so that two meshes of the
/// same triangles compare equal whatever the order of their vertices.
pub(crate) fn triangles(mesh: &crate::model::PreviewMesh) -> Vec<Vec<[f32; 5]>> {
    let corner = |i: u32| {
        let (p, t) = (i as usize * 3, i as usize * 2);
        [
            mesh.positions[p],
            mesh.positions[p + 1],
            mesh.positions[p + 2],
            mesh.uvs[t],
            mesh.uvs[t + 1],
        ]
    };
    let key = |c: &[f32; 5]| c.map(|x| (x * 1000.0).round() as i64);
    let mut out: Vec<Vec<[f32; 5]>> = mesh
        .indices
        .chunks(3)
        .map(|t| {
            let mut corners: Vec<[f32; 5]> = t.iter().map(|i| corner(*i)).collect();
            // Turned to start at its least corner: the order around the triangle is kept.
            let least = (0..3).min_by_key(|i| key(&corners[*i])).unwrap();
            corners.rotate_left(least);
            corners
        })
        .collect();
    out.sort_by_key(|t| t.iter().map(key).collect::<Vec<_>>());
    out
}

#[test]
fn a_z_up_centimetre_file_lands_where_a_glb_of_the_same_model_does() {
    let (made, notes, asked) = read(&wall(), GlbKind::Static);
    // The picture is asked for by its file name alone: no folder of the file's own path is opened.
    assert_eq!(asked, ["paint.png"]);
    assert!(notes[0].contains("FBX 7400 (text)"), "{notes:?}");
    assert!(notes[0].contains("0.01 m"), "{notes:?}");
    assert_eq!(made.parts.len(), 2);

    // The same model as a .glb would give it: metres, Y up, the picture's first row at the top; read by the same reader.
    let mut pack = crate::model::glb::pack::Pack::default();
    let paint = pack.picture(&picture(), "image/png");
    let wall_points = [
        0.0, 0.5, 0.0, 2.0, 0.5, 0.0, 2.0, 1.5, 0.0, 0.0, 0.5, 0.0, 2.0, 1.5, 0.0, 0.0, 1.5, 0.0f32,
    ];
    let wall_uvs = [
        0.0, 1.0, 1.0, 1.0, 1.0, 0.0, 0.0, 1.0, 1.0, 0.0, 0.0, 0.0f32,
    ];
    let apart_points = [0.0, 0.5, -3.0, 1.0, 0.5, -3.0, 0.0, 1.0, -3.0f32];
    let apart_uvs = [0.25, 0.75, 0.75, 0.75, 0.25, 0.25f32];
    let mut primitives = Vec::new();
    for (points, uvs, material) in [
        (&wall_points[..], &wall_uvs[..], 0),
        (&apart_points[..], &apart_uvs[..], 1),
    ] {
        let count = points.len() / 3;
        let normals = [0.0, 0.0, 1.0f32].repeat(count);
        let indices: Vec<u32> = (0..count as u32).collect();
        primitives.push(serde_json::json!({
            "attributes": {
                "POSITION": pack.bounded(points, "VEC3", 3),
                "NORMAL": pack.floats(&normals, "VEC3", 3),
                "TEXCOORD_0": pack.floats(uvs, "VEC2", 2),
            },
            "indices": pack.indices(&indices), "mode": 4, "material": material
        }));
    }
    pack.materials.push(serde_json::json!({
        "pbrMetallicRoughness": { "baseColorTexture": { "index": paint }, "metallicFactor": 0, "roughnessFactor": 1 }
    }));
    pack.materials.push(serde_json::json!({
        "pbrMetallicRoughness": { "baseColorFactor": [1, 0, 0, 1], "metallicFactor": 0, "roughnessFactor": 1 }
    }));
    pack.meshes
        .push(serde_json::json!({ "primitives": primitives }));
    pack.nodes.push(serde_json::json!({ "mesh": 0 }));
    let wanted = decode(&pack.finish(&[0], "a test").unwrap(), GlbKind::Static).unwrap();

    for (is, wanted) in made.parts.iter().zip(&wanted.parts) {
        let (is_triangles, wanted_triangles) = (triangles(&is.mesh), triangles(&wanted.mesh));
        assert_eq!(is_triangles.len(), wanted_triangles.len());
        for (a, b) in is_triangles
            .iter()
            .flatten()
            .zip(wanted_triangles.iter().flatten())
        {
            assert!(near(a, b), "{is_triangles:?}\n{wanted_triangles:?}");
        }
        // Every normal as the .glb's: the wall looks the same way.
        for (a, b) in is.mesh.normals.chunks(3).zip(wanted.mesh.normals.chunks(3)) {
            assert!(near(a, b), "{a:?} {b:?}");
        }
        assert_eq!(is.image, wanted.image);
        assert_eq!(is.alpha, wanted.alpha);
    }
}

#[test]
fn a_picture_that_is_nowhere_is_said_and_its_material_drawn_in_its_colour() {
    let mut open = |_: &str| Err(Error::from(ErrorKind::NotFound));
    let made = to_glb(&wall(), &mut open).unwrap();
    assert!(
        made.notes
            .iter()
            .any(|n| n.contains("paint.png") && n.contains("not beside it")),
        "{:?}",
        made.notes
    );
    let model = decode(&made.glb, GlbKind::Static).unwrap();
    // The material's own grey: 0.8 as an amount of light, which a .glb's colour is too, so 230 of 255 on the screen.
    assert_eq!(&model.parts[0].image.rgba[..4], [230, 230, 230, 255]);
}

#[test]
fn a_polygon_of_many_corners_is_cut_into_triangles_that_cover_it() {
    // An L of six corners, 3 by 3 with a 2 by 2 bite: its area is 5.
    let points = [
        0.0, 0.0, 0.0, 300.0, 0.0, 0.0, 300.0, 0.0, 100.0, 100.0, 0.0, 100.0, 100.0, 0.0, 300.0,
        0.0, 0.0, 300.0,
    ];
    let objects = [
        geometry(
            100,
            &points,
            &[0, 1, 2, 3, 4, -6],
            &[0.0, -1.0, 0.0].repeat(6),
            &[0.0; 12],
            &[0],
        ),
        model(200, "L", "Mesh", [0.0; 3]),
    ]
    .concat();
    let (made, _, _) = read(
        &file(
            1.0,
            &objects,
            &[connect(200, 0), connect(100, 200)].concat(),
        ),
        GlbKind::Static,
    );
    let mesh = &made.parts[0].mesh;
    assert_eq!(mesh.indices.len(), 4 * 3);
    let point = |i: u32| {
        [
            mesh.positions[i as usize * 3],
            mesh.positions[i as usize * 3 + 1],
        ]
    };
    let area: f32 = mesh
        .indices
        .chunks(3)
        .map(|t| {
            let (a, b, c) = (point(t[0]), point(t[1]), point(t[2]));
            ((b[0] - a[0]) * (c[1] - a[1]) - (c[0] - a[0]) * (b[1] - a[1])).abs() / 2.0
        })
        .sum();
    assert!((area - 5.0).abs() < 1e-4, "{area}");
}

/// A strip of two triangles 2 m tall on two bones, the upper bone 1 m up; one corner follows both bones. The clip
/// "walk" turns the upper bone a quarter turn about X in one second.
fn strip() -> Vec<u8> {
    let points = [
        -10.0, 0.0, 0.0, 10.0, 0.0, 0.0, 10.0, 0.0, 200.0, -10.0, 0.0, 200.0,
    ];
    let uvs = [0.0, 0.0, 1.0, 0.0, 1.0, 1.0, 0.0, 0.0, 1.0, 1.0, 0.0, 1.0];
    let bone = |id: u32, name: &str| {
        format!(
            "\tNodeAttribute: {id}, \"NodeAttribute::{name}\", \"LimbNode\" {{\n\t\tTypeFlags: \"Skeleton\"\n\t}}\n"
        )
    };
    // A cluster: the vertices a bone moves and how much, the mesh in the bone's space, and the bone in the world.
    let cluster = |id: u32, vertices: &[i32], weights: &[f64], up: f64| {
        format!(
            r#"	Deformer: {id}, "SubDeformer::", "Cluster" {{
		Version: 100
		Indexes: {}
		Weights: {}
		Transform: {}
		TransformLink: {}
	}}
"#,
            list(vertices),
            list(weights),
            list(&[
                1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, -up, 1.0
            ]),
            list(&[
                1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, up, 1.0
            ]),
        )
    };
    let objects = [
        geometry(
            100,
            &points,
            &[0, 1, -3, 0, 2, -4],
            &[0.0, -1.0, 0.0].repeat(6),
            &uvs,
            &[0, 0],
        ),
        model(200, "Body", "Mesh", [0.0; 3]),
        model(201, "bone0", "LimbNode", [0.0; 3]),
        model(202, "bone1", "LimbNode", [0.0, 0.0, 100.0]),
        bone(600, "bone0"),
        bone(601, "bone1"),
        "\tDeformer: 500, \"Deformer::\", \"Skin\" {\n\t\tVersion: 101\n\t}\n".to_owned(),
        cluster(501, &[0, 1, 2], &[1.0, 1.0, 0.25], 0.0),
        cluster(502, &[2, 3], &[0.75, 1.0], 100.0),
        format!(
            r#"	AnimationStack: 700, "AnimStack::Armature|walk", "" {{
		Properties70:  {{
			P: "LocalStop", "KTime", "Time", "",{SECOND}
			P: "ReferenceStop", "KTime", "Time", "",{SECOND}
		}}
	}}
	AnimationLayer: 701, "AnimLayer::Base", "" {{
	}}
	AnimationCurveNode: 702, "AnimCurveNode::R", "" {{
		Properties70:  {{
			P: "d|X", "Number", "", "A",0
			P: "d|Y", "Number", "", "A",0
			P: "d|Z", "Number", "", "A",0
		}}
	}}
	AnimationCurve: 703, "AnimCurve::", "" {{
		Default: 0
		KeyVer: 4008
		KeyTime: {}
		KeyValueFloat: {}
		KeyAttrFlags: {}
		KeyAttrDataFloat: {}
		KeyAttrRefCount: {}
	}}
"#,
            list(&[0, SECOND]),
            list(&[0.0, 90.0]),
            list(&[4]),
            list(&[0.0, 0.0, 0.0, 0.0]),
            list(&[2]),
        ),
    ]
    .concat();
    let connections = [
        connect(200, 0),
        connect(201, 0),
        connect(202, 201),
        connect(600, 201),
        connect(601, 202),
        connect(100, 200),
        connect(500, 100),
        connect(501, 500),
        connect(502, 500),
        connect(201, 501),
        connect(202, 502),
        connect(701, 700),
        connect(702, 701),
        connect_to(702, 202, "Lcl Rotation"),
        connect_to(703, 702, "d|X"),
    ]
    .concat();
    file(1.0, &objects, &connections)
}

#[test]
fn a_skin_and_its_clip_carry_each_vertex_where_the_bones_take_it() {
    let (made, _, _) = read(&strip(), GlbKind::Entity);
    assert_eq!(made.bones.len(), 2);
    // "Armature|walk" is the clip "walk", as a .glb from the same program names it.
    assert_eq!(made.clips.len(), 1);
    assert_eq!(made.clips[0].name, "walk");
    let part = &made.parts[0];
    let clip = &made.clips[0].animation;

    // By hand, in the file's own space (Z up, centimetres): a point `up` above the upper bone, turned `degrees` about X.
    let turned = |x: f64, up: f64, degrees: f64| {
        let a = degrees.to_radians();
        [x, -up * a.sin(), 100.0 + up * a.cos()]
    };
    for (frame, degrees) in [(0.0, 0.0), (15.0, 45.0), (30.0, 90.0)] {
        let skinned = skin_mesh(&part.mesh, &part.palette, &sample_frame(clip, frame)).unwrap();
        // The corner that follows both bones: a quarter with the lower one, which stands still.
        let both = turned(10.0, 100.0, degrees);
        let blended = [10.0, 0.75 * both[1], 0.25 * 200.0 + 0.75 * both[2]];
        let wanted = [
            [-10.0, 0.0, 0.0],
            [10.0, 0.0, 0.0],
            blended,
            turned(-10.0, 100.0, degrees),
        ];
        for at in wanted {
            // The file's (x, y, z) in centimetres is the client's (x, z, y) in metres: Y up, and Z turned over twice,
            // once for the right hand and once for the client's left.
            let client = [
                (at[0] / 100.0) as f32,
                (at[2] / 100.0) as f32,
                (at[1] / 100.0) as f32,
            ];
            assert!(
                skinned.positions.chunks(3).any(|p| near(p, &client)),
                "frame {frame}: no vertex at {client:?} in {:?}",
                skinned.positions
            );
        }
    }
}

#[test]
fn what_is_no_fbx_is_refused_in_words() {
    let mut open = |_: &str| Err(Error::from(ErrorKind::NotFound));
    for bytes in [
        &b""[..],
        b"not a model",
        &b"Kaydara FBX Binary  \0\x1a\0"[..],
    ] {
        let Err(why) = to_glb(bytes, &mut open) else {
            panic!("{bytes:?} was read");
        };
        assert!(why.to_string().starts_with("FBX model: "), "{why}");
    }
}

#[test]
fn a_damaged_file_is_refused_or_read_and_never_brings_the_studio_down() {
    let mut open = |_: &str| Err(Error::from(ErrorKind::NotFound));
    for whole in [wall(), strip()] {
        // Cut short at every 37th byte, and with a byte of it turned over at every 53rd.
        for end in (0..whole.len()).step_by(37) {
            if let Ok(made) = to_glb(&whole[..end], &mut open) {
                let _ = decode(&made.glb, GlbKind::Static);
            }
        }
        for at in (0..whole.len()).step_by(53) {
            let mut damaged = whole.clone();
            damaged[at] ^= 0x55;
            if let Ok(made) = to_glb(&damaged, &mut open) {
                let _ = decode(&made.glb, GlbKind::Entity);
            }
        }
    }
}
