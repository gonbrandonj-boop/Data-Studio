//! What a map needs beside its models, on a small client made here: its terrain textures (from the terrain detail
//! folder alone), its effect file with what its rows play, its music and its sounds; and the terrain textures the
//! missing report names.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::path::{Path, PathBuf};

use studio_formats::sah::{Folder, Sah, SahFile};

use super::{EffectUse, FileUse, MapDepends, TerrainUse, map_depends};
use crate::commands::legacy_art_textures::missing_textures;
use crate::commands::legacy_map_draw::DetailMissing;
use crate::commands::legacy_open::open;
use crate::legacy::real_tests::samples;
use crate::legacy::route::tests::{entry, state};

/// A 256-byte name slot.
fn name(w: &mut Vec<u8>, text: &[u8]) {
    let mut slot = [0u8; 256];
    slot[..text.len()].copy_from_slice(text);
    w.extend(slot);
}

/// A count and that many names.
fn names(w: &mut Vec<u8>, all: &[&[u8]]) {
    w.extend((all.len() as u32).to_le_bytes());
    all.iter().for_each(|n| name(w, n));
}

/// A field of Episodes 4 to 6 with nothing placed: terrain layers `grass.tga`, `rock.tga` and `GRASS.TGA`; the effect
/// file `0.eft` with a row of sequence 0 and one of sequence 5; the music `town.wav` and `gone.wav`; the sounds
/// `step.wav`, `wind.wav` and `STEP.WAV`.
fn field() -> Vec<u8> {
    let mut w = Vec::new();
    w.extend(b"FLD\0");
    w.extend(2u32.to_le_bytes());
    [0u16, 100, 200, 300]
        .iter()
        .for_each(|h| w.extend(h.to_le_bytes()));
    w.extend([0u8; 4]);
    w.extend(3u32.to_le_bytes());
    for texture in [&b"grass.tga"[..], b"rock.tga", b"GRASS.TGA"] {
        name(&mut w, texture);
        w.extend(4.0f32.to_le_bytes());
        name(&mut w, b"");
    }
    name(&mut w, b"");
    w.extend([0u8; 7 * 8]); // seven empty placement lists
    w.extend([0u8; 8]); // no MANI names or rows
    name(&mut w, b"0.eft");
    w.extend(2u32.to_le_bytes());
    for sequence in [0i32, 5] {
        [1.0f32, 0.0, 1.0, 0.0, 0.0, 1.0, 0.0, 1.0, 0.0]
            .iter()
            .for_each(|v| w.extend(v.to_le_bytes()));
        w.extend(sequence.to_le_bytes());
    }
    w.extend([0u8; 12]);
    w.extend([0u8; 2 * 4]); // no object names or rows
    names(&mut w, &[b"town.wav", b"gone.wav"]);
    w.extend([0u8; 4]); // no music zones
    names(&mut w, &[b"step.wav", b"wind.wav", b"STEP.WAV"]);
    w.extend([0u8; 7 * 4]); // no sound zones, sounds, passed-over records, portals, spawns, boxes or NPCs
    (0..3).for_each(|_| name(&mut w, b""));
    w.extend([0u8; 9 * 4]);
    w.extend(10.0f32.to_le_bytes());
    w.extend(300.0f32.to_le_bytes());
    w
}

/// An EF3 naming the mesh `ring.3DE` and the texture `fog.dds`, with one record that draws with both and the
/// sequence `cast`, which plays it.
fn eft() -> Vec<u8> {
    let mut w = Vec::new();
    let i = |w: &mut Vec<u8>, v: i32| w.extend(v.to_le_bytes());
    let text = |w: &mut Vec<u8>, t: &[u8]| {
        w.extend((t.len() as i32).to_le_bytes());
        w.extend(t);
    };
    w.extend(b"EF3");
    i(&mut w, 1);
    text(&mut w, b"ring.3DE\0");
    i(&mut w, 1);
    text(&mut w, b"fog.dds\0");
    // One record: its name, 184 bytes of fields up to its two EF3 words, no keys, four words, one texture.
    i(&mut w, 1);
    text(&mut w, b"s\0");
    w.extend([0; 184]);
    (0..3).for_each(|_| i(&mut w, 0));
    w.extend([0u8; 16]);
    i(&mut w, 1);
    i(&mut w, 0);
    // One sequence of one entry: record 0 at half a second.
    i(&mut w, 1);
    text(&mut w, b"cast\0");
    i(&mut w, 1);
    i(&mut w, 0);
    w.extend(0.5f32.to_le_bytes());
    w
}

/// A client of Episode 4 with the field as `world\0.wld`, `grass.dds` in the terrain detail folder, a `rock.dds` in
/// `Etc` only, the effect file and its texture but not its mesh, and the sounds named in `field` but `gone.wav`
/// (`town.wav` in `Sound\Music`, `step.wav` in `Sound`, `wind.wav` in `Sound\back` and in `Sound`).
fn client(dir: &Path) -> PathBuf {
    client_with(dir, true)
}

/// [`client`], with its effect file or without it.
fn client_with(dir: &Path, effect_file: bool) -> PathBuf {
    let mut saf = Vec::new();
    let mut file = |name: &str, bytes: &[u8]| {
        let offset = saf.len() as u64;
        saf.extend(bytes);
        SahFile {
            name: [name.as_bytes(), b"\0"].concat(),
            offset,
            size: u32::try_from(bytes.len()).unwrap(),
            kept: 0,
        }
    };
    let folder = |name: &str, files: Vec<SahFile>, folders: Vec<Folder>| Folder {
        name: [name.as_bytes(), b"\0"].concat(),
        files,
        folders,
    };
    let world = folder("world", vec![file("0.wld", &field())], vec![]);
    let detail = folder("Detail", vec![file("Grass.dds", b"DDS ")], vec![]);
    let etc = folder("Etc", vec![file("rock.dds", b"DDS ")], vec![]);
    let pictures = folder("DDS", vec![file("fog.dds", b"DDS ")], vec![]);
    let own = match effect_file {
        true => vec![file("0.eft", &eft())],
        false => vec![],
    };
    let effect = folder("Effect", own, vec![pictures]);
    let music = folder("Music", vec![file("town.wav", b"RIFF")], vec![]);
    let back = folder("back", vec![file("wind.wav", b"RIFF")], vec![]);
    let own = vec![file("step.wav", b"RIFF"), file("wind.wav", b"RIFF")];
    let sound = folder("Sound", own, vec![music, back]);
    let top = vec![
        world,
        folder("Terrain", vec![], vec![detail]),
        etc,
        effect,
        sound,
    ];
    let index = Sah {
        version: 0,
        reserved: [0; 40],
        root: folder("", vec![], top),
        tail: vec![0; 8],
        keyed: None,
        protection: None,
    };
    std::fs::create_dir_all(dir).unwrap();
    std::fs::write(dir.join("data.sah"), index.to_bytes().unwrap()).unwrap();
    std::fs::write(dir.join("data.saf"), saf).unwrap();
    dir.join("data.sah")
}

fn used(name: &str, path: &str, there: bool) -> FileUse {
    FileUse {
        name: name.to_owned(),
        path: path.to_owned(),
        there,
    }
}

#[test]
fn a_map_needs_its_terrain_textures_its_effect_file_and_its_sounds_each_where_the_client_reads_it()
{
    let dir = tempfile::tempdir().unwrap();
    let state = state(&dir.path().join("profile"));
    let id = open(&state, &client(&dir.path().join("EP4"))).unwrap().id;
    let got = map_depends(&state, id, entry(&state, id, r"world\0.wld")).unwrap();
    let terrain = |slots: &[usize], name: &str, path: &str, there| TerrainUse {
        slots: slots.to_vec(),
        name: name.to_owned(),
        path: path.to_owned(),
        there,
    };
    let want = MapDepends {
        // `rock.dds` stands in `Etc`: not where a terrain texture is read, so the map's is missing.
        terrain: vec![
            terrain(&[0, 2], "grass.tga", r"Terrain\Detail\grass.dds", true),
            terrain(&[1], "rock.tga", r"Terrain\Detail\rock.dds", false),
        ],
        effect: Some(EffectUse {
            file: used("0.eft", r"Effect\0.eft", true),
            problem: None,
            no_sequence: vec![5],
            textures: vec![used("fog.dds", r"Effect\DDS\fog.dds", true)],
            meshes: vec![used("ring.3DE", r"Effect\3DE\ring.3DE", false)],
        }),
        music: vec![
            used("town.wav", r"Sound\Music\town.wav", true),
            used("gone.wav", r"Sound\Music\gone.wav", false),
        ],
        sounds: vec![
            // A sound is looked for in `Sound\Back` first: `wind.wav` stands in `Sound` too.
            used("step.wav", r"Sound\step.wav", true),
            used("wind.wav", r"Sound\Back\wind.wav", true),
        ],
    };
    assert_eq!(got, want);
    // A file that is no map is refused in words.
    let refused = map_depends(&state, id, entry(&state, id, r"Effect\0.eft")).unwrap_err();
    assert!(!refused.message.is_empty());
    // A client without the effect file: the map still names it, and it is said as not there, never as a map that
    // names none.
    let id = open(&state, &client_with(&dir.path().join("Bare"), false))
        .unwrap()
        .id;
    let got = map_depends(&state, id, entry(&state, id, r"world\0.wld")).unwrap();
    let effect = got.effect.expect("the map names an effect file");
    assert_eq!(effect.file, used("0.eft", r"Effect\0.eft", false));
    assert_eq!(
        (effect.problem, effect.textures, effect.meshes),
        (None, vec![], vec![])
    );
}

#[test]
fn the_missing_report_names_the_terrain_textures_the_terrain_detail_folder_lacks() {
    let dir = tempfile::tempdir().unwrap();
    let state = state(&dir.path().join("profile"));
    let id = open(&state, &client(&dir.path().join("EP4"))).unwrap().id;
    let got =
        missing_textures(&state, id, entry(&state, id, r"world\0.wld"), &[], &[0, 5]).unwrap();
    assert_eq!(
        got.terrain,
        [DetailMissing {
            slots: vec![1],
            name: "rock.tga".to_owned(),
            path: r"Terrain\Detail\rock.dds".to_owned(),
            elsewhere: vec![r"Etc\rock.dds".to_owned()],
        }]
    );
    // The effect sequences are told of as before: sequence 0 lacks no texture, the file has no sequence 5.
    assert_eq!(got.effects, [Some(Vec::new()), None]);
}

/// Real (`STUDIO_LEGACY_SAMPLES`): what every map directly in each sample client's `world` folder needs beside its
/// models, counted: how many of each kind the client has, and the first few it lacks. A terrain texture that is there
/// is in the terrain detail folder.
#[test]
#[ignore = "needs STUDIO_LEGACY_SAMPLES, the folder of the sample clients"]
fn real_maps_say_what_they_need_beside_their_models() {
    let Some(dir) = samples() else { return };
    for name in ["EP4", "EP5", "EP6", "EP8"] {
        let profile = tempfile::tempdir().unwrap();
        let state = state(profile.path());
        let id = open(&state, &dir.join(name).join("data.sah")).unwrap().id;
        let archive = state.archive(id).unwrap();
        let maps: Vec<usize> = (0..archive.pack.entries().len())
            .filter(|&e| {
                let path = archive.pack.display_name(e).to_ascii_lowercase();
                let file = path.rsplit('\\').next().unwrap_or_default();
                path.ends_with(&format!("world\\{file}")) && file.ends_with(".wld")
            })
            .collect();
        // [there, all] of terrain textures, effect files, effect textures, effect meshes, music, sounds.
        let mut counts = [[0usize; 2]; 6];
        let (mut read, mut lacking) = (0, Vec::new());
        let mut folders = std::collections::BTreeMap::new();
        for at in maps {
            let Ok(got) = map_depends(&state, id, at) else {
                continue;
            };
            read += 1;
            let mut count = |kind: usize, path: &str, there: bool| {
                counts[kind][0] += usize::from(there);
                counts[kind][1] += 1;
                if !there {
                    lacking.push(format!("{}: {path}", archive.pack.display_name(at)));
                }
            };
            for t in &got.terrain {
                assert!(t.path.starts_with(r"Terrain\Detail\"), "{}", t.path);
                count(0, &t.path, t.there);
            }
            if let Some(effect) = &got.effect {
                count(1, &effect.file.path, effect.file.there);
                (effect.textures.iter()).for_each(|f| count(2, &f.path, f.there));
                (effect.meshes.iter()).for_each(|f| count(3, &f.path, f.there));
            }
            (got.music.iter()).for_each(|f| count(4, &f.path, f.there));
            (got.sounds.iter()).for_each(|f| count(5, &f.path, f.there));
            for (kind, files) in [("music", &got.music), ("sound", &got.sounds)] {
                for f in files.iter().filter(|f| f.there) {
                    let folder = f.path.rsplit_once('\\').map_or("", |(folder, _)| folder);
                    *folders.entry((kind, folder.to_owned())).or_insert(0usize) += 1;
                }
            }
        }
        let said = |k: usize| format!("{}/{}", counts[k][0], counts[k][1]);
        println!(
            "{name}: {read} maps read; there/named: terrain {}, effect files {}, effect textures {}, effect meshes {}, \
             music {}, sounds {}; found in {folders:?}; {} lacking, the first: {:?}",
            said(0),
            said(1),
            said(2),
            said(3),
            said(4),
            said(5),
            lacking.len(),
            lacking.iter().take(8).collect::<Vec<_>>()
        );
        assert!(read > 0 && counts[0][1] > 0, "{name}");
    }
}
