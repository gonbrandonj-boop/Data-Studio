//! An item table opened from the disk saved in another episode's format. The dry run writes nothing
//! and lists what the format cannot hold; a new file is written beside nothing it would cover and opens in its new
//! form; the table keeps its rows and edits; Undo removes only what it wrote, while unchanged; a client change of a
//! disk file, and an unknown format are refused.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::path::Path;

use studio_formats::sdata::envelope;
use studio_formats::sdata::item::{EP54_RECORD, EP64_RECORD, ItemFile, ItemRecord};
use studio_formats::tables::Step;

use super::{FormatTo, change_format, change_format_as, format_targets, format_undo};
use crate::commands::table_files::open_file;
use crate::commands::tables::{with_doc, with_edit};
use crate::state::AppState;

/// A profile; a file on the disk opens editable through the built-in layout.
pub(super) fn state(dir: &Path) -> AppState {
    let mut state = AppState::default();
    state.profile = Some(dir.join("profile"));
    state
}

/// Two items of group 1 in records of `len` bytes; the second one's bytes 84-87 (`record5c`) are 7 in a 134.
fn items(len: usize) -> Vec<u8> {
    let item = |name: &[u8], id: u8| {
        let mut fixed = vec![0u8; len];
        (fixed[0], fixed[1], fixed[4], fixed[14], fixed[15]) = (1, id, 10 + id, 1, 1);
        if len == EP64_RECORD && id == 2 {
            fixed[84] = 7;
        }
        ItemRecord {
            texts: [[name, b"\0"].concat(), vec![0]],
            fixed,
        }
    };
    let file = ItemFile {
        record: len,
        groups: vec![vec![item(b"Sword", 1), item(b"Axe", 2)]],
    };
    file.write()
}

/// The file `bytes` as `Item.SData` in `dir`, opened as a table.
fn opened(state: &AppState, dir: &Path, bytes: &[u8]) -> u64 {
    std::fs::create_dir_all(dir).unwrap();
    let path = dir.join("Item.SData");
    std::fs::write(&path, bytes).unwrap();
    open_file(state, &path).unwrap().table_id
}

fn new_file(dir: &Path) -> FormatTo {
    FormatTo::NewFile {
        dir: Some(dir.to_path_buf()),
        base: None,
    }
}

#[test]
fn a_dry_run_writes_nothing_and_lists_what_the_format_cannot_hold() {
    let dir = tempfile::tempdir().unwrap();
    let state = state(dir.path());
    let table = opened(&state, &dir.path().join("ep6"), &items(EP64_RECORD));
    let ids: Vec<&str> = format_targets(&state, table)
        .unwrap()
        .targets
        .iter()
        .map(|t| t.id)
        .collect();
    assert_eq!(ids, ["ep4", "ep5", "ep6-132", "ep6", "ep8-db"]);
    let out = dir.path().join("out");
    std::fs::create_dir_all(&out).unwrap();
    let made = change_format(&state, table, "ep5", &new_file(&out), true).unwrap();
    assert_eq!(made.lost, ["record5c: 1 item (1:2)"]);
    // Every field of the record, the worst first: the one that loses a value, then those no item has a value in.
    let first = &made.fields[0];
    assert_eq!(
        (first.what.as_str(), first.fate, first.unit),
        ("record5c", "dropped", "item")
    );
    assert_eq!((first.changed, first.rows), (1, first.rows));
    let fates: Vec<&str> = made.fields.iter().map(|f| f.fate).collect();
    let order = ["dropped", "cut", "filled", "mapped", "moved", "copied"];
    let place = |fate: &str| order.iter().position(|o| *o == fate);
    assert!(
        fates.windows(2).all(|w| place(w[0]) <= place(w[1])),
        "{fates:?}"
    );
    assert!(fates.contains(&"copied") && fates.contains(&"moved"));
    let losing = made.fields.iter().filter(|f| f.changed > 0).count();
    assert_eq!(losing, 1, "only the listed field loses a value");
    assert!(made.written.is_empty());
    assert_eq!(
        std::fs::read_dir(&out).unwrap().count(),
        0,
        "a dry run writes nothing"
    );
}

#[test]
fn a_new_file_opens_in_its_new_form_and_the_table_keeps_its_edits() {
    let dir = tempfile::tempdir().unwrap();
    let state = state(dir.path());
    let source = items(EP54_RECORD);
    let table = opened(&state, &dir.path().join("ep5"), &source);
    let level = [
        Step::Field("items".to_owned()),
        Step::Index(0),
        Step::Field("required_level".to_owned()),
    ];
    with_edit(&state, table, |doc| Ok(doc.session.set(&level, "70")?)).unwrap();
    let before = with_doc(&state, table, |doc| {
        Ok((
            doc.session
                .save_bytes(&doc.file.as_ref().unwrap().layouts)?,
            doc.on_disk,
        ))
    })
    .unwrap();

    let out = dir.path().join("out");
    std::fs::create_dir_all(&out).unwrap();
    let made = change_format(&state, table, "ep6", &new_file(&out), false).unwrap();
    assert!(made.lost.is_empty() && !made.filled.is_empty());
    assert_eq!(made.written.len(), 1);
    let written = std::fs::read(&made.written[0].path).unwrap();
    let file = ItemFile::parse(&envelope::open(&written).unwrap()).unwrap();
    assert_eq!(file.record, EP64_RECORD);
    assert_eq!(
        file.groups[0][0].fixed[4], 70,
        "the unsaved edit went into the new file"
    );
    // The source table and its file did not change.
    let after = with_doc(&state, table, |doc| {
        Ok((
            doc.session
                .save_bytes(&doc.file.as_ref().unwrap().layouts)?,
            doc.on_disk,
        ))
    })
    .unwrap();
    assert_eq!(after, before);
    assert!(with_doc(&state, table, |doc| Ok(doc.session.dirty())).unwrap());
    assert_eq!(
        std::fs::read(dir.path().join("ep5").join("Item.SData")).unwrap(),
        source
    );
    // The copy opens as Episode 6's items.
    let copy = open_file(&state, &made.written[0].path).unwrap();
    assert!(copy.editable);
}

#[test]
fn a_target_over_a_file_or_an_open_tables_file_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let state = state(dir.path());
    let folder = dir.path().join("ep5");
    let source = items(EP54_RECORD);
    let table = opened(&state, &folder, &source);
    let why = change_format(&state, table, "ep6", &new_file(&folder), false).unwrap_err();
    assert!(why.message.contains("Item.SData"), "{}", why.message);
    assert_eq!(std::fs::read(folder.join("Item.SData")).unwrap(), source);
    // Gone from the disk, the open table's file is still not written over.
    std::fs::remove_file(folder.join("Item.SData")).unwrap();
    let why = change_format(&state, table, "ep6", &new_file(&folder), false).unwrap_err();
    assert!(why.message.contains("open table"), "{}", why.message);
    assert!(!folder.join("Item.SData").exists());
}

#[test]
fn undo_removes_only_an_unchanged_file_it_wrote() {
    let dir = tempfile::tempdir().unwrap();
    let state = state(dir.path());
    let table = opened(&state, &dir.path().join("ep5"), &items(EP54_RECORD));
    let out = dir.path().join("out");
    std::fs::create_dir_all(&out).unwrap();
    let made = change_format(&state, table, "ep6", &new_file(&out), false).unwrap();
    let path = made.written[0].path.clone();
    std::fs::write(&path, b"changed").unwrap();
    let why = format_undo(&state, &made.written).unwrap_err();
    assert!(
        why.message.contains("changed since it was written"),
        "{}",
        why.message
    );
    assert_eq!(std::fs::read(&path).unwrap(), b"changed");
    std::fs::remove_file(&path).unwrap();

    let made = change_format(&state, table, "ep6-132", &new_file(&out), false).unwrap();
    let mut other = made.written.clone();
    other[0].path = dir.path().join("ep5").join("Item.SData");
    assert!(
        format_undo(&state, &other).is_err(),
        "a file it did not write is never removed"
    );
    assert_eq!(
        format_undo(&state, &made.written).unwrap(),
        [made.written[0].path.clone()]
    );
    assert!(!made.written[0].path.exists());
}

/// A written file open in a tab is kept however its path is spelled, and a removal that fails
/// midway names the files it removed before.
#[cfg(windows)]
#[test]
fn undo_keeps_a_file_open_under_another_spelling_and_names_what_it_removed_before_a_failure() {
    use std::os::windows::fs::OpenOptionsExt;
    let dir = tempfile::tempdir().unwrap();
    let state = state(dir.path());
    let table = opened(&state, &dir.path().join("ep5"), &items(EP54_RECORD));
    let out = dir.path().join("out");
    std::fs::create_dir_all(&out).unwrap();
    let made = change_format(&state, table, "ep6", &new_file(&out), false).unwrap();
    let path = made.written[0].path.clone();
    let spelled =
        Path::new(&path.to_string_lossy().replace('\\', "/").to_uppercase()).to_path_buf();
    let tab = open_file(&state, &spelled).unwrap().table_id;
    let why = format_undo(&state, &made.written).unwrap_err();
    assert!(why.message.contains("is open in a tab"), "{}", why.message);
    assert!(path.exists());
    crate::commands::tables::close_table(&state, tab, false).unwrap();

    // A file held open without delete sharing cannot be removed: the second removal fails after the first one is done.
    let other = dir.path().join("out2");
    std::fs::create_dir_all(&other).unwrap();
    let second = change_format(&state, table, "ep6-132", &new_file(&other), false).unwrap();
    let held = &second.written[0].path;
    const FILE_SHARE_READ: u32 = 1;
    let lock = (std::fs::OpenOptions::new().read(true))
        .share_mode(FILE_SHARE_READ)
        .open(held)
        .unwrap();
    let both = [made.written.clone(), second.written.clone()].concat();
    let why = format_undo(&state, &both);
    drop(lock);
    let why = why.unwrap_err().message;
    assert!(why.contains("could not be removed"), "{why}");
    assert!(why.contains(&path.display().to_string()), "{why}");
    assert!(!path.exists() && held.exists());
}

#[test]
fn a_disk_file_has_no_client_change_and_no_unknown_format() {
    let dir = tempfile::tempdir().unwrap();
    let state = state(dir.path());
    let table = opened(&state, &dir.path().join("ep5"), &items(EP54_RECORD));
    assert!(format_targets(&state, table).unwrap().client.is_none());
    assert!(change_format(&state, table, "ep6", &FormatTo::Client, true).is_err());
    let out = dir.path().join("out");
    std::fs::create_dir_all(&out).unwrap();
    for target in ["xyz", "ep7"] {
        assert!(change_format(&state, table, target, &new_file(&out), false).is_err());
    }
    assert_eq!(std::fs::read_dir(&out).unwrap().count(), 0);
}

/// A new `.SData` file is written in the envelope the user chooses: encrypted or not, both of which the client's legacy
/// reader takes (`envelope::open`, after `DecodeLegacySData`); without a choice, the target episode's, as before.
#[test]
fn a_new_sdata_file_is_written_encrypted_or_not_as_chosen() {
    let dir = tempfile::tempdir().unwrap();
    let state = state(dir.path());
    let table = opened(&state, &dir.path().join("ep5"), &items(EP54_RECORD));
    let targets = format_targets(&state, table).unwrap().targets;
    let default = |id: &str| targets.iter().find(|t| t.id == id).unwrap().sealed;
    // Episode 6's client seals Item.SData, Episode 4's does not; Episode 8's BinarySData has its own rule: no choice.
    assert_eq!(
        (default("ep6"), default("ep4"), default("ep8-db")),
        (Some(true), Some(false), None)
    );
    let written = |out: &str, sealed: Option<bool>| {
        let out = dir.path().join(out);
        std::fs::create_dir_all(&out).unwrap();
        let made = change_format_as(&state, table, "ep6", &new_file(&out), false, sealed).unwrap();
        std::fs::read(&made.written[0].path).unwrap()
    };
    let plain = written("plain", Some(false));
    assert!(!envelope::is_enveloped(&plain));
    assert_eq!(ItemFile::parse(&plain).unwrap().record, EP64_RECORD);
    let sealed = written("sealed", Some(true));
    assert!(envelope::is_enveloped(&sealed));
    assert_eq!(
        envelope::open(&sealed).unwrap(),
        plain,
        "the same table either way"
    );
    assert!(
        envelope::is_enveloped(&written("default", None)),
        "Episode 6's own, as before"
    );
    // The dry run checks the form chosen too.
    let out = dir.path().join("dry");
    std::fs::create_dir_all(&out).unwrap();
    assert!(change_format_as(&state, table, "ep4", &new_file(&out), true, Some(true)).is_ok());
    // A target with no such choice is refused, never written in another form than asked.
    let why =
        change_format_as(&state, table, "ep8-db", &new_file(&out), true, Some(false)).unwrap_err();
    assert!(why.message.contains("encrypted"), "{}", why.message);
    assert_eq!(std::fs::read_dir(&out).unwrap().count(), 0);
}
