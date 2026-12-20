//! A static model's copy with its sphere, a box, a texture name or a mesh's vertices changed, on files made here as
//! the reader reads them.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use super::*;
use crate::model::PreviewMesh;

/// A mesh of a made file: the bytes its name's count gives it, how many vertices it has, and its faces.
type Mesh<'a> = (&'a [u8], usize, &'a [u16]);

/// Three meshes, each name held as the clients hold it, the name and one NUL: one whose faces name its vertices 2, 0
/// and 1 and never its vertex 3; one without a face, which is not drawn; and one whose face names all three of its
/// vertices in file order.
const MESHES: [Mesh; 3] = [
    (b"leaf.dds\0", 4, &[2, 0, 1, 2, 1, 0]),
    (b"none.dds\0", 2, &[]),
    (b"bark01.dds\0", 3, &[0, 1, 2]),
];

/// For each of [`MESHES`]: which mesh of the preview it is, and the vertices the preview keeps of it, in its order.
const DRAWN: [(Option<usize>, &[usize]); 3] =
    [(Some(0), &[2, 0, 1]), (None, &[]), (Some(1), &[0, 1, 2])];

/// No collision mesh, by either rule: a count, or a flag, of 0.
const PLAIN: &[u8] = &[0, 0, 0, 0];

const LEFT_OVER: &[u8] = b"left over";

/// One collision mesh as both rules hold it: three points and a face that names `face`.
fn solid(face: [u16; 3]) -> Vec<u8> {
    let mut out = 3u32.to_le_bytes().to_vec();
    out.extend((0..9).flat_map(|i| (700.5 + i as f32).to_le_bytes()));
    out.extend(1u32.to_le_bytes());
    out.extend(face.iter().flat_map(|i| i.to_le_bytes()));
    out
}

/// A count of `meshes` (Episode 8's flag when it is not 0), and that many collision meshes.
fn solids(meshes: u32) -> Vec<u8> {
    let mut out = meshes.to_le_bytes().to_vec();
    (0..meshes).for_each(|_| out.extend(solid([0, 1, 2])));
    out
}

/// A made file, and where each mesh's name count and first vertex lie in it, and the second box.
struct Made {
    bytes: Vec<u8>,
    names: Vec<usize>,
    vertices: Vec<usize>,
    second_box: usize,
}

/// A model in which no two floats and no two colours are the same; `tail` follows the second box.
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
    b.extend((meshes.len() as u32).to_le_bytes());
    let (mut names, mut vertices) = (Vec::new(), Vec::new());
    for &(room, count, faces) in meshes {
        names.push(b.len());
        b.extend((room.len() as u32).to_le_bytes());
        b.extend(room);
        b.extend((count as u32).to_le_bytes());
        vertices.push(b.len());
        for _ in 0..count {
            floats(&mut b, 6);
            b.extend((0xff00_0000 + b.len() as u32).to_le_bytes());
            floats(&mut b, 2);
        }
        b.extend((faces.len() as u32 / 3).to_le_bytes());
        b.extend(faces.iter().flat_map(|i| i.to_le_bytes()));
    }
    let second_box = b.len();
    floats(&mut b, 6);
    b.extend(tail);
    Made {
        bytes: b,
        names,
        vertices,
        second_box,
    }
}

/// The reader's reading for Episodes 4 to 6.
fn model(bytes: &[u8]) -> PreviewModel {
    smod::read(bytes, false).unwrap().0
}

/// Where two files of one length differ.
fn diff(a: &[u8], b: &[u8]) -> Vec<usize> {
    assert_eq!(a.len(), b.len());
    (0..a.len()).filter(|&i| a[i] != b[i]).collect()
}

/// The `part` bytes of each of the `count` vertices of a mesh whose first vertex lies at `first`.
fn places(first: usize, count: usize, part: Range<usize>) -> Vec<usize> {
    (0..count)
        .flat_map(|v| first + v * 36 + part.start..first + v * 36 + part.end)
        .collect()
}

fn words(made: Result<Vec<u8>>) -> String {
    made.unwrap_err().to_string()
}

/// The values of `width` each that the preview keeps of a mesh's, by `order`.
fn kept_of<T: Copy>(values: &[T], width: usize, order: &[usize]) -> Vec<T> {
    (order.iter())
        .flat_map(|&v| values[v * width..(v + 1) * width].to_vec())
        .collect()
}

/// Every thing a change can name, set to what the file holds for it.
fn as_held<'a>(shape: &'a Shape, all: &'a [Vertices]) -> Vec<Change<'a>> {
    let mut changes = vec![
        Change::Sphere {
            center: shape.center,
            radius: shape.radius,
        },
        Change::Box {
            min: shape.box_min,
            max: shape.box_max,
        },
        Change::SecondBox {
            min: shape.second_box_min,
            max: shape.second_box_max,
        },
    ];
    for (mesh, (held, v)) in shape.meshes.iter().zip(all).enumerate() {
        changes.push(Change::Texture {
            mesh,
            name: &held.texture,
        });
        changes.push(Change::Positions {
            mesh,
            values: &v.positions,
        });
        changes.push(Change::Normals {
            mesh,
            values: &v.normals,
        });
        changes.push(Change::Colors {
            mesh,
            values: &v.colors,
        });
        changes.push(Change::Uvs {
            mesh,
            values: &v.uvs,
        });
    }
    changes
}

/// A change of one part of a mesh's vertices, the part's bytes in a vertex, the values as bits, and how to take the
/// part from what the file holds and from what the reader shows.
type Case<'a> = (Change<'a>, Range<usize>, Vec<u32>, Held, Shown);
type Held = fn(&Vertices) -> Vec<u32>;
type Shown = fn(&PreviewMesh) -> Vec<u32>;

fn all_vertices(file: &[u8]) -> Vec<Vertices> {
    let meshes = shape(file).unwrap().meshes.len();
    (0..meshes).map(|m| vertices(file, m).unwrap()).collect()
}

#[test]
fn a_file_written_with_nothing_changed_is_the_same_bytes() {
    let mut left_over = solids(1);
    left_over.extend(LEFT_OVER);
    for tail in [PLAIN.to_vec(), solids(1), solids(2), left_over] {
        let file = made(&MESHES, &tail).bytes;
        assert_eq!(with(&file, &[]).unwrap(), file);
        // Everything a change can name, set to what the file holds for it.
        let shape = shape(&file).unwrap();
        let all = all_vertices(&file);
        let changes = as_held(&shape, &all);
        assert_eq!(changes.len(), 3 + 3 * 5);
        assert_eq!(with(&file, &changes).unwrap(), file);
    }
}

#[test]
fn the_shape_is_what_the_reader_reads() {
    let m = made(&MESHES, &solids(1));
    let file = &m.bytes;
    let shape = shape(file).unwrap();
    // The made file's floats run from 1.5, one apart: ten in the header.
    assert_eq!((shape.center, shape.radius), ([1.5, 2.5, 3.5], 4.5));
    assert_eq!(
        (shape.box_min, shape.box_max),
        ([5.5, 6.5, 7.5], [8.5, 9.5, 10.5])
    );
    let second: [f32; 6] = floats(&file[m.second_box..m.second_box + 24]);
    assert_eq!(shape.second_box_min, [second[0], second[1], second[2]]);
    assert_eq!(shape.second_box_max, [second[3], second[4], second[5]]);
    assert_eq!(second[0], 10.5 + 9.0 * 8.0 + 1.0);
    let told: Vec<(&[u8], bool, usize, usize)> = (shape.meshes.iter())
        .map(|m| (&m.texture[..], m.texture_can_change, m.vertices, m.faces))
        .collect();
    assert_eq!(
        told,
        [
            (&b"leaf.dds"[..], true, 4, 2),
            (&b"none.dds"[..], true, 2, 0),
            (&b"bark01.dds"[..], true, 3, 1)
        ]
    );
    // One collision mesh and nothing after it: each episode reads the whole file by its own rule.
    for (episode8, rule) in [
        (false, CollisionRule::Counted),
        (true, CollisionRule::Flagged),
    ] {
        let collision = CollisionShape {
            rule,
            meshes: 1,
            read_length: file.len(),
        };
        assert_eq!(shape.collision(episode8), Some(collision));
        assert_eq!(shape.read_length(episode8), Some(file.len()));
    }
    // The vertices are the file's, in file order; the preview holds those a face names, in the faces' order, and
    // no mesh without a face.
    let preview = model(file);
    assert_eq!(preview.meshes.len(), 2);
    for (mesh, (drawn, order)) in DRAWN.iter().enumerate() {
        let held = vertices(file, mesh).unwrap();
        let count = MESHES[mesh].1;
        assert_eq!(held.indices, MESHES[mesh].2);
        assert_eq!(
            (
                held.positions.len(),
                held.normals.len(),
                held.colors.len(),
                held.uvs.len()
            ),
            (count * 3, count * 3, count, count * 2)
        );
        let first: [f32; 3] = floats(&file[m.vertices[mesh]..m.vertices[mesh] + 12]);
        assert_eq!(held.positions[..3], first);
        let Some(drawn) = drawn else {
            continue;
        };
        let shown = &preview.meshes[*drawn];
        assert_eq!(shown.positions, kept_of(&held.positions, 3, order));
        assert_eq!(shown.normals, kept_of(&held.normals, 3, order));
        assert_eq!(shown.colors, kept_of(&held.colors, 1, order));
        assert_eq!(shown.uvs, kept_of(&held.uvs, 2, order));
    }
    assert!(words(vertices(file, 3).map(|_| Vec::new())).contains("no mesh 4"));
    // Every byte of the sphere, the two boxes and the vertices has an owner a change can name, and no other byte
    // has one.
    let map = seen(file).unwrap().map;
    let owned = (0..file.len())
        .filter(|&at| owner(&map, at).is_some())
        .count();
    assert_eq!(owned, 40 + 24 + (4 + 2 + 3) * 36);
    assert_eq!(owner(&map, 15), Some(Owner::Sphere));
    assert_eq!(owner(&map, 16), Some(Owner::Box));
    assert_eq!(owner(&map, 40), None);
    assert_eq!(owner(&map, m.second_box - 1), None);
    assert_eq!(owner(&map, m.second_box + 23), Some(Owner::SecondBox));
    assert_eq!(owner(&map, m.second_box + 24), None);
    let position = Owner::Vertices {
        mesh: 2,
        part: Part::Position,
    };
    assert_eq!(owner(&map, m.vertices[2]), Some(position));
    assert_eq!(owner(&map, m.vertices[2] - 1), None);
    assert_eq!(owner(&map, m.vertices[2] + 3 * 36), None);
}

#[test]
fn the_sphere_and_each_box_change_their_own_bytes_alone() {
    let m = made(&MESHES, &solids(1));
    let file = &m.bytes;
    let was = shape(file).unwrap();
    let (low, high) = ([-1_000_000.0, 0.0, -0.5], [1_000_000.0, 12.25, 3.0]);
    let sphere = Change::Sphere {
        center: low,
        radius: 77.5,
    };
    let first = Change::Box {
        min: low,
        max: high,
    };
    let second = Change::SecondBox {
        min: high,
        max: low,
    };
    for (change, own) in [
        (sphere, 0..16),
        (first, 16..40),
        (second, m.second_box..m.second_box + 24),
    ] {
        let copy = with(file, &[change]).unwrap();
        let changed = diff(file, &copy);
        assert!(!changed.is_empty() && changed.iter().all(|at| own.contains(at)));
        let now = shape(&copy).unwrap();
        // The shape gives the new values, and all it gave for the rest.
        let mut wanted = was.clone();
        match change {
            Change::Sphere { center, radius } => (wanted.center, wanted.radius) = (center, radius),
            Change::Box { min, max } => (wanted.box_min, wanted.box_max) = (min, max),
            Change::SecondBox { min, max } => {
                (wanted.second_box_min, wanted.second_box_max) = (min, max);
            }
            _ => unreachable!(),
        }
        assert_eq!(now, wanted);
        assert_eq!(model(&copy), model(file));
        assert_eq!(with(&copy, &[change]).unwrap(), copy);
    }
    // All three at once, with a longer name before the second box: it is written where the copy has it.
    let name = Change::Texture {
        mesh: 2,
        name: b"a_longer_bark.dds",
    };
    let copy = with(file, &[second, name, sphere, first]).unwrap();
    let now = shape(&copy).unwrap();
    assert_eq!((now.center, now.radius), (low, 77.5));
    assert_eq!((now.box_min, now.box_max), (low, high));
    assert_eq!((now.second_box_min, now.second_box_max), (high, low));
    assert_eq!(now.meshes[2].texture, b"a_longer_bark.dds");
    // A float the reader refuses there is not written: no number, an infinity, or one past 1,000,000.
    for bad in [f32::NAN, f32::INFINITY, -1_000_000.1, 1_000_001.0] {
        let mut corner = low;
        corner[1] = bad;
        for change in [
            Change::Sphere {
                center: corner,
                radius: 1.0,
            },
            Change::Sphere {
                center: low,
                radius: bad,
            },
            Change::Box {
                min: corner,
                max: high,
            },
            Change::SecondBox {
                min: low,
                max: corner,
            },
        ] {
            assert!(words(with(file, &[change])).contains("a value the client refuses"));
        }
    }
    assert_eq!(*file, made(&MESHES, &solids(1)).bytes);
}

#[test]
fn a_meshs_vertices_change_their_own_bytes_alone_and_read_back() {
    let tail = solids(2);
    let m = made(&MESHES, &tail);
    let file = &m.bytes;
    let before = model(file);
    for (mesh, (drawn, order)) in DRAWN.iter().enumerate() {
        let count = MESHES[mesh].1;
        let threes: Vec<f32> = (0..count * 3).map(|i| -1000.0 - i as f32).collect();
        let twos: Vec<f32> = (0..count * 2).map(|i| 0.001 * i as f32 - 0.5).collect();
        let colors: Vec<u32> = (0..count as u32).map(|i| 0x0102_0304 * (i + 1)).collect();
        let cases: [Case; 4] = [
            (
                Change::Positions {
                    mesh,
                    values: &threes,
                },
                0..12,
                bits(&threes).collect(),
                |v| bits(&v.positions).collect(),
                |m| bits(&m.positions).collect(),
            ),
            (
                Change::Normals {
                    mesh,
                    values: &threes,
                },
                12..24,
                bits(&threes).collect(),
                |v| bits(&v.normals).collect(),
                |m| bits(&m.normals).collect(),
            ),
            (
                Change::Colors {
                    mesh,
                    values: &colors,
                },
                24..28,
                colors.clone(),
                |v| v.colors.clone(),
                |m| m.colors.clone(),
            ),
            (
                Change::Uvs {
                    mesh,
                    values: &twos,
                },
                28..36,
                bits(&twos).collect(),
                |v| bits(&v.uvs).collect(),
                |m| bits(&m.uvs).collect(),
            ),
        ];
        for (change, part, wanted, held, shown) in &cases {
            let copy = with(file, &[*change]).unwrap();
            // No byte differs but in that part of the mesh's vertices, where the new values lie.
            let own = places(m.vertices[mesh], count, part.clone());
            let changed = diff(file, &copy);
            assert!(!changed.is_empty(), "{change:?}");
            assert!(changed.iter().all(|at| own.contains(at)), "{change:?}");
            let written: Vec<u8> = own.iter().map(|&at| copy[at]).collect();
            let wanted_bytes: Vec<u8> = wanted.iter().flat_map(|w| w.to_le_bytes()).collect();
            assert_eq!(written, wanted_bytes, "{change:?}");
            assert_eq!(held(&vertices(&copy, mesh).unwrap()), *wanted, "{change:?}");
            // The reader gives the new values for the vertices it keeps, and every other mesh as it was.
            let now = model(&copy);
            assert_eq!(now.textures, before.textures);
            for (i, was) in before.meshes.iter().enumerate() {
                if Some(i) == *drawn {
                    let width = part.len() / 4;
                    assert_eq!(
                        shown(&now.meshes[i]),
                        kept_of(wanted, width, order),
                        "{change:?}"
                    );
                    let same = [
                        now.meshes[i].positions == was.positions,
                        now.meshes[i].normals == was.normals,
                        now.meshes[i].colors == was.colors,
                        now.meshes[i].uvs == was.uvs,
                    ];
                    assert_eq!(same.iter().filter(|s| **s).count(), 3, "{change:?}");
                    assert_eq!(now.meshes[i].indices, was.indices);
                } else {
                    assert_eq!(now.meshes[i], *was, "{change:?}");
                }
            }
            // The same change again changes nothing more.
            assert_eq!(with(&copy, &[*change]).unwrap(), copy);
        }
        // All four at once, with the sphere: the whole of the mesh's vertices and bytes 0 to 16.
        let mut all: Vec<Change> = cases.iter().map(|c| c.0).collect();
        all.push(Change::Sphere {
            center: [0.0; 3],
            radius: 7.0,
        });
        let copy = with(file, &all).unwrap();
        let own = places(m.vertices[mesh], count, 0..36);
        assert!(
            diff(file, &copy)
                .iter()
                .all(|at| (0..16).contains(at) || own.contains(at))
        );
        let now = vertices(&copy, mesh).unwrap();
        for (_, _, wanted, held, _) in &cases {
            assert_eq!(held(&now), *wanted);
        }
        assert_eq!(now.indices, MESHES[mesh].2);
    }
    assert_eq!(*file, made(&MESHES, &tail).bytes);
}

#[test]
fn a_texture_name_is_written_with_its_count_and_every_other_byte_is_kept() {
    let mut tail = solids(1);
    tail.extend(LEFT_OVER);
    let m = made(&MESHES, &tail);
    let file = &m.bytes;
    let longest = [b'x'; TEXTURE_MOST];
    // Longer, shorter, as long, one byte, empty, the longest written, and one that is not ASCII; of a drawn mesh and
    // of the one that is not drawn.
    for (mesh, name) in [
        (0usize, &b"leaf_autumn_02.dds"[..]),
        (0, b"l.dds"),
        (0, b"lead.dds"),
        (2, b"b"),
        (2, b""),
        (2, &longest),
        (2, b"\xb9\xd9\xb4\xda.dds"),
        (1, b"some.dds"),
        (1, b""),
    ] {
        let copy = with(file, &[Change::Texture { mesh, name }]).unwrap();
        let at = m.names[mesh];
        let old = MESHES[mesh].0.len();
        assert_eq!(copy.len() + old, file.len() + name.len() + 1);
        // Before the count; the count, the name and one NUL; after the name's place.
        assert_eq!(copy[..at], file[..at]);
        assert_eq!(copy[at..at + 4], (name.len() as u32 + 1).to_le_bytes());
        assert_eq!(copy[at + 4..at + 4 + name.len()], *name);
        assert_eq!(copy[at + 4 + name.len()], 0);
        assert_eq!(copy[at + 5 + name.len()..], file[at + 4 + old..]);
        // The shape gives the name, and the reader does for a mesh it draws; the vertices and the other meshes'
        // names are as they were.
        let now = shape(&copy).unwrap();
        assert_eq!(now.meshes[mesh].texture, name);
        assert!(now.meshes[mesh].texture_can_change);
        for other in (0..3).filter(|&o| o != mesh) {
            assert_eq!(now.meshes[other].texture, stored(MESHES[other].0));
        }
        let (read, was) = (model(&copy), model(file));
        if let Some(drawn) = DRAWN[mesh].0 {
            let held = (read.meshes[drawn].texture).map(|t| read.textures[t].name_bytes.clone());
            assert_eq!(held.unwrap_or_default(), name);
        }
        for (a, b) in read.meshes.iter().zip(&was.meshes) {
            assert_eq!(
                (&a.positions, &a.normals, &a.colors, &a.uvs, &a.indices),
                (&b.positions, &b.normals, &b.colors, &b.uvs, &b.indices)
            );
        }
        assert_eq!(all_vertices(&copy), all_vertices(file));
        // Given its first name again, the copy is the file.
        let back = Change::Texture {
            mesh,
            name: stored(MESHES[mesh].0),
        };
        assert_eq!(with(&copy, &[back]).unwrap(), *file);
    }
    // Every name and a part of two meshes' vertices at once: the vertices are found where the file has them, whatever
    // the names' new lengths.
    let positions: Vec<f32> = (0..9).map(|i| 50.0 + i as f32).collect();
    let normals: Vec<f32> = (0..12).map(|i| 70.0 + i as f32).collect();
    let changes = [
        Change::Positions {
            mesh: 2,
            values: &positions,
        },
        Change::Texture {
            mesh: 2,
            name: b"a_much_longer_bark_name.dds",
        },
        Change::Normals {
            mesh: 0,
            values: &normals,
        },
        Change::Texture {
            mesh: 0,
            name: b"x.dds",
        },
        Change::Texture { mesh: 1, name: b"" },
    ];
    let copy = with(file, &changes).unwrap();
    assert_eq!(vertices(&copy, 2).unwrap().positions, positions);
    assert_eq!(vertices(&copy, 0).unwrap().normals, normals);
    let names: Vec<Vec<u8>> = (shape(&copy).unwrap().meshes.into_iter())
        .map(|m| m.texture)
        .collect();
    assert_eq!(
        names,
        [
            b"x.dds".to_vec(),
            Vec::new(),
            b"a_much_longer_bark_name.dds".to_vec()
        ]
    );
    // The second box, the collision mesh and what follows it are the file's.
    let kept_tail = 24 + tail.len();
    assert_eq!(
        copy[copy.len() - kept_tail..],
        file[file.len() - kept_tail..]
    );
    // Made in two steps, it is the same file.
    let first = with(file, &changes[..2]).unwrap();
    assert_eq!(with(&first, &changes[2..]).unwrap(), copy);
    assert_eq!(*file, made(&MESHES, &tail).bytes);
}

#[test]
fn a_name_held_in_another_form_is_kept_and_no_other_name_is_written_in_it() {
    // A name that fills its count (as the studio's own imported models hold theirs), one with two NULs, one with
    // bytes after its NUL, and a mesh without a name.
    let forms: [Mesh; 4] = [
        (b"leaf.dds", 3, &[0, 1, 2]),
        (b"leaf.dds\0\0", 3, &[0, 1, 2]),
        (b"leaf.dds\0old", 3, &[0, 1, 2]),
        (b"", 3, &[0, 1, 2]),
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
        values: &values,
    };
    let copy = with(&file, &[change]).unwrap();
    assert_eq!(model(&copy).meshes[3].positions, values);
}

#[test]
fn a_files_own_numbers_that_are_none_are_written_back_and_no_new_one_is_written() {
    let m = made(&MESHES, PLAIN);
    let mut file = m.bytes.clone();
    // The second vertex of mesh 1 has a normal and a texture coordinate that are no numbers.
    let vertex = m.vertices[0] + 36;
    file[vertex + 16..vertex + 20].copy_from_slice(&0x7fc0_0abcu32.to_le_bytes());
    file[vertex + 28..vertex + 32].copy_from_slice(&0xffc0_0001u32.to_le_bytes());
    let held = vertices(&file, 0).unwrap();
    assert_eq!(held.normals[4].to_bits(), 0x7fc0_0abc);
    assert_eq!(held.uvs[2].to_bits(), 0xffc0_0001);
    // The reader gives 0 for the coordinate (the vertex is the third the faces name).
    assert_eq!(model(&file).meshes[0].uvs[4], 0.0);
    // The normals and the coordinates as held go back as they were; with another vertex's changed, the ones that are
    // no numbers stay.
    let back = [
        Change::Normals {
            mesh: 0,
            values: &held.normals,
        },
        Change::Uvs {
            mesh: 0,
            values: &held.uvs,
        },
    ];
    assert_eq!(with(&file, &back).unwrap(), file);
    let (mut normals, mut uvs) = (held.normals.clone(), held.uvs.clone());
    normals[0] = 0.25;
    uvs[7] = 0.75;
    let changes = [
        Change::Normals {
            mesh: 0,
            values: &normals,
        },
        Change::Uvs {
            mesh: 0,
            values: &uvs,
        },
    ];
    let copy = with(&file, &changes).unwrap();
    let changed = diff(&file, &copy);
    let first = m.vertices[0];
    assert!(!changed.is_empty());
    assert!(
        (changed.iter()).all(|at| (first + 12..first + 16).contains(at)
            || (first + 3 * 36 + 32..first + 4 * 36).contains(at))
    );
    // A new value that is no number, or an infinity, is refused: in a place that held a number, and in the place
    // that holds another that is none.
    for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        for at in [0, 4, 8] {
            let mut values = held.normals.clone();
            values[at] = bad;
            let change = Change::Normals {
                mesh: 0,
                values: &values,
            };
            let why = words(with(&file, &[change]));
            assert!(why.contains("vertex") && why.contains("that is not a finite number"));
        }
        for at in [2, 5] {
            let mut two = held.uvs.clone();
            two[at] = bad;
            let change = Change::Uvs {
                mesh: 0,
                values: &two,
            };
            assert!(words(with(&file, &[change])).contains("that is not a finite number"));
        }
    }
    // A position is one the reader takes: finite, and at most 1,000,000 either way.
    for (value, taken) in [
        (1_000_000.0, true),
        (-1_000_000.0, true),
        (1_000_000.1, false),
        (-2_000_000.0, false),
        (f32::NAN, false),
        (f32::INFINITY, false),
    ] {
        let mut values = held.positions.clone();
        values[10] = value;
        let change = Change::Positions {
            mesh: 0,
            values: &values,
        };
        let copy = with(&file, &[change]);
        if taken {
            let copy = copy.unwrap();
            assert_eq!(vertices(&copy, 0).unwrap().positions[10], value);
            let own = first + 3 * 36 + 4..first + 3 * 36 + 8;
            let changed = diff(&file, &copy);
            assert!(!changed.is_empty() && changed.iter().all(|at| own.contains(at)));
        } else {
            assert!(words(copy).contains("vertex 4 the client refuses"));
        }
    }
}

#[test]
fn a_refused_change_makes_nothing() {
    let mut tail = solids(1);
    tail.extend(LEFT_OVER);
    let m = made(&MESHES, &tail);
    let file = &m.bytes;
    let threes = [0.5f32; 9];
    let positions = |mesh, values| Change::Positions { mesh, values };
    // A mesh the file does not have.
    assert!(words(with(file, &[positions(3, &threes)])).contains("no mesh 4"));
    let name = Change::Texture {
        mesh: 3,
        name: b"a.dds",
    };
    assert!(words(with(file, &[name])).contains("has 3 meshes: it has no mesh 4"));
    // More or fewer values than the mesh has vertices: mesh 1 has 4, mesh 3 has 3.
    assert!(words(with(file, &[positions(0, &threes)])).contains("has 4 vertices of 3"));
    assert!(words(with(file, &[positions(2, &threes[..8])])).contains("has 3 vertices of 3"));
    let colors = Change::Colors {
        mesh: 2,
        values: &[1, 2],
    };
    assert!(words(with(file, &[colors])).contains("has 3 vertices of 1"));
    let uvs = Change::Uvs {
        mesh: 2,
        values: &threes,
    };
    assert!(words(with(file, &[uvs])).contains("has 3 vertices of 2"));
    // One thing twice, though another change lies between.
    let sphere = Change::Sphere {
        center: [0.0; 3],
        radius: 1.0,
    };
    let twice = [positions(2, &threes), sphere, positions(2, &threes)];
    assert!(words(with(file, &twice)).contains("Mesh 3's positions is changed twice"));
    assert!(words(with(file, &[sphere, sphere])).contains("The sphere is changed twice"));
    let named = |name| Change::Texture { mesh: 2, name };
    assert!(
        words(with(file, &[named(b"a"), named(b"b")])).contains("texture name is changed twice")
    );
    // A name with a NUL or a control character in it, and one longer than the longest written.
    let rule = "no NUL, no control character and at most 46 bytes";
    assert!(words(with(file, &[named(b"a\0.dds")])).contains(rule));
    assert!(words(with(file, &[named(b"a\t.dds")])).contains(rule));
    assert!(words(with(file, &[named(b"a\x7f.dds")])).contains(rule));
    let long = [b'x'; TEXTURE_MOST + 1];
    assert!(words(with(file, &[named(&long)])).contains(rule));
    // A name the game reads no texture by: one that leaves the texture folder, and one no file can have.
    for name in [&b"..\\up.dds"[..], b"C:\\a.dds", b"a?.dds", b"\\a.dds"] {
        assert!(words(with(file, &[named(name)])).contains("reads no texture by the name"));
    }
    // A change that would be made is not, when one after it is refused.
    assert!(with(file, &[sphere]).is_ok());
    assert!(with(file, &[sphere, named(&long)]).is_err());
    // What the reader refuses is never copied: cut inside the collision mesh, inside a vertex, inside the header,
    // and empty.
    let cut = file.len() - LEFT_OVER.len() - 1;
    for bytes in [
        &file[..cut],
        &file[..m.vertices[1] + 5],
        &file[..39],
        &[][..],
    ] {
        assert!(with(bytes, &[]).is_err());
        assert!(with(bytes, &[sphere]).is_err());
        assert!(shape(bytes).is_err());
        assert!(vertices(bytes, 0).is_err());
    }
    // So is a file with a face that names a vertex its mesh does not have, in a mesh or in the collision.
    let stray: [Mesh; 1] = [(b"leaf.dds\0", 3, &[0, 1, 3])];
    let mut outside = 1u32.to_le_bytes().to_vec();
    outside.extend(solid([0, 1, 3]));
    for bytes in [made(&stray, PLAIN).bytes, made(&MESHES, &outside).bytes] {
        assert!(words(with(&bytes, &[])).contains("outside vertex array"));
        assert!(shape(&bytes).is_err());
    }
    assert_eq!(*file, made(&MESHES, &tail).bytes);
}

#[test]
fn a_longer_name_than_the_longest_written_is_kept_and_may_be_as_long_again() {
    // A mesh that holds 60 bytes of name already: one as long is written, one longer is not.
    let room = [&[b'n'; 60][..], &[0]].concat();
    let file = made(&[(&room, 3, &[0, 1, 2])], PLAIN).bytes;
    let as_long = [b'm'; 60];
    let copy = with(
        &file,
        &[Change::Texture {
            mesh: 0,
            name: &as_long,
        }],
    )
    .unwrap();
    assert_eq!(shape(&copy).unwrap().meshes[0].texture, as_long);
    assert_eq!(diff(&file, &copy).len(), 60);
    let longer = [b'm'; 61];
    let change = Change::Texture {
        mesh: 0,
        name: &longer,
    };
    assert!(words(with(&file, &[change])).contains("at most 60 bytes"));
}

#[test]
fn a_model_without_a_mesh_takes_a_sphere_and_nothing_of_a_mesh() {
    let file = made(&[], &solids(1)).bytes;
    let sphere = Change::Sphere {
        center: [1.0, 2.0, 3.0],
        radius: 250.0,
    };
    let copy = with(&file, &[sphere]).unwrap();
    assert!(diff(&file, &copy).iter().all(|at| (0..16).contains(at)));
    assert_eq!(shape(&copy).unwrap().radius, 250.0);
    assert!(shape(&copy).unwrap().meshes.is_empty());
    let change = Change::Positions {
        mesh: 0,
        values: &[],
    };
    assert!(words(with(&file, &[change])).contains("has 0 meshes"));
}

#[test]
fn the_collision_and_every_byte_after_it_are_kept_as_each_episode_reads_them() {
    let one = solid([0, 1, 2]).len();
    let mut left_over = solids(1);
    left_over.extend(LEFT_OVER);
    // Two collision meshes of which the second has a face outside its points: Episodes 4 to 6 read both and refuse
    // the file; Episode 8 reads the first alone.
    let mut second_stray = 2u32.to_le_bytes().to_vec();
    second_stray.extend(solid([0, 1, 2]));
    second_stray.extend(solid([0, 1, 3]));
    type Read = Option<(CollisionRule, usize, usize)>;
    // For each tail: the rule, the meshes and the bytes left unread, for Episodes 4 to 6 and for Episode 8.
    let cases: [(Vec<u8>, Read, Read); 5] = [
        (
            PLAIN.to_vec(),
            Some((CollisionRule::Counted, 0, 0)),
            Some((CollisionRule::Flagged, 0, 0)),
        ),
        (
            solids(1),
            Some((CollisionRule::Counted, 1, 0)),
            Some((CollisionRule::Flagged, 1, 0)),
        ),
        // Bytes after one mesh: Episodes 4 to 6 refuse them, and the reader reads the file by Episode 8's rule.
        (
            left_over,
            Some((CollisionRule::Flagged, 1, LEFT_OVER.len())),
            Some((CollisionRule::Flagged, 1, LEFT_OVER.len())),
        ),
        // Two meshes: Episode 8 reads the first and nothing after it.
        (
            solids(2),
            Some((CollisionRule::Counted, 2, 0)),
            Some((CollisionRule::Flagged, 1, one)),
        ),
        (second_stray, None, Some((CollisionRule::Flagged, 1, one))),
    ];
    let positions: Vec<f32> = (0..12).map(|i| 9.0 * i as f32).collect();
    let changes = [
        Change::Texture {
            mesh: 0,
            name: b"a_longer_leaf.dds",
        },
        Change::Positions {
            mesh: 0,
            values: &positions,
        },
        Change::SecondBox {
            min: [-1.0; 3],
            max: [1.0; 3],
        },
    ];
    for (tail, early, late) in &cases {
        let file = made(&MESHES, tail).bytes;
        let told = |bytes: &[u8]| -> [Read; 2] {
            let shape = shape(bytes).unwrap();
            [false, true].map(|episode8| {
                let c = shape.collision(episode8)?;
                assert_eq!(shape.read_length(episode8), Some(c.read_length));
                Some((c.rule, c.meshes, bytes.len() - c.read_length))
            })
        };
        assert_eq!(told(&file), [*early, *late]);
        assert_eq!(smod::read(&file, false).is_ok(), early.is_some());
        assert!(smod::read(&file, true).is_ok());
        // A copy with a longer name, moved vertices and another second box ends in the tail's bytes, and each
        // episode reads it as it read the file.
        let copy = with(&file, &changes).unwrap();
        assert_eq!(copy.len(), file.len() + 9);
        assert!(copy.ends_with(tail));
        assert_eq!(told(&copy), [*early, *late]);
        assert_eq!(smod::read(&copy, false).is_ok(), early.is_some());
        assert_eq!(vertices(&copy, 0).unwrap().positions, positions);
        // With the file's own values back, it is the file.
        let was = shape(&file).unwrap();
        let held = vertices(&file, 0).unwrap();
        let back = [
            Change::Texture {
                mesh: 0,
                name: b"leaf.dds",
            },
            Change::Positions {
                mesh: 0,
                values: &held.positions,
            },
            Change::SecondBox {
                min: was.second_box_min,
                max: was.second_box_max,
            },
        ];
        assert_eq!(with(&copy, &back).unwrap(), file);
    }
}
