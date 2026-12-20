//! Real (`STUDIO_LEGACY_SAMPLES`): every `.SMOD` of four real clients (Episodes 4, 5, 6 and 8), read from its
//! client's `data.saf` into memory. Each one the client reads is copied with nothing changed, with every mesh's
//! vertices written back as held, with one vertex moved, with a box changed, and with a texture name made longer or
//! shorter and given back, and every copy is read again. How the clients hold a texture name, on which the writer's
//! rule for names rests, is counted and pinned. Nothing is written to disk. Ignored unless asked for
//! (`--ignored`); unset, it fails.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::path::Path;

use super::super::real_tests::{CLIENTS, listing, samples};
use super::*;
use crate::file_name::decode_ansi;
use crate::sah::{Saf, Sah};

/// How many threads read one client's files.
const THREADS: usize = 8;

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
struct Counts {
    files: usize,
    /// Files the reader refuses by both rules, which are never copied.
    refused: usize,
    meshes: usize,
    /// Meshes without a face, which the reader does not draw.
    undrawn: usize,
    /// Vertices no face of their mesh names, which the reader does not keep.
    unnamed_vertices: usize,
    /// Meshes by how their name is held: the name and one NUL; the name alone, filling its count; a count of 0; and
    /// any other form.
    one_nul: usize,
    fills: usize,
    nameless: usize,
    other_form: usize,
    /// The longest name held, in bytes, and the longest place a count gives a name.
    longest: usize,
    longest_place: usize,
    /// Files the reader reads for one episode alone, files it reads for their client's episode by the other
    /// episode's rule, and files in which the two episodes do not read the same collision meshes and bytes.
    one_episode: usize,
    other_rule: usize,
    rules_differ: usize,
    /// Files with bytes after what the reader reads for their client's episode, and files with a collision mesh.
    longer: usize,
    solid: usize,
    /// Files in which a normal or a texture coordinate is no number.
    no_number: usize,
    moved: usize,
    renamed: usize,
}

impl Counts {
    fn add(&mut self, other: &Counts) {
        let Counts {
            files,
            refused,
            meshes,
            undrawn,
            unnamed_vertices,
            one_nul,
            fills,
            nameless,
            other_form,
            longest,
            longest_place,
            one_episode,
            other_rule,
            rules_differ,
            longer,
            solid,
            no_number,
            moved,
            renamed,
        } = *other;
        self.files += files;
        self.refused += refused;
        self.meshes += meshes;
        self.undrawn += undrawn;
        self.unnamed_vertices += unnamed_vertices;
        self.one_nul += one_nul;
        self.fills += fills;
        self.nameless += nameless;
        self.other_form += other_form;
        self.longest = self.longest.max(longest);
        self.longest_place = self.longest_place.max(longest_place);
        self.one_episode += one_episode;
        self.other_rule += other_rule;
        self.rules_differ += rules_differ;
        self.longer += longer;
        self.solid += solid;
        self.no_number += no_number;
        self.moved += moved;
        self.renamed += renamed;
    }
}

/// Where two files of one length differ.
fn diff(a: &[u8], b: &[u8]) -> Vec<usize> {
    assert_eq!(a.len(), b.len());
    (0..a.len()).filter(|&i| a[i] != b[i]).collect()
}

fn one(bytes: &[u8], episode8: bool, path: &str, count: &mut Counts) {
    let Ok(held) = seen(bytes) else {
        count.refused += 1;
        assert!(with(bytes, &[]).is_err(), "{path}");
        assert!(shape(bytes).is_err(), "{path}");
        return;
    };
    let map = &held.map;
    let shape = shape(bytes).unwrap();
    count.files += 1;
    count.meshes += shape.meshes.len();
    let (early, late) = (shape.collision(false), shape.collision(true));
    let own = if episode8 {
        CollisionRule::Flagged
    } else {
        CollisionRule::Counted
    };
    let read = |c: Option<CollisionShape>| c.map(|c| (c.meshes, c.read_length));
    count.one_episode += usize::from(early.is_none() || late.is_none());
    count.other_rule += usize::from(shape.collision(episode8).is_some_and(|c| c.rule != own));
    count.rules_differ += usize::from(read(early) != read(late));
    // Whichever episode the reader reads the file for, when it refuses it for the client's own.
    let read_as = shape.collision(episode8).or(early).or(late).unwrap();
    count.longer += usize::from(read_as.read_length != bytes.len());
    count.solid += usize::from(read_as.meshes > 0);
    for (mesh, place) in shape.meshes.iter().zip(&map.meshes) {
        let room = &bytes[place.room()];
        count.undrawn += usize::from(mesh.faces == 0);
        count.unnamed_vertices += mesh.vertices - place.drawn(bytes).len();
        count.longest = count.longest.max(mesh.texture.len());
        count.longest_place = count.longest_place.max(room.len());
        if mesh.texture_can_change {
            count.one_nul += 1;
        } else if room.is_empty() {
            count.nameless += 1;
        } else if !room.contains(&0) {
            count.fills += 1;
        } else {
            count.other_form += 1;
        }
    }

    // Nothing changed, and every mesh's vertices written back as held: the client's file, byte for byte.
    assert_eq!(with(bytes, &[]).unwrap(), bytes, "{path}");
    let all: Vec<Vertices> = (0..shape.meshes.len())
        .map(|mesh| {
            let place = &map.meshes[mesh];
            let numbers = |part| -> Vec<f32> {
                (place.words(bytes, part).iter())
                    .map(|w| f32::from_le_bytes(*w))
                    .collect()
            };
            Vertices {
                positions: numbers(Part::Position),
                normals: numbers(Part::Normal),
                colors: (place.words(bytes, Part::Color).iter())
                    .map(|w| u32::from_le_bytes(*w))
                    .collect(),
                uvs: numbers(Part::Uv),
                indices: place.indices(bytes),
            }
        })
        .collect();
    let mut back = Vec::new();
    for (mesh, v) in all.iter().enumerate() {
        back.push(Change::Positions {
            mesh,
            values: &v.positions,
        });
        back.push(Change::Normals {
            mesh,
            values: &v.normals,
        });
        back.push(Change::Colors {
            mesh,
            values: &v.colors,
        });
        back.push(Change::Uvs {
            mesh,
            values: &v.uvs,
        });
    }
    assert_eq!(with(bytes, &back).unwrap(), bytes, "{path}");
    let no_number = |v: &Vertices| v.normals.iter().chain(&v.uvs).any(|f| !f.is_finite());
    count.no_number += usize::from(all.iter().any(no_number));

    // One vertex of the last mesh that has one, moved, and the box changed with it: only that position's 12 bytes
    // and the box's 24 differ, and the copy holds the new position.
    if let Some(mesh) = shape.meshes.iter().rposition(|m| m.vertices > 0) {
        let vertex = shape.meshes[mesh].vertices - 1;
        let mut positions = all[mesh].positions.clone();
        for p in &mut positions[vertex * 3..vertex * 3 + 3] {
            *p = if p.abs() < 900_000.0 { *p + 1.5 } else { 0.25 };
        }
        let moved = Change::Positions {
            mesh,
            values: &positions,
        };
        let copy = with(bytes, &[moved]).unwrap();
        let own = map.meshes[mesh].part(vertex, Part::Position);
        let changed = diff(bytes, &copy);
        assert!(!changed.is_empty(), "{path}");
        assert!(changed.iter().all(|at| own.contains(at)), "{path}");
        let written: Vec<u8> = positions[vertex * 3..]
            .iter()
            .flat_map(|p| p.to_le_bytes())
            .collect();
        assert_eq!(copy[own.clone()], written[..], "{path}");
        let min = shape.box_min.map(|v| v - 2.0);
        let boxed = Change::Box {
            min,
            max: shape.box_max,
        };
        let both = with(bytes, &[boxed, moved]).unwrap();
        assert!(
            (diff(bytes, &both).iter()).all(|at| own.contains(at) || BOX.contains(at)),
            "{path}"
        );
        // Each given back, the copy is the client's file.
        let was = Change::Positions {
            mesh,
            values: &all[mesh].positions,
        };
        let unboxed = Change::Box {
            min: shape.box_min,
            max: shape.box_max,
        };
        assert_eq!(with(&both, &[was, unboxed]).unwrap(), bytes, "{path}");
        count.moved += 1;
    }

    // The first mesh's name that may change, one byte longer (or, where that is past the longest written, one byte
    // shorter): the file is that much longer or shorter, reads with the name, and is the client's file again once the
    // mesh has its own name back.
    let Some(mesh) = shape.meshes.iter().position(|m| m.texture_can_change) else {
        return;
    };
    let held = &shape.meshes[mesh].texture;
    let longer = [&b"x"[..], held].concat();
    let name = if longer.len() <= TEXTURE_MOST {
        &longer[..]
    } else {
        &held[1..]
    };
    let copy = with(bytes, &[Change::Texture { mesh, name }]).unwrap();
    assert_eq!(copy.len() + held.len(), bytes.len() + name.len(), "{path}");
    let now = super::shape(&copy).unwrap();
    assert_eq!(now.meshes[mesh].texture, name, "{path}");
    for episode8 in [false, true] {
        let rest = |s: &Shape, length: usize| s.read_length(episode8).map(|read| length - read);
        assert_eq!(rest(&now, copy.len()), rest(&shape, bytes.len()), "{path}");
    }
    let own = Change::Texture { mesh, name: held };
    assert_eq!(with(&copy, &[own]).unwrap(), bytes, "{path}");
    count.renamed += 1;
}

/// The `.SMOD` files of one client, the `part`th of every [`THREADS`].
fn client(dir: &Path, name: &str, part: usize) -> Counts {
    let index = Sah::read(&dir.join("data.sah")).unwrap();
    let episode8 = index.version == 1;
    let saf = Saf::open(&dir.join("data.saf")).unwrap();
    let mut count = Counts::default();
    let mut nth = 0;
    for (path, entry) in index.files() {
        let path = decode_ansi(&path).to_ascii_lowercase();
        if !path.ends_with(".smod") {
            continue;
        }
        nth += 1;
        if nth % THREADS != part {
            continue;
        }
        let bytes = saf.read(entry.offset, entry.size).unwrap();
        one(&bytes, episode8, &format!("{name}:{path}"), &mut count);
    }
    count
}

#[test]
#[ignore = "needs STUDIO_LEGACY_SAMPLES, the folder of the sample clients"]
fn every_static_model_of_the_four_clients_is_copied_as_it_was_and_changed_in_its_own_bytes_alone() {
    let Some(samples) = samples() else {
        eprintln!("STUDIO_LEGACY_SAMPLES is not set: skipped");
        return;
    };
    let before = listing(&samples);
    let mut all = Counts::default();
    for name in CLIENTS {
        let dir = samples.join(name);
        let parts: Vec<Counts> = std::thread::scope(|s| {
            let threads: Vec<_> = (0..THREADS)
                .map(|part| {
                    let dir = &dir;
                    s.spawn(move || client(dir, name, part))
                })
                .collect();
            (threads.into_iter()).map(|t| t.join().unwrap()).collect()
        });
        let mut count = Counts::default();
        parts.iter().for_each(|p| count.add(p));
        eprintln!("{name}: {count:?}");
        all.add(&count);
    }
    eprintln!("all: {all:?}");
    assert_eq!(listing(&samples), before, "a client's folder changed");
    assert!(all.files > 0 && all.renamed > 0 && all.moved > 0, "{all:?}");
    // What the writer's rule for names rests on: every mesh of the clients holds its name and one NUL, and the
    // longest name is the longest written.
    assert_eq!(
        (all.fills + all.nameless + all.other_form, all.longest),
        (0, TEXTURE_MOST),
        "{all:?}"
    );
    assert_eq!(all.one_nul, all.meshes, "{all:?}");
    // No client file holds a byte the reader does not read.
    assert_eq!(all.longer, 0, "{all:?}");
}
