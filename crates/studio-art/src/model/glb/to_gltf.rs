//! A `.glb` taken apart as a `.gltf` and the files beside it: the JSON as text, the numbers in one `.bin`, each picture
//! a file of its own. Nothing of the model changes: [`super::from_gltf`] puts the same `.glb`'s model together again.

use serde_json::{Value, json};

use super::read::{at, fail, index, list, read_glb};
use crate::error::Result;

/// The files of the `.glb` `bytes` as a `.gltf` named `stem`: the `.gltf` first, then `<stem>.bin`, then its pictures
/// (`<stem>_<n>.png` or `.jpg`), each with its bytes.
pub fn split(bytes: &[u8], stem: &str) -> Result<Vec<(String, Vec<u8>)>> {
    let doc = read_glb(bytes)?;
    let mut gltf = doc.gltf.clone();
    let views = list(&doc.gltf, "bufferViews");
    // The views that hold a picture go out as files; the others keep their order in the .bin.
    let mut pictures: Vec<Option<usize>> = vec![None; views.len()];
    let mut files = Vec::new();
    let mut images = Vec::new();
    for (i, image) in list(&doc.gltf, "images").iter().enumerate() {
        let view = index(at(image, "bufferView")?)?;
        let data = doc.image(i)?;
        let ending = match data.starts_with(&[0xFF, 0xD8, 0xFF]) {
            true => "jpg",
            false => "png",
        };
        let name = format!("{stem}_{i}.{ending}");
        match pictures.get_mut(view) {
            Some(slot) => *slot = Some(i),
            None => return fail("glTF: an image names a buffer view the file does not have"),
        }
        images.push(match image.get("name") {
            Some(given) => json!({ "name": given, "uri": name }),
            None => json!({ "uri": name }),
        });
        files.push((name, data.to_vec()));
    }
    let (mut bin, mut kept, mut number) = (Vec::new(), Vec::new(), vec![None; views.len()]);
    for (i, view) in views.iter().enumerate() {
        if pictures[i].is_some() {
            continue;
        }
        let (offset, length) = (
            view.get("byteOffset").map_or(Ok(0), index)?,
            index(at(view, "byteLength")?)?,
        );
        let Some(data) = doc.bin.get(offset..offset + length) else {
            return fail("glTF: buffer view outside the binary chunk");
        };
        bin.resize(bin.len().next_multiple_of(4), 0);
        let mut view = view.clone();
        view["byteOffset"] = json!(bin.len());
        bin.extend_from_slice(data);
        number[i] = Some(kept.len());
        kept.push(view);
    }
    if let Some(accessors) = gltf.get_mut("accessors").and_then(Value::as_array_mut) {
        for accessor in accessors {
            let Some(view) = accessor.get("bufferView") else {
                continue;
            };
            match number.get(index(view)?).copied().flatten() {
                Some(now) => accessor["bufferView"] = json!(now),
                None => return fail("glTF: an accessor reads a picture's bytes"),
            }
        }
    }
    let Some(whole) = gltf.as_object_mut() else {
        return fail("glTF JSON: not an object");
    };
    for (key, values) in [("bufferViews", kept), ("images", images)] {
        match values.is_empty() {
            true => whole.remove(key),
            false => whole.insert(key.to_owned(), values.into()),
        };
    }
    gltf["buffers"] = json!([{ "uri": format!("{stem}.bin"), "byteLength": bin.len() }]);
    let text = serde_json::to_vec_pretty(&gltf).or_else(|e| fail(format!("glTF JSON: {e}")))?;
    let mut out = vec![(format!("{stem}.gltf"), text), (format!("{stem}.bin"), bin)];
    out.extend(files);
    Ok(out)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use std::io::{Error, ErrorKind};

    use super::split;
    use crate::model::anim::sample_frame;
    use crate::model::glb::from_gltf::to_glb;
    use crate::model::glb::tests::{glb, model};
    use crate::model::glb::{GlbKind, decode};

    #[test]
    fn a_glb_taken_apart_and_put_together_is_the_same_model() {
        let (gltf, bin) = model("walk");
        let whole = glb(gltf, &bin);
        let files = split(&whole, "mob").unwrap();
        let names: Vec<&str> = files.iter().map(|(name, _)| name.as_str()).collect();
        assert_eq!(&names[..2], ["mob.gltf", "mob.bin"]);
        assert!(
            names[2..].iter().all(|n| n.starts_with("mob_")),
            "{names:?}"
        );
        // The .gltf is text a person can read, and names what is beside it.
        let text = String::from_utf8(files[0].1.clone()).unwrap();
        assert!(text.contains("\"uri\": \"mob.bin\""), "{text}");

        let mut open = |name: &str| match files.iter().find(|(n, _)| n == name) {
            Some((_, bytes)) => Ok(bytes.clone()),
            None => Err(Error::from(ErrorKind::NotFound)),
        };
        let again = to_glb(&files[0].1, &mut open).unwrap();
        let (is, was) = (
            decode(&again, GlbKind::Entity).unwrap(),
            decode(&whole, GlbKind::Entity).unwrap(),
        );
        assert_eq!(is.parts.len(), was.parts.len());
        for (a, b) in is.parts.iter().zip(&was.parts) {
            assert_eq!(a.mesh, b.mesh);
            assert_eq!(a.palette, b.palette);
            assert_eq!(a.image, b.image);
        }
        assert_eq!(is.bones, was.bones);
        assert_eq!(is.clips.len(), was.clips.len());
        for (a, b) in is.clips.iter().zip(&was.clips) {
            assert_eq!(a.name, b.name);
            for frame in [0.0, 7.0, a.animation.last_frame as f32] {
                assert_eq!(
                    sample_frame(&a.animation, frame),
                    sample_frame(&b.animation, frame)
                );
            }
        }
    }
}
