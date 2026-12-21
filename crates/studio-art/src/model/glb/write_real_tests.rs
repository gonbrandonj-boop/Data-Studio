//! Real (`STUDIO_LEGACY_SAMPLES`): models of four real clients (Episodes 4, 5, 6 and 8), read from each `data.saf` into memory, written
//! as a .glb and read again by the writer itself. Nothing is written to disk but with `STUDIO_GLB_OUT` (a folder):
//! then a few files, for the client's own decoder. Ignored unless asked for (`--ignored`); unset, it fails.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::collections::BTreeMap;

use super::super::{CLIP_NAMES, GlbClip, GlbPart, to_fbx, to_original};
use super::tests::picture;
use super::*;
use crate::file_name::decode_ansi;
use crate::legacy::looks::{Wanted, in_client, wanted};
use crate::legacy::real_tests::{CLIENTS, listing, samples};
use crate::legacy::{Reader, ani, read, reader_of};
use crate::model::PreviewModel;
use crate::model::fbx;
use crate::model::skin::skin_mesh;
use crate::sah::{Saf, Sah};
use crate::tables::legacy_layout::{self, LAYOUT};
use crate::tables::path::Step;
use crate::tables::{TableDocument, raw_file};

/// A client's files by their paths in lower case.
struct Client {
    files: BTreeMap<String, (u64, u32)>,
    saf: Saf,
}

impl Client {
    fn open(dir: &std::path::Path) -> Self {
        let index = Sah::read(&dir.join("data.sah")).unwrap();
        let files = (index.files().into_iter())
            .map(|(path, f)| {
                (
                    in_client(&decode_ansi(&path)).to_ascii_lowercase(),
                    (f.offset, f.size),
                )
            })
            .collect();
        let saf = Saf::open(&dir.join("data.saf")).unwrap();
        Self { files, saf }
    }

    fn read(&self, path: &str) -> Option<Vec<u8>> {
        let &(offset, size) = self.files.get(path)?;
        Some(self.saf.read(offset, size).unwrap())
    }
}

/// Runs `one` on each client at once; what each gives, in order. The samples are unchanged after it.
fn each_client<T: Send>(one: fn(&Client, &str) -> T) -> Option<Vec<T>> {
    let samples = samples()?;
    let before = listing(&samples);
    let out = std::thread::scope(|s| {
        let runs = CLIENTS.map(|name| {
            let dir = samples.join(name);
            s.spawn(move || one(&Client::open(&dir), name))
        });
        runs.into_iter().map(|run| run.join().unwrap()).collect()
    });
    assert_eq!(listing(&samples), before, "the samples were written");
    Some(out)
}

/// Keeps `bytes` as `name` for the client's own decoder.
fn keep(name: &str, bytes: &[u8]) {
    if let Some(dir) = std::env::var_os("STUDIO_GLB_OUT") {
        std::fs::write(std::path::Path::new(&dir).join(name), bytes).unwrap();
    }
}

/// The meshes `glb` gives an old client, in order, as `parts` of it: each draws what its own file drew.
fn back(glb: &[u8], kind: GlbKind, parts: &[&PreviewModel]) -> to_original::Original {
    let made = to_original::read(glb, kind, Some(parts.len()), None).unwrap();
    assert_eq!(made.lost, [""; 0]);
    let reader = match kind {
        GlbKind::Item => Reader::Item,
        _ => Reader::Character,
    };
    for (part, was) in made.parts.iter().zip(parts) {
        let is = read(reader, &part.mesh, false, 0).unwrap().model;
        let (a, b) = (&is.meshes[0], &was.meshes[0]);
        assert!(a.positions == b.positions && a.uvs == b.uvs && a.indices == b.indices);
        assert_eq!(a.normals, unit(&b.normals));
        let (Some(held), Some(own)) = (&a.skin, &b.skin) else {
            continue;
        };
        let own = influences("own", own).unwrap();
        assert_eq!(held.joints, own.joints);
        assert!(
            held.weights
                .iter()
                .zip(&own.weights)
                .all(|p| apart(p) < 1e-6)
        );
        let (is, was) = (
            is.skeleton.unwrap().joints,
            &was.skeleton.as_ref().unwrap().joints,
        );
        assert_eq!(is.len(), part.bones);
        assert!(
            is.iter()
                .zip(was)
                .all(|(a, b)| a.inverse_bind == b.inverse_bind)
        );
    }
    made
}

/// `made` written as an `.ANI` of `was`'s form and read again: the farthest a number of a bone's matrix is from `was` on
/// the whole frames, and half way between them; and whether the start poses are `was`'s.
fn clip_back(made: &GlbClip, was: &Animation) -> (f32, f32, bool) {
    let bytes = to_original::clip(made, was.key_offset == 1).unwrap();
    let is = ani::read(&bytes).unwrap();
    assert_eq!(
        (is.last_frame, is.key_offset),
        (was.last_frame, was.key_offset)
    );
    let far = |frame: f32| {
        let (is, was) = (sample_frame(&is, frame), sample_frame(was, frame));
        let pairs = is.joints.iter().zip(&was.joints);
        pairs
            .flat_map(|(a, b)| a.global.iter().zip(&b.global))
            .map(apart)
            .fold(0.0, f32::max)
    };
    let whole = (0..=was.last_frame).map(|f| far(f as f32));
    let half = (0..was.last_frame).map(|f| far(f as f32 + 0.5));
    let own = is.tracks.len() == was.tracks.len()
        && is
            .tracks
            .iter()
            .zip(&was.tracks)
            .all(|(a, b)| a.bind == b.bind);
    (whole.fold(0.0, f32::max), half.fold(0.0, f32::max), own)
}

const NO_NUMBER: &str = "normal is not a number, which a .glb cannot hold";

/// Files written, and those refused by reason.
type Counts = (usize, BTreeMap<String, usize>);

/// Per client: written, refused. The refusals: a number that is none, a flat bone, a joint that scales, a clip of another
/// skeleton or with fewer bones, and places so far out that a float rounds them by more than 0.001.
fn totals(all: &[Counts]) -> Vec<(usize, usize)> {
    all.iter()
        .map(|(made, not)| (*made, not.values().sum()))
        .collect()
}

/// Counts `made`; a refusal by its words without names and numbers.
fn count(counts: &mut Counts, what: &str, made: Result<Vec<u8>>) {
    match made {
        Ok(bytes) => {
            // One file of each client in 400.
            if counts.0.is_multiple_of(400) {
                keep(
                    &format!("{}.glb", what.replace(['\\', ' ', '.'], "_")),
                    &bytes,
                );
            }
            counts.0 += 1;
        }
        Err(e) => {
            println!("{what}: {e}");
            let why = e.to_string();
            let why = why
                .trim_matches(|c: char| !c.is_ascii())
                .replace(|c: char| c.is_ascii_digit(), "");
            *counts.1.entry(why).or_default() += 1;
        }
    }
}

#[test]
#[ignore = "needs STUDIO_LEGACY_SAMPLES, the folder of the sample clients"]
fn every_character_mesh_comes_back_from_its_glb() {
    let Some(all) = each_client(|client, name| {
        let (mut counts, image) = (Counts::default(), picture());
        for path in client
            .files
            .keys()
            .filter(|p| reader_of(p) == Some(Reader::Character))
        {
            let Ok(opened) = read(Reader::Character, &client.read(path).unwrap(), false, 0) else {
                continue;
            };
            let palette = opened.model.skeleton.as_ref().unwrap();
            let drawn = Drawn {
                mesh: &opened.model.meshes[0],
                image: &image,
                alpha: 1,
            };
            // A body's part; any other is of a whole model.
            let body = path.starts_with("character") && !path.contains("wing");
            let kind = if body { GlbKind::Part } else { GlbKind::Entity };
            let made = model(kind, &standing(palette), &[(drawn, palette)], &[]);
            if let Ok(glb) = &made {
                back(glb, kind, &[&opened.model]);
            }
            count(&mut counts, &format!("{name} {path}"), made);
        }
        println!("{name}: meshes {counts:?}");
        counts
    }) else {
        return;
    };
    assert_eq!(
        totals(&all),
        [(2260, 24), (3211, 46), (7046, 73), (6411, 75)]
    );
}

#[test]
#[ignore = "needs STUDIO_LEGACY_SAMPLES, the folder of the sample clients"]
fn every_clip_plays_from_its_glb_as_the_game_plays_it() {
    let Some(all) = each_client(|client, name| {
        let mut counts = Counts::default();
        // Clips with their own start poses, and by form those that move more than 0.01 elsewhere between two frames.
        let (mut own, mut between) = (0, [0, 0]);
        for path in client.files.keys().filter(|p| p.ends_with(".ani")) {
            let Ok(clip) = ani::read(&client.read(path).unwrap()) else {
                continue;
            };
            let made = model(GlbKind::Clip, &clip, &[], &[("motion", &clip)]);
            if let Ok(glb) = &made {
                let read = to_original::read(glb, GlbKind::Clip, None, None).unwrap();
                assert_eq!(read.lost, [""; 0]);
                let (whole, half, start) = clip_back(&read.clips[0], &clip);
                assert!(whole < NEAR, "{name} {path}: {whole}");
                own += usize::from(start);
                between[clip.key_offset as usize - 1] += usize::from(half > 0.01);
            }
            count(&mut counts, &format!("{name} {path}"), made);
        }
        println!(
            "{name}: clips {counts:?}, {own} with their own start, {between:?} apart between frames"
        );
        counts
    }) else {
        return;
    };
    assert_eq!(
        totals(&all),
        [(3341, 85), (3636, 95), (5521, 136), (5825, 126)]
    );
}

/// Every record of a `.mon` of `client` that the game draws with files the client has: where it is, its meshes and
/// its clips.
fn creatures(
    client: &Client,
    name: &str,
    mut one: impl FnMut(&str, &[PreviewModel], &[Animation]),
) {
    let store = legacy_layout::store().unwrap();
    for path in client.files.keys().filter(|p| p.ends_with(".mon")) {
        let Ok(table) = raw_file::open(*b"MON_", &client.read(path).unwrap(), LAYOUT, &store)
        else {
            continue;
        };
        let doc = TableDocument::decode(&table, &store).unwrap();
        let list = [Step::Field("records".to_owned())];
        let records = crate::sdata::fields::tables_of(&doc.schema, &doc.root, "records").unwrap();
        for row in 0..records.len() {
            let found = wanted("MON_", path, &doc.schema, &doc.root, &list, row);
            // A record the game draws nothing of has no model.
            let Ok(Wanted::Own { drawn, .. }) = found else {
                continue;
            };
            let bytes = |path: &String| client.read(&path.to_ascii_lowercase());
            let meshes: Option<Vec<_>> = (drawn.parts.iter())
                .map(|p| Some(read(p.reader, &bytes(&p.mesh)?, false, 0).ok()?.model))
                .collect();
            let clips: Option<Vec<_>> = (drawn.clips.iter())
                .map(|path| ani::read(&bytes(path)?).ok())
                .collect();
            let (Some(meshes), Some(clips)) = (meshes, clips) else {
                continue;
            };
            if meshes.iter().all(|m| m.skeleton.is_some()) {
                one(&format!("{name} {path} {row}"), &meshes, &clips);
            }
        }
    }
}

/// A creature as the `.glb` the studio exports of it.
fn creature(
    image: &EmbeddedImage,
    meshes: &[PreviewModel],
    clips: &[Animation],
) -> Result<Vec<u8>> {
    let parts: Vec<_> = (meshes.iter())
        .filter_map(|m| {
            let drawn = Drawn {
                mesh: &m.meshes[0],
                image,
                alpha: 0,
            };
            Some((drawn, m.skeleton.as_ref()?))
        })
        .collect();
    let clips: Vec<_> = CLIP_NAMES.iter().copied().zip(clips).collect();
    model(GlbKind::Entity, clips[0].1, &parts, &clips)
}

#[test]
#[ignore = "needs STUDIO_LEGACY_SAMPLES, the folder of the sample clients"]
fn every_creature_comes_back_whole_from_its_glb() {
    let Some(all) = each_client(|client, name| {
        let (mut counts, image) = (Counts::default(), picture());
        creatures(client, name, |what, meshes, clips| {
            let made = creature(&image, meshes, clips);
            if let Ok(glb) = &made {
                let models: Vec<_> = meshes.iter().collect();
                let made = back(glb, GlbKind::Entity, &models);
                for (read, clip) in made.clips.iter().zip(clips) {
                    let (whole, ..) = clip_back(read, clip);
                    assert!(whole < NEAR, "{what}: {whole}");
                }
            }
            count(&mut counts, what, made);
        });
        println!("{name}: creatures {counts:?}");
        counts
    }) else {
        return;
    };
    assert_eq!(totals(&all), [(663, 43), (866, 58), (2073, 89), (1421, 90)]);
}

/// Where each corner of each triangle of `part` is at `frame` of `clip`.
fn corners(part: &GlbPart, clip: &Animation, frame: f32) -> Vec<f32> {
    let skinned = skin_mesh(&part.mesh, &part.palette, &sample_frame(clip, frame)).unwrap();
    let corner = |i: &u32| {
        let at = *i as usize * 3;
        [
            skinned.positions[at],
            skinned.positions[at + 1],
            skinned.positions[at + 2],
        ]
    };
    part.mesh.indices.iter().flat_map(corner).collect()
}

/// Every creature the studio exports, written as an `.fbx` and read again by the reader any `.fbx` goes through:
/// the same triangles, each corner where it was at every frame of every clip. Per client: those that played, the
/// farthest any corner was from its place, and those not written or not read, by reason.
#[test]
#[ignore = "needs STUDIO_LEGACY_SAMPLES, the folder of the sample clients"]
fn every_creature_plays_from_its_fbx_as_from_its_glb() {
    let Some(all) = each_client(|client, name| {
        let image = picture();
        let (mut played, mut farthest) = (0usize, 0f32);
        let mut not: BTreeMap<String, usize> = BTreeMap::new();
        creatures(client, name, |what, meshes, clips| {
            let Ok(glb) = creature(&image, meshes, clips) else {
                return;
            };
            let was = decode(&glb, GlbKind::Entity).unwrap();
            let read = to_fbx::write(&glb, "creature").and_then(|made| {
                let mut open = |name: &str| match made.files.iter().find(|(n, _)| n == name) {
                    Some((_, bytes)) => Ok(bytes.clone()),
                    None => Err(std::io::Error::from(std::io::ErrorKind::NotFound)),
                };
                decode(
                    &fbx::to_glb(&made.files[0].1, &mut open)?.glb,
                    GlbKind::Entity,
                )
            });
            let is = match read {
                Ok(is) => is,
                Err(e) => {
                    println!("{what}: {e}");
                    let why = e.to_string().replace(|c: char| c.is_ascii_digit(), "");
                    *not.entry(why).or_default() += 1;
                    return;
                }
            };
            assert_eq!(is.parts.len(), was.parts.len(), "{what}");
            assert_eq!(is.clips.len(), was.clips.len(), "{what}");
            let mut far = 0f32;
            for (now, then) in is.clips.iter().zip(&was.clips) {
                assert_eq!(now.name, then.name, "{what}");
                assert_eq!(
                    now.animation.last_frame, then.animation.last_frame,
                    "{what}"
                );
                for frame in 0..=then.animation.last_frame {
                    for (a, b) in is.parts.iter().zip(&was.parts) {
                        let now = corners(a, &now.animation, frame as f32);
                        let then = corners(b, &then.animation, frame as f32);
                        assert_eq!(now.len(), then.len(), "{what}");
                        // An .fbx does not keep the mark of the game's own order, so a triangle may come back
                        // turned over: the same three corners, the last two the other way round.
                        for (is, was) in now.as_chunks::<9>().0.iter().zip(then.as_chunks::<9>().0)
                        {
                            let turned: [f32; 9] =
                                std::array::from_fn(|i| was[[0, 1, 2, 6, 7, 8, 3, 4, 5][i]]);
                            let apart_from =
                                |was: &[f32; 9]| is.iter().zip(was).map(apart).fold(0.0, f32::max);
                            far = far.max(apart_from(was).min(apart_from(&turned)));
                        }
                    }
                }
            }
            if far > 0.01 {
                println!("{what}: {far} apart");
            }
            farthest = farthest.max(far);
            played += 1;
        });
        println!("{name}: {played} played, at most {farthest} apart, not: {not:?}");
        (played, farthest, not)
    }) else {
        return;
    };
    for (_, farthest, not) in &all {
        assert!(*farthest < 0.01, "{farthest}");
        assert!(not.is_empty(), "{not:?}");
    }
    let played: Vec<usize> = all.iter().map(|(played, ..)| *played).collect();
    assert_eq!(played, [663, 866, 2073, 1421]);
}

#[test]
#[ignore = "needs STUDIO_LEGACY_SAMPLES, the folder of the sample clients"]
fn every_item_mesh_comes_back_from_its_glb_as_it_was() {
    let Some(all) = each_client(|client, name| {
        let (mut counts, image) = (Counts::default(), picture());
        for path in client
            .files
            .keys()
            .filter(|p| reader_of(p) == Some(Reader::Item))
        {
            let Ok(opened) = read(Reader::Item, &client.read(path).unwrap(), false, 0) else {
                continue;
            };
            let drawn = Drawn {
                mesh: &opened.model.meshes[0],
                image: &image,
                alpha: 0,
            };
            match item("item", &drawn) {
                Ok(bytes) => {
                    back(&bytes, GlbKind::Item, &[&opened.model]);
                    if counts.0 == 0 {
                        keep(&format!("item {name}.glb"), &bytes);
                    }
                    counts.0 += 1;
                }
                Err(e) => {
                    println!("{name} {path}: {e}");
                    let why = e.to_string();
                    let why = why.split_once("'s ").map_or(&*why, |(_, rest)| rest);
                    *counts.1.entry(why.to_owned()).or_default() += 1;
                }
            }
        }
        println!("{name}: {counts:?}");
        counts
    }) else {
        return;
    };
    // Refused: a normal that is not a number, as the client's own export refuses it.
    let refused = |count| match count {
        0 => BTreeMap::new(),
        _ => BTreeMap::from([(NO_NUMBER.to_owned(), count)]),
    };
    let expected = [(298, 0), (404, 10), (451, 11), (502, 12)];
    assert_eq!(all, expected.map(|(made, not)| (made, refused(not))));
}
