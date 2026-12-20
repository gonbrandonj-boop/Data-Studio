//! A terrain layer's detail texture is the file of that name in the client's terrain detail folder, and no other: on a
//! made-up client, and (real, `STUDIO_LEGACY_SAMPLES`) counted over every map of four real clients against the two
//! rules the pictures had before, which also took a file of that name from any folder.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::collections::HashMap;

use studio_formats::archive::ClientArchive;
use studio_formats::archive::folder::list_folder;
use studio_formats::file_name::{basename, decode_ansi, fold, id_of};
use studio_formats::legacy;
use studio_formats::model::texture_ref::original_dds_name;
use studio_formats::world::scene::WorldModel;

use super::tiny_world;
use crate::protocol::Open;
use crate::scene::{Client, Scene, load};

/// A folder holding the tiny map as `world\1.wld`, whose one terrain layer names `grass.tga`, and a small green picture
/// at each of `pictures` (paths below the folder, parts split by `/`).
fn client_with(pictures: &[&str]) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("world")).unwrap();
    std::fs::write(dir.path().join("world").join("1.wld"), tiny_world()).unwrap();
    let green = image::RgbaImage::from_pixel(4, 4, image::Rgba([40, 160, 40, 255]));
    for picture in pictures {
        let at = dir.path().join(picture);
        std::fs::create_dir_all(at.parent().unwrap()).unwrap();
        let png = at.with_extension("png");
        green
            .save_with_format(&png, image::ImageFormat::Png)
            .unwrap();
        std::fs::rename(&png, &at).unwrap();
    }
    dir
}

fn scene_of(client: &tempfile::TempDir) -> Scene {
    let open = Open {
        source: client.path().to_path_buf(),
        map: 1,
        x: 2.0,
        z: 2.0,
        revision: 1,
        world: None,
    };
    load(&open).unwrap().0
}

#[test]
fn a_file_of_the_layers_name_in_another_folder_is_not_the_terrains_texture() {
    // The name stands in the entity textures, in a folder of its own and at the top, as `.dds` and as the layer
    // spells it: none of them is in the terrain detail folder.
    let client = client_with(&[
        "Entity/Texture/grass.dds",
        "Etc/grass.dds",
        "Etc/Detail/grass.tga",
        "grass.dds",
        "Terrain/grass.dds",
        "Terrain/Brush/grass.dds",
    ]);
    let found = Client::open(client.path()).unwrap();
    assert_eq!(found.detail(b"grass.tga"), None);
    // Both pictures drew one of those files before.
    let listing = list_folder(client.path()).unwrap();
    let archive = ClientArchive::from_extracted(client.path(), &listing, 0).unwrap();
    let (game, studio) = Before::of(&archive).found(b"grass.tga");
    assert!(game.is_some() && studio.is_some());
    let scene = scene_of(&client);
    let terrain = scene.terrain.as_ref().unwrap();
    assert_eq!(terrain.parts.len(), 1);
    assert_eq!(terrain.parts[0].texture, None);
    assert!(scene.textures.is_empty());
    // The layer's texture is counted as skipped, once; the house too.
    assert_eq!((scene.skipped_models, scene.skipped_textures), (1, 1));
}

#[test]
fn the_terrains_texture_is_found_in_its_folder_however_the_client_spells_it() {
    let client = client_with(&["data/TERRAIN/detail/Grass.DDS", "Etc/grass.dds"]);
    let found = Client::open(client.path()).unwrap();
    assert!(found.detail(b"GRASS.tga").is_some());
    let scene = scene_of(&client);
    let terrain = scene.terrain.as_ref().unwrap();
    assert_eq!(terrain.parts[0].texture, Some(0));
    assert_eq!(scene.textures.len(), 1);
    assert_eq!(scene.skipped_textures, 0);
}

/// The archive's check that the `data.saf` it holds is the one beside the index: not asked here.
fn is_at(_: &std::fs::File, _: &std::path::Path) -> std::io::Result<bool> {
    Ok(true)
}

/// The two lookups the pictures had before the asset index, kept here to count what they found that the index does
/// not: the path first, then a file with the texture's last name in any folder (the Game picture took the last such
/// file of the client, the Studio picture the first).
struct Before {
    ids: HashMap<u64, usize>,
    first: HashMap<Vec<u8>, usize>,
    last: HashMap<Vec<u8>, usize>,
}

impl Before {
    fn of(archive: &ClientArchive) -> Self {
        let (mut ids, mut first, mut last) = (HashMap::new(), HashMap::new(), HashMap::new());
        for (i, entry) in archive.entries().iter().enumerate() {
            if entry.id != 0 {
                ids.insert(entry.id, i);
                first.entry(fold(basename(&entry.name))).or_insert(i);
                last.insert(fold(basename(&entry.name)), i);
            }
        }
        Self { ids, first, last }
    }

    /// The file at `Terrain\detail\<dds>`, under a root `data` too.
    fn at_path(&self, dds: &[u8]) -> Option<usize> {
        let path = [b"Terrain\\detail\\".as_slice(), dds].concat();
        let under = [b"data\\".as_slice(), &path].concat();
        (self.ids.get(&id_of(&path)))
            .or_else(|| self.ids.get(&id_of(&under)))
            .copied()
    }

    /// What each picture drew for the layer texture `own`: the Game picture's file, the Studio picture's.
    fn found(&self, own: &[u8]) -> (Option<usize>, Option<usize>) {
        let dds = original_dds_name(own, 5);
        let at = self.at_path(&dds);
        let by = |names: &HashMap<Vec<u8>, usize>| {
            [dds.as_slice(), own]
                .iter()
                .find_map(|n| names.get(&fold(basename(n))).copied())
        };
        (
            at.or_else(|| by(&self.last)),
            at.or_else(|| by(&self.first)),
        )
    }
}

/// Each `.wld` that stands in the client's `world` folder itself (under a root `data` too): its entry and its name.
fn world_files(archive: &ClientArchive) -> Vec<(usize, String)> {
    (archive.entries().iter().enumerate())
        .filter(|(_, e)| e.id != 0)
        .map(|(i, e)| (i, decode_ansi(&e.name)))
        .filter(|(_, name)| {
            let lower = name.to_ascii_lowercase();
            let below = lower.strip_prefix("data\\").unwrap_or(&lower);
            (below.strip_prefix("world\\"))
                .is_some_and(|file| file.ends_with(".wld") && !file.contains('\\'))
        })
        .collect()
}

/// Real (`STUDIO_LEGACY_SAMPLES`): every terrain layer texture of every map of the four sample clients, counted as the
/// asset index finds it and as the two pictures found it before. A name the index does not find and a picture did is
/// printed with the file that picture drew. Ignored unless asked for (`--ignored`); unset, it fails.
#[test]
#[ignore = "needs STUDIO_LEGACY_SAMPLES, the folder of the sample clients"]
fn real_terrain_textures_are_found_in_their_own_folder_only() {
    let Some(samples) = std::env::var_os("STUDIO_LEGACY_SAMPLES").map(std::path::PathBuf::from)
    else {
        panic!("STUDIO_LEGACY_SAMPLES is not set");
    };
    for name in ["EP4", "EP5", "EP6", "EP8"] {
        let sah = samples.join(name).join("data.sah");
        let client = Client::open(&sah).unwrap();
        let archive = ClientArchive::from_sah_with_keys(&sah, is_at, &[]).unwrap();
        let before = Before::of(&archive);
        let (mut maps, mut fields, mut named) = (0, 0, 0);
        let (mut now, mut game, mut studio, mut differ, mut own) = (0, 0, 0, 0, 0);
        let mut lost: Vec<String> = Vec::new();
        for (entry, file) in world_files(&archive) {
            let map = basename(file.as_bytes());
            let map = decode_ansi(&map[..map.len() - 4]);
            let Ok(bytes) = archive.read_entry(entry) else {
                continue;
            };
            let Ok(opened) = legacy::world::read(&file, &bytes, client.episode8) else {
                continue;
            };
            let WorldModel::World(world) = opened.value else {
                continue;
            };
            maps += 1;
            fields += usize::from(world.layers.iter().any(|l| !l.texture.is_empty()));
            for layer in world.layers.iter().filter(|l| !l.texture.is_empty()) {
                named += 1;
                let found = client.detail(&layer.texture).is_some();
                let (was_game, was_studio) = before.found(&layer.texture);
                now += usize::from(found);
                let dds = original_dds_name(&layer.texture, 5);
                own += usize::from(before.at_path(&dds).is_some());
                game += usize::from(was_game.is_some());
                studio += usize::from(was_studio.is_some());
                differ += usize::from(was_game != was_studio);
                if !found && (was_game.is_some() || was_studio.is_some()) {
                    let at = |e: Option<usize>| {
                        e.map_or("nothing".to_owned(), |e| {
                            decode_ansi(&archive.entries()[e].name)
                        })
                    };
                    lost.push(format!(
                        "map {map}: {} (the Game picture drew {}, the Studio picture {})",
                        decode_ansi(&layer.texture),
                        at(was_game),
                        at(was_studio)
                    ));
                }
            }
        }
        eprintln!(
            "{name}: {maps} maps read, {fields} with terrain layers, {named} layer textures named: {now} found now; \
             before, {game} by the Game picture and {studio} by the Studio picture ({own} of them in the terrain \
             detail folder, {differ} where the two drew different files)"
        );
        for line in &lost {
            eprintln!("{name}: no longer found: {line}");
        }
        // The index finds each texture that stands in the terrain detail folder, and no other.
        assert_eq!(now, own, "{name}");
        assert_eq!(lost.len(), game.max(studio) - now, "{name}");
    }
}
