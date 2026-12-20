//! Check client and the client's asset index: a map whose terrain names a texture the terrain detail folder does not
//! have is flagged, whatever other folder has a file of that name; and the file names that stand in more than one
//! folder are counted apart from the flags. On small clients made here.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::path::Path;
use std::sync::atomic::AtomicBool;

use studio_formats::sah::{Folder, Sah};

use super::check::{ClientCheck, Flag, check};
use super::map_edit_tests::field;
use super::tests::{Saf, folder, state};
use crate::commands::legacy_open::open;

/// A folder path (its parts, each a folder of the one before) and the names of its files.
type Held<'a> = (&'a [&'a str], &'a [&'a str]);

/// A client whose `world\0.wld` is a field with one terrain layer, `grass.tga`, and one building, `house.smod` (which
/// the client has), and whose other folders are `held`, checked. No two paths of `held` may start with the same
/// folder, nor with `world` or `Models`.
fn checked(dir: &Path, held: &[Held<'_>]) -> ClientCheck {
    let mut saf = Saf::default();
    let building = folder(b"Building", vec![saf.file(b"house.smod", b"model")], vec![]);
    let mut top = vec![
        folder(b"world", vec![saf.file(b"0.wld", &field(false))], vec![]),
        folder(b"Entity", vec![], vec![building]),
    ];
    for (path, names) in held {
        let (last, above) = path.split_last().unwrap();
        let files = (names.iter())
            .map(|n| saf.file(n.as_bytes(), b"picture"))
            .collect();
        let mut one: Folder = folder(last.as_bytes(), files, vec![]);
        for part in above.iter().rev() {
            one = folder(part.as_bytes(), vec![], vec![one]);
        }
        top.push(one);
    }
    let index = Sah {
        version: 0,
        reserved: [0; 40],
        root: folder(b"", vec![], top),
        tail: vec![0; 8],
        keyed: None,
        protection: None,
    };
    let client = dir.join("client");
    std::fs::create_dir_all(&client).unwrap();
    std::fs::write(client.join("data.sah"), index.to_bytes().unwrap()).unwrap();
    std::fs::write(client.join("data.saf"), saf.0).unwrap();
    let state = state(&dir.join("profile"));
    let id = open(&state, &client.join("data.sah")).unwrap().id;
    check(&state, id, &AtomicBool::new(false), &mut |_, _| {})
        .unwrap()
        .unwrap()
}

/// The files flagged `flag`, each with its words.
fn flagged(check: &ClientCheck, flag: Flag) -> Vec<(String, String)> {
    (check.flagged.iter())
        .filter(|g| g.title == flag.title())
        .flat_map(|g| &g.files)
        .map(|f| (f.path.clone(), f.why.clone().unwrap_or_default()))
        .collect()
}

#[test]
fn a_map_whose_terrain_texture_stands_in_its_folder_is_not_flagged_however_it_is_spelled() {
    let dir = tempfile::tempdir().unwrap();
    let check = checked(dir.path(), &[(&["TERRAIN", "detail"], &["Grass.DDS"])]);
    assert!(flagged(&check, Flag::Terrain).is_empty());
    assert!(flagged(&check, Flag::World).is_empty());
}

#[test]
fn a_map_whose_terrain_texture_is_missing_is_flagged_with_where_its_namesakes_stand() {
    let dir = tempfile::tempdir().unwrap();
    let none = flagged(&checked(&dir.path().join("a"), &[]), Flag::Terrain);
    assert_eq!(none.len(), 1, "{none:?}");
    assert_eq!(none[0].0, r"Data\world\0.wld");
    assert_eq!(
        none[0].1,
        "Its terrain names Terrain\\Detail\\grass.dds (slot 0), which the client does not have. A terrain texture is \
         read from Terrain\\Detail only: one of the same name in another folder is not it. The studio draws those \
         slots without a texture; what the game does with a terrain texture it does not find is not known. Add the \
         files to that folder, or give the slots a texture the client has."
    );
    // A file of that name in the entity textures, and another as the layer spells it: named, and still missing.
    let elsewhere = checked(
        &dir.path().join("b"),
        &[
            (&["Etc", "Texture"], &["grass.dds"]),
            (&["Old"], &["GRASS.TGA"]),
        ],
    );
    let named = flagged(&elsewhere, Flag::Terrain);
    assert_eq!(named.len(), 1, "{named:?}");
    assert!(
        named[0].1.starts_with(
            "Its terrain names Terrain\\Detail\\grass.dds (slot 0; files of that name are at Etc\\Texture\\grass.dds \
             and 1 more), which the client does not have."
        ),
        "{}",
        named[0].1
    );
    // The map's models are all there: the game's own refusal is not said of it.
    assert!(flagged(&elsewhere, Flag::World).is_empty());
}

#[test]
fn a_name_in_many_folders_says_its_first_namesakes_and_counts_the_rest() {
    let dir = tempfile::tempdir().unwrap();
    let folders = ["A1", "A2", "A3", "A4", "A5", "A6", "A7"];
    let mut held: Vec<Held<'_>> = vec![(&["Terrain", "Detail"], &["grass.dds"])];
    let paths: Vec<[&str; 1]> = folders.iter().map(|f| [*f]).collect();
    held.extend(paths.iter().map(|p| (&p[..], &["grass.dds"][..])));
    let same = checked(dir.path(), &held).same_names;
    assert_eq!(
        (same.names, same.by_maps, same.listed.files.len()),
        (1, 1, 8)
    );
    // Each of the eight has seven namesakes: five are named, two counted.
    let terrain = (same.listed.files.iter())
        .find(|f| f.path == r"Data\Terrain\Detail\grass.dds")
        .unwrap();
    assert_eq!(
        terrain.why.as_deref(),
        Some(
            r"Also at Data\A1\grass.dds, Data\A2\grass.dds, Data\A3\grass.dds, Data\A4\grass.dds, Data\A5\grass.dds and 2 more"
        )
    );
    assert!(
        same.listed
            .files
            .iter()
            .all(|f| f.why.as_deref().is_some_and(|w| w.ends_with("and 2 more")))
    );
}

#[test]
fn the_file_names_in_more_than_one_folder_are_counted_apart_from_the_flags() {
    let dir = tempfile::tempdir().unwrap();
    let held: [Held<'_>; 5] = [
        (&["Effect", "DDS"], &["wall.dds", "spark.dds"]),
        (&["Etc"], &["grass.dds", "x.bin", "WALL.dds"]),
        (&["Terrain", "Detail"], &["grass.dds"]),
        (&["Other"], &["x.bin"]),
        (&["Sky"], &["Grass.DDS"]),
    ];
    let with = checked(&dir.path().join("a"), &held);
    let same = &with.same_names;
    // grass.dds and wall.dds have a file a map's names are read from; x.bin has none.
    assert_eq!((same.names, same.by_maps), (3, 2));
    let listed: Vec<(&str, &str)> = (same.listed.files.iter())
        .map(|f| (f.path.as_str(), f.why.as_deref().unwrap()))
        .collect();
    assert_eq!(
        listed,
        [
            (
                r"Data\Etc\grass.dds",
                r"Also at Data\Terrain\Detail\grass.dds, Data\Sky\Grass.DDS"
            ),
            (
                r"Data\Terrain\Detail\grass.dds",
                r"Also at Data\Etc\grass.dds, Data\Sky\Grass.DDS"
            ),
            (
                r"Data\Sky\Grass.DDS",
                r"Also at Data\Etc\grass.dds, Data\Terrain\Detail\grass.dds"
            ),
            (r"Data\Effect\DDS\wall.dds", r"Also at Data\Etc\WALL.dds"),
            (r"Data\Etc\WALL.dds", r"Also at Data\Effect\DDS\wall.dds"),
        ]
    );
    assert!((same.listed.why.as_deref().unwrap()).starts_with(
        "3 file names stand in more than one folder of this client. Listed are the 2 with"
    ),);
    // None of them is flagged for it, and the map, whose texture is in its folder, is not flagged either.
    assert!(with.flagged.iter().all(|g| g.title != same.listed.title));
    assert!(flagged(&with, Flag::Terrain).is_empty());
    // A client with no such name has none.
    let without = checked(
        &dir.path().join("b"),
        &[(&["Terrain", "Detail"], &["grass.dds"])],
    );
    assert_eq!(
        (without.same_names.names, without.same_names.by_maps),
        (0, 0)
    );
    assert!(without.same_names.listed.files.is_empty());
}
