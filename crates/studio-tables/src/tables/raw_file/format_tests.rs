//! A weapon list made IT2 over Episode 8's file of its name and back, byte for byte;
//! a row that file does not hold alike refuses the change by name, nothing made; an MO3 model list made MO2 and MO4.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use super::{MappingFile, open, write_over};
use crate::tables::TableDocument;
use crate::tables::legacy_layout::{LAYOUT, store};

/// A name as the character files hold it.
pub(super) fn put(out: &mut Vec<u8>, name: &[u8]) {
    out.extend((name.len() as u32).to_le_bytes());
    out.extend(name);
}

/// A weapon list with these names and rows (mesh, texture), no trail; an IT2 row's 32 places (a pandaIT2 row's 48)
/// are `fill` plus its row.
pub(super) fn weapons(
    signature: &[u8],
    meshes: &[&[u8]],
    textures: &[&[u8]],
    rows: &[(i32, i32)],
    fill: u8,
) -> Vec<u8> {
    let mut out = signature.to_vec();
    for names in [meshes, textures] {
        out.extend((names.len() as u32).to_le_bytes());
        names.iter().for_each(|n| put(&mut out, n));
    }
    out.extend((rows.len() as u32).to_le_bytes());
    for (i, (mesh, texture)) in rows.iter().enumerate() {
        // Mesh, texture, effect 2, a number the game skips, no trail, alpha 1.
        out.extend([*mesh, *texture, 2, 9, 0, 1].map(i32::to_le_bytes).concat());
        let bodies = match signature {
            b"IT2" => 32,
            b"pandaIT2" => 48,
            _ => 0,
        };
        out.resize(out.len() + bodies * 32, fill + i as u8);
    }
    out
}

/// A `.MON` of one model with the label, the render byte, 17 empty clips and sounds, effect file 5 `fifth` in MO3 and
/// MO4, one part, the parameter, no events, and bytes after it.
pub(super) fn models(signature: &[u8; 3], fifth: &[u8]) -> Vec<u8> {
    let mut out = [&signature[..], &1u32.to_le_bytes()].concat();
    put(&mut out, b"Bear");
    out.push(3);
    (0..17).for_each(|_| put(&mut out, b""));
    if signature != b"MO2" {
        put(&mut out, fifth);
    }
    out.extend(1u32.to_le_bytes());
    put(&mut out, b"bear.3DC");
    put(&mut out, b"bear.dds");
    out.extend([7u32, 0].map(u32::to_le_bytes).concat());
    out.extend(b"rest");
    out
}

/// The file as its table, read through the built-in layout.
pub(super) fn doc(schema_id: [u8; 4], bytes: &[u8]) -> TableDocument {
    let layouts = store().unwrap();
    let table = open(schema_id, bytes, LAYOUT, &layouts).unwrap();
    TableDocument::decode(&table, &layouts).unwrap()
}

/// `bytes` of a `schema_id` file in the format `to` over `base`, with what it says it leaves out.
pub(super) fn changed(
    schema_id: [u8; 4],
    bytes: &[u8],
    to: &[u8],
    base: Option<&[u8]>,
) -> Result<(Vec<u8>, Vec<String>), String> {
    let mut notes = Vec::new();
    let made = write_over(&doc(schema_id, bytes), bytes, to, base, &mut notes);
    made.map(|made| (made, notes)).map_err(|e| e.to_string())
}

/// The 32 places of each row of an IT2 file.
pub(super) fn places(it2: &[u8]) -> Vec<Vec<u8>> {
    let file = MappingFile::parse(it2, false).unwrap();
    file.entries.into_iter().map(|e| e.transforms).collect()
}

const MESHES: [&[u8]; 2] = [b"bow.3DC", b"axe.3DC"];
const TEXTURES: [&[u8]; 2] = [b"bow.dds", b"axe.dds"];

/// An Episode 6 weapon list: a bow, an axe and a row of neither.
fn ep6() -> Vec<u8> {
    weapons(b"ITM", &MESHES, &TEXTURES, &[(0, 0), (1, 1), (-1, -1)], 0)
}

#[test]
fn a_weapon_list_becomes_it2_over_episode_8s_file_and_back_byte_for_byte() {
    let itm = ep6();
    // Episode 8's file lists its names in another order and has a row more: its rows are matched by what they name.
    let base = weapons(
        b"IT2",
        &[b"axe.3DC", b"bow.3DC", b"new.3DC"],
        &[b"axe.dds", b"bow.dds", b"new.dds"],
        &[(1, 1), (0, 0), (-1, -1), (2, 2)],
        40,
    );
    let (it2, notes) = changed(*b"ITM_", &itm, b"IT2", Some(&base)).unwrap();
    assert!(notes.is_empty(), "{notes:?}");
    assert!(it2.starts_with(b"IT2"));
    // Each row is held where the base's row of its place is.
    assert_eq!(places(&it2), places(&base)[..3]);
    // The same table, and back as ITM: the source byte for byte.
    assert!(doc(*b"ITM_", &it2).root == doc(*b"ITM_", &itm).root);
    let (back, notes) = changed(*b"ITM_", &it2, b"ITM", None).unwrap();
    assert!(back == itm);
    assert_eq!(
        notes,
        [
            "Where each body holds the weapon is left out, for every row: an ITM file has no place for it"
        ]
    );
    // Episode 8's own file as ITM, and IT2 again over itself: that file byte for byte.
    let (own, _) = changed(*b"ITM_", &base, b"ITM", None).unwrap();
    assert!(changed(*b"ITM_", &own, b"IT2", Some(&base)).unwrap().0 == base);
}

#[test]
fn a_row_episode_8s_file_does_not_hold_alike_refuses_the_change_by_name() {
    let itm = ep6();
    // Row 1 names another texture there, and there is no row 2.
    let base = weapons(
        b"IT2",
        &MESHES,
        &[b"bow.dds", b"axe_red.dds"],
        &[(0, 0), (1, 1)],
        40,
    );
    let why = changed(*b"ITM_", &itm, b"IT2", Some(&base)).unwrap_err();
    assert!(
        why.starts_with("entries 1 (axe.3DC, axe.dds), 2 (none, none): ")
            && why.contains("nothing was made"),
        "{why}"
    );
    // A row whose mesh is none in one file and named in the other is not alike either.
    let none = weapons(b"IT2", &MESHES, &TEXTURES, &[(0, 0), (1, 1), (0, -1)], 40);
    let why = changed(*b"ITM_", &itm, b"IT2", Some(&none)).unwrap_err();
    assert!(why.starts_with("entries 2 (none, none): "), "{why}");

    // No base, a base of another format, and a source that is no ITM file: refused, nothing guessed.
    let why = changed(*b"ITM_", &itm, b"IT2", None).unwrap_err();
    assert!(why.contains("Episode 8's own file"), "{why}");
    let rows = [(0, 0), (1, 1), (-1, -1)];
    for other in [&b"ITM"[..], b"pandaIT2"] {
        let not_it2 = weapons(other, &MESHES, &TEXTURES, &rows, 0);
        let why = changed(*b"ITM_", &itm, b"IT2", Some(&not_it2)).unwrap_err();
        assert!(why.contains("not an IT2 weapon list"), "{why}");
    }
    let it2 = weapons(b"IT2", &MESHES, &TEXTURES, &rows, 5);
    let why = changed(*b"ITM_", &it2, b"IT2", Some(&it2)).unwrap_err();
    assert!(why.contains("only an ITM weapon list is made IT2"), "{why}");
    // pandaIT2 is a source only: no place is made up for its 48 bodies.
    assert!(changed(*b"ITM_", &itm, b"pandaIT2", Some(&base)).is_err());
}

#[test]
fn an_mo3_model_list_becomes_mo2_and_mo4() {
    let mo3 = models(b"MO3", b"bear.EFT");
    let (mo2, notes) = changed(*b"MON_", &mo3, b"MO2", None).unwrap();
    assert!(mo2 == models(b"MO2", b""));
    assert_eq!(
        notes,
        [
            "Effect file 5 is left out: an MO2 file has no place for it. Records with a name there (1): 0 (bear.EFT)."
        ]
    );
    let (mo4, notes) = changed(*b"MON_", &mo3, b"MO4", None).unwrap();
    assert!(mo4 == models(b"MO4", b"bear.EFT") && notes.is_empty());
    // MO2 to MO4 and back: the same bytes, nothing left out.
    let (made, notes) = changed(*b"MON_", &mo2, b"MO4", None).unwrap();
    assert!(made == models(b"MO4", b"") && notes.is_empty());
    assert_eq!(
        changed(*b"MON_", &made, b"MO2", None),
        Ok((mo2, Vec::new()))
    );
    // A model list never becomes a weapon list, nor MO3.
    for to in [&b"ITM"[..], b"IT2", b"MO3"] {
        assert!(changed(*b"MON_", &mo3, to, None).is_err());
    }
}

/// The studio's own 32 MiB for a character file, just below it, at it and above it: a file of that size is read
/// (and opened or refused for what it holds, never for its size), one byte more is refused for its size, in words
/// that say the limit is the studio's.
#[test]
fn a_character_file_is_refused_for_its_size_only_past_the_studios_32_mib() {
    let store = store().unwrap();
    for (name, signature) in [("a.itm", &b"IT2"[..]), ("a.mlt", b"ML2"), ("a.alt", b"AL3")] {
        let schema_id = super::schema_of_path(name).unwrap();
        let mut file = signature.to_vec();
        for len in [super::MAX_FILE - 1, super::MAX_FILE] {
            file.resize(len, 0);
            let why = open(schema_id, &file, LAYOUT, &store)
                .map_or_else(|e| e.to_string(), |_| String::new());
            assert!(!why.contains("32 MiB"), "{name} of {len} bytes: {why}");
        }
        file.resize(super::MAX_FILE + 1, 0);
        let why = open(schema_id, &file, LAYOUT, &store)
            .unwrap_err()
            .to_string();
        assert!(
            why.contains("larger than 32 MiB") && why.contains("the studio"),
            "{name}: {why}"
        );
    }
}
