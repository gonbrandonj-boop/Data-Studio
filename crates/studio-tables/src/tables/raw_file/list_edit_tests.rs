//! A body-part list (`.MLT`), an action list (`.ALT`), a model list (`.MON`) and a weapon list (`.ITM`) each open, save unchanged byte for
//! byte, and take one edit that changes only its own bytes; what the client would read as something else is refused,
//! and nothing is written of it. Fixtures made here, shaped as `parse` reads them.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use super::format_tests::{doc, models, put, weapons};
use super::write;
use crate::sdata::fields::{bytes_of, int_of, set_bytes, set_int, tables_mut, tables_of};
use crate::tables::TableDocument;

/// The places where `a` and `b` differ (same length).
fn changed(a: &[u8], b: &[u8]) -> Vec<usize> {
    assert_eq!(a.len(), b.len());
    (0..a.len()).filter(|&i| a[i] != b[i]).collect()
}

/// Row `i` of the root's list `list` gets `value` in `field`.
fn number(doc: &mut TableDocument, list: &str, i: usize, field: &str, value: u32) {
    let schema = doc.schema.clone();
    let rows = tables_mut(&schema, &mut doc.root, list).unwrap();
    set_int(&schema, &mut rows[i], field, value.into()).unwrap();
}

fn read_number(doc: &TableDocument, list: &str, i: usize, field: &str) -> u32 {
    let rows = tables_of(&doc.schema, &doc.root, list).unwrap();
    int_of(&doc.schema, &rows[i], field).unwrap() as u32
}

/// An ML2 file: two meshes, two textures, and three rows (mesh, texture, alpha) of 12 bytes each.
fn body_parts(rows: &[(i32, i32, u32)]) -> Vec<u8> {
    let mut out = b"ML2".to_vec();
    for names in [
        [&b"body.3DC"[..], b"hair.3DC"],
        [&b"body.dds"[..], b"hair.dds"],
    ] {
        out.extend(2u32.to_le_bytes());
        names.iter().for_each(|n| put(&mut out, n));
    }
    out.extend((rows.len() as u32).to_le_bytes());
    for (mesh, texture, alpha) in rows {
        out.extend(mesh.to_le_bytes());
        out.extend(texture.to_le_bytes());
        out.extend(alpha.to_le_bytes());
    }
    out
}

const PARTS: [(i32, i32, u32); 3] = [(0, 0, 0), (1, 1, 2), (-1, -1, 1)];
/// Where the rows of [`body_parts`] start: the signature, two lists of two 8-letter names, the row count.
const FIRST_PART: usize = 3 + 2 * (4 + 2 * (4 + 8)) + 4;

#[test]
fn a_body_part_list_opens_saves_unchanged_and_one_edit_changes_only_its_number() {
    let bytes = body_parts(&PARTS);
    let opened = doc(*b"MLT_", &bytes);
    assert_eq!(write(&opened, &bytes).unwrap(), bytes);
    assert_eq!(read_number(&opened, "entries", 1, "texture"), 1);
    assert_eq!(read_number(&opened, "entries", 2, "mesh"), u32::MAX);

    // Row 1's texture, 1 to 0: its four bytes and no other.
    let mut edited = doc(*b"MLT_", &bytes);
    number(&mut edited, "entries", 1, "texture", 0);
    let out = write(&edited, &bytes).unwrap();
    let at = FIRST_PART + 12 + 4;
    let diff = changed(&bytes, &out);
    assert!(
        !diff.is_empty() && diff.iter().all(|i| (at..at + 4).contains(i)),
        "{diff:?}"
    );
    assert_eq!(
        read_number(&doc(*b"MLT_", &out), "entries", 1, "texture"),
        0
    );
    assert_eq!(read_number(&doc(*b"MLT_", &out), "entries", 1, "alpha"), 2);
}

#[test]
fn a_body_part_list_refuses_what_the_client_would_not_read_and_writes_nothing() {
    let bytes = body_parts(&PARTS);
    // A blend the client has no meaning for.
    let mut edited = doc(*b"MLT_", &bytes);
    number(&mut edited, "entries", 0, "alpha", 3);
    let refused = write(&edited, &bytes).unwrap_err().to_string();
    assert!(refused.contains("is not 0 to 2"), "{refused}");
    // A texture the file does not name.
    let mut edited = doc(*b"MLT_", &bytes);
    number(&mut edited, "entries", 0, "texture", 2);
    let refused = write(&edited, &bytes).unwrap_err().to_string();
    assert!(refused.contains("is not in the file"), "{refused}");
    // A trail: a body part's file has no place for one.
    let mut edited = doc(*b"MLT_", &bytes);
    number(&mut edited, "entries", 0, "has_trail", 1);
    assert!(write(&edited, &bytes).is_err());
    // Bytes after the last row: never opened, so that none is lost.
    let longer = [&bytes[..], b"x"].concat();
    let layouts = crate::tables::legacy_layout::store().unwrap();
    let refused = super::open(
        *b"MLT_",
        &longer,
        crate::tables::legacy_layout::LAYOUT,
        &layouts,
    )
    .unwrap_err()
    .to_string();
    assert!(refused.contains("bytes after its last row"), "{refused}");
}

/// An AL3 file of three actions: one with a clip and its six numbers, one without a clip (the file holds no numbers for
/// it), one more with a clip; then bytes the client ignores.
fn actions() -> Vec<u8> {
    let mut out = b"AL3".to_vec();
    out.extend(3u32.to_le_bytes());
    put(&mut out, b"run.ANI");
    // End mode 2 under a byte the client does not read, next 5, a trail from 0.25 to 0.75, two skipped numbers.
    let run = [
        0x0102,
        5,
        0.25f32.to_bits(),
        0.75f32.to_bits(),
        0xAAAA_AAAA,
        0xBBBB_BBBB,
    ];
    out.extend(run.iter().flat_map(|n: &u32| n.to_le_bytes()));
    put(&mut out, b"");
    put(&mut out, b"hit.ANI");
    let hit = [1, 0, 0f32.to_bits(), 1f32.to_bits(), 7, 8];
    out.extend(hit.iter().flat_map(|n: &u32| n.to_le_bytes()));
    out.extend(b"tail");
    out
}

/// Where the first action's numbers start: the signature, the count, a 7-letter clip.
const RUN_NUMBERS: usize = 3 + 4 + 4 + 7;

#[test]
fn an_action_list_opens_saves_unchanged_and_one_edit_changes_only_its_number() {
    let bytes = actions();
    let opened = doc(*b"ALT_", &bytes);
    assert_eq!(write(&opened, &bytes).unwrap(), bytes);
    // The client reads the low byte of the end mode.
    assert_eq!(read_number(&opened, "actions", 0, "end_mode"), 2);
    assert_eq!(read_number(&opened, "actions", 0, "next"), 5);

    // "Next" of the first action, 5 to 9: its four bytes and no other.
    let mut edited = doc(*b"ALT_", &bytes);
    number(&mut edited, "actions", 0, "next", 9);
    let out = write(&edited, &bytes).unwrap();
    let at = RUN_NUMBERS + 4;
    let diff = changed(&bytes, &out);
    assert!(
        !diff.is_empty() && diff.iter().all(|i| (at..at + 4).contains(i)),
        "{diff:?}"
    );
    assert_eq!(read_number(&doc(*b"ALT_", &out), "actions", 0, "next"), 9);

    // The end mode, 2 to 1: one byte, and the byte above it the client does not read stays.
    let mut edited = doc(*b"ALT_", &bytes);
    number(&mut edited, "actions", 0, "end_mode", 1);
    let out = write(&edited, &bytes).unwrap();
    assert_eq!(changed(&bytes, &out), [RUN_NUMBERS]);
    assert_eq!(out[RUN_NUMBERS..RUN_NUMBERS + 4], 0x0101u32.to_le_bytes());
    assert!(out.ends_with(b"tail"));
}

#[test]
fn an_action_list_refuses_what_the_client_would_read_as_another_value() {
    let bytes = actions();
    // The game reads 0 to 255: 300 would be read as 44.
    let mut edited = doc(*b"ALT_", &bytes);
    number(&mut edited, "actions", 0, "end_mode", 300);
    let refused = write(&edited, &bytes).unwrap_err().to_string();
    assert!(refused.contains("the game reads 0 to 255"), "{refused}");
    // A number on a row without a clip: the file has no place for it.
    let mut edited = doc(*b"ALT_", &bytes);
    number(&mut edited, "actions", 1, "next", 4);
    assert!(write(&edited, &bytes).is_err());
}

/// [`body_parts`] with each name closed by a zero byte, as the clients' own `.MLT` files hold them.
fn closed_body_parts() -> Vec<u8> {
    let mut out = b"ML2".to_vec();
    for names in [
        [&b"body.3DC\0"[..], b"hair.3DC\0"],
        [&b"body.dds\0"[..], b"hair.dds\0"],
    ] {
        out.extend(2u32.to_le_bytes());
        names.iter().for_each(|n| put(&mut out, n));
    }
    out.extend(0u32.to_le_bytes());
    out
}

fn rename(doc: &mut TableDocument, list: &str, i: usize, name: &[u8]) {
    let schema = doc.schema.clone();
    let rows = tables_mut(&schema, &mut doc.root, list).unwrap();
    set_bytes(&schema, &mut rows[i], "bytes", name).unwrap();
}

#[test]
fn a_name_typed_over_a_closed_one_is_closed_the_same_and_the_old_name_gives_the_old_bytes() {
    let bytes = closed_body_parts();
    let opened = doc(*b"MLT_", &bytes);
    assert_eq!(write(&opened, &bytes).unwrap(), bytes);
    let name = |d: &TableDocument| {
        let rows = tables_of(&d.schema, &d.root, "meshes").unwrap();
        bytes_of(&d.schema, &rows[1], "bytes").unwrap()
    };
    // The table shows the name without its closing byte.
    assert_eq!(name(&opened), b"hair.3DC");

    // Another name of the same length: those letters and no other byte, the closing zero and the length as they were.
    let mut edited = doc(*b"MLT_", &bytes);
    rename(&mut edited, "meshes", 1, b"helm.3DC");
    let out = write(&edited, &bytes).unwrap();
    let at = bytes.windows(8).position(|w| w == b"hair.3DC").unwrap();
    let diff = changed(&bytes, &out);
    assert!(
        !diff.is_empty() && diff.iter().all(|i| (at..at + 8).contains(i)),
        "{diff:?}"
    );
    assert_eq!(out[at - 4..at], 9u32.to_le_bytes());
    assert_eq!(out[at + 8], 0);

    // Saved, opened again, and the old name typed: the file the client had, byte for byte.
    let mut back = doc(*b"MLT_", &out);
    assert_eq!(name(&back), b"helm.3DC");
    rename(&mut back, "meshes", 1, b"hair.3DC");
    assert_eq!(write(&back, &out).unwrap(), bytes);

    // A file whose names have no closing byte keeps them so.
    let open = body_parts(&PARTS);
    let mut edited = doc(*b"MLT_", &open);
    rename(&mut edited, "meshes", 1, b"helm.3DC");
    let out = write(&edited, &open).unwrap();
    assert_eq!(out.len(), open.len());
}

/// The texture of part 0 of record 0 of a `.MON` table.
fn texture(doc: &TableDocument) -> Vec<u8> {
    let records = tables_of(&doc.schema, &doc.root, "records").unwrap();
    let parts = tables_of(&doc.schema, &records[0], "parts").unwrap();
    bytes_of(&doc.schema, &parts[0], "texture").unwrap()
}

fn retexture(doc: &mut TableDocument, name: &[u8]) {
    let schema = doc.schema.clone();
    let records = tables_mut(&schema, &mut doc.root, "records").unwrap();
    let parts = tables_mut(&schema, &mut records[0], "parts").unwrap();
    set_bytes(&schema, &mut parts[0], "texture", name).unwrap();
}

#[test]
fn a_model_list_saves_unchanged_and_a_row_edited_changes_only_its_name() {
    for signature in [b"MO2", b"MO3", b"MO4"] {
        let bytes = models(signature, b"fx.EFT");
        let opened = doc(*b"MON_", &bytes);
        assert_eq!(write(&opened, &bytes).unwrap(), bytes, "{signature:?}");
        assert_eq!(texture(&opened), b"bear.dds");

        // A name of the same length: the file is the old one with those letters changed. The label, the render
        // byte, the clips, the parameter and the bytes after the record are the file's own.
        let mut edited = doc(*b"MON_", &bytes);
        retexture(&mut edited, b"boar.dds");
        let out = write(&edited, &bytes).unwrap();
        let at = bytes.windows(8).position(|w| w == b"bear.dds").unwrap();
        let diff = changed(&bytes, &out);
        assert!(
            !diff.is_empty() && diff.iter().all(|i| (at..at + 8).contains(i)),
            "{signature:?} {diff:?}"
        );
        assert_eq!(texture(&doc(*b"MON_", &out)), b"boar.dds");

        // A longer name: its length and letters, and everything after it moved on unchanged.
        let mut edited = doc(*b"MON_", &bytes);
        retexture(&mut edited, b"polar_bear.dds");
        let out = write(&edited, &bytes).unwrap();
        assert_eq!(out.len(), bytes.len() + 6, "{signature:?}");
        assert_eq!(out[..at - 4], bytes[..at - 4]);
        assert_eq!(out[at - 4..at], 14u32.to_le_bytes());
        assert_eq!(out[at + 14..], bytes[at + 8..]);
        assert_eq!(texture(&doc(*b"MON_", &out)), b"polar_bear.dds");
    }
}

#[test]
fn a_model_list_refuses_a_name_the_game_would_not_read() {
    let bytes = models(b"MO3", b"fx.EFT");
    let mut edited = doc(*b"MON_", &bytes);
    retexture(&mut edited, br"skins\bear.dds");
    let refused = write(&edited, &bytes).unwrap_err().to_string();
    assert!(
        refused.contains("is no file name the game reads"),
        "{refused}"
    );
}

/// Where the rows of a [`weapons`] file of two 7-letter meshes and two 7-letter textures start.
const FIRST_WEAPON: usize = 3 + 2 * (4 + 2 * (4 + 7)) + 4;
/// A weapon row without a trail: six numbers. An IT2 row has the weapon's place on 32 bodies after it.
const WEAPON: usize = 24;
const PLACES: usize = 32 * 32;

#[test]
fn a_weapon_list_saves_unchanged_and_a_row_edited_changes_only_its_number() {
    let names: [&[&[u8]]; 2] = [&[b"bow.3DC", b"axe.3DC"], &[b"bow.dds", b"axe.dds"]];
    for (signature, row) in [(&b"ITM"[..], WEAPON), (b"IT2", WEAPON + PLACES)] {
        let bytes = weapons(
            signature,
            names[0],
            names[1],
            &[(0, 0), (1, 1), (-1, -1)],
            0x40,
        );
        let opened = doc(*b"ITM_", &bytes);
        assert_eq!(write(&opened, &bytes).unwrap(), bytes, "{signature:?}");
        assert_eq!(read_number(&opened, "entries", 1, "alpha"), 1);

        // Row 1's blend, 1 to 0: the last of its six numbers. The number the game skips and, in IT2, the weapon's
        // place on each body are the file's own.
        let mut edited = doc(*b"ITM_", &bytes);
        number(&mut edited, "entries", 1, "alpha", 0);
        let out = write(&edited, &bytes).unwrap();
        let at = FIRST_WEAPON + row + 20;
        let diff = changed(&bytes, &out);
        assert!(
            !diff.is_empty() && diff.iter().all(|i| (at..at + 4).contains(i)),
            "{signature:?} {diff:?}"
        );
        assert_eq!(read_number(&doc(*b"ITM_", &out), "entries", 1, "alpha"), 0);
        assert_eq!(read_number(&doc(*b"ITM_", &out), "entries", 1, "effect"), 2);
    }
}

#[test]
fn a_weapon_list_refuses_a_trail_colour_that_is_none() {
    let bytes = weapons(b"ITM", &[b"bow.3DC"], &[b"bow.dds"], &[(0, 0)], 0);
    let mut edited = doc(*b"ITM_", &bytes);
    number(&mut edited, "entries", 0, "has_trail", 1);
    number(&mut edited, "entries", 0, "trail_color", 0x0100_0000);
    let refused = write(&edited, &bytes).unwrap_err().to_string();
    assert!(refused.contains("is no colour"), "{refused}");
    // A mesh the file does not name.
    let mut edited = doc(*b"ITM_", &bytes);
    number(&mut edited, "entries", 0, "mesh", 1);
    let refused = write(&edited, &bytes).unwrap_err().to_string();
    assert!(refused.contains("is not in the file"), "{refused}");
}

/// A table that holds a part of each row only in its file, by the row's place, takes a snapshot back only while it is
/// of the bytes the snapshot was taken of: a table opened from the file as it was saved since refuses it, looked at
/// or put back, and nothing changes. A table of the same bytes takes it.
#[test]
fn a_snapshot_of_rows_held_by_their_place_goes_back_only_onto_the_same_file() {
    use crate::tables::path::Step;
    use crate::tables::session::{Session, rows_by_place, snapshot_head};
    use studio_base::crypto::sha256;

    let layouts = crate::tables::legacy_layout::store().unwrap();
    let session = |bytes: &[u8]| {
        let table = super::open(
            *b"MLT_",
            bytes,
            crate::tables::legacy_layout::LAYOUT,
            &layouts,
        );
        Session::open(&table.unwrap(), &layouts, Default::default()).unwrap()
    };
    let bytes = body_parts(&PARTS);
    let sum = sha256(&bytes);
    let mut first = session(&bytes);
    assert!(rows_by_place(&first.doc.schema_id));
    let take = |s: &Session, of| {
        let (name, table) = ("Three rows".to_owned(), "body.MLT".to_owned());
        s.snapshot(name, table, false, "test".to_owned(), 1, of)
            .unwrap()
    };
    let snap = take(&first, Some(&sum));
    assert_eq!(
        snapshot_head(&snap).unwrap().of.as_deref().map(str::len),
        Some(64)
    );

    // The last row removed, and the file saved so: two rows.
    let list = [Step::Field("entries".into())];
    first.remove_rows(&list, &[2]).unwrap();
    let saved = write(&first.doc, &bytes).unwrap();
    assert_ne!(saved, bytes);
    // In the session that took it, the rows are still of the bytes it was opened from: it goes back.
    assert_eq!(first.restore(&snap, Some(&sum)).unwrap(), 1);
    assert_eq!(write(&first.doc, &bytes).unwrap(), bytes);

    // Opened again from the saved file, the rows are of other bytes: refused, and nothing changed.
    let mut again = session(&saved);
    let now = sha256(&saved);
    let root = again.doc.root.clone();
    for refused in [
        again.snapshot_differs(&snap, Some(&now)).map(|_| ()),
        again.restore(&snap, Some(&now)).map(|_| ()),
        // A table whose owner does not know its bytes is not taken for the same file either.
        again.restore(&snap, None).map(|_| ()),
        again.restore(&take(&first, None), Some(&now)).map(|_| ()),
    ] {
        let why = refused.unwrap_err().to_string();
        assert!(why.contains("by the row's place"), "{why}");
    }
    assert!(again.doc.root == root && !again.dirty());
    assert_eq!(write(&again.doc, &saved).unwrap(), saved);
}
