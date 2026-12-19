#![allow(clippy::unwrap_used)]

use serde_json::json;

use super::super::tests::{glb, model};
use super::*;

fn made(gltf: &Value, bin: &[u8], parts: usize) -> Result<Original> {
    read(&glb(gltf.clone(), bin), GlbKind::Entity, Some(parts), None)
}

fn refusal(gltf: &Value, bin: &[u8], parts: usize) -> String {
    made(gltf, bin, parts).err().unwrap().to_string()
}

#[test]
fn a_model_gives_a_mesh_a_picture_and_its_clips() {
    let (gltf, bin) = model("idle");
    let made = made(&gltf, &bin, 1).unwrap();
    let part = &made.parts[0];
    let mesh = read_mesh(Reader::Character, &part.mesh, false, 0)
        .unwrap()
        .model;
    assert_eq!(mesh.meshes[0].positions[..3], [0.0, 2.0, -1.0]);
    assert_eq!((mesh.skeleton.unwrap().joints.len(), part.bones), (2, 2));
    assert_eq!(
        made.lost,
        ["Material 0 \"\": its alpha cutoff 0.50 (clearer pixels are cut out of the picture)"]
    );
    for v2 in [true, false] {
        let bytes = clip(&made.clips[0], v2).unwrap();
        assert_eq!(bytes.starts_with(b"ANI_V2"), v2);
        let y = |frame| sample_frame(&ani::read(&bytes).unwrap(), frame).joints[1].global[13];
        assert!((y(15.0) - 3.5).abs() < 1e-3 && (y(30.0) - 5.0).abs() < 1e-3);
        // One even move needs its two ends only.
        let keys = ani::read(&bytes).unwrap().tracks[1].translations.len();
        assert_eq!(keys, 2);
    }
}

#[test]
fn a_clip_of_the_studio_keeps_its_own_start_while_it_still_fits() {
    let (mut gltf, bin) = model("idle");
    // Bone 1's key covers its place, so its own start may stand elsewhere; bone 0's is the rest.
    let mut start = [0.0f32; 32];
    for i in 0..4 {
        (start[i * 5], start[16 + i * 5]) = (1.0, 1.0);
    }
    start[16 + 12] = 7.0;
    gltf["animations"][0]["extras"] = json!({ "STUDIO_bind": start });
    let starts = |gltf: &Value| -> Vec<f32> {
        let made = made(gltf, &bin, 1).unwrap();
        let tracks = ani::read(&clip(&made.clips[0], true).unwrap())
            .unwrap()
            .tracks;
        tracks.iter().map(|t| t.bind[12]).collect()
    };
    assert_eq!(starts(&gltf), [0.0, 7.0]);
    // Moved in another program: the file's rest is right, what the extras say is old.
    gltf["nodes"][0]["translation"] = json!([3, 0, 0]);
    assert_eq!(starts(&gltf), [3.0, 3.0]);
    gltf["nodes"][0]["translation"] = json!([0, 0, 0]);
    for broken in [
        json!([1, 2]),
        json!(null),
        json!(vec!["a"; 32]),
        json!(vec![1e300; 32]),
    ] {
        gltf["animations"][0]["extras"]["STUDIO_bind"] = broken;
        assert_eq!(starts(&gltf), [0.0, 0.0]);
    }
}

#[test]
fn what_the_old_formats_lack_is_named() {
    let (mut gltf, bin) = model("idle");
    gltf["materials"][0] = json!({
        "name": "skin",
        "normalTexture": { "index": 0 },
        "emissiveFactor": [0, 1, 0],
        "pbrMetallicRoughness": { "metallicRoughnessTexture": { "index": 0 } },
        "extensions": { "KHR_materials_sheen": {} }
    });
    let primitive = &mut gltf["meshes"][0]["primitives"][0];
    primitive["attributes"]["COLOR_0"] = json!(1);
    primitive["targets"] = json!([{}]);
    let mut second = gltf["animations"][0].clone();
    second["name"] = json!("n".repeat(100));
    second["samplers"][0]["interpolation"] = json!("STEP");
    gltf["animations"].as_array_mut().unwrap().push(second);
    let image = crate::texture::codec::encode_png(4, 4, &[9; 64]).unwrap();
    let mut bin = bin;
    bin.resize(bin.len().next_multiple_of(4), 0);
    let views = gltf["bufferViews"].as_array_mut().unwrap();
    views.push(json!({ "buffer": 0, "byteOffset": bin.len(), "byteLength": image.len() }));
    gltf["images"] = json!([{ "bufferView": views.len() - 1 }]);
    gltf["textures"] = json!([{ "source": 0 }]);
    bin.extend(image);
    let made = made(&gltf, &bin, 1).unwrap();
    let long = format!("{}...", "n".repeat(60));
    assert_eq!(
        made.lost,
        [
            "Material 0 \"skin\": its normal map, its metal and roughness map, its glow (the colour stays in the \
             picture), its \"KHR_materials_sheen\""
                .to_owned(),
            "In mesh 0 primitive 0: its vertex colours, its shape keys".to_owned(),
            format!(
                "The clip \"{long}\": what it does between whole frames (30 a second), and jumps without a blend"
            ),
            format!(
                "The clip \"{long}\": the game plays only walk, run, attack1, attack2, attack3, death, idle, hit, fidget"
            ),
        ]
    );
    assert_eq!(made.clips.len(), 1);
}

#[test]
fn meshes_join_only_with_one_picture() {
    let (mut gltf, bin) = model("idle");
    let primitives = gltf["meshes"][0]["primitives"].as_array_mut().unwrap();
    primitives.push(primitives[0].clone());
    assert_eq!(made(&gltf, &bin, 2).unwrap().parts.len(), 2);
    let one = made(&gltf, &bin, 1).unwrap();
    let mesh = read_mesh(Reader::Character, &one.parts[0].mesh, false, 0)
        .unwrap()
        .model;
    assert_eq!(mesh.meshes[0].indices, [0, 2, 1, 3, 5, 4]);
    assert!(refusal(&gltf, &bin, 3).contains("draws 2 meshes"));
    // Another colour is another picture.
    gltf["materials"] = json!([
        { "name": "coat" },
        { "name": "boots", "pbrMetallicRoughness": { "baseColorFactor": [1, 0, 0, 1] } }
    ]);
    gltf["meshes"][0]["primitives"][1]["material"] = json!(1);
    let why = refusal(&gltf, &bin, 1);
    assert!(
        why.contains("\"coat\"") && why.contains("\"boots\""),
        "{why}"
    );
}

#[test]
fn a_file_of_a_stranger_is_refused_and_opens_nothing() {
    let (good, bin) = model("idle");
    let changed = |change: fn(&mut Value)| {
        let mut gltf = good.clone();
        change(&mut gltf);
        refusal(&gltf, &bin, 1)
    };
    let said = changed(|g| {
        g["materials"][0]["pbrMetallicRoughness"]["baseColorTexture"] = json!({ "index": 0 });
        g["textures"] = json!([{ "source": 0 }]);
        g["images"] = json!([{ "uri": "C:\\Windows\\win.ini" }]);
    });
    assert!(said.contains("only images embedded"), "{said}");
    let said = changed(|g| g["nodes"][1]["children"] = json!([0]));
    assert!(said.contains("cycle") || said.contains("parent"), "{said}");
    let said = changed(|g| g["accessors"][0]["count"] = json!(4_000_000));
    assert!(said.contains("vertices"), "{said}");
    let said = changed(|g| g["accessors"][6]["count"] = json!(900_000));
    assert!(said.contains("outside its buffer view"), "{said}");
    let said = changed(|g| g["animations"][0]["channels"][0]["target"]["path"] = json!("scale"));
    assert!(said.contains("scales"), "{said}");
    let said = changed(|g| {
        let nodes = g["nodes"].as_array_mut().unwrap();
        nodes.extend((0..300).map(|_| json!({})));
        g["skins"][0]["joints"] = json!((0..303).filter(|n| *n != 2).collect::<Vec<_>>());
    });
    assert!(said.contains("256"), "{said}");
    let mut other = glb(good.clone(), &bin);
    other.truncate(other.len() - 1);
    assert!(read(&other, GlbKind::Entity, Some(1), None).is_err());
}

#[test]
fn a_picture_is_written_in_the_form_of_the_one_it_replaces() {
    let part = |width, height, alpha: u8, cuts_out| Part {
        materials: String::new(),
        mesh: Vec::new(),
        bones: 0,
        cuts_out,
        image: Arc::new(EmbeddedImage {
            width,
            height,
            rgba: [40, 80, 120, alpha].repeat((width * height) as usize),
        }),
    };
    let form = |part: &Part, cuts, old: Option<&[u8]>| {
        let made = picture(part, cuts, old, "dds").unwrap();
        made.map(|w| (Form::of(&w.bytes).unwrap(), w.bytes))
    };
    let (dxt1, opaque) = form(&part(8, 8, 255, false), false, None).unwrap();
    assert_eq!(dxt1, Form::Dxt1);
    assert_eq!(
        form(&part(8, 8, 0, true), true, None).unwrap().0,
        Form::Dxt5
    );
    let (plain, odd) = form(&part(6, 5, 255, false), false, Some(&opaque)).unwrap();
    assert_eq!(plain, Form::Dds32);
    // The old one's form stays, and the same picture is left alone.
    assert_eq!(
        form(&part(8, 8, 255, false), false, Some(&odd)).unwrap().0,
        Form::Dds32
    );
    assert!(form(&part(6, 5, 255, false), true, Some(&odd)).is_none());
    // A clear pixel matters only to a row that cuts out, and only when the .glb means it.
    assert!(form(&part(6, 5, 0, true), false, Some(&odd)).is_none());
    assert!(form(&part(6, 5, 0, false), true, Some(&odd)).is_none());
    assert!(form(&part(6, 5, 0, true), true, Some(&odd)).is_some());
}

#[test]
fn a_worn_part_must_fit_the_bones_of_its_body() {
    let (mut gltf, bin) = model("idle");
    let bytes = glb(gltf.clone(), &bin);
    let body = decode(&bytes, GlbKind::Part).unwrap().idle();
    let part = |gltf: &Value| {
        let bytes = glb(gltf.clone(), &bin);
        let made = read(&bytes, GlbKind::Part, Some(1), Some(&body));
        made.map(|m| m.lost).map_err(|e| e.to_string())
    };
    assert!(
        part(&gltf)
            .unwrap()
            .iter()
            .any(|l| l.contains("Its clips (idle)"))
    );
    gltf["nodes"][0]["children"] = json!([]);
    let why = part(&gltf).unwrap_err();
    assert!(why.contains("bone1's parent is none"), "{why}");
}

/// What another program's file says that the old formats have no place for.
#[test]
fn edges_and_turned_triangles_are_named() {
    let (mut gltf, mut bin) = model("idle");
    let image = crate::texture::codec::encode_png(4, 4, &[9; 64]).unwrap();
    bin.resize(bin.len().next_multiple_of(4), 0);
    let views = gltf["bufferViews"].as_array_mut().unwrap();
    views.push(json!({ "buffer": 0, "byteOffset": bin.len(), "byteLength": image.len() }));
    gltf["images"] = json!([{ "bufferView": views.len() - 1 }]);
    gltf["textures"] = json!([{ "source": 0, "sampler": 0 }]);
    bin.extend(image);
    // The game draws a skin from both sides, so only its edges are lost.
    let material = json!({
        "doubleSided": true,
        "pbrMetallicRoughness": { "baseColorTexture": { "index": 0 } }
    });
    gltf["samplers"] = json!([{ "wrapS": 33071 }]);
    gltf["materials"][0] = material;
    assert_eq!(
        made(&gltf, &bin, 1).unwrap().lost,
        ["Material 0 \"\": its picture's edges (the game repeats a picture)"]
    );
    gltf["samplers"] = json!([{ "wrapS": 10497 }]);
    assert!(made(&gltf, &bin, 1).unwrap().lost.is_empty());

    // Wound against its normals: the studio's mark says it is meant so, else the normals win, and it is said.
    let at = |view: usize| gltf["bufferViews"][view]["byteOffset"].as_u64().unwrap() as usize;
    let mut turned = bin.clone();
    turned[at(5)..at(5) + 6].copy_from_slice(&[0, 0, 2, 0, 1, 0]);
    let lost = made(&gltf, &turned, 1).unwrap().lost;
    assert!(
        lost[0].starts_with("In mesh 0 primitive 0: the side its triangles face")
            && lost.len() == 1,
        "{lost:?}"
    );
    gltf["meshes"][0]["extras"] = json!({ "STUDIO_game_winding": true });
    assert!(made(&gltf, &turned, 1).unwrap().lost.is_empty());
}

/// Only what the decoder read: lists it never looks at may say anything.
#[test]
fn lists_the_game_does_not_read_are_no_loss_and_no_refusal() {
    let (mut gltf, bin) = model("idle");
    gltf["materials"] = json!([{}]);
    let unused = json!({ "input": 999, "output": 999, "interpolation": "STEP" });
    let samplers = gltf["animations"][0]["samplers"].as_array_mut().unwrap();
    samplers.push(unused);
    assert_eq!(made(&gltf, &bin, 1).unwrap().lost, Vec::<String>::new());

    // An item has no bones.
    gltf["nodes"] = json!([{ "mesh": 0 }]);
    gltf["animations"] = json!([]);
    gltf["meshes"][0]["primitives"][0]["attributes"]["WEIGHTS_0"] = json!(999);
    let bytes = glb(gltf, &bin);
    let item = read(&bytes, GlbKind::Item, Some(1), None).unwrap();
    assert_eq!(item.lost, Vec::<String>::new());
}

#[test]
fn a_worn_part_of_another_rest_is_named() {
    let (mut gltf, bin) = model("idle");
    gltf["materials"] = json!([{}]);
    gltf["animations"] = json!([]);
    let lost = |gltf: &Value, body: &Animation| {
        let bytes = glb(gltf.clone(), &bin);
        read(&bytes, GlbKind::Part, Some(1), Some(body))
            .unwrap()
            .lost
    };
    let body = decode(&glb(gltf.clone(), &bin), GlbKind::Part)
        .unwrap()
        .idle();
    assert!(lost(&gltf, &body).is_empty());
    gltf["nodes"][1]["translation"] = json!([0, 2.5, 0]);
    let said = lost(&gltf, &body);
    assert!(
        said.len() == 1 && said[0].contains("bone1 stands elsewhere"),
        "{said:?}"
    );
}

#[test]
fn a_file_that_is_no_picture_is_never_written_over_and_a_new_one_is_what_its_name_says() {
    let image = |alpha: u8| EmbeddedImage {
        width: 8,
        height: 8,
        rgba: [40, 80, 120, alpha].repeat(64),
    };
    let part = |alpha| Part {
        materials: String::new(),
        mesh: Vec::new(),
        bones: 0,
        cuts_out: alpha == 0,
        image: Arc::new(image(alpha)),
    };
    let why = picture(&part(255), false, Some(b"a quest text"), "dds").unwrap_err();
    assert!(why.to_string().contains("is not a DDS"), "{why}");
    let new = |alpha: u8, extension: &str| picture(&part(alpha), alpha == 0, None, extension);
    for (extension, form) in [
        ("DDS", Form::Dxt1),
        ("tga", Form::Tga24),
        ("bmp", Form::Bmp24),
    ] {
        let made = new(255, extension).unwrap().unwrap();
        assert_eq!(Form::of(&made.bytes), Some(form));
    }
    for extension in ["jpg", "png", "txt", ""] {
        let why = new(255, extension).unwrap_err().to_string();
        assert!(why.contains("as a new picture"), "{extension}: {why}");
        // A file that is there is not called new.
        let why = picture(&part(255), false, Some(b""), extension).unwrap_err();
        assert!(why.to_string().contains("is empty"), "{extension}: {why}");
    }
    // What the file is stored as and its smaller sizes are named when they change.
    let old = new(255, "dds").unwrap().unwrap().bytes;
    let made = picture(&part(0), true, Some(&old), "dds").unwrap().unwrap();
    let said = made.notes.join(" ");
    assert!(
        said.contains("DDS DXT5") && said.contains("DDS DXT1"),
        "{said}"
    );
    let mut single = old.clone();
    single[28..32].copy_from_slice(&1u32.to_le_bytes());
    let mut other = part(255);
    other.image = Arc::new(EmbeddedImage {
        rgba: [9, 9, 9, 255].repeat(64),
        ..image(255)
    });
    let made = picture(&other, false, Some(&single), "dds")
        .unwrap()
        .unwrap();
    let said = made.notes.join(" ");
    assert!(
        said.contains("3 smaller sizes") && said.contains("it had 0"),
        "{said}"
    );
}

/// Two meshes of one picture that are few enough vertices and too many triangles stay two.
#[test]
fn a_join_past_the_triangles_the_game_takes_is_not_made() {
    let (gltf, bin) = model("idle");
    let half = |triangles: usize| {
        let made = decode(&glb(gltf.clone(), &bin), GlbKind::Entity).unwrap();
        let mut part = made.parts.into_iter().next().unwrap();
        part.mesh.indices = [0, 1, 2].repeat(triangles);
        part
    };
    assert!(fits(&half(100_000), &half(100_000)));
    assert!(!fits(&half(100_000), &half(100_001)));
    let why = together(vec![half(100_000), half(100_001)], Some(1));
    assert!(why.err().unwrap().to_string().contains("200,000 triangles"));
}

#[test]
fn an_items_primitives_with_their_own_pictures_are_one_mesh_on_one_packed_picture() {
    let (mut gltf, bin) = model("idle");
    gltf["nodes"] = json!([{ "mesh": 0 }]);
    gltf["animations"] = json!([]);
    let colour = |c: [u8; 3]| json!({ "pbrMetallicRoughness": { "baseColorFactor": [c[0], c[1], c[2], 1] } });
    gltf["materials"] = json!([colour([1, 0, 0]), colour([0, 0, 1])]);
    let mut second = gltf["meshes"][0]["primitives"][0].clone();
    second["material"] = json!(1);
    let first = gltf["meshes"][0]["primitives"][0].clone();
    gltf["meshes"][0]["primitives"] = json!([first, second]);
    let item = read(&glb(gltf, &bin), GlbKind::Item, Some(1), None).unwrap();
    assert_eq!(item.parts.len(), 1);
    let part = &item.parts[0];
    let mesh = &read_mesh(Reader::Item, &part.mesh, false, 0)
        .unwrap()
        .model
        .meshes[0];
    assert_eq!((mesh.positions.len() / 3, mesh.indices.len() / 3), (6, 2));
    // Each half of the mesh draws its own colour from the one picture.
    let image = &part.image;
    let at = |v: usize| {
        let (u, w) = (mesh.uvs[v * 2], mesh.uvs[v * 2 + 1]);
        let (x, y) = (
            (u * image.width as f32) as usize,
            (w * image.height as f32) as usize,
        );
        image.rgba[(y * image.width as usize + x) * 4..][..4].to_vec()
    };
    assert_eq!(at(0), [255, 0, 0, 255]);
    assert_eq!(at(3), [0, 0, 255, 255]);
    assert!(!part.cuts_out);
}
