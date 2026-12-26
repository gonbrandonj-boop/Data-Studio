//! An `.fbx` in place of a `.glb`: read as the `.glb` the studio makes of it, with the picture beside it, and held to
//! the same dry run, single change and refusals.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use super::*;

/// A text `.fbx` as a modelling program lays it out (Z up, centimetres): one triangle 1 m wide and 2 m tall, drawn with
/// the picture `blade.png`, which it names by a path of the computer it was made on.
pub(in crate::legacy) const FBX: &str = r#"; FBX 7.4.0 project file
FBXHeaderExtension:  {
	FBXHeaderVersion: 1003
	FBXVersion: 7400
}
GlobalSettings:  {
	Version: 1000
	Properties70:  {
		P: "UpAxis", "int", "Integer", "",2
		P: "UpAxisSign", "int", "Integer", "",1
		P: "FrontAxis", "int", "Integer", "",1
		P: "FrontAxisSign", "int", "Integer", "",-1
		P: "CoordAxis", "int", "Integer", "",0
		P: "CoordAxisSign", "int", "Integer", "",1
		P: "UnitScaleFactor", "double", "Number", "",1
	}
}
Objects:  {
	Geometry: 100, "Geometry::Blade", "Mesh" {
		Vertices: *9 {
			a: 0,0,0,100,0,0,0,0,200
		}
		PolygonVertexIndex: *3 {
			a: 0,1,-3
		}
		LayerElementNormal: 0 {
			Version: 101
			Name: ""
			MappingInformationType: "ByPolygonVertex"
			ReferenceInformationType: "Direct"
			Normals: *9 {
				a: 0,-1,0,0,-1,0,0,-1,0
			}
		}
		LayerElementUV: 0 {
			Version: 101
			Name: "UVMap"
			MappingInformationType: "ByPolygonVertex"
			ReferenceInformationType: "IndexToDirect"
			UV: *6 {
				a: 0,0,1,0,0,1
			}
			UVIndex: *3 {
				a: 0,1,2
			}
		}
		LayerElementMaterial: 0 {
			Version: 101
			Name: ""
			MappingInformationType: "AllSame"
			ReferenceInformationType: "IndexToDirect"
			Materials: *1 {
				a: 0
			}
		}
		Layer: 0 {
			Version: 100
			LayerElement:  {
				Type: "LayerElementNormal"
				TypedIndex: 0
			}
			LayerElement:  {
				Type: "LayerElementUV"
				TypedIndex: 0
			}
			LayerElement:  {
				Type: "LayerElementMaterial"
				TypedIndex: 0
			}
		}
	}
	Model: 200, "Model::Blade", "Mesh" {
		Version: 232
	}
	Material: 300, "Material::Steel", "" {
		Version: 102
		ShadingModel: "phong"
	}
	Texture: 400, "Texture::blade", "" {
		Type: "TextureVideoClip"
		Version: 202
		TextureName: "Texture::blade"
		FileName: "C:\art\swords\blade.png"
		RelativeFilename: "blade.png"
	}
}
Connections:  {
	C: "OO",200,0
	C: "OO",100,200
	C: "OO",300,200
	C: "OP",400,300, "DiffuseColor"
}
"#;

const SWORD: &str = r"Item\3DO\sword.3DO";
const SKIN: &str = r"Item\DDS\sword.dds";

/// A 4 by 4 picture of one colour, as a PNG.
fn png(colour: [u8; 4]) -> Vec<u8> {
    studio_formats::texture::codec::encode_png(4, 4, &colour.repeat(16)).unwrap()
}

#[test]
fn an_fbx_with_its_picture_beside_it_replaces_an_items_mesh_as_one_change() {
    let to = Open::new(&files(BLUE, 5.0));
    let art = to.dir.path().join("art");
    std::fs::create_dir_all(&art).unwrap();
    let fbx = art.join("blade.fbx");
    std::fs::write(&fbx, FBX).unwrap();
    std::fs::write(art.join("blade.png"), png([0, 255, 0, 255])).unwrap();
    let of = to.file(SWORD);
    let now = || (to.now(SWORD), to.now(SKIN));
    let before = now();

    // A dry run says what would change and what the file is, and changes nothing.
    let dry = to.replace(&of, &fbx, false, None).unwrap();
    assert_eq!(dry.files, [SWORD, SKIN]);
    assert!(
        dry.notes.iter().any(|n| n.starts_with("FBX 7400 (text)")),
        "{:?}",
        dry.notes
    );
    assert!(kept(&to.state, to.id).changes.is_empty());
    assert_eq!(now(), before);

    to.replace(&of, &fbx, false, Some(&dry.base)).unwrap();
    assert!(!kept(&to.state, to.id).changes.is_empty());
    // The triangle in the client's own file, in metres: 1 wide, 2 tall.
    let read = read(Reader::Item, &to.now(SWORD), false, 0).unwrap();
    let mesh = &read.model.meshes[0];
    assert_eq!(mesh.indices.len(), 3);
    let mut points: Vec<[i32; 3]> = mesh
        .positions
        .chunks(3)
        .map(|p| [p[0], p[1], p[2]].map(|x| (x * 1000.0).round() as i32))
        .collect();
    points.sort_unstable();
    assert_eq!(points, [[0, 0, 0], [0, 2000, 0], [1000, 0, 0]]);
    assert_ne!(to.now(SKIN), before.1);

    // One Undo takes all of it back.
    let last = kept(&to.state, to.id).changes.last().unwrap().id;
    undo(&to.state, to.id, last).unwrap();
    assert!(kept(&to.state, to.id).changes.is_empty());
    assert_eq!(now(), before);

    // The picture beside the .fbx is part of what was checked: another one since, and the change is refused.
    let dry = to.replace(&of, &fbx, false, None).unwrap();
    std::fs::write(art.join("blade.png"), png([255, 0, 0, 255])).unwrap();
    let why = to.replace(&of, &fbx, false, Some(&dry.base)).unwrap_err();
    assert!(
        why.message.contains("changed since it was checked"),
        "{}",
        why.message
    );
    assert_eq!(now(), before);

    // Without the picture the .fbx is still read, and what is missing is said.
    std::fs::remove_file(art.join("blade.png")).unwrap();
    let dry = to.replace(&of, &fbx, false, None).unwrap();
    assert!(
        dry.notes
            .iter()
            .any(|n| n.contains("blade.png") && n.contains("not beside it")),
        "{:?}",
        dry.notes
    );
}

#[test]
fn what_is_named_fbx_and_is_none_is_refused_and_nothing_changes() {
    let to = Open::new(&files(BLUE, 5.0));
    let fbx = to.dir.path().join("broken.fbx");
    std::fs::write(&fbx, "not a model").unwrap();
    let why = to.refused(&to.file(SWORD), &fbx);
    assert!(why.starts_with("FBX model: "), "{why}");
}

/// The triangle of [`FBX`] as an `.obj` of two materials (one a picture, one a colour) and as a `.gltf` whose buffer
/// is a file beside it.
#[test]
fn an_obj_and_a_gltf_with_their_files_beside_them_replace_an_items_mesh_too() {
    let to = Open::new(&files(BLUE, 5.0));
    let art = to.dir.path().join("art");
    std::fs::create_dir_all(&art).unwrap();
    let of = to.file(SWORD);
    let now = || (to.now(SWORD), to.now(SKIN));
    let before = now();
    let points = |o: &Open| {
        let read = read(Reader::Item, &o.now(SWORD), false, 0).unwrap();
        let mesh = &read.model.meshes[0];
        let mut points: Vec<[i32; 3]> = mesh
            .positions
            .chunks(3)
            .map(|p| [p[0], p[1], p[2]].map(|x| (x * 1000.0).round() as i32))
            .collect();
        points.sort_unstable();
        points.dedup();
        (points, mesh.indices.len() / 3)
    };

    // Two triangles, each of its own material: one mesh on one packed picture, as an item's file needs.
    std::fs::write(art.join("blade.png"), png([0, 255, 0, 255])).unwrap();
    std::fs::write(
        art.join("blade.mtl"),
        "newmtl steel\nmap_Kd blade.png\nnewmtl grip\nKd 1 0 0\n",
    )
    .unwrap();
    let obj = art.join("blade.obj");
    std::fs::write(
        &obj,
        "mtllib blade.mtl\nv 0 0 0\nv 1 0 0\nv 0 2 0\nv 0 -1 0\nvt 0 0\nvt 1 0\nvt 0 1\nvn 0 0 1\n\
         usemtl steel\nf 1/1/1 2/2/1 3/3/1\nusemtl grip\nf 1/1/1 4/3/1 2/2/1\n",
    )
    .unwrap();
    let dry = to.replace(&of, &obj, false, None).unwrap();
    assert_eq!(dry.files, [SWORD, SKIN]);
    assert!(
        dry.notes.iter().any(|n| n.starts_with("An .obj")),
        "{:?}",
        dry.notes
    );
    assert_eq!(now(), before);
    to.replace(&of, &obj, false, Some(&dry.base)).unwrap();
    // The client's space turns Z over: the points are where the file has them, with Z 0.
    assert_eq!(
        points(&to),
        (
            vec![[0, -1000, 0], [0, 0, 0], [0, 2000, 0], [1000, 0, 0]],
            2
        )
    );
    let last = kept(&to.state, to.id).changes.last().unwrap().id;
    undo(&to.state, to.id, last).unwrap();
    assert_eq!(now(), before);

    // A .gltf: one triangle, its numbers in blade.bin beside it.
    let floats = |values: &[f32]| {
        values
            .iter()
            .flat_map(|v| v.to_le_bytes())
            .collect::<Vec<u8>>()
    };
    let bin = [
        floats(&[0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 2.0, 0.0]),
        floats(&[0.0, 0.0, 1.0].repeat(3)),
        floats(&[0.0, 1.0, 1.0, 1.0, 0.0, 0.0]),
        [0u16, 1, 2].map(u16::to_le_bytes).concat(),
    ]
    .concat();
    std::fs::write(art.join("blade.bin"), &bin).unwrap();
    let gltf = serde_json::json!({
        "asset": { "version": "2.0" },
        "scene": 0,
        "scenes": [{ "nodes": [0] }],
        "nodes": [{ "mesh": 0 }],
        "meshes": [{ "primitives": [{
            "attributes": { "POSITION": 0, "NORMAL": 1, "TEXCOORD_0": 2 }, "indices": 3, "material": 0
        }] }],
        "materials": [{ "pbrMetallicRoughness": { "baseColorTexture": { "index": 0 } } }],
        "textures": [{ "source": 0 }],
        "images": [{ "uri": "blade.png" }],
        "accessors": [
            { "bufferView": 0, "componentType": 5126, "count": 3, "type": "VEC3", "min": [0, 0, 0], "max": [1, 2, 0] },
            { "bufferView": 1, "componentType": 5126, "count": 3, "type": "VEC3" },
            { "bufferView": 2, "componentType": 5126, "count": 3, "type": "VEC2" },
            { "bufferView": 3, "componentType": 5123, "count": 3, "type": "SCALAR" },
        ],
        "bufferViews": [
            { "buffer": 0, "byteOffset": 0, "byteLength": 36 },
            { "buffer": 0, "byteOffset": 36, "byteLength": 36 },
            { "buffer": 0, "byteOffset": 72, "byteLength": 24 },
            { "buffer": 0, "byteOffset": 96, "byteLength": 6 },
        ],
        "buffers": [{ "uri": "blade.bin", "byteLength": bin.len() }],
    });
    let file = art.join("blade.gltf");
    std::fs::write(&file, gltf.to_string()).unwrap();
    let dry = to.replace(&of, &file, false, None).unwrap();
    assert!(
        dry.notes.iter().any(|n| n.starts_with("A .gltf")),
        "{:?}",
        dry.notes
    );
    to.replace(&of, &file, false, Some(&dry.base)).unwrap();
    assert_eq!(
        points(&to),
        (vec![[0, 0, 0], [0, 2000, 0], [1000, 0, 0]], 1)
    );
    let last = kept(&to.state, to.id).changes.last().unwrap().id;
    undo(&to.state, to.id, last).unwrap();
    assert_eq!(now(), before);

    // A buffer the .gltf names outside its folder is never opened: refused, nothing changes.
    let mut outside = gltf.clone();
    outside["buffers"][0]["uri"] = serde_json::json!("../blade.bin");
    std::fs::write(&file, outside.to_string()).unwrap();
    let why = to.refused(&of, &file);
    assert!(why.contains("not a file beside the .gltf"), "{why}");
}
