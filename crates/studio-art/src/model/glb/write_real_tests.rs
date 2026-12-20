//! Real (`STUDIO_LEGACY_SAMPLES`): models of four real clients (Episodes 4, 5, 6 and 8), read from each `data.saf` into memory, written
//! as a .glb and read again by the writer itself. Nothing is written to disk but with `STUDIO_GLB_OUT` (a folder):
//! then a few files, for the client's own decoder. Ignored unless asked for (`--ignored`); unset, it fails.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::collections::BTreeMap;

use super::super::{CLIP_NAMES, GlbClip, to_original};
use super::tests::picture;
use super::*;
use crate::file_name::decode_ansi;
use crate::legacy::looks::{Wanted, in_client, wanted};
use crate::legacy::real_tests::{CLIENTS, listing, samples};
use crate::legacy::{Reader, ani, read, reader_of};
use crate::model::PreviewModel;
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

#[test]
#[ignore = "needs STUDIO_LEGACY_SAMPLES, the folder of the sample clients"]
fn every_creature_comes_back_whole_from_its_glb() {
    let Some(all) = each_client(|client, name| {
        let (mut counts, image) = (Counts::default(), picture());
        let store = legacy_layout::store().unwrap();
        for path in client.files.keys().filter(|p| p.ends_with(".mon")) {
            let Ok(table) = raw_file::open(*b"MON_", &client.read(path).unwrap(), LAYOUT, &store)
            else {
                continue;
            };
            let doc = TableDocument::decode(&table, &store).unwrap();
            let list = [Step::Field("records".to_owned())];
            let records =
                crate::sdata::fields::tables_of(&doc.schema, &doc.root, "records").unwrap();
            for row in 0..records.len() {
                let found = wanted("MON_", path, &doc.schema, &doc.root, &list, row);
                // A record the game draws nothing of has no model.
                let Ok(Wanted::Own { drawn, .. }) = found else {
                    continue;
                };
                let bytes = |path: &String| client.read(&path.to_ascii_lowercase());
                let meshes: Option<Vec<_>> = (drawn.parts.iter())
                    .map(|p| read(p.reader, &bytes(&p.mesh)?, false, 0).ok())
                    .collect();
                let clips: Option<Vec<_>> = (drawn.clips.iter())
                    .map(|path| ani::read(&bytes(path)?).ok())
                    .collect();
                let (Some(meshes), Some(clips)) = (meshes, clips) else {
                    continue;
                };
                let parts: Option<Vec<_>> = (meshes.iter())
                    .map(|o| {
                        let drawn = Drawn {
                            mesh: &o.model.meshes[0],
                            image: &image,
                            alpha: 0,
                        };
                        Some((drawn, o.model.skeleton.as_ref()?))
                    })
                    .collect();
                let names: Vec<_> = (0..clips.len()).map(|c| CLIP_NAMES[c]).collect();
                let clips: Vec<_> = names.into_iter().zip(&clips).collect();
                let Some(parts) = parts else { continue };
                let made = model(GlbKind::Entity, clips[0].1, &parts, &clips);
                if let Ok(glb) = &made {
                    let models: Vec<_> = meshes.iter().map(|o| &o.model).collect();
                    let made = back(glb, GlbKind::Entity, &models);
                    for (read, (_, clip)) in made.clips.iter().zip(&clips) {
                        let (whole, ..) = clip_back(read, clip);
                        assert!(whole < NEAR, "{name} {path} {row}: {whole}");
                    }
                }
                count(&mut counts, &format!("{name} {path} {row}"), made);
            }
        }
        println!("{name}: creatures {counts:?}");
        counts
    }) else {
        return;
    };
    assert_eq!(totals(&all), [(663, 43), (866, 58), (2073, 89), (1421, 90)]);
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
