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
    let first = read();
    assert!(
        Arc::ptr_eq(&first, &read()),
        "read again with nothing changed"
    );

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
    assert!(Arc::ptr_eq(&staged, &read()));

    // Open, it is read from its tab each time.
    o.table(SKINS);
    assert!(!Arc::ptr_eq(&read(), &read()));
}
