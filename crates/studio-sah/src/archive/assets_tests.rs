//! The asset index on made-up lists of names, and (real, `STUDIO_LEGACY_SAMPLES`) on four real clients (Episodes 4, 5, 6
//! and 8), whose categories, folder spellings and file names in more than one folder are printed. Nothing is written.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use super::{AssetIndex, Category};
use crate::archive::ClientArchive;
use crate::file_name::decode_ansi;

/// The index of `names`, numbered in order.
fn index(names: &[&str]) -> AssetIndex {
    AssetIndex::of(names.iter().enumerate().map(|(i, n)| (i, n.as_bytes())))
}

fn spellings(index: &AssetIndex, category: Category) -> Vec<(String, usize)> {
    (index.spellings(category))
        .map(|(path, files)| (decode_ansi(path), files))
        .collect()
}

#[test]
fn a_terrain_texture_that_stands_only_in_another_folder_does_not_resolve() {
    let index = index(&[
        r"Entity\Texture\grass.dds",
        r"Etc\rock.dds",
        r"Terrain\Brush\sand.dds",
        r"Terrain\Detail\moss.dds",
        r"Detail\snow.dds",
        r"Old\Terrain\Detail\lava.dds",
    ]);
    for elsewhere in ["grass.dds", "rock.dds", "sand.dds", "snow.dds", "lava.dds"] {
        assert_eq!(
            index.resolve(Category::TerrainDetail, elsewhere.as_bytes()),
            None,
            "{elsewhere}"
        );
        assert_eq!(index.named(elsewhere.as_bytes()).len(), 1, "{elsewhere}");
    }
    assert_eq!(index.resolve(Category::TerrainDetail, b"moss.dds"), Some(3));
    assert_eq!(
        index.resolve(Category::EntityTexture, b"grass.dds"),
        Some(0)
    );
    assert_eq!(index.resolve(Category::EntityTexture, b"moss.dds"), None);
    // A name cannot climb out of its folder: no file's name has a `..` part.
    let climbing = br"..\..\Entity\Texture\grass.dds";
    assert_eq!(index.resolve(Category::TerrainDetail, climbing), None);
    assert_eq!(index.resolve(Category::TerrainDetail, b""), None);
    assert_eq!(index.count(Category::TerrainDetail), 1);
}

#[test]
fn a_name_resolves_in_any_case_under_a_root_data_and_in_a_folder_below() {
    let index = index(&[
        r"data\Terrain\Detail\Moss.DDS",
        r"DATA\world\1.wld",
        r"data\World\dungeon\Hall\floor.dg",
    ]);
    assert_eq!(index.resolve(Category::TerrainDetail, b"moss.dds"), Some(0));
    assert_eq!(index.resolve(Category::TerrainDetail, b"MOSS.dds"), Some(0));
    assert_eq!(index.resolve(Category::World, b"1.WLD"), Some(1));
    assert_eq!(index.resolve(Category::Dungeon, br"hall\FLOOR.dg"), Some(2));
    assert_eq!(index.resolve(Category::Dungeon, b"hall/floor.dg"), Some(2));
    assert_eq!(index.resolve(Category::Dungeon, b"floor.dg"), None);
    assert_eq!(
        spellings(&index, Category::TerrainDetail),
        [(r"data\Terrain\Detail".to_owned(), 1)]
    );
    assert_eq!(
        spellings(&index, Category::World),
        [(r"DATA\world".to_owned(), 1)]
    );
}

#[test]
fn two_spellings_of_one_folder_are_both_listed_and_both_resolve() {
    let index = index(&[
        r"Terrain\Detail\a.dds",
        r"terrain\detail\b.dds",
        r"Terrain\Detail\c.dds",
        r"data\Terrain\detail\d.dds",
    ]);
    assert_eq!(
        spellings(&index, Category::TerrainDetail),
        [
            (r"Terrain\Detail".to_owned(), 2),
            (r"data\Terrain\detail".to_owned(), 1),
            (r"terrain\detail".to_owned(), 1),
        ]
    );
    for (name, entry) in [("a.dds", 0), ("b.dds", 1), ("c.dds", 2), ("d.dds", 3)] {
        assert_eq!(
            index.resolve(Category::TerrainDetail, name.as_bytes()),
            Some(entry)
        );
    }
    assert_eq!(index.count(Category::TerrainDetail), 4);
    // A category the client has no file of has no spelling.
    assert_eq!(spellings(&index, Category::Water), []);
    assert!(index.duplicates().is_empty());
}

#[test]
fn a_name_in_two_folders_is_reported_and_two_spellings_of_one_folder_are_not() {
    let index = index(&[
        r"Terrain\Detail\grass.dds",
        r"Entity\Texture\GRASS.DDS",
        r"Entity\Texture\wall.dds",
        r"entity\texture\Wall.dds",
        r"Etc\grass.dds",
        r"Entity\Texture\alone.dds",
    ]);
    let duplicates = index.duplicates();
    assert_eq!(duplicates.len(), 1);
    assert_eq!(duplicates[0].name, b"grass.dds");
    let files: Vec<(usize, String)> = (duplicates[0].files.iter())
        .map(|(entry, path)| (*entry, decode_ansi(path)))
        .collect();
    assert_eq!(
        files,
        [
            (0, r"Terrain\Detail\grass.dds".to_owned()),
            (1, r"Entity\Texture\GRASS.DDS".to_owned()),
            (4, r"Etc\grass.dds".to_owned()),
        ]
    );
    assert_eq!(index.named(br"any\folder\Grass.dds"), [0, 1, 4]);
    assert_eq!(index.named(b"none.dds"), [0usize; 0]);
    // The terrain's own file is the one found, whatever its namesakes.
    assert_eq!(
        index.resolve(Category::TerrainDetail, b"grass.dds"),
        Some(0)
    );
}

#[test]
fn a_file_is_of_the_category_with_the_longest_folder_it_stands_in() {
    let index = index(&[
        r"world\1.wld",
        r"world\1.svr",
        r"world\dungeon\hall.dg",
        r"world\Field\3\a.dds",
        r"world\env\1.env",
        r"Sound\step.wav",
        r"Sound\back\town.wav",
        r"Sound\Music\login.wav",
        r"Effect\0.eft",
        r"Effect\DDS\spark.dds",
        r"Building\a.smod",
        r"Entity\Building\a.smod",
        r"Monster\3DC\m.3dc",
        r"Npc\DDS\n.dds",
        r"Character\Human\3DC\h.3dc",
        r"Entity\VAni\flag.vani",
        r"Entity\MAni\door.mani",
        "readme.txt",
        "World",
    ]);
    let counts: Vec<(Category, usize)> = Category::ALL
        .into_iter()
        .map(|c| (c, index.count(c)))
        .filter(|(_, n)| *n > 0)
        .collect();
    assert_eq!(
        counts,
        [
            (Category::World, 2),
            (Category::Dungeon, 1),
            (Category::Field, 1),
            (Category::Building, 1),
            (Category::MovingModel, 1),
            (Category::MovingBuilding, 1),
            (Category::Effect, 2),
            (Category::Character, 1),
            (Category::Monster, 1),
            (Category::Npc, 1),
            (Category::Sound, 1),
            (Category::Music, 1),
            (Category::SoundBack, 1),
        ]
    );
    assert_eq!(index.entries(Category::World), [0, 1]);
    assert_eq!(index.entries(Category::Sound), [5]);
    assert_eq!(index.files(), 19);
    // A file is found by its path below its category's folder, whichever category counts it.
    assert_eq!(index.resolve(Category::Sound, br"back\town.wav"), Some(6));
    assert_eq!(index.resolve(Category::SoundBack, b"town.wav"), Some(6));
    assert_eq!(index.resolve(Category::Music, b"login.wav"), Some(7));
    assert_eq!(index.resolve(Category::Music, b"town.wav"), None);
    assert_eq!(index.resolve(Category::Building, b"a.smod"), Some(11));
}

#[test]
fn the_plain_path_is_found_before_the_one_under_data_and_a_later_copy_before_an_earlier() {
    let under_first = index(&[r"data\Terrain\Detail\a.dds", r"Terrain\Detail\a.dds"]);
    assert_eq!(
        under_first.resolve(Category::TerrainDetail, b"a.dds"),
        Some(1)
    );
    let plain_first = index(&[r"Terrain\Detail\a.dds", r"data\Terrain\Detail\a.dds"]);
    assert_eq!(
        plain_first.resolve(Category::TerrainDetail, b"a.dds"),
        Some(0)
    );
    let twice = index(&[r"Terrain\Detail\a.dds", r"Terrain\Detail\A.dds"]);
    assert_eq!(twice.resolve(Category::TerrainDetail, b"a.dds"), Some(1));
    // A folder `data` is the root only at the start of a name.
    let deeper = index(&[r"Etc\data\Terrain\Detail\a.dds", "data"]);
    assert_eq!(deeper.resolve(Category::TerrainDetail, b"a.dds"), None);
}

#[test]
fn the_summary_lists_every_category_with_its_folder_and_the_duplicates_by_path() {
    let index = index(&[
        r"data\Terrain\Detail\grass.dds",
        r"data\Entity\Texture\grass.dds",
    ]);
    let summary = index.summary();
    assert_eq!(summary.files, 2);
    assert_eq!(summary.categories.len(), Category::ALL.len());
    let detail = (summary.categories.iter())
        .find(|c| c.category == Category::TerrainDetail)
        .unwrap();
    assert_eq!(
        (detail.folder.as_str(), detail.files),
        (r"Terrain\Detail", 1)
    );
    assert_eq!(detail.spellings[0].path, r"data\Terrain\Detail");
    assert_eq!(summary.duplicates.len(), 1);
    assert_eq!(summary.duplicates[0].entries, [0, 1]);
    assert_eq!(
        summary.duplicates[0].paths,
        [
            r"data\Terrain\Detail\grass.dds",
            r"data\Entity\Texture\grass.dds"
        ]
    );
    let json = serde_json::to_value(&summary).unwrap();
    assert_eq!(json["categories"][12]["category"], "terrainDetail");
}

/// The archive's check that the `data.saf` it holds is the one beside the index: not asked here.
fn is_at(_: &std::fs::File, _: &std::path::Path) -> std::io::Result<bool> {
    Ok(true)
}

/// Real (`STUDIO_LEGACY_SAMPLES`): each sample client's index. Every category the maps name has files, each file is
/// found again by its category and its name there, and what is printed is the client's own spelling of each folder.
/// Ignored unless asked for (`--ignored`); unset, it fails.
#[test]
#[ignore = "needs STUDIO_LEGACY_SAMPLES, the folder of the sample clients"]
fn real_clients_are_indexed_by_category() {
    let Some(samples) = std::env::var_os("STUDIO_LEGACY_SAMPLES").map(std::path::PathBuf::from)
    else {
        panic!("STUDIO_LEGACY_SAMPLES is not set");
    };
    for name in ["EP4", "EP5", "EP6", "EP8"] {
        let sah = samples.join(name).join("data.sah");
        let archive = ClientArchive::from_sah_with_keys(&sah, is_at, &[]).unwrap();
        let started = std::time::Instant::now();
        let index = AssetIndex::of_archive(&archive);
        let took = started.elapsed();
        let summary = index.summary();
        println!(
            "{name}: {} files indexed in {took:?}, {} names in more than one folder",
            summary.files,
            summary.duplicates.len()
        );
        for c in &summary.categories {
            let spelled: Vec<String> = (c.spellings.iter())
                .map(|s| format!("{} ({})", s.path, s.files))
                .collect();
            println!(
                "  {:?}: {} files; {}",
                c.category,
                c.files,
                spelled.join(", ")
            );
        }
        let near_maps = (summary.duplicates.iter())
            .filter(|d| d.entries.iter().any(|&e| in_a_map_category(&index, e)))
            .count();
        println!(
            "  {near_maps} of those names have a file in a folder a map's names are read from"
        );
        for category in [
            Category::World,
            Category::Dungeon,
            Category::Building,
            Category::EntityTexture,
            Category::TerrainDetail,
            Category::Effect,
            Category::Monster,
            Category::Npc,
            Category::Character,
            Category::Sound,
        ] {
            assert!(index.count(category) > 0, "{name}: {category:?}");
        }
        // Each file of a category is the one found by its name below the category's folder.
        for category in Category::ALL {
            for &entry in index.entries(category) {
                let full = &archive.entries()[entry].name;
                let below = &full[full.len() - below_folder(full, category)..];
                assert_eq!(
                    index.resolve(category, below),
                    Some(entry),
                    "{name}: {}",
                    decode_ansi(full)
                );
            }
        }
    }
}

/// How many bytes of `full` stand below `category`'s folder (the folder may stand under a root `data`).
fn below_folder(full: &[u8], category: Category) -> usize {
    let under = full.len() > 5 && full[..5].eq_ignore_ascii_case(b"data\\");
    full.len() - if under { 5 } else { 0 } - category.folder().len() - 1
}

/// Whether `entry` is a file of a category a map names its files in.
fn in_a_map_category(index: &AssetIndex, entry: usize) -> bool {
    [
        Category::Dungeon,
        Category::Building,
        Category::Shape,
        Category::Tree,
        Category::Grass,
        Category::MovingModel,
        Category::MovingBuilding,
        Category::Object,
        Category::EntityTexture,
        Category::Water,
        Category::TerrainDetail,
        Category::Effect,
        Category::Sky,
        Category::Sound,
        Category::Music,
        Category::SoundBack,
    ]
    .into_iter()
    .any(|c| index.entries(c).binary_search(&entry).is_ok())
}
