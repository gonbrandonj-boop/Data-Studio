#![allow(clippy::unwrap_used)]

use std::sync::Arc;

use crate::commands::legacy_stage::client_table;
use crate::commands::legacy_stage::tests::Opened;
use crate::legacy::row_files::entry_now;

const SKINS: &str = r"BinarySData\DBWeaponSkinData.SData";

/// A client table is read once while nothing changes, read again once its file is staged anew (never shown stale),
/// and an open table is read as it is, not kept.
#[test]
fn a_client_table_is_kept_until_its_file_changes() {
    let o = Opened::new();
    let archive = o.state.archive(o.id).unwrap();
    let read = || {
        client_table(&o.state, &archive, o.id, SKINS)
            .unwrap()
            .unwrap()
    };
    // What is kept is one list for the whole studio, so in a test run every other test's reads pass through it too
    // and can push this one's out between two lines here (seen once in a full run): "kept" is two reads in a row
    // giving the same one, tried again when the others got in between. A list that keeps nothing never passes.
    let kept = || {
        (0..50).any(|_| {
            let once = read();
            Arc::ptr_eq(&once, &read())
        })
    };
    let first = read();
    assert!(kept(), "read again with nothing changed");

    // The same bytes staged as a replacement: the change list moved, so it is read again.
    let entry = entry_now(&o.state, &archive, SKINS).unwrap();
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("DBWeaponSkinData.SData");
    std::fs::write(&file, archive.pack.read_entry(entry).unwrap()).unwrap();
    let seen = hex::encode(archive.pack.client().index_sha256());
    crate::legacy::import::replace(&o.state, o.id, &seen, entry, &file).unwrap();
    let staged = read();
    assert!(
        !Arc::ptr_eq(&first, &staged),
        "a staged file was shown stale"
    );
    assert!(kept(), "kept again once staged");

    // Open, it is read from its tab each time.
    o.table(SKINS);
    assert!(!Arc::ptr_eq(&read(), &read()));
}
