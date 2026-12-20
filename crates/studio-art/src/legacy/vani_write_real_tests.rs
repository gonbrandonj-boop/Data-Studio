//! Real (`STUDIO_LEGACY_SAMPLES`): every `.VANI` of four real clients (Episodes 4, 5, 6 and 8), read from its
//! client's `data.saf` into memory. Each one the client reads is copied with nothing changed, with frames written
//! back as read, with a frame's positions moved, and with its first texture name made longer and shorter, and every
//! copy is read again. How the clients hold a texture name, on which the writer's rule for names rests, is counted
//! and pinned. Nothing is written to disk. Ignored unless asked for (`--ignored`); unset, it fails.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use super::super::real_tests::{CLIENTS, listing, samples};
use super::*;
use crate::file_name::decode_ansi;
use crate::sah::{Saf, Sah};

#[derive(Debug, Default)]
struct Seen {
    files: usize,
    /// Files the reader refuses, which are never copied.
    refused: usize,
    meshes: usize,
    most_frames: usize,
    /// Meshes whose name is not held as the name and one NUL.
    other_form: usize,
    /// The longest name held, in bytes.
    longest: usize,
    /// Files with bytes after what the client reads, and files with a collision mesh.
    longer: usize,
    solid: usize,
    /// Files in which a frame's texture coordinates, written back as read, change a byte (one is no number).
    uvs_differ: usize,
    renamed: usize,
}

fn one(bytes: &[u8], path: &str, seen: &mut Seen) {
    let Ok(map) = map(bytes) else {
        seen.refused += 1;
        assert!(with(bytes, &[]).is_err(), "{path}");
        return;
    };
    let shape = shape(bytes).unwrap();
    seen.files += 1;
    seen.meshes += shape.meshes.len();
    seen.most_frames = seen.most_frames.max(shape.frames);
    seen.longer += usize::from(shape.read_length != bytes.len());
    // Without a collision mesh, what is read ends 28 bytes after the last mesh's vertices: the second box and a flag.
    let meshes_end = (map.meshes.last()).map_or(HEADER_BYTES, |m| {
        m.vertices_at + m.vertices * VERTEX_BYTES * map.frames
    });
    seen.solid += usize::from(map.read != meshes_end + 28);
    for mesh in &shape.meshes {
        seen.other_form += usize::from(!mesh.texture_can_change);
        seen.longest = seen.longest.max(mesh.texture.len());
    }
    assert_eq!(with(bytes, &[]).unwrap(), bytes, "{path}");
    let Some(last) = shape.meshes.len().checked_sub(1) else {
        return;
    };

    // The first and the last frame of every mesh, written back as the reader gives them.
    let ends = BTreeSet::from([0, shape.frames - 1]);
    let models: Vec<(usize, _)> = (ends.iter())
        .map(|&f| (f, vani::read(bytes, f as u32).unwrap().0))
        .collect();
    let mut back = Vec::new();
    let mut back_uvs = Vec::new();
    for (frame, model) in &models {
        for (mesh, held) in model.meshes.iter().enumerate() {
            let (frame, values) = (*frame, &held.positions[..]);
            back.push(Change::Positions {
                mesh,
                frame,
                values,
            });
            let values = &held.normals[..];
            back.push(Change::Normals {
                mesh,
                frame,
                values,
            });
            let values = &held.colors[..];
            back.push(Change::Colors {
                mesh,
                frame,
                values,
            });
            let values = &held.uvs[..];
            back_uvs.push(Change::Uvs {
                mesh,
                frame,
                values,
            });
        }
    }
    assert_eq!(with(bytes, &back).unwrap(), bytes, "{path}");
    seen.uvs_differ += usize::from(with(bytes, &back_uvs).unwrap() != bytes);

    // The last mesh's positions in the last frame, each moved: only bytes of those positions differ, the reader
    // gives the new ones, and the first frame reads as it did.
    let frame = shape.frames - 1;
    let was = &models.last().unwrap().1;
    let moved: Vec<f32> = (was.meshes[last].positions.iter())
        .map(|p| if p.is_finite() { p + 1.5 } else { *p })
        .collect();
    let change = Change::Positions {
        mesh: last,
        frame,
        values: &moved,
    };
    let copy = with(bytes, &[change, Change::FrameMilliseconds(41)]).unwrap();
    let positions = Owner::Vertices {
        mesh: last,
        frame,
        part: Part::Position,
    };
    for at in (0..bytes.len()).filter(|&at| copy[at] != bytes[at]) {
        let owner = owner(&map, at).unwrap();
        assert!(owner == positions || owner == Owner::Milliseconds, "{path}");
    }
    let now = vani::read(&copy, frame as u32).unwrap().0;
    assert!(bits(&now.meshes[last].positions).eq(bits(&moved)), "{path}");
    assert_eq!(now.morph.unwrap().frame_milliseconds, 41, "{path}");
    if frame > 0 {
        let first = vani::read(&copy, 0).unwrap().0;
        assert!(
            bits(&first.meshes[last].positions).eq(bits(&models[0].1.meshes[last].positions)),
            "{path}"
        );
    }

    // The first mesh's name, one byte longer and one shorter: the file is that much longer and shorter, reads with
    // the name, and is the client's file again once it has its own name back.
    let held = &shape.meshes[0].texture;
    if !shape.meshes[0].texture_can_change || held.len() < 2 {
        return;
    }
    let longer = [&b"x"[..], held].concat();
    for name in [&longer[..], &held[1..]] {
        if name.len() > TEXTURE_MOST {
            continue;
        }
        let copy = with(bytes, &[Change::Texture { mesh: 0, name }]).unwrap();
        assert_eq!(copy.len() + held.len(), bytes.len() + name.len(), "{path}");
        let model = vani::read(&copy, frame as u32).unwrap().0;
        let read = model.meshes[0]
            .texture
            .map(|t| &model.textures[t].name_bytes[..]);
        assert_eq!(read, Some(name), "{path}");
        assert!(
            bits(&model.meshes[last].positions).eq(bits(&was.meshes[last].positions)),
            "{path}"
        );
        let own = Change::Texture {
            mesh: 0,
            name: held,
        };
        assert_eq!(with(&copy, &[own]).unwrap(), bytes, "{path}");
        seen.renamed += 1;
    }
}

#[test]
#[ignore = "needs STUDIO_LEGACY_SAMPLES, the folder of the sample clients"]
fn every_vertex_frame_model_of_the_four_clients_is_copied_as_it_was_and_changed_in_its_own_bytes_alone()
 {
    let Some(samples) = samples() else {
        eprintln!("STUDIO_LEGACY_SAMPLES is not set: skipped");
        return;
    };
    let before = listing(&samples);
    let mut seen = Seen::default();
    for name in CLIENTS {
        let dir = samples.join(name);
        let index = Sah::read(&dir.join("data.sah")).unwrap();
        let saf = Saf::open(&dir.join("data.saf")).unwrap();
        for (path, entry) in index.files() {
            let path = decode_ansi(&path).to_ascii_lowercase();
            if !path.ends_with(".vani") {
                continue;
            }
            let bytes = saf.read(entry.offset, entry.size).unwrap();
            one(&bytes, &format!("{name}:{path}"), &mut seen);
        }
    }
    eprintln!("{seen:?}");
    assert_eq!(listing(&samples), before, "a client's folder changed");
    assert!(seen.files > 0 && seen.renamed > 0, "{seen:?}");
    // What the writer's rule for names rests on: every mesh of the clients holds its name and one NUL, and the
    // longest name is the longest written.
    assert_eq!(
        (seen.other_form, seen.longest),
        (0, TEXTURE_MOST),
        "{seen:?}"
    );
    // No client file holds a byte the client does not read.
    assert_eq!(seen.longer, 0, "{seen:?}");
}
