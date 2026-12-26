//! Episode 5.4's 81-byte items in the editor, over a synthetic file: every field opens from its place and saves alone
//! at it, a value wider than its place and a value with no place are refused, and a new item is written as 81 bytes.
//! An item takes every byte of its record with it when its key changes.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use super::SLOTS;
use crate::Result;
use crate::sdata::fields::{Slot, int_of, list_of, read_int, tables_of};
use crate::sdata::file::{self, SDataFormat};
use crate::sdata::item::{EP54_RECORD, ItemFile, ItemRecord};
use crate::tables::legacy_layout::{LAYOUT, store};
use crate::tables::text::CodePage;
use crate::tables::{Session, Step, TableDocument};

/// An 81-byte record of type `t` and id `id`: byte k is k * 5 + 3 + `id`, so no two places hold the same value, and
/// no two items the same record; bytes 0, 14 and 15 are the type and byte 1 the id, as in every item of the clients.
fn record(t: u8, id: u8) -> Vec<u8> {
    let mut r: Vec<u8> = (0..EP54_RECORD).map(|k| (k * 5 + 3) as u8).collect();
    r.iter_mut().for_each(|b| *b = b.wrapping_add(id));
    (r[0], r[1], r[14], r[15]) = (t, id, t, t);
    r
}

/// The record bytes that repeat an item's key (`item_record::ids`): they follow the key.
const IDS: [usize; 4] = [0, 1, 14, 15];

/// Texts as every client has them: the name and one NUL, an empty description as a lone NUL.
fn item(name: &[u8], fixed: Vec<u8>) -> ItemRecord {
    ItemRecord {
        texts: [[name, &[0]].concat(), vec![0]],
        fixed,
    }
}

/// Two items in group 1, one in group 2.
fn file() -> ItemFile {
    ItemFile {
        record: EP54_RECORD,
        groups: vec![
            vec![item(b"Sword", record(1, 1)), item(b"Axe", record(1, 2))],
            vec![item(b"Bow", record(2, 1))],
        ],
    }
}

fn opened(bytes: &[u8]) -> (Session, SDataFormat) {
    let (layouts, page) = (store().unwrap(), CodePage::default());
    let (table, format) = file::open("Item.SData", bytes, LAYOUT, &layouts, page).unwrap();
    (Session::open(&table, &layouts, page).unwrap(), format)
}

/// The file `bytes` saved with the session's values, as the studio saves it.
fn saved(session: &Session, format: SDataFormat, bytes: &[u8]) -> Result<Vec<u8>> {
    saved_noting(session, format, bytes, &mut Vec::new())
}

fn saved_noting(
    session: &Session,
    format: SDataFormat,
    bytes: &[u8],
    notes: &mut Vec<String>,
) -> Result<Vec<u8>> {
    let layouts = store().unwrap();
    let doc = TableDocument::decode(&session.save_bytes(&layouts)?, &layouts)?;
    format.write(&doc, bytes, &layouts, notes)
}

fn f(name: &str) -> Step {
    Step::Field(name.to_owned())
}

/// The cell of `name` in row `row` (a list's second value), the byte it starts at in the record, and its width.
fn cell(row: usize, name: &str, slot: Slot) -> (Vec<Step>, usize, usize) {
    let path = vec![f("items"), Step::Index(row), f(name)];
    match slot {
        Slot::Int { at, width } => (path, at, width),
        Slot::List {
            at, stride, width, ..
        } => ([path, vec![Step::Index(1)]].concat(), at + stride, width),
    }
}

#[test]
fn every_field_opens_from_its_place_in_the_81_bytes() {
    let bytes = file().write();
    let (session, format) = opened(&bytes);
    assert!(format.ep54 && !format.sealed && format.old.is_none());
    let s = &session.doc.schema;
    let rows = tables_of(s, &session.doc.root, "items").unwrap();
    assert_eq!(rows.len(), 3);
    let fixed = record(1, 2);
    for &(name, slot) in SLOTS {
        let shown = match slot {
            Slot::Int { at, width } => vec![read_int(&fixed, at, width)],
            Slot::List {
                at,
                stride,
                count,
                width,
            } => (0..count)
                .map(|i| read_int(&fixed, at + i * stride, width))
                .collect(),
        };
        let held = match slot {
            Slot::Int { .. } => vec![int_of(s, &rows[1], name).unwrap()],
            Slot::List { .. } => list_of(s, &rows[1], name).unwrap(),
        };
        assert_eq!(held, shown, "{name}");
    }
    assert_eq!(saved(&session, format, &bytes).unwrap(), bytes);
}

#[test]
fn each_field_alone_changes_only_its_own_bytes() {
    let bytes = file().write();
    let was = file();
    for &(name, slot) in SLOTS {
        let (mut session, format) = opened(&bytes);
        let (path, at, width) = cell(1, name, slot);
        let value = read_int(&was.groups[0][1].fixed, at, width);
        session.set(&path, &(value ^ 1).to_string()).unwrap();
        let after = ItemFile::parse(&saved(&session, format, &bytes).unwrap()).unwrap();
        let mut expected = was.clone();
        expected.groups[0][1].fixed[at] ^= 1;
        assert_eq!(after, expected, "{name}");
    }
}

#[test]
fn a_value_wider_than_its_one_byte_place_is_refused() {
    let bytes = file().write();
    let (mut session, format) = opened(&bytes);
    let range = vec![f("items"), Step::Index(0), f("attack_range")];
    session.set(&range, "256").unwrap();
    let why = saved(&session, format, &bytes).unwrap_err().to_string();
    assert!(
        why.contains("item 1:1: attack_range is 256") && why.contains("at most 255"),
        "{why}"
    );
    session.set(&range, "255").unwrap();
    let after = ItemFile::parse(&saved(&session, format, &bytes).unwrap()).unwrap();
    assert_eq!(after.groups[0][0].fixed[32], 255);
    // record20 keeps 2 bytes of Episode 6's 4.
    session
        .set(&[f("items"), Step::Index(0), f("record20")], "65536")
        .unwrap();
    let why = saved(&session, format, &bytes).unwrap_err().to_string();
    assert!(why.contains("record20 is 65536"), "{why}");
}

#[test]
fn a_value_with_no_place_is_refused() {
    let bytes = file().write();
    let (mut session, format) = opened(&bytes);
    session
        .set(&[f("items"), Step::Index(2), f("record5c")], "7")
        .unwrap();
    let why = saved(&session, format, &bytes).unwrap_err().to_string();
    assert!(why.contains("record5c"), "{why}");
}

/// A value kept inside the record that the grid shows as a column of its own is told by that column's name.
#[test]
fn a_value_of_the_record_with_no_place_is_refused_by_its_columns_name() {
    let bytes = file().write();
    let (mut session, format) = opened(&bytes);
    session
        .set(&[f("items"), Step::Index(0), f("arg10")], "7")
        .unwrap();
    let why = saved(&session, format, &bytes).unwrap_err().to_string();
    assert!(
        why.contains("item 1:1: arg10 is not 0 (byte 114 of its record is 7)")
            && why.contains("nothing was saved"),
        "{why}"
    );
    session
        .set(&[f("items"), Step::Index(0), f("arg10")], "0")
        .unwrap();
    saved(&session, format, &bytes).unwrap();
}

#[test]
fn a_new_item_is_written_as_81_bytes() {
    let bytes = file().write();
    let (mut session, format) = opened(&bytes);
    let items = [f("items")];
    // A copy of Axe, and an empty item after it.
    let copy = session.insert_row(&items, None, Some(1)).unwrap();
    let blank = session.insert_row(&items, None, None).unwrap();
    let key = |session: &Session, row: usize| {
        let rows = tables_of(&session.doc.schema, &session.doc.root, "items").unwrap();
        int_of(&session.doc.schema, &rows[row], "key").unwrap()
    };
    let (copy_key, blank_key) = (key(&session, copy), key(&session, blank));
    session
        .set(&[f("items"), Step::Index(copy), f("required_level")], "70")
        .unwrap();
    let saved = saved(&session, format, &bytes).unwrap();
    let after = ItemFile::parse(&saved).unwrap();
    assert_eq!(after.record, EP54_RECORD);
    let at =
        |key: u64| &after.groups[usize::from((key >> 8) as u8) - 1][usize::from(key as u8) - 1];
    // The copy keeps every byte of Axe's record but its key's and the level typed.
    let (new, axe) = (at(copy_key), &file().groups[0][1]);
    assert_eq!(new.fixed.len(), EP54_RECORD);
    assert_eq!(read_int(&new.fixed, 4, 2), 70);
    for k in (0..EP54_RECORD).filter(|k| !IDS.contains(k) && !(4..6).contains(k)) {
        assert_eq!(new.fixed[k], axe.fixed[k], "byte {k}");
    }
    assert_eq!(
        IDS.map(|k| new.fixed[k]),
        [
            (copy_key >> 8) as u8,
            copy_key as u8,
            (copy_key >> 8) as u8,
            (copy_key >> 8) as u8
        ]
    );
    // The empty item is 0 but for its key's bytes.
    let empty = at(blank_key);
    for k in (0..EP54_RECORD).filter(|k| !IDS.contains(k)) {
        assert_eq!(empty.fixed[k], 0, "byte {k}");
    }
    // The file's own items are as they were; it opens again with the new ones.
    assert_eq!(after.groups[0][..2], file().groups[0][..]);
    let (again, _) = opened(&saved);
    let rows = tables_of(&again.doc.schema, &again.doc.root, "items").unwrap();
    assert_eq!(rows.len(), 5);
}

/// Sets the key of row `row` (its type and id, `type << 8 | id`).
fn rekey(session: &mut Session, row: usize, key: u16) {
    session
        .set(&[f("items"), Step::Index(row), f("key")], &key.to_string())
        .unwrap();
}

/// The file saved after the session's key changes, checked against `was`: each item of `was` at `moved`'s first key is
/// at its second, with every byte of its record and texts, its key's bytes ([`IDS`]) following the key; every other
/// item where it was; no other item in the file.
fn every_byte_moves_with_its_item(session: &Session, format: SDataFormat, moved: &[(u16, u16)]) {
    let (was, bytes) = (file(), file().write());
    let after = ItemFile::parse(&saved(session, format, &bytes).unwrap()).unwrap();
    let to = |key: u16| moved.iter().find(|m| m.0 == key).map_or(key, |m| m.1);
    let mut held = 0;
    for (key, item) in was.keyed() {
        let new = to(key);
        let (t, id) = ((new >> 8) as u8, new as u8);
        let now = &after.groups[usize::from(t) - 1][usize::from(id) - 1];
        let mut expected = item.clone();
        (
            expected.fixed[0],
            expected.fixed[1],
            expected.fixed[14],
            expected.fixed[15],
        ) = (t, id, t, t);
        assert_eq!(
            *now,
            expected,
            "the item at {}:{} moved to {t}:{id}",
            key >> 8,
            key & 0xFF
        );
        held += 1;
    }
    assert_eq!(after.keyed().count(), held, "{moved:?}");
}

#[test]
fn a_moved_item_takes_every_byte_with_it() {
    let (mut session, format) = opened(&file().write());
    rekey(&mut session, 0, 0x0105);
    every_byte_moves_with_its_item(&session, format, &[(0x0101, 0x0105)]);
    // Into another group too.
    rekey(&mut session, 0, 0x0203);
    every_byte_moves_with_its_item(&session, format, &[(0x0101, 0x0203)]);
}

#[test]
fn two_items_that_swap_keys_keep_their_own_bytes() {
    let (mut session, format) = opened(&file().write());
    rekey(&mut session, 0, 0x0109);
    rekey(&mut session, 1, 0x0101);
    rekey(&mut session, 0, 0x0102);
    every_byte_moves_with_its_item(&session, format, &[(0x0101, 0x0102), (0x0102, 0x0101)]);
}

#[test]
fn an_item_moved_onto_a_key_another_just_left_keeps_its_bytes() {
    let (mut session, format) = opened(&file().write());
    rekey(&mut session, 0, 0x0105);
    rekey(&mut session, 1, 0x0101);
    every_byte_moves_with_its_item(&session, format, &[(0x0101, 0x0105), (0x0102, 0x0101)]);
}

/// Episode 6's columns of the record (attack, STR, element, the set) read and write the Episode 5 bytes that no field
/// names, at their places: attack is bytes 39 and 40, STR 53 and 54, the set 77 and 78.
#[test]
fn the_record_columns_hold_the_bytes_no_field_names() {
    let bytes = file().write();
    let (mut session, format) = opened(&bytes);
    let fixed = record(1, 2);
    let view = session.view(&[f("items")], 1, 1, "", None, None).unwrap();
    let shown = |name: &str| {
        let at = view.columns.iter().position(|c| c.key == name).unwrap();
        view.rows[0].cells[at].text.clone()
    };
    for (name, at) in [("attack", 39), ("str", 53), ("set_id", 77)] {
        assert_eq!(shown(name), read_int(&fixed, at, 2).to_string(), "{name}");
    }
    assert_eq!(shown("element"), fixed[34].to_string());
    let attack = read_int(&fixed, 39, 2) ^ 1;
    session
        .set(
            &[f("items"), Step::Index(1), f("attack")],
            &attack.to_string(),
        )
        .unwrap();
    let after = ItemFile::parse(&saved(&session, format, &bytes).unwrap()).unwrap();
    let mut expected = file();
    expected.groups[0][1].fixed[39] ^= 1;
    assert_eq!(after, expected);
}

/// A byte of Episode 6's record that the 81 bytes have no place for (a mount's, past byte 83) refuses the save.
#[test]
fn a_record_byte_with_no_place_is_refused() {
    let bytes = file().write();
    let (mut session, format) = opened(&bytes);
    session
        .set(
            &[
                f("items"),
                Step::Index(0),
                f("fixed_record"),
                Step::Index(100),
            ],
            "5",
        )
        .unwrap();
    let why = saved(&session, format, &bytes).unwrap_err().to_string();
    assert!(
        why.contains("item 1:1") && why.contains("byte 100"),
        "{why}"
    );
}

/// A row with no record at all (one added to an item file that has none, or imported) is written over zeros, as before
/// Its fields at their places, its type byte its group.
#[test]
fn a_row_with_no_record_is_written_over_zeros() {
    let bytes = file().write();
    let (session, format) = opened(&bytes);
    let layouts = store().unwrap();
    let mut doc = TableDocument::decode(&session.save_bytes(&layouts).unwrap(), &layouts).unwrap();
    let schema = doc.schema.clone();
    let rows = crate::sdata::fields::tables_mut(&schema, &mut doc.root, "items").unwrap();
    let empty = crate::sdata::item::bytes(&[]);
    crate::sdata::fields::set(&schema, &mut rows[2], "fixed_record", empty).unwrap();
    let after = ItemFile::parse(
        &format
            .write(&doc, &bytes, &layouts, &mut Vec::new())
            .unwrap(),
    )
    .unwrap();
    // Bow's bytes where a field has its place, 0 elsewhere; bytes 0 and 14 its group.
    let (bow, was) = (&after.groups[1][0], record(2, 1));
    let mut expected = [0; EP54_RECORD];
    for (_, slot) in SLOTS {
        let (at, stride, count, width) = match *slot {
            Slot::Int { at, width } => (at, 0, 1, width),
            Slot::List {
                at,
                stride,
                count,
                width,
            } => (at, stride, count, width),
        };
        for k in (0..count).map(|k| at + k * stride) {
            expected[k..k + width].copy_from_slice(&was[k..k + width]);
        }
    }
    (expected[0], expected[14]) = (2, 2);
    assert_eq!(bow.fixed[..], expected[..]);
}

/// An item taken out leaves a slot whose texts are each the NUL alone, whatever the file's own texts are: here none
/// of them is empty, and the only item of the last type goes. With texts of no bytes the saved file would be one
/// the studio's own reader refuses (it counts on the NUL of every text, as the clients' files have it).
#[test]
fn a_removed_item_leaves_a_slot_that_reads_again_also_where_no_text_of_the_file_is_empty() {
    let with = |name: &[u8], fixed: Vec<u8>| ItemRecord {
        texts: [[name, &[0]].concat(), b"A description\0".to_vec()],
        fixed,
    };
    let bytes = ItemFile {
        record: EP54_RECORD,
        groups: vec![
            vec![with(b"Sword", record(1, 1)), with(b"Axe", record(1, 2))],
            vec![with(b"Bow", record(2, 1))],
        ],
    }
    .write();
    let (mut session, format) = opened(&bytes);
    session.remove_rows(&[f("items")], &[2]).unwrap();
    let gone = saved(&session, format, &bytes).unwrap();
    let after = ItemFile::parse(&gone).expect("the saved file reads again");
    assert_eq!(after.groups[1][0].texts, [vec![0], vec![0]]);
    assert_eq!(after.keyed().count(), 2);
    // And an empty description typed on the item that stays.
    let (mut session, format) = opened(&bytes);
    session
        .set(&[f("items"), Step::Index(0), f("description")], "")
        .unwrap();
    let emptied = saved(&session, format, &bytes).unwrap();
    assert_eq!(
        ItemFile::parse(&emptied).unwrap().groups[0][0].texts[1],
        [0]
    );
}
