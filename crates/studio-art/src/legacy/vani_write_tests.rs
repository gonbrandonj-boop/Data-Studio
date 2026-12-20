//! A vertex-frame model's copy with its frame time, a texture name or a frame's vertices changed, on files made here
//! as the reader reads them.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use super::super::vani::read;
use super::*;
use crate::model::PreviewModel;

const FRAMES: usize = 3;

/// A mesh of a made file: the bytes its name's count gives it, its faces and its vertices.
type Mesh<'a> = (&'a [u8], usize, usize);

/// Two meshes, each name held as the clients hold it: the name and one NUL.
const MESHES: [Mesh; 2] = [(b"leaf.dds\0", 1, 3), (b"bark01.dds\0", 2, 4)];

/// No collision mesh, and nothing after its flag.
const PLAIN: &[u8] = &[0, 0, 0, 0];

/// A collision mesh of two points and one face, which nothing reads, and bytes after it, which the client does not
/// read.
fn solid() -> Vec<u8> {
    let mut out = 1i32.to_le_bytes().to_vec();
    out.extend(2i32.to_le_bytes());
    out.extend((1..=24).map(|i| i as u8));
    out.extend(1i32.to_le_bytes());
    out.extend([9, 8, 7, 6, 5, 4]);
    out.extend(b"left over");
    out
}

/// A made file, and where each mesh's name count and first vertex lie in it.
struct Made {
    bytes: Vec<u8>,
    names: Vec<usize>,
    vertices: Vec<usize>,
}

/// A model of [`FRAMES`] frames in which no two floats and no two colours are the same; `tail` follows the second
/// box.
fn made(meshes: &[Mesh], tail: &[u8]) -> Made {
    let mut b = Vec::new();
    let mut next = 0.5f32;
    let mut floats = |b: &mut Vec<u8>, n: usize| {
        for _ in 0..n {
            next += 1.0;
            b.extend(next.to_le_bytes());
        }
    };
    floats(&mut b, 10);
    b.extend((meshes.len() as i32).to_le_bytes());
    b.extend((FRAMES as i32).to_le_bytes());
    b.extend(100i32.to_le_bytes());
    let (mut names, mut vertices) = (Vec::new(), Vec::new());
    for &(room, faces, count) in meshes {
        names.push(b.len());
        b.extend((room.len() as i32).to_le_bytes());
        b.extend(room);
        b.extend((faces as i32).to_le_bytes());
        for i in 0..faces * 3 {
            b.extend(((i % count) as u16).to_le_bytes());
        }
        b.extend((count as i32).to_le_bytes());
        vertices.push(b.len());
        for _ in 0..FRAMES * count {
            floats(&mut b, 6);
            b.extend((0xff00_0000 + b.len() as u32).to_le_bytes());
            floats(&mut b, 2);
        }
    }
    floats(&mut b, 6);
    b.extend(tail);
    Made {
        bytes: b,
        names,
        vertices,
    }
}

fn model(bytes: &[u8], frame: usize) -> PreviewModel {
    read(bytes, frame as u32).unwrap().0
}

/// Where two files of one length differ.
fn diff(a: &[u8], b: &[u8]) -> Vec<usize> {
    assert_eq!(a.len(), b.len());
    (0..a.len()).filter(|&i| a[i] != b[i]).collect()
}

/// The bytes of the vertices of `frame` of a mesh of `count` vertices whose first vertex lies at `first`: the `part`
/// bytes of each.
fn places(first: usize, count: usize, frame: usize, part: Range<usize>) -> Vec<usize> {
    (0..count)
        .flat_map(|v| {
            let at = first + (frame * count + v) * 36;
            at + part.start..at + part.end
        })
        .collect()
}

fn words(made: Result<Vec<u8>>) -> String {
    made.unwrap_err().to_string()
}

#[test]
fn a_file_written_with_nothing_changed_is_the_same_bytes() {
    for tail in [PLAIN.to_vec(), solid()] {
        let file = made(&MESHES, &tail).bytes;
        assert_eq!(with(&file, &[]).unwrap(), file);
        // Everything a change can name, set to what the reader gives for it: every frame of every mesh, the names
        // and the frame time.
        let models: Vec<PreviewModel> = (0..FRAMES).map(|f| model(&file, f)).collect();
        let mut changes = vec![
            Change::FrameMilliseconds(100),
            Change::Texture {
                mesh: 0,
                name: b"leaf.dds",
            },
            Change::Texture {
                mesh: 1,
                name: b"bark01.dds",
            },
        ];
        for (frame, m) in models.iter().enumerate() {
            for (mesh, held) in m.meshes.iter().enumerate() {
                changes.push(Change::Positions {
                    mesh,
                    frame,
                    values: &held.positions,
                });
                changes.push(Change::Normals {
                    mesh,
                    frame,
                    values: &held.normals,
                });
                changes.push(Change::Colors {
                    mesh,
                    frame,
                    values: &held.colors,
                });
                changes.push(Change::Uvs {
                    mesh,
                    frame,
                    values: &held.uvs,
                });
            }
        }
        assert_eq!(changes.len(), 3 + FRAMES * 2 * 4);
        assert_eq!(with(&file, &changes).unwrap(), file);
    }
}

#[test]
fn the_shape_is_what_the_reader_reads() {
    let tail = solid();
    let file = made(&MESHES, &tail).bytes;
    let shape = shape(&file).unwrap();
    assert_eq!((shape.frames, shape.frame_milliseconds), (FRAMES, 100));
    assert_eq!(shape.read_length, file.len() - b"left over".len());
    let told: Vec<(&[u8], bool, usize, usize)> = (shape.meshes.iter())
        .map(|m| (&m.texture[..], m.texture_can_change, m.vertices, m.faces))
        .collect();
    assert_eq!(
        told,
        [
            (&b"leaf.dds"[..], true, 3, 1),
            (&b"bark01.dds"[..], true, 4, 2)
        ]
    );
    let first = model(&file, 0);
    assert_eq!(first.morph.unwrap().frame_count as usize, shape.frames);
    for (mesh, held) in first.meshes.iter().enumerate() {
        assert_eq!(held.positions.len(), shape.meshes[mesh].vertices * 3);
        assert_eq!(held.indices.len(), shape.meshes[mesh].faces * 3);
    }
    // Every byte of the vertices and of the frame time has an owner a change can name, and no other byte has one.
    let map = map(&file).unwrap();
    let owned = (0..file.len())
        .filter(|&at| owner(&map, at).is_some())
        .count();
    assert_eq!(owned, 4 + FRAMES * (3 + 4) * 36);
    assert_eq!(owner(&map, 47), None);
    assert_eq!(owner(&map, 48), Some(Owner::Milliseconds));
    assert_eq!(owner(&map, 52), None);
}

#[test]
fn the_frame_time_changes_its_four_bytes_alone() {
    let file = made(&MESHES, &solid()).bytes;
    for value in [1, 33, -5, 0, i32::MAX] {
        let copy = with(&file, &[Change::FrameMilliseconds(value)]).unwrap();
        assert!(diff(&file, &copy).iter().all(|i| (48..52).contains(i)));
        assert_eq!(copy[48..52], value.to_le_bytes());
        assert_eq!(model(&copy, 0).morph.unwrap().frame_milliseconds, value);
        assert_eq!(shape(&copy).unwrap().frame_milliseconds, value);
    }
}

#[test]
fn a_frames_vertices_change_their_own_bytes_alone_and_read_back() {
    let tail = solid();
    let m = made(&MESHES, &tail);
    let file = &m.bytes;
    let before: Vec<PreviewModel> = (0..FRAMES).map(|f| model(file, f)).collect();
    // The second mesh (4 vertices), the last frame; then the first mesh (3 vertices), the first frame.
    for (mesh, frame, count) in [(1, 2, 4), (0, 0, 3), (0, 1, 3)] {
        let threes: Vec<f32> = (0..count * 3).map(|i| -1000.0 - i as f32).collect();
        let twos: Vec<f32> = (0..count * 2).map(|i| 0.001 * i as f32 - 0.5).collect();
        let colors: Vec<u32> = (0..count as u32).map(|i| 0x0102_0304 * (i + 1)).collect();
        type Got = fn(&PreviewModel, usize) -> Vec<u32>;
        let cases: [(Change, Range<usize>, Vec<u32>, Got); 4] = [
            (
                Change::Positions {
                    mesh,
                    frame,
                    values: &threes,
                },
                0..12,
                bits(&threes).collect(),
                |m, i| bits(&m.meshes[i].positions).collect(),
            ),
            (
                Change::Normals {
                    mesh,
                    frame,
                    values: &threes,
                },
                12..24,
                bits(&threes).collect(),
                |m, i| bits(&m.meshes[i].normals).collect(),
            ),
            (
                Change::Colors {
                    mesh,
                    frame,
                    values: &colors,
                },
                24..28,
                colors.clone(),
                |m, i| m.meshes[i].colors.clone(),
            ),
            (
                Change::Uvs {
                    mesh,
                    frame,
                    values: &twos,
                },
                28..36,
                bits(&twos).collect(),
                |m, i| bits(&m.meshes[i].uvs).collect(),
            ),
        ];
        for (change, part, wanted, got) in &cases {
            let copy = with(file, &[*change]).unwrap();
            // No byte differs but in the part of the frame's vertices, where the new values lie.
            let own = places(m.vertices[mesh], count, frame, part.clone());
            let changed = diff(file, &copy);
            assert!(!changed.is_empty(), "{change:?}");
            assert!(changed.iter().all(|at| own.contains(at)), "{change:?}");
            let written: Vec<u8> = own.iter().map(|&at| copy[at]).collect();
            let wanted_bytes: Vec<u8> = wanted.iter().flat_map(|w| w.to_le_bytes()).collect();
            assert_eq!(written, wanted_bytes, "{change:?}");
            assert_eq!(got(&model(&copy, frame), mesh), *wanted, "{change:?}");
            // The frame's other parts, the other mesh and the other frames read as they did.
            for (f, was) in before.iter().enumerate() {
                let now = model(&copy, f);
                assert_eq!(now.textures, was.textures);
                for (i, held) in was.meshes.iter().enumerate() {
                    if (f, i) == (frame, mesh) {
                        let same = [
                            now.meshes[i].positions == held.positions,
                            now.meshes[i].normals == held.normals,
                            now.meshes[i].colors == held.colors,
                            now.meshes[i].uvs == held.uvs,
                        ];
                        assert_eq!(same.iter().filter(|s| **s).count(), 3, "{change:?}");
                    } else {
                        assert_eq!(now.meshes[i], *held, "{change:?}");
                    }
                }
            }
            // The same change again changes nothing more.
            assert_eq!(with(&copy, &[*change]).unwrap(), copy);
        }
        // All four at once, with the frame time: the whole of the frame's vertices and bytes 48 to 52.
        let mut all: Vec<Change> = cases.iter().map(|c| c.0).collect();
        all.push(Change::FrameMilliseconds(7));
        let copy = with(file, &all).unwrap();
        let own = places(m.vertices[mesh], count, frame, 0..36);
        assert!(
            diff(file, &copy)
                .iter()
                .all(|at| (48..52).contains(at) || own.contains(at))
        );
        assert_eq!(copy[48..52], 7i32.to_le_bytes());
        let now = model(&copy, frame);
        for (_, _, wanted, got) in &cases {
            assert_eq!(got(&now, mesh), *wanted);
        }
    }
    assert_eq!(*file, made(&MESHES, &tail).bytes);
}

#[test]
fn a_texture_name_is_written_with_its_count_and_every_other_byte_is_kept() {
    let tail = solid();
    let m = made(&MESHES, &tail);
    let file = &m.bytes;
    let longest = [b'x'; TEXTURE_MOST];
    // Longer, shorter, as long, one byte, empty, and the longest written.
    for (mesh, name) in [
        (0usize, &b"leaf_autumn_02.dds"[..]),
        (0, b"l.dds"),
        (0, b"lead.dds"),
        (1, b"b"),
        (1, b""),
        (1, &longest),
        (1, b"\xb9\xd9\xb4\xda.dds"),
    ] {
        let copy = with(file, &[Change::Texture { mesh, name }]).unwrap();
        let at = m.names[mesh];
        let old = MESHES[mesh].0.len();
        assert_eq!(copy.len() + old, file.len() + name.len() + 1);
        // Before the count; the count, the name and one NUL; after the name's place.
        assert_eq!(copy[..at], file[..at]);
        assert_eq!(copy[at..at + 4], (name.len() as i32 + 1).to_le_bytes());
        assert_eq!(copy[at + 4..at + 4 + name.len()], *name);
        assert_eq!(copy[at + 4 + name.len()], 0);
        assert_eq!(copy[at + 5 + name.len()..], file[at + 4 + old..]);
        // The reader and the shape give the name; every frame's vertices and the other mesh's name are as they were.
        let shape = shape(&copy).unwrap();
        assert_eq!(shape.meshes[mesh].texture, name);
        assert!(shape.meshes[mesh].texture_can_change);
        assert_eq!(shape.meshes[1 - mesh].texture, stored(MESHES[1 - mesh].0));
        for frame in 0..FRAMES {
            let (now, was) = (model(&copy, frame), model(file, frame));
            let read = (now.meshes[mesh].texture).map(|t| now.textures[t].name_bytes.clone());
            assert_eq!(read.unwrap_or_default(), name);
            for (a, b) in now.meshes.iter().zip(&was.meshes) {
                assert_eq!(
                    (&a.positions, &a.normals, &a.colors, &a.uvs, &a.indices),
                    (&b.positions, &b.normals, &b.colors, &b.uvs, &b.indices)
                );
            }
        }
        // Given its first name again, the copy is the file.
        let back = Change::Texture {
            mesh,
            name: stored(MESHES[mesh].0),
        };
        assert_eq!(with(&copy, &[back]).unwrap(), *file);
    }
    // Both names and a frame of each mesh at once: the vertices are found where the file has them, whatever the
    // names' new lengths.
    let positions: Vec<f32> = (0..12).map(|i| 50.0 + i as f32).collect();
    let normals: Vec<f32> = (0..9).map(|i| 70.0 + i as f32).collect();
    let changes = [
        Change::Positions {
            mesh: 1,
            frame: 2,
            values: &positions,
        },
        Change::Texture {
            mesh: 1,
            name: b"a_much_longer_bark_name.dds",
        },
        Change::Normals {
            mesh: 0,
            frame: 1,
            values: &normals,
        },
        Change::Texture {
            mesh: 0,
            name: b"x.dds",
        },
    ];
    let copy = with(file, &changes).unwrap();
    assert_eq!(model(&copy, 2).meshes[1].positions, positions);
    assert_eq!(model(&copy, 1).meshes[0].normals, normals);
    let names: Vec<Vec<u8>> = (shape(&copy).unwrap().meshes.into_iter())
        .map(|m| m.texture)
        .collect();
    assert_eq!(
        names,
        [b"x.dds".to_vec(), b"a_much_longer_bark_name.dds".to_vec()]
    );
    // The second box, the collision mesh and what follows it are the file's.
    let kept_tail = 24 + tail.len();
    assert_eq!(
        copy[copy.len() - kept_tail..],
        file[file.len() - kept_tail..]
    );
    // Made the other way round, in two steps, it is the same file.
    let first = with(file, &changes[..2]).unwrap();
    assert_eq!(with(&first, &changes[2..]).unwrap(), copy);
    assert_eq!(*file, made(&MESHES, &tail).bytes);
}

#[test]
fn a_name_held_in_another_form_is_kept_and_no_other_name_is_written_in_it() {
    // A name that fills its count, one with two NULs, one with bytes after its NUL, and a mesh without a name.
    let forms: [Mesh; 4] = [
        (b"leaf.dds", 1, 3),
        (b"leaf.dds\0\0", 1, 3),
        (b"leaf.dds\0old", 1, 3),
        (b"", 1, 3),
    ];
    let file = made(&forms, PLAIN).bytes;
    let shape = shape(&file).unwrap();
    for (mesh, form) in forms.iter().enumerate() {
        assert!(!shape.meshes[mesh].texture_can_change);
        assert_eq!(shape.meshes[mesh].texture, stored(form.0));
        // The name it has is no change; another is refused.
        let same = Change::Texture {
            mesh,
            name: stored(form.0),
        };
        assert_eq!(with(&file, &[same]).unwrap(), file);
        let other = Change::Texture {
            mesh,
            name: b"bark.dds",
        };
        assert!(words(with(&file, &[other])).contains("not held as a name and one NUL"));
    }
    // Its vertices are written as any mesh's are.
    let values: Vec<f32> = (0..9).map(|i| i as f32).collect();
    let change = Change::Positions {
        mesh: 3,
        frame: 1,
        values: &values,
    };
    let copy = with(&file, &[change]).unwrap();
    assert_eq!(model(&copy, 1).meshes[3].positions, values);
}

#[test]
fn a_files_own_numbers_that_are_none_are_written_back_and_no_new_one_is_written() {
    let m = made(&MESHES, PLAIN);
    let mut file = m.bytes.clone();
    // The second vertex of mesh 1 in frame 1 has a normal and a texture coordinate that are no numbers.
    let vertex = m.vertices[0] + (3 + 1) * 36;
    file[vertex + 16..vertex + 20].copy_from_slice(&0x7fc0_0abcu32.to_le_bytes());
    file[vertex + 28..vertex + 32].copy_from_slice(&0xffc0_0001u32.to_le_bytes());
    let held = model(&file, 1);
    let normals = held.meshes[0].normals.clone();
    assert!(normals[4].is_nan());
    // The normals as read go back as they were, and with another vertex's changed, the one that is no number stays.
    let back = Change::Normals {
        mesh: 0,
        frame: 1,
        values: &normals,
    };
    assert_eq!(with(&file, &[back]).unwrap(), file);
    let mut other = normals.clone();
    other[0] = 0.25;
    let change = Change::Normals {
        mesh: 0,
        frame: 1,
        values: &other,
    };
    let copy = with(&file, &[change]).unwrap();
    assert_eq!(
        diff(&file, &copy),
        [vertex - 36 + 12 + 2, vertex - 36 + 12 + 3]
    );
    // A coordinate that is no number is read as 0: written back as read, it is 0 in the file.
    assert_eq!(held.meshes[0].uvs[2], 0.0);
    let uvs = Change::Uvs {
        mesh: 0,
        frame: 1,
        values: &held.meshes[0].uvs,
    };
    let copy = with(&file, &[uvs]).unwrap();
    assert_eq!(diff(&file, &copy), [vertex + 28, vertex + 30, vertex + 31]);
    assert_eq!(copy[vertex + 28..vertex + 32], [0; 4]);
    // A new value that is no number, or an infinity, is refused: in a place that held a number, and in the place
    // that holds another that is none.
    for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        for at in [0, 4, 8] {
            let mut values = normals.clone();
            values[at] = bad;
            for change in [
                Change::Normals {
                    mesh: 0,
                    frame: 1,
                    values: &values,
                },
                Change::Positions {
                    mesh: 0,
                    frame: 1,
                    values: &values,
                },
            ] {
                let why = words(with(&file, &[Change::FrameMilliseconds(1), change]));
                assert!(why.contains("not a finite number"), "{why}");
            }
        }
        let mut two = held.meshes[0].uvs.clone();
        two[5] = bad;
        let change = Change::Uvs {
            mesh: 0,
            frame: 1,
            values: &two,
        };
        assert!(words(with(&file, &[change])).contains("not a finite number"));
    }
}

#[test]
fn a_refused_change_makes_nothing() {
    let m = made(&MESHES, &solid());
    let file = &m.bytes;
    let threes = [0.5f32; 9];
    let positions = |mesh, frame, values| Change::Positions {
        mesh,
        frame,
        values,
    };
    // A mesh or a frame the file does not have.
    assert!(words(with(file, &[positions(2, 0, &threes)])).contains("no mesh 3"));
    assert!(words(with(file, &[positions(0, 3, &threes)])).contains("no frame 4"));
    let name = Change::Texture {
        mesh: 2,
        name: b"a.dds",
    };
    assert!(words(with(file, &[name])).contains("no mesh 3"));
    // More or fewer values than the mesh has vertices: mesh 2 has 4.
    assert!(words(with(file, &[positions(1, 0, &threes)])).contains("has 4 vertices of 3"));
    assert!(words(with(file, &[positions(0, 0, &threes[..8])])).contains("has 3 vertices of 3"));
    let colors = Change::Colors {
        mesh: 0,
        frame: 0,
        values: &[1, 2],
    };
    assert!(words(with(file, &[colors])).contains("has 3 vertices of 1"));
    let uvs = Change::Uvs {
        mesh: 0,
        frame: 0,
        values: &threes,
    };
    assert!(words(with(file, &[uvs])).contains("has 3 vertices of 2"));
    // One thing twice, though another change lies between.
    let twice = [
        positions(0, 1, &threes),
        Change::FrameMilliseconds(1),
        positions(0, 1, &threes),
    ];
    assert!(words(with(file, &twice)).contains("positions of frame 2 is changed twice"));
    let twice = [Change::FrameMilliseconds(1), Change::FrameMilliseconds(1)];
    assert!(words(with(file, &twice)).contains("frame time is changed twice"));
    let named = |name| Change::Texture { mesh: 1, name };
    assert!(
        words(with(file, &[named(b"a"), named(b"b")])).contains("texture name is changed twice")
    );
    // A name with a NUL in it, and one longer than the longest written.
    assert!(words(with(file, &[named(b"a\0.dds")])).contains("no NUL and at most 31 bytes"));
    let long = [b'x'; TEXTURE_MOST + 1];
    assert!(words(with(file, &[named(&long)])).contains("no NUL and at most 31 bytes"));
    // A change that would be made is not, when one after it is refused.
    let mixed = [Change::FrameMilliseconds(1), named(&long)];
    assert!(with(file, &mixed).is_err());
    // What the reader refuses is never copied: cut inside the collision mesh, inside a vertex, and empty.
    let cut = file.len() - b"left over".len() - 1;
    for bytes in [&file[..cut], &file[..m.vertices[1] + 5], &[][..]] {
        assert!(with(bytes, &[]).is_err());
        assert!(with(bytes, &[Change::FrameMilliseconds(1)]).is_err());
        assert!(shape(bytes).is_err());
    }
    assert_eq!(*file, made(&MESHES, &solid()).bytes);
}

#[test]
fn a_longer_name_than_the_longest_written_is_kept_and_may_be_as_long_again() {
    // A mesh that holds 40 bytes of name already: one as long is written, one longer is not.
    let room = [&[b'n'; 40][..], &[0]].concat();
    let file = made(&[(&room, 1, 3)], PLAIN).bytes;
    let as_long = [b'm'; 40];
    let copy = with(
        &file,
        &[Change::Texture {
            mesh: 0,
            name: &as_long,
        }],
    )
    .unwrap();
    assert_eq!(shape(&copy).unwrap().meshes[0].texture, as_long);
    assert_eq!(diff(&file, &copy).len(), 40);
    let longer = [b'm'; 41];
    let change = Change::Texture {
        mesh: 0,
        name: &longer,
    };
    assert!(words(with(&file, &[change])).contains("at most 40 bytes"));
}

#[test]
fn a_model_without_a_mesh_takes_a_frame_time_and_nothing_else() {
    let file = made(&[], &solid()).bytes;
    let copy = with(&file, &[Change::FrameMilliseconds(250)]).unwrap();
    assert_eq!(diff(&file, &copy), [48]);
    assert_eq!(shape(&copy).unwrap().frame_milliseconds, 250);
    let change = Change::Positions {
        mesh: 0,
        frame: 0,
        values: &[],
    };
    assert!(words(with(&file, &[change])).contains("has 0 meshes"));
}
