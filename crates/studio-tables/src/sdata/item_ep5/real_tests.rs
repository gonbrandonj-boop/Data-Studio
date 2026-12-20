//! Real (`STUDIO_LEGACY_SAMPLES`): Episode 4's and 5's `Item\Item.SData` open through the built-in layout with no
//! problem in the grid, save unchanged byte for byte, and each named field edited alone changes only its own bytes of
//! its own item, saved through the table's session as the studio saves. An item moved to a free key, and two that swap
//! keys, take every byte of their records and texts with them. Every file is read only from its client's
//! `data.saf`, into memory; nothing is written. Ignored unless asked for (`--ignored`); unset, it fails.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use super::SLOTS;
use crate::sdata::envelope;
use crate::sdata::fields::{Slot, int_of, read_int, tables_of};
use crate::sdata::file;
use crate::sdata::item::{EP54_RECORD, ItemFile, ItemRecord};
use crate::tables::legacy_layout::{LAYOUT, store};
use crate::tables::text::CodePage;
use crate::tables::{LayoutStore, Session, Step, TableDocument};

fn plain(bytes: &[u8]) -> Vec<u8> {
    if envelope::is_enveloped(bytes) {
        envelope::open(bytes).unwrap()
    } else {
        bytes.to_vec()
    }
}

fn f(name: &str) -> Step {
    Step::Field(name.to_owned())
}

fn check(client: &str, bytes: &[u8], layouts: &LayoutStore) {
    let page = CodePage::default();
    let (table, format) = file::open("Item.SData", bytes, LAYOUT, layouts, page).unwrap();
    assert!(format.ep54, "{client}");
    let mut session = Session::open(&table, layouts, page).unwrap();
    let errors = session
        .validate()
        .into_iter()
        .filter(|i| i.severity == "error");
    assert_eq!(errors.count(), 0, "{client}: problems in the grid");
    let saved = |session: &Session| {
        let doc = TableDocument::decode(&session.save_bytes(layouts).unwrap(), layouts).unwrap();
        format.write(&doc, bytes, layouts, &mut Vec::new()).unwrap()
    };
    assert!(
        saved(&session) == bytes,
        "{client}: saved unchanged, the bytes differ"
    );
    let before = ItemFile::parse(&plain(bytes)).unwrap();
    assert_eq!(before.record, EP54_RECORD, "{client}");
    // Each field edited alone in its own item, from the middle of the table on: one save shows them all (a save of
    // the whole table is slow in a test build).
    let rows = tables_of(&session.doc.schema, &session.doc.root, "items").unwrap();
    let first = rows.len() / 2;
    let keys: Vec<u64> = (rows[first..first + SLOTS.len()].iter())
        .map(|r| int_of(&session.doc.schema, r, "key").unwrap())
        .collect();
    let mut expected = before.clone();
    for (k, &(name, slot)) in SLOTS.iter().enumerate() {
        let row = first + k;
        let path = vec![f("items"), Step::Index(row), f(name)];
        let (path, at, width) = match slot {
            Slot::Int { at, width } => (path, at, width),
            Slot::List { at, width, .. } => ([path, vec![Step::Index(0)]].concat(), at, width),
        };
        let (g, i) = (
            usize::from((keys[k] >> 8) as u8) - 1,
            usize::from(keys[k] as u8) - 1,
        );
        let value = read_int(&before.groups[g][i].fixed, at, width);
        session.set(&path, &(value ^ 1).to_string()).unwrap();
        expected.groups[g][i].fixed[at] ^= 1;
    }
    let after = ItemFile::parse(&plain(&saved(&session))).unwrap();
    for (k, (old, new)) in (before.groups.iter().flatten())
        .zip(after.groups.iter().flatten())
        .enumerate()
    {
        let changed: Vec<usize> = (0..EP54_RECORD)
            .filter(|&b| old.fixed[b] != new.fixed[b])
            .collect();
        assert!(
            changed.len() <= 1 && old.texts == new.texts,
            "{client}: record {k} changed at {changed:?}"
        );
    }
    assert!(
        after == expected,
        "{client}: a field changed other bytes than its own"
    );
    while session.undo().unwrap() {}
    assert!(
        saved(&session) == bytes,
        "{client}: undone, the bytes differ"
    );
    moves(
        client,
        &mut session,
        &before,
        keys[..3].try_into().unwrap(),
        &saved,
    );
}

/// The items at `keys` (rows `len / 2` on): the first moved to a free key, the other two swapped through another;
/// every item of the file is then where it went with every byte, its key's bytes following the key.
fn moves(
    client: &str,
    session: &mut Session,
    before: &ItemFile,
    keys: [u64; 3],
    saved: &dyn Fn(&Session) -> Vec<u8>,
) {
    let rows = tables_of(&session.doc.schema, &session.doc.root, "items").unwrap();
    let row_of = |key: u64| {
        (rows.iter()).position(|r| int_of(&session.doc.schema, r, "key").unwrap() == key)
    };
    let rows_of = keys.map(|k| row_of(k).unwrap());
    let taken: Vec<u64> = before.keyed().map(|(k, _)| u64::from(k)).collect();
    // Free keys of the first type that has two (the middle item's own type can be full).
    let free: Vec<u64> = (0x0101..=0xFFFF)
        .filter(|k| k & 0xFF != 0 && !taken.contains(k))
        .take(2)
        .collect();
    let mut set = |row: usize, key: u64| {
        let path = [f("items"), Step::Index(row), f("key")];
        session.set(&path, &key.to_string()).unwrap();
    };
    set(rows_of[0], free[0]);
    set(rows_of[1], free[1]);
    set(rows_of[2], keys[1]);
    set(rows_of[1], keys[2]);
    let to = |key: u64| match key {
        k if k == keys[0] => free[0],
        k if k == keys[1] => keys[2],
        k if k == keys[2] => keys[1],
        k => k,
    };
    let after = ItemFile::parse(&plain(&saved(session))).unwrap();
    for (key, item) in before.keyed() {
        let new = to(u64::from(key));
        let (t, id) = ((new >> 8) as u8, new as u8);
        let now = &after.groups[usize::from(t) - 1][usize::from(id) - 1];
        let mut expected = item.clone();
        (
            expected.fixed[0],
            expected.fixed[1],
            expected.fixed[14],
            expected.fixed[15],
        ) = (t, id, t, t);
        assert!(
            *now == expected,
            "{client}: the item at {key:#06x}, now at {new:#06x}, changed"
        );
    }
    assert_eq!(after.keyed().count(), before.keyed().count(), "{client}");
    // The place the first item left is as the client's own empty records are (zeros, each text a lone NUL).
    let (t, id) = ((keys[0] >> 8) as usize, (keys[0] & 0xFF) as usize);
    let unread = |r: &&ItemRecord| r.fixed[0] == 0 && r.fixed[1] == 0;
    if let Some(own) = before.groups.iter().flatten().find(unread) {
        assert_eq!(&after.groups[t - 1][id - 1], own, "{client}");
    }
}

#[test]
#[ignore = "needs STUDIO_LEGACY_SAMPLES, the folder of the sample clients"]
fn episode_4_and_5_items_save_unchanged_and_each_field_at_its_place() {
    let Some(files) = crate::sdata::tests::real_files(b"\\item\\item.sdata") else {
        return;
    };
    let layouts = store().unwrap();
    let old: Vec<(&str, Vec<u8>)> = (files.into_iter())
        .filter(|(_, bytes)| ItemFile::parse(&plain(bytes)).is_ok_and(|f| f.record == EP54_RECORD))
        .collect();
    let clients: Vec<&str> = old.iter().map(|(c, _)| *c).collect();
    assert_eq!(clients, ["EP4", "EP5"]);
    std::thread::scope(|scope| {
        for (client, bytes) in &old {
            let layouts = &layouts;
            scope.spawn(move || check(client, bytes, layouts));
        }
    });
}
