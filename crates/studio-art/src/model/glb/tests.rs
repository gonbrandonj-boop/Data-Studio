#![allow(clippy::unwrap_used)]

use serde_json::{Value, json};

use super::*;

/// A .glb of `gltf` and its binary chunk.
pub(super) fn glb(mut gltf: Value, bin: &[u8]) -> Vec<u8> {
    gltf["buffers"] = json!([{ "byteLength": bin.len() }]);
    let mut text = gltf.to_string().into_bytes();
    text.resize(text.len().next_multiple_of(4), b' ');
    let mut out = b"glTF\x02\0\0\0".to_vec();
    out.extend(((28 + text.len() + bin.len()) as u32).to_le_bytes());
    for (tag, data) in [(b"JSON", &text[..]), (b"BIN\0", bin)] {
        out.extend((data.len() as u32).to_le_bytes());
        out.extend(tag);
        out.extend(data);
    }
    out
}

/// A triangle on two bones, the second 2 above the first and raised by a third over a second; `walk` is the first
/// clip's name.
pub(super) fn model(walk: &str) -> (Value, Vec<u8>) {
    let mut bin: Vec<u8> = Vec::new();
    let (mut views, mut accessors) = (Vec::new(), Vec::new());
    let mut add = |bytes: Vec<u8>, count: usize, kind: &str, component: u32| {
        views.push(json!({ "buffer": 0, "byteOffset": bin.len(), "byteLength": bytes.len() }));
        bin.extend(bytes);
        bin.resize(bin.len().next_multiple_of(4), 0);
        accessors.push(json!({
            "bufferView": views.len() - 1, "count": count, "type": kind, "componentType": component
        }));
    };
    let floats = |values: &[f32]| values.iter().flat_map(|v| v.to_le_bytes()).collect();
    add(
        floats(&[0.0, 2.0, 1.0, 1.0, 2.0, 1.0, 0.0, 3.0, 1.0]),
        3,
        "VEC3",
        5126,
    );
    add(floats(&[0.0, 0.0, 1.0].repeat(3)), 3, "VEC3", 5126);
    add(floats(&[0.0; 6]), 3, "VEC2", 5126);
    add([1, 0, 0, 0].repeat(3), 3, "VEC4", 5121);
    add(floats(&[1.0, 0.0, 0.0, 0.0].repeat(3)), 3, "VEC4", 5126);
    add(vec![0, 0, 1, 0, 2, 0], 3, "SCALAR", 5123);
    add(floats(&[0.0, 1.0]), 2, "SCALAR", 5126);
    add(floats(&[0.0, 2.0, 0.0, 0.0, 5.0, 0.0]), 2, "VEC3", 5126);
    let mut bind = [0f32; 32];
    for i in 0..4 {
        (bind[i * 5], bind[16 + i * 5]) = (1.0, 1.0);
    }
    bind[16 + 13] = -2.0;
    add(floats(&bind), 2, "MAT4", 5126);
    let gltf = json!({
        "asset": { "version": "2.0" },
        "nodes": [
            { "name": "bone0", "children": [1] },
            { "name": "bone1", "translation": [0, 2, 0] },
            { "mesh": 0, "skin": 0 }
        ],
        "skins": [{ "joints": [0, 1], "inverseBindMatrices": 8 }],
        "meshes": [{ "primitives": [{
            "attributes": {
                "POSITION": 0, "NORMAL": 1, "TEXCOORD_0": 2, "JOINTS_0": 3, "WEIGHTS_0": 4
            },
            "indices": 5, "material": 0
        }] }],
        "materials": [{
            "alphaMode": "MASK",
            "pbrMetallicRoughness": { "baseColorFactor": [1, 0, 1, 0.25] }
        }],
        "animations": [{
            "name": walk,
            "channels": [{ "sampler": 0, "target": { "node": 1, "path": "translation" } }],
            "samplers": [{ "input": 6, "output": 7 }]
        }],
        "accessors": accessors,
        "bufferViews": views
    });
    (gltf, bin)
}

fn refusal(gltf: &Value, bin: &[u8], kind: GlbKind) -> String {
    decode(&glb(gltf.clone(), bin), kind)
        .err()
        .unwrap()
        .to_string()
}

#[test]
fn a_file_is_held_to_the_rules_of_what_it_is_read_for() {
    let (gltf, bin) = model("idle");
    for kind in [GlbKind::Part, GlbKind::Clip] {
        let m = decode(&glb(gltf.clone(), &bin), kind).unwrap();
        let (parts, clips) = (m.parts.len(), m.clips.len());
        assert_eq!(
            (parts, clips),
            if kind == GlbKind::Part {
                (1, 0)
            } else {
                (0, 1)
            }
        );
    }
    assert!(refusal(&gltf, &bin, GlbKind::Item).contains("an ITM model is static"));

    let mut unnamed = gltf.clone();
    unnamed["nodes"][1]["name"] = json!("hand");
    assert!(decode(&glb(unnamed.clone(), &bin), GlbKind::Entity).is_ok());
    assert!(refusal(&unnamed, &bin, GlbKind::Part).contains("is not named bone<N>"));

    // An item's node transform is baked in, and no skin is read.
    let mut item = gltf.clone();
    item["nodes"] = json!([{ "translation": [1, 0, 0], "children": [1] }, { "mesh": 0 }]);
    let m = decode(&glb(item.clone(), &bin), GlbKind::Item).unwrap();
    assert_eq!(m.parts[0].mesh.positions[..3], [1.0, 2.0, -1.0]);
    assert!(m.parts[0].mesh.skin.is_none() && m.bones.is_empty());

    // An item and a map's static model take several primitives (made one mesh later).
    let mut two = item.clone();
    let primitive = two["meshes"][0]["primitives"][0].clone();
    two["meshes"][0]["primitives"] = json!([primitive.clone(), primitive]);
    assert_eq!(
        decode(&glb(two.clone(), &bin), GlbKind::Item)
            .unwrap()
            .parts
            .len(),
        2
    );
    assert_eq!(
        decode(&glb(two, &bin), GlbKind::Static)
            .unwrap()
            .parts
            .len(),
        2
    );
}

#[test]
fn a_bad_file_is_refused_with_the_clients_reason() {
    let (gltf, bin) = model("idle");
    let cases: [(&str, Value, &str); 8] = [
        (
            "/materials/0/alphaMode",
            json!("BLEND"),
            "only OPAQUE and MASK",
        ),
        ("/animations/0/name", json!(""), "animation 0 has no name"),
        (
            "/animations/0/samplers/0",
            json!({ "input": 6, "output": 7, "interpolation": "CUBICSPLINE" }),
            "only LINEAR and STEP",
        ),
        ("/accessors/5/count", json!(4), "has 4 indices"),
        ("/accessors/0/count", json!(400), "outside its buffer view"),
        ("/nodes/1/scale", json!(null), "index out of range"),
        (
            "/skins/0/joints",
            json!([0, 9]),
            "skin joint 9 is not a node",
        ),
        ("/meshes/0/primitives/0/mode", json!(1), "only TRIANGLES"),
    ];
    for (path, value, reason) in cases {
        let mut bad = gltf.clone();
        let (parent, key) = path.rsplit_once('/').unwrap();
        match bad.pointer_mut(parent).unwrap() {
            Value::Array(list) => list[key.parse::<usize>().unwrap()] = value,
            object => object[key] = value,
        }
        let said = refusal(&bad, &bin, GlbKind::Entity);
        assert!(said.contains(reason), "{path}: {said}");
    }
    let whole = glb(gltf, &bin);
    for cut in [0, 3, 11, 19, 40, whole.len() - 1] {
        assert!(decode(&whole[..cut], GlbKind::Entity).is_err());
    }
}

#[test]
fn a_parts_skeleton_must_be_the_characters() {
    let (gltf, bin) = model("idle");
    let m = decode(&glb(gltf, &bin), GlbKind::Part).unwrap();
    let mut idle = m.idle();
    assert!(check_skeleton(&m.bones, &idle).is_ok());
    idle.tracks[1].parent = None;
    let said = check_skeleton(&m.bones, &idle).unwrap_err().to_string();
    assert!(said.contains("bone1's parent is bone0; the character's is none"));
    idle.tracks.pop();
    assert!(check_skeleton(&m.bones, &idle).is_ok());
}
