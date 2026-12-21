//! A `.gltf` with its buffers and its picture outside it is the model its one-file `.glb` is; and a file it names
//! outside its own folder is never opened.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::io::{Error, ErrorKind};

use serde_json::{Value, json};

use super::to_glb;
use crate::model::glb::tests::glb;
use crate::model::glb::{GlbKind, decode};
use crate::texture::codec::encode_png;

fn bytes_of(values: &[f32]) -> Vec<u8> {
    values.iter().flat_map(|v| v.to_le_bytes()).collect()
}

/// A triangle with no symmetry: its points and normals in one buffer, its UVs and corners in another.
fn buffers() -> (Vec<u8>, Vec<u8>) {
    let points = [0.0, 0.0, 0.0, 2.0, 0.0, 0.0, 0.0, 1.0, 0.5f32];
    let normals = [0.0, 0.0, 1.0f32].repeat(3);
    let uvs = [0.0, 1.0, 1.0, 1.0, 0.0, 0.25f32];
    let first = [bytes_of(&points), bytes_of(&normals)].concat();
    let second = [bytes_of(&uvs), [0u16, 1, 2].map(u16::to_le_bytes).concat()].concat();
    (first, second)
}

fn picture() -> Vec<u8> {
    let rgba = [
        [9, 200, 30, 255],
        [250, 0, 0, 255],
        [0, 0, 250, 255],
        [1, 2, 3, 255],
    ];
    encode_png(2, 2, &rgba.concat()).unwrap()
}

/// The triangle's JSON: `first`, `second` and `image` are what its two buffers and its picture are named by.
fn gltf(first: Value, second: Value, image: Value) -> Value {
    json!({
        "asset": { "version": "2.0" },
        "scene": 0,
        "scenes": [{ "nodes": [0] }],
        "nodes": [{ "mesh": 0 }],
        "meshes": [{ "primitives": [{
            "attributes": { "POSITION": 0, "NORMAL": 1, "TEXCOORD_0": 2 }, "indices": 3, "material": 0
        }] }],
        "materials": [{ "pbrMetallicRoughness": { "baseColorTexture": { "index": 0 } } }],
        "textures": [{ "source": 0 }],
        "images": [image],
        "accessors": [
            { "bufferView": 0, "componentType": 5126, "count": 3, "type": "VEC3", "min": [0, 0, 0], "max": [2, 1, 0.5] },
            { "bufferView": 1, "componentType": 5126, "count": 3, "type": "VEC3" },
            { "bufferView": 2, "componentType": 5126, "count": 3, "type": "VEC2" },
            { "bufferView": 3, "componentType": 5123, "count": 3, "type": "SCALAR" },
        ],
        "bufferViews": [
            { "buffer": 0, "byteOffset": 0, "byteLength": 36 },
            { "buffer": 0, "byteOffset": 36, "byteLength": 36 },
            { "buffer": 1, "byteOffset": 0, "byteLength": 24 },
            { "buffer": 1, "byteOffset": 24, "byteLength": 6 },
        ],
        "buffers": [first, second],
    })
}

fn base64(bytes: &[u8]) -> String {
    const LETTERS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for three in bytes.chunks(3) {
        let n = three.iter().fold(0u32, |n, b| n << 8 | u32::from(*b)) << (8 * (3 - three.len()));
        for i in 0..4 {
            match i <= three.len() {
                true => out.push(LETTERS[(n >> (18 - 6 * i) & 63) as usize] as char),
                false => out.push('='),
            }
        }
    }
    out
}

/// What refuses `gltf`, with only `mesh data.bin` beside it.
fn refusal(gltf: &Value) -> String {
    let mut open = |name: &str| match name {
        "mesh data.bin" => Ok(buffers().0),
        _ => Err(Error::from(ErrorKind::NotFound)),
    };
    match to_glb(gltf.to_string().as_bytes(), &mut open) {
        Ok(_) => panic!("read"),
        Err(e) => e.to_string(),
    }
}

#[test]
fn a_gltf_with_its_files_beside_it_is_the_model_its_glb_is() {
    let (first, second) = buffers();
    // A file with a space in its name, a buffer kept in the JSON, and a picture in a folder below.
    let outside = gltf(
        json!({ "uri": "mesh%20data.bin", "byteLength": 72 }),
        json!({ "uri": format!("data:application/octet-stream;base64,{}", base64(&second)), "byteLength": 30 }),
        json!({ "uri": "pictures/skin.png" }),
    );
    let mut asked = Vec::new();
    let mut open = |name: &str| {
        asked.push(name.to_owned());
        match name {
            "mesh data.bin" => Ok(first.clone()),
            "pictures/skin.png" => Ok(picture()),
            _ => Err(Error::from(ErrorKind::NotFound)),
        }
    };
    let made = to_glb(outside.to_string().as_bytes(), &mut open).unwrap();
    assert_eq!(asked, ["mesh data.bin", "pictures/skin.png"]);
    let is = decode(&made, GlbKind::Static).unwrap();

    // The same model in one file.
    let png = picture();
    let mut bin = [first, second].concat();
    bin.resize(bin.len().next_multiple_of(4), 0);
    let at = bin.len();
    bin.extend(&png);
    let mut inside = gltf(
        json!({}),
        json!({}),
        json!({ "bufferView": 4, "mimeType": "image/png" }),
    );
    inside["bufferViews"][2]["buffer"] = json!(0);
    inside["bufferViews"][2]["byteOffset"] = json!(72);
    inside["bufferViews"][3]["buffer"] = json!(0);
    inside["bufferViews"][3]["byteOffset"] = json!(96);
    inside["bufferViews"]
        .as_array_mut()
        .unwrap()
        .push(json!({ "buffer": 0, "byteOffset": at, "byteLength": png.len() }));
    let wanted = decode(&glb(inside, &bin), GlbKind::Static).unwrap();

    assert_eq!(is.parts.len(), 1);
    assert_eq!(is.parts[0].mesh, wanted.parts[0].mesh);
    assert_eq!(is.parts[0].image, wanted.parts[0].image);
}

#[test]
fn a_file_outside_the_gltfs_folder_is_never_opened() {
    let named = |uri: &str| {
        gltf(
            json!({ "uri": uri, "byteLength": 72 }),
            json!({ "uri": "b.bin", "byteLength": 30 }),
            json!({}),
        )
    };
    for uri in [
        "../secret.bin",
        "C:/secret.bin",
        "/etc/secret",
        "http://a.example/x.bin",
        r"..\secret.bin",
    ] {
        let why = refusal(&named(uri));
        assert!(why.contains("not a file beside the .gltf"), "{uri}: {why}");
    }
    // Beside it, and not there.
    let why = refusal(&named("mesh%20data.bin"));
    assert!(
        why.contains("buffer 1, b.bin, is not beside the .gltf"),
        "{why}"
    );
    // Shorter than the .gltf says.
    let why = refusal(&gltf(
        json!({ "uri": "mesh%20data.bin", "byteLength": 73 }),
        json!({}),
        json!({}),
    ));
    assert!(why.contains("fewer than the 73"), "{why}");
    // A data: URI that is no base64, and a buffer that names nothing.
    let why = refusal(&gltf(
        json!({ "uri": "data:text/plain,hello", "byteLength": 1 }),
        json!({}),
        json!({}),
    ));
    assert!(why.contains("not base64"), "{why}");
    let why = refusal(&gltf(json!({ "byteLength": 72 }), json!({}), json!({})));
    assert!(why.contains("names no file"), "{why}");
    assert!(refusal(&json!([1, 2])).contains("not an object"));
}
