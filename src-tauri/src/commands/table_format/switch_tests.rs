//! An item table opened from the disk changed into another episode's format in place. The
//! dry run lists what the format cannot hold and changes nothing (Cancel); the change is one edit whose Undo gives the
//! table back byte for byte, edits included; Save writes the new form over the file, kept first; the menu ticks the
//! table's form and sends a target of other files to Save a copy; a check seen before an edit is not taken.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::path::{Path, PathBuf};

use studio_formats::sdata::episode;
use studio_formats::sdata::item::{EP54_RECORD, EP64_RECORD, ItemFile, ItemRecord};
use studio_formats::sdata::{Kind, envelope};
use studio_formats::tables::{Step, TableDocument};

use super::super::table_files::{FileFormat, open_file, save_file};
use super::super::tables::{info, redo, undo, with_doc, with_edit};
use super::switch::{How, format_menu, switch_format};
use super::tests::state;
use crate::state::AppState;

/// Two items of group 1 in records of `len` bytes; the second one's byte 84 (`record5c`) is 7 in a 134.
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

/// The table's bytes, whether it has unsaved edits, and the file its save would write now.
fn now(state: &AppState, table: u64) -> (Vec<u8>, bool, Vec<u8>) {
    with_doc(state, table, |doc| {
        let file = doc.file.as_ref().unwrap();
        let table = doc.session.save_bytes(&file.layouts)?;
        let (FileFormat::SData(format), from) = file.now(&doc.session) else {
            panic!("not an .SData file");
        };
        let decoded = TableDocument::decode(&table, &file.layouts)?;
        let own = format.write(&decoded, &from, &file.layouts, &mut Vec::new())?;
        Ok((table, doc.session.dirty(), own))
    })
    .unwrap()
}

fn format(state: &AppState, table: u64) -> String {
    with_doc(state, table, |doc| Ok(info(table, doc).format)).unwrap()
}

fn level() -> [Step; 3] {
    [
        Step::Field("items".to_owned()),
        Step::Index(0),
        Step::Field("required_level".to_owned()),
    ]
}

#[test]
fn a_dry_run_lists_what_the_form_cannot_hold_and_changes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let state = state(dir.path());
    let source = items(EP64_RECORD);
    let table = opened(&state, &dir.path().join("ep6"), &source);
    let before = now(&state, table);
    let dry = switch_format(&state, table, "ep5", true, None).unwrap();
    assert_eq!(dry.lost, ["record5c: 1 item (1:2)"]);
    assert!(!dry.same && dry.state.is_none() && dry.warning.is_none());
    // Cancel is no call at all: the table, its form and its file are as they were.
    assert_eq!(now(&state, table), before);
    assert!(!before.1);
    assert_eq!(before.2, source);
    assert_eq!(
        std::fs::read(dir.path().join("ep6").join("Item.SData")).unwrap(),
        source
    );
}

#[test]
fn a_switch_is_one_edit_that_undo_takes_back_byte_for_byte_and_redo_takes_again() {
    let dir = tempfile::tempdir().unwrap();
    let state = state(dir.path());
    let source = items(EP64_RECORD);
    let table = opened(&state, &dir.path().join("ep6"), &source);
    with_edit(&state, table, |doc| Ok(doc.session.set(&level(), "70")?)).unwrap();
    let edited = now(&state, table);
    assert_eq!(
        format(&state, table),
        ".SData, Episode 5 and 6, not encrypted"
    );

    let dry = switch_format(&state, table, "ep5", true, None).unwrap();
    let made = switch_format(&state, table, "ep5", false, Some(dry.revision)).unwrap();
    assert_eq!(made.lost, dry.lost);
    assert!(made.state.unwrap().dirty);
    // The table is what 33a's change gives for the same target, its edit included; the file keeps its envelope.
    let named = [("Item.SData".to_owned(), edited.2.clone())];
    let promised = episode::change(Kind::Item, &named, "ep5", Some(false), &[]).unwrap();
    let switched = now(&state, table);
    assert_eq!(switched.2, promised.outputs[0].bytes);
    assert_eq!(ItemFile::parse(&switched.2).unwrap().record, EP54_RECORD);
    assert_eq!(
        ItemFile::parse(&switched.2).unwrap().groups[0][0].fixed[4],
        70
    );
    assert_eq!(format(&state, table), ".SData, Episode 5.4, not encrypted");

    // One Undo: the table, its edit, its form and the bytes its save writes, exactly as before.
    undo(&state, table).unwrap();
    assert_eq!(now(&state, table), edited);
    assert_eq!(
        format(&state, table),
        ".SData, Episode 5 and 6, not encrypted"
    );
    // Redo takes the change again.
    redo(&state, table).unwrap();
    assert_eq!(now(&state, table), switched);
    // Back past the edit: the file as it was opened.
    undo(&state, table).unwrap();
    undo(&state, table).unwrap();
    let opened_again = now(&state, table);
    assert_eq!(opened_again.2, source);
    assert!(!opened_again.1);
}

#[test]
fn save_writes_the_new_form_over_the_file_kept_first_and_undo_saves_the_old_one_again() {
    let dir = tempfile::tempdir().unwrap();
    let state = state(dir.path());
    let folder = dir.path().join("ep6");
    let source = items(EP64_RECORD);
    let table = opened(&state, &folder, &source);
    let made = switch_format(&state, table, "ep5", false, None).unwrap();
    assert_eq!(made.lost.len(), 1);
    let switched = now(&state, table).2;
    let saved = save_file(&state, table).unwrap();
    let path = folder.join("Item.SData");
    assert_eq!(std::fs::read(&path).unwrap(), switched);
    assert_eq!(saved.backups.len(), 1);
    assert_eq!(
        std::fs::read(&saved.backups[0]).unwrap(),
        source,
        "kept first"
    );
    assert!(!now(&state, table).1);

    // Undo of the change after the save: the table as opened, saved in its own form again.
    undo(&state, table).unwrap();
    assert!(now(&state, table).1);
    save_file(&state, table).unwrap();
    assert_eq!(std::fs::read(&path).unwrap(), source);
}

#[test]
fn a_check_seen_before_an_edit_is_not_taken_and_nothing_changes() {
    let dir = tempfile::tempdir().unwrap();
    let state = state(dir.path());
    let table = opened(&state, &dir.path().join("ep6"), &items(EP64_RECORD));
    let dry = switch_format(&state, table, "ep5", true, None).unwrap();
    with_edit(&state, table, |doc| Ok(doc.session.set(&level(), "70")?)).unwrap();
    let before = now(&state, table);
    let why = switch_format(&state, table, "ep5", false, Some(dry.revision)).unwrap_err();
    assert!(why.message.contains("changed"), "{}", why.message);
    assert_eq!(now(&state, table), before);
}

#[test]
fn the_menu_ticks_the_tables_form_and_sends_other_files_to_save_a_copy() {
    let dir = tempfile::tempdir().unwrap();
    let state = state(dir.path());
    let table = opened(&state, &dir.path().join("ep6"), &items(EP64_RECORD));
    assert!(with_doc(&state, table, |doc| Ok(info(table, doc).formats)).unwrap());
    let menu = format_menu(&state, table).unwrap();
    let shown: Vec<(&str, bool, How, bool)> = menu
        .items
        .iter()
        .map(|i| (i.id, i.current, i.how, i.reason.is_some()))
        .collect();
    assert_eq!(
        shown,
        [
            ("ep4", false, How::Here, false),
            ("ep5", false, How::Here, false),
            ("ep6-132", false, How::Here, false),
            ("ep6", true, How::Here, false),
            ("ep8-db", false, How::Copy, false),
        ]
    );
    // Episode 6's and Episode 8's legacy file are one format, ticked once (a plain file too: the only one
    // of its form); "ep8" still names it.
    assert_eq!(
        menu.items[3].label,
        "Episode 6 and Episode 8's legacy file (Item.SData, 134 bytes a record)"
    );
    assert!(
        switch_format(&state, table, "ep8", true, None)
            .unwrap()
            .same
    );
    assert!(menu.items[4].several);
    assert_eq!(menu.sealed, Some(false));
    // Episode 8's BinarySData is several files: never in place.
    let why = switch_format(&state, table, "ep8-db", true, None).unwrap_err();
    assert!(why.message.contains("Save a copy"), "{}", why.message);

    // After a switch the menu ticks the new form.
    switch_format(&state, table, "ep6-132", false, None).unwrap();
    let menu = format_menu(&state, table).unwrap();
    let current: Vec<&str> = (menu.items.iter().filter(|i| i.current))
        .map(|i| i.id)
        .collect();
    assert_eq!(current, ["ep6-132"]);
}

#[test]
fn a_table_that_is_episode_8s_binarysdata_changes_only_by_save_a_copy() {
    let dir = tempfile::tempdir().unwrap();
    let state = state(dir.path());
    let folder = dir.path().join("db");
    super::db_tests::binary_sdata(&folder);
    let db = open_file(&state, &folder.join("DBItemData.SData"))
        .unwrap()
        .table_id;
    let menu = format_menu(&state, db).unwrap();
    for item in &menu.items {
        match item.id {
            "ep8-db" => assert!(item.current, "{item:?}"),
            _ => assert!(
                item.how == How::Copy && !item.current && !item.several,
                "{item:?}"
            ),
        }
    }
    let why = switch_format(&state, db, "ep6", true, None).unwrap_err();
    assert!(why.message.contains("Save a copy"), "{}", why.message);
}

#[test]
fn two_files_of_one_name_change_each_on_its_own() {
    let dir = tempfile::tempdir().unwrap();
    let state = state(dir.path());
    let source = items(EP64_RECORD);
    let one = opened(&state, &dir.path().join("one"), &source);
    let two = opened(&state, &dir.path().join("two"), &source);
    assert_ne!(one, two);
    let before = now(&state, two);
    switch_format(&state, one, "ep5", false, None).unwrap();
    assert_eq!(now(&state, two), before);
    assert!(now(&state, one).1);
}

fn samples() -> Option<PathBuf> {
    let dir = std::env::var_os("STUDIO_LEGACY_SAMPLES").map(PathBuf::from);
    if dir.is_none() {
        panic!("STUDIO_LEGACY_SAMPLES is not set");
    }
    dir
}

/// Real (`STUDIO_LEGACY_SAMPLES`; unset, it skips): the Episode 8 sample's legacy `Item.SData`, copied out of its
/// archive into a temporary folder (the sample is only read), changed to 81 bytes a row in place: the list is 33a's for
/// the same file, and one Undo gives back the table and the bytes its save writes, exactly.
#[test]
#[ignore = "needs STUDIO_LEGACY_SAMPLES, the folder of the sample clients"]
fn the_real_episode_8_legacy_item_table_becomes_81_and_undo_gives_it_back() {
    let Some(samples) = samples() else { return };
    let client = samples.join("EP8");
    let index = studio_formats::sah::Sah::read(&client.join("data.sah")).unwrap();
    let saf = studio_formats::sah::Saf::open(&client.join("data.saf")).unwrap();
    let files = index.files();
    let legacy = |p: &[u8]| {
        let p = String::from_utf8_lossy(p).to_ascii_lowercase();
        (p == "item\\item.sdata" || p.ends_with("\\item\\item.sdata")) && !p.contains("binarysdata")
    };
    let (_, entry) = files.iter().find(|(p, _)| legacy(p)).unwrap();
    let source = saf.read(entry.offset, entry.size).unwrap();
    assert!(envelope::is_enveloped(&source));

    let dir = tempfile::tempdir().unwrap();
    let state = state(dir.path());
    let table = opened(&state, &dir.path().join("EP8 files"), &source);
    let before = now(&state, table);
    assert_eq!(
        before.2, source,
        "an unchanged table saves its file as it is"
    );
    let named = [("Item.SData".to_owned(), source.clone())];
    let promised = episode::change(Kind::Item, &named, "ep5", Some(true), &[]).unwrap();
    let lines: Vec<String> = promised.lost.iter().map(episode::Lost::line).collect();
    assert!(!lines.is_empty());

    let dry = switch_format(&state, table, "ep5", true, None).unwrap();
    assert_eq!(dry.lost, lines, "the 33a list");
    assert_eq!(now(&state, table), before, "the check changes nothing");
    switch_format(&state, table, "ep5", false, Some(dry.revision)).unwrap();
    let switched = now(&state, table);
    assert_eq!(switched.2, promised.outputs[0].bytes);
    assert_eq!(
        ItemFile::parse(&envelope::open(&switched.2).unwrap())
            .unwrap()
            .record,
        EP54_RECORD
    );
    undo(&state, table).unwrap();
    assert_eq!(now(&state, table), before, "byte for byte");
    eprintln!(
        "EP8 legacy Item.SData {} bytes -> 81 bytes a row ({} bytes), listing {}; Undo exact",
        source.len(),
        switched.2.len(),
        lines.join("; ")
    );
}
