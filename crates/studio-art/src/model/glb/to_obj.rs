//! A `.glb`'s meshes as a Wavefront `.obj`, with its `.mtl` and its pictures beside it. An `.obj` holds meshes, their
//! normals and UVs and a picture a material, and nothing else: what the `.glb` has beyond that (bones, weights,
//! movement, cut-out) is named as lost, never dropped in silence.
//!
//! The meshes stand in glTF's own space (Y up, right-handed), which is an `.obj`'s too; a skinned mesh stands as it
//! was bound. [`crate::model::obj::to_glb`] reads what is written here back to the same triangles.

use std::fmt::Write;

use serde_json::Value;

use super::read::{at, fail, index, list, nth, read_glb, text};
use super::to_fbx::{idle_said, joined, name_of};
use crate::error::Result;

/// What an `.obj` of a `.glb` is.
pub struct AsObj {
    /// The `.obj` first, then `<stem>.mtl`, then its pictures (`<stem>_<n>.png` or `.jpg`), each with its bytes.
    pub files: Vec<(String, Vec<u8>)>,
    /// What the `.glb` holds that the `.obj` does not, in words.
    pub lost: Vec<String>,
}

/// The `.mtl` of the `.glb`'s materials: `material<n>` each, and `white` for a primitive that names none.
fn materials(gltf: &Value, pictures: &[String]) -> Result<String> {
    let mut mtl = String::new();
    for (m, material) in list(gltf, "materials").iter().enumerate() {
        let pbr = material.get("pbrMetallicRoughness");
        let mut colour = [1.0; 3];
        if let Some(given) = pbr
            .and_then(|p| p.get("baseColorFactor"))
            .and_then(Value::as_array)
        {
            for (slot, v) in colour.iter_mut().zip(given) {
                *slot = v.as_f64().filter(|x| x.is_finite()).unwrap_or(1.0);
            }
        }
        // Infallible: a String takes any text.
        let _ = writeln!(
            mtl,
            "newmtl material{m}\nKd {} {} {}",
            colour[0], colour[1], colour[2]
        );
        let picture = pbr
            .and_then(|p| p.get("baseColorTexture"))
            .map(|t| index(at(t, "index")?))
            .transpose()?
            .map(|t| index(at(nth(at(gltf, "textures")?, t)?, "source")?))
            .transpose()?;
        if let Some(name) = picture.and_then(|p| pictures.get(p)) {
            let _ = writeln!(mtl, "map_Kd {name}");
        }
    }
    mtl.push_str("newmtl white\nKd 1 1 1\n");
    Ok(mtl)
}

/// What `gltf` holds that an `.obj` does not.
fn lost(gltf: &Value) -> Vec<String> {
    let mut lost = Vec::new();
    if !list(gltf, "skins").is_empty() {
        lost.push(
            "The bones and each vertex's weights: an .obj holds meshes only, standing as they were bound. This model \
             cannot be made of the .obj again"
                .to_owned(),
        );
    }
    let clips = list(gltf, "animations").len();
    if clips > 0 {
        lost.push(format!("Every clip ({clips}): an .obj holds no movement"));
    }
    let cut = |m: &Value| m.get("alphaMode").map(text) == Some("MASK");
    if list(gltf, "materials").iter().any(cut) {
        lost.push(
            "Which pictures are cut out where they are clear: the pictures keep their alpha, the .mtl does not say to \
             use it"
                .to_owned(),
        );
    }
    let marked = |mesh: &Value| {
        let extras = mesh.get("extras");
        extras.is_some_and(|e| e.get("STUDIO_game_winding").is_some())
    };
    if list(gltf, "meshes").iter().any(marked) {
        lost.push(
            "The mark that a mesh's triangles are kept in the game's own order: from this .obj they are turned to \
             agree with their normals"
                .to_owned(),
        );
    }
    lost
}

/// The `.glb` `bytes` as an `.obj` named `stem`, its `.mtl` and its pictures.
pub fn write(bytes: &[u8], stem: &str) -> Result<AsObj> {
    let doc = read_glb(bytes)?;
    let mut pictures = Vec::new();
    let mut files = Vec::new();
    for i in 0..list(&doc.gltf, "images").len() {
        let data = doc.image(i)?;
        let ending = match data.starts_with(&[0xFF, 0xD8, 0xFF]) {
            true => "jpg",
            false => "png",
        };
        pictures.push(format!("{stem}_{i}.{ending}"));
        files.push((format!("{stem}_{i}.{ending}"), data.to_vec()));
    }
    let known = list(&doc.gltf, "materials").len();
    let mut obj = format!("# Data Studio\nmtllib {stem}.mtl\n");
    let mut first = 1usize;
    let mut idle = 0usize;
    for (n, node) in list(&doc.gltf, "nodes").iter().enumerate() {
        let Some(mesh) = node.get("mesh") else {
            continue;
        };
        // A node that moves its mesh would have to move every point: the studio's own files have none.
        if node.get("skin").is_none()
            && ["translation", "rotation", "scale", "matrix"]
                .iter()
                .any(|key| node.get(key).is_some())
        {
            return fail("glTF: a mesh its node moves is not written as an .obj");
        }
        let mesh = joined(&doc, nth(at(&doc.gltf, "meshes")?, index(mesh)?)?, false)?;
        idle += mesh.idle();
        let name = name_of(node.get("name"), format!("node{n}")).replace(char::is_whitespace, "_");
        let _ = writeln!(obj, "o {name}");
        for p in mesh.positions.as_chunks::<3>().0 {
            let _ = writeln!(obj, "v {} {} {}", p[0], p[1], p[2]);
        }
        for t in mesh.uvs.as_chunks::<2>().0 {
            let _ = writeln!(obj, "vt {} {}", t[0], t[1]);
        }
        for normal in mesh.normals.as_chunks::<3>().0 {
            let _ = writeln!(obj, "vn {} {} {}", normal[0], normal[1], normal[2]);
        }
        let mut drawn_with = None;
        for (corners, primitive) in mesh.corners.as_chunks::<3>().0.iter().zip(&mesh.of) {
            if drawn_with != Some(*primitive) {
                drawn_with = Some(*primitive);
                match mesh.materials[*primitive].filter(|m| *m < known) {
                    Some(m) => {
                        let _ = writeln!(obj, "usemtl material{m}");
                    }
                    None => obj.push_str("usemtl white\n"),
                }
            }
            let [a, b, c] = corners.map(|v| first + v as usize);
            let _ = writeln!(obj, "f {a}/{a}/{a} {b}/{b}/{b} {c}/{c}/{c}");
        }
        first += mesh.positions.len() / 3;
    }
    if first == 1 {
        return fail("The model has no mesh: an .obj holds nothing else");
    }
    let mtl = materials(&doc.gltf, &pictures)?;
    let mut out = vec![
        (format!("{stem}.obj"), obj.into_bytes()),
        (format!("{stem}.mtl"), mtl.into_bytes()),
    ];
    out.extend(files);
    let mut lost = lost(&doc.gltf);
    lost.extend(idle_said(idle, "obj"));
    Ok(AsObj { files: out, lost })
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use std::io::{Error, ErrorKind};

    use super::write;
    use crate::model::fbx::tests::triangles;
    use crate::model::glb::tests::{glb, model};
    use crate::model::glb::to_fbx::tests::two_quads;
    use crate::model::glb::{GlbKind, decode};
    use crate::model::obj;

    #[test]
    fn a_mesh_of_two_materials_comes_back_from_its_obj() {
        let whole = two_quads();
        let made = write(&whole, "two").unwrap();
        assert!(made.lost.is_empty(), "{:?}", made.lost);
        let names: Vec<&str> = made.files.iter().map(|(n, _)| n.as_str()).collect();
        assert_eq!(names, ["two.obj", "two.mtl", "two_0.png", "two_1.png"]);
        let mut open = |name: &str| match made.files.iter().find(|(n, _)| n == name) {
            Some((_, bytes)) => Ok(bytes.clone()),
            None => Err(Error::from(ErrorKind::NotFound)),
        };
        let (back, notes) = obj::to_glb(&made.files[0].1, &mut open).unwrap();
        assert!(notes.is_empty(), "{notes:?}");
        let (is, was) = (
            decode(&back, GlbKind::Static).unwrap(),
            decode(&whole, GlbKind::Static).unwrap(),
        );
        assert_eq!(is.parts.len(), 2);
        for (a, b) in is.parts.iter().zip(&was.parts) {
            assert_eq!(triangles(&a.mesh), triangles(&b.mesh));
            assert_eq!(a.mesh.normals, b.mesh.normals);
            assert_eq!(a.image, b.image);
        }
    }

    #[test]
    fn what_an_obj_cannot_hold_is_said() {
        let (gltf, bin) = model("walk");
        let made = write(&glb(gltf, &bin), "mob").unwrap();
        assert_eq!(made.lost.len(), 3, "{:?}", made.lost);
        assert!(made.lost[0].contains("bones") && made.lost[1].contains("Every clip (1)"));
        assert!(made.lost[2].contains("cut out"));
        // The mesh is there, as it was bound: its three points, in the file's own space.
        let text = String::from_utf8(made.files[0].1.clone()).unwrap();
        assert!(text.contains("v 0 2 1\nv 1 2 1\nv 0 3 1\n"), "{text}");
        assert!(text.contains("f 1/1/1 2/2/2 3/3/3"), "{text}");
        assert!(write(b"no model", "x").is_err());
    }
}
