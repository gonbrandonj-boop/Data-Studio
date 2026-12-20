//! Real: the maps of the real clients at hand (`D:\NotoriousCaptureData` or `STUDIO_NOTORIOUS_DATA`, the EP6-era client
//! `STUDIO_EP6_DATA`, passed over when it is not set): every model a map names and every effect sequence of
//! its effect file is told of, a texture it lacks is a path the client does not have, and a model that is not there is
//! not told of. A client not there is passed over.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::path::{Path, PathBuf};

use studio_formats::sah::{Folder, Sah, SahFile};
use studio_formats::tables::text::show_codepage;
use studio_formats::world::scene::WorldModel;

use super::{Depends, ModelName, TextureUse, depends, missing_textures};
use crate::commands::legacy_maps::read_entry;
use crate::commands::legacy_models::tests::smod;
use crate::commands::legacy_open::open;
use crate::legacy::map_edit_tests::field;
use crate::legacy::row_files::entry_now;
use crate::state::AppState;

fn clients() -> Vec<PathBuf> {
    let env = |key: &str, or: &str| {
        std::env::var_os(key).map_or_else(|| PathBuf::from(or), PathBuf::from)
    };
    [
        env("STUDIO_NOTORIOUS_DATA", r"D:\NotoriousCaptureData"),
        std::env::var_os("STUDIO_EP6_DATA").map_or_else(PathBuf::new, PathBuf::from),
    ]
    .into_iter()
    .filter(|d| !d.as_os_str().is_empty())
    .filter_map(|d| {
        ["data.sah", "Data.sah"]
            .map(|n| d.join(n))
            .into_iter()
            .find(|p| p.is_file())
    })
    .collect()
}

#[test]
fn a_real_maps_models_and_effects_say_which_textures_their_client_lacks() {
    for sah in clients() {
        let profile = tempfile::tempdir().unwrap();
        let mut state = AppState::default();
        state.profile = Some(profile.path().to_path_buf());
        let id = open(&state, &sah).unwrap().id;
        let entries = state.archive(id).unwrap().pack.entries().len();
        let maps: Vec<usize> = (0..entries)
            .filter(|&e| {
                let name = state
                    .archive(id)
                    .unwrap()
                    .pack
                    .display_name(e)
                    .to_ascii_lowercase();
                name.ends_with(r"world\0.wld") || name.ends_with(r"world\1.wld")
            })
            .collect();
        let (mut told, mut lacking) = (0, 0);
        for at in maps {
            let Ok((_, opened, page, ..)) = read_entry(&state, id, at) else {
                continue;
            };
            let WorldModel::World(w) = opened.value else {
                continue;
            };
            let mut models: Vec<ModelName> = (w.placements.iter().enumerate())
                .flat_map(|(k, l)| l.names.iter().map(move |n| (k, n)))
                .map(|(k, n)| ModelName {
                    list: format!("place{k}"),
                    name: show_codepage(n, page),
                })
                .filter(|m| !m.name.is_empty())
                .take(100)
                .collect();
            models.push(ModelName {
                list: "place0".into(),
                name: "studio-no-such-model.smod".into(),
            });
            let sequences: Vec<usize> = (0..w.effects.len().min(50)).collect();
            let got = missing_textures(&state, id, at, &models, &sequences).unwrap();
            assert_eq!(
                (got.models.len(), got.effects.len()),
                (models.len(), sequences.len())
            );
            assert_eq!(
                got.models.last().unwrap(),
                &None,
                "a model not there is not told of"
            );
            let archive = state.archive(id).unwrap();
            for path in got.models.iter().chain(&got.effects).flatten().flatten() {
                assert!(
                    entry_now(&state, &archive, path).is_none(),
                    "{path} is there"
                );
                lacking += 1;
            }
            told += got
                .models
                .iter()
                .chain(&got.effects)
                .filter(|m| m.is_some())
                .count();
        }
        println!(
            "{}: {told} models and effects told of, {lacking} textures lacking",
            sah.display()
        );
        assert!(told > 0, "{}", sah.display());
    }
}

/// An Episode 4 client in `dir`: `world\0.wld` placing `house.smod` (an SMOD drawn with `wall.tga`, which the client
/// reads as `Entity\Texture\wall.dds`), with that texture when `wall`.
fn small(dir: &Path, wall: bool) -> PathBuf {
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
    let world = folder("world", vec![file("0.wld", &field(false))], vec![]);
    let building = folder("Building", vec![file("house.smod", &smod())], vec![]);
    let texture = folder(
        "Texture",
        if wall {
            vec![file("wall.dds", b"DDS ")]
        } else {
            vec![]
        },
        vec![],
    );
    let entity = folder("Entity", vec![], vec![building, texture]);
    let index = Sah {
        version: 0,
        reserved: [0; 40],
        root: folder("", vec![], vec![world, entity]),
        tail: vec![0; 8],
        keyed: None,
        protection: None,
    };
    std::fs::create_dir_all(dir).unwrap();
    std::fs::write(dir.join("data.sah"), index.to_bytes().unwrap()).unwrap();
    std::fs::write(dir.join("data.saf"), saf).unwrap();
    dir.join("data.sah")
}

#[test]
fn a_model_whose_texture_the_client_lacks_names_it() {
    let dir = tempfile::tempdir().unwrap();
    for (wall, lacking) in [
        (false, vec![r"Entity\Texture\wall.dds".to_owned()]),
        (true, vec![]),
    ] {
        let mut state = AppState::default();
        state.profile = Some(dir.path().join(format!("profile{wall}")));
        let id = open(&state, &small(&dir.path().join(format!("c{wall}")), wall))
            .unwrap()
            .id;
        let at = (0..state.archive(id).unwrap().pack.entries().len())
            .find(|&e| {
                state
                    .archive(id)
                    .unwrap()
                    .pack
                    .display_name(e)
                    .eq_ignore_ascii_case(r"world\0.wld")
            })
            .unwrap();
        let models = [
            ModelName {
                list: "place0".into(),
                name: "House.SMOD".into(),
            },
            ModelName {
                list: "place0".into(),
                name: "gone.smod".into(),
            },
        ];
        let got = missing_textures(&state, id, at, &models, &[0]).unwrap();
        assert_eq!(got.models, [Some(lacking), None]);
        assert_eq!(got.effects, [None], "no effect file: not told");
    }
    let too_many = vec![
        ModelName {
            list: "place0".into(),
            name: "x".into()
        };
        257
    ];
    let mut state = AppState::default();
    state.profile = Some(dir.path().join("p"));
    let id = open(&state, &small(&dir.path().join("c"), true))
        .unwrap()
        .id;
    assert!(missing_textures(&state, id, 0, &too_many, &[]).is_err());
}

#[test]
fn what_a_model_needs_is_its_file_and_each_texture_with_whether_the_client_has_it() {
    let dir = tempfile::tempdir().unwrap();
    for wall in [false, true] {
        let mut state = AppState::default();
        state.profile = Some(dir.path().join(format!("profile{wall}")));
        let id = open(&state, &small(&dir.path().join(format!("c{wall}")), wall))
            .unwrap()
            .id;
        let archive = state.archive(id).unwrap();
        let at = (0..archive.pack.entries().len())
            .find(|&e| {
                archive
                    .pack
                    .display_name(e)
                    .eq_ignore_ascii_case(r"world\0.wld")
            })
            .unwrap();
        drop(archive);
        let name = |list: &str, name: &str| ModelName {
            list: list.into(),
            name: name.into(),
        };
        let asked = [
            name("place0", "House.SMOD"),
            name("place0", "gone.smod"),
            name("effects", "3"),
        ];
        let got = depends(&state, id, at, &asked).unwrap();
        assert_eq!(got.len(), 3);
        assert_eq!(
            got[0],
            Depends {
                file: Some(r"Entity\Building\House.SMOD".to_owned()),
                there: true,
                problem: None,
                textures: vec![TextureUse {
                    name: got[0].textures[0].name.clone(),
                    path: Some(r"Entity\Texture\wall.dds".to_owned()),
                    there: wall,
                }],
            }
        );
        // A model the client lacks: its file is named, nothing is said of textures nobody read.
        assert_eq!(
            got[1],
            Depends {
                file: Some(r"Entity\Building\gone.smod".to_owned()),
                ..Depends::default()
            }
        );
        // A list whose rows name no file: the client was not asked, which is said, and is not "the client lacks it".
        assert_eq!((got[2].file.as_ref(), got[2].there), (None, false));
        assert!(got[2].problem.as_ref().unwrap().contains("not looked for"));
        assert!(got[2].textures.is_empty());
        assert!(depends(&state, id, at, &vec![name("place0", "x"); 257]).is_err());
    }
}
