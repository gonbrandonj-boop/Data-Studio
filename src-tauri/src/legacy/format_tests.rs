//! An old client's item table changed into another episode's format inside its client is one
//! Replace of its entry in the change list; the table keeps its rows, edits and fingerprint, so its own
//! Save is refused; Undo of the change gives the client's bytes back; a refused change stages nothing.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use studio_formats::archive::folder_write::FolderLock;
use studio_formats::sdata::envelope;
use studio_formats::sdata::item::{EP54_RECORD, EP64_RECORD, ItemFile, ItemRecord};
use studio_formats::tables::{Step, legacy_layout};
use tauri::async_runtime::block_on;

use super::changes::{self, COPIES, Change};
use super::changes_more1_tests::work;
use super::changes_tests::kept;
use super::route::tests::{client_of, entry, state};
use crate::commands::legacy_open::open;
use crate::commands::table_format::{FormatTo, change_format, format_targets};
use crate::commands::tables::{close_table, open_table, stage, with_doc, with_edit};

const ITEMS: &str = r"Item\Item.SData";

/// An Episode 5 `Item.SData`, enveloped: two items of group 1 with every byte of their 81 set.
pub(super) fn ep5_items() -> Vec<u8> {
    let item = |name: &[u8], id: u8| {
        let mut fixed: Vec<u8> = (0..EP54_RECORD)
            .map(|k| (k as u8).wrapping_mul(3) | 1)
            .collect();
        (fixed[0], fixed[1], fixed[14], fixed[15]) = (1, id, 1, 1);
        ItemRecord {
            texts: [[name, b"\0"].concat(), vec![0]],
            fixed,
        }
    };
    let file = ItemFile {
        record: EP54_RECORD,
        groups: vec![vec![item(b"Sword", 1), item(b"Axe", 2)]],
    };
    envelope::seal(&file.write()).unwrap()
}

#[test]
fn an_item_table_into_episode_6_inside_its_client_is_one_replace_that_undo_takes_back() {
    let dir = tempfile::tempdir().unwrap();
    let state = state(&dir.path().join("profile"));
    let sealed = ep5_items();
    let sah = client_of(
        &dir.path().join("EP5"),
        &[("Item", vec![("Item.SData", sealed.clone())])],
    );
    let id = open(&state, &sah).unwrap().id;
    let at = entry(&state, id, ITEMS);
    let table = block_on(open_table(&state, id, at)).unwrap().table_id;
    let targets = format_targets(&state, table).unwrap();
    assert!(targets.client.unwrap().ends_with(ITEMS));
    let level = [
        Step::Field("items".to_owned()),
        Step::Index(1),
        Step::Field("required_level".to_owned()),
    ];
    with_edit(&state, table, |doc| Ok(doc.session.set(&level, "70")?)).unwrap();
    let before = with_doc(&state, table, |doc| {
        Ok((
            doc.session.save_bytes(&legacy_layout::store()?)?,
            doc.on_disk,
        ))
    })
    .unwrap();

    // A refused change stages nothing.
    assert!(change_format(&state, table, "ep7", &FormatTo::Client, false).is_err());
    assert!(kept(&state, id).changes.is_empty());
    // The dry run says what it would do and stages nothing either.
    let dry = change_format(&state, table, "ep6", &FormatTo::Client, true).unwrap();
    assert!(dry.lost.is_empty() && dry.staged.is_none());
    assert!(kept(&state, id).changes.is_empty());

    let made = change_format(&state, table, "ep6", &FormatTo::Client, false).unwrap();
    assert!(made.staged.is_some() && made.added);
    let list = kept(&state, id);
    assert_eq!(list.changes.len(), 1);
    let Change::Replace { entry: e, copy, .. } = &list.changes[0].change else {
        panic!("{list:?}");
    };
    assert_eq!(*e, at);
    let copy = std::fs::read(work(&state, id).join("changes").join(&copy.file)).unwrap();
    let file = ItemFile::parse(&envelope::open(&copy).unwrap()).unwrap();
    assert_eq!(
        file.record, EP64_RECORD,
        "the entry's envelope and Episode 6's records"
    );
    assert_eq!(
        file.groups[0][1].fixed[4], 70,
        "with the table's unsaved edit"
    );

    // The table keeps its rows, edits and fingerprint: its own Save is refused, its edits stay.
    let after = with_doc(&state, table, |doc| {
        Ok((
            doc.session.save_bytes(&legacy_layout::store()?)?,
            doc.on_disk,
        ))
    })
    .unwrap();
    assert_eq!(after, before);
    let why = stage(&state, table).unwrap_err();
    assert!(
        why.message
            .contains("is not the file this table was opened from"),
        "{}",
        why.message
    );
    assert!(with_doc(&state, table, |doc| Ok(doc.session.dirty())).unwrap());

    // Undo of the change gives the client's bytes back.
    close_table(&state, table, false).unwrap();
    changes::undo(&state, id, list.changes[0].id).unwrap();
    assert!(kept(&state, id).changes.is_empty());
    assert_eq!(super::route::bytes_now(&state, id, at).unwrap(), sealed);
}

/// A change of format refused while another studio holds the client's change list stages nothing; one that gives
/// the entry's own bytes adds nothing to the list, and its result says so (the dialog's words follow `added`).
#[test]
fn a_format_change_adds_nothing_while_the_list_is_held_or_when_the_entry_holds_its_bytes_already() {
    let dir = tempfile::tempdir().unwrap();
    let state = state(&dir.path().join("profile"));
    let sah = client_of(
        &dir.path().join("EP5"),
        &[("Item", vec![("Item.SData", ep5_items())])],
    );
    let id = open(&state, &sah).unwrap().id;
    let at = entry(&state, id, ITEMS);
    let table = block_on(open_table(&state, id, at)).unwrap().table_id;

    let copies = work(&state, id).join(COPIES);
    std::fs::create_dir_all(&copies).unwrap();
    let other = FolderLock::take(&copies).unwrap().unwrap();
    let why = change_format(&state, table, "ep6", &FormatTo::Client, false).unwrap_err();
    assert!(
        why.message.contains("change list is held right now by"),
        "{}",
        why.message
    );
    drop(other);
    assert!(kept(&state, id).changes.is_empty());

    let made = change_format(&state, table, "ep5", &FormatTo::Client, false).unwrap();
    assert!(!made.added);
    let staged = made.staged.unwrap();
    assert!(
        (staged.warnings.iter())
            .any(|w| w.message.contains("nothing was added to the change list")),
        "{:?}",
        staged.warnings
    );
    assert!(kept(&state, id).changes.is_empty());
}

/// An Episode 8 table read in its client with its text file holds the pair's fingerprint.
/// It is a source for another episode's format as the same files from the disk are, not a file
/// that changed since it opened; its formats are new files only, as from the disk, and into the client nothing is
/// staged.
#[test]
fn a_client_s_episode_8_table_read_with_its_texts_is_a_source_as_its_files_from_the_disk() {
    let dir = tempfile::tempdir().unwrap();
    let (state, id) = super::tables_tests::opened(dir.path(), &super::tables_tests::ep8_client());
    let table = super::tables_tests::table(&state, id, super::tables_tests::DATA).table_id;
    let targets = format_targets(&state, table).unwrap();
    let ids: Vec<&str> = targets.targets.iter().map(|t| t.id).collect();
    assert_eq!(ids, ["ep4", "ep5", "ep8"]);
    assert_eq!(targets.client, None);
    let to = FormatTo::NewFile {
        dir: None,
        base: None,
    };
    let dry = change_format(&state, table, "ep6", &to, true).unwrap();
    assert!(dry.written.is_empty() && dry.staged.is_none());
    let why = change_format(&state, table, "ep6", &FormatTo::Client, false)
        .unwrap_err()
        .message;
    assert!(
        !why.contains("is not the file this table was opened from"),
        "{why}"
    );
    assert!(kept(&state, id).changes.is_empty());
}

/// Episode 6's `Skill4.SData` (Episode 4's skills in its own form) opened from its client is a
/// skill table to change, as it is from the disk: Episode 4's form as a new file holds its 3 levels; into its own entry
/// it is one Replace.
#[test]
fn episode_6s_skill4_from_its_client_changes_like_a_skill_table() {
    use crate::commands::table_files::open_file;
    use studio_formats::sdata::skill::{LEVELS, SkillFile, SkillRecord, TAIL};

    let dir = tempfile::tempdir().unwrap();
    let state = state(&dir.path().join("profile"));
    let level = |l: usize| match l {
        0..3 => SkillRecord {
            name: format!("Slash {l}\0").into_bytes(),
            description: vec![0],
            tail: std::array::from_fn(|i| if i == 0 { l as u8 + 1 } else { 0 }),
        },
        _ => SkillRecord {
            name: vec![0],
            description: vec![0],
            tail: [0; TAIL],
        },
    };
    let file = SkillFile {
        skills: vec![(0..LEVELS).map(level).collect()],
    };
    let sealed = envelope::seal(&file.write()).unwrap();
    let sah = client_of(
        &dir.path().join("EP6"),
        &[("Character", vec![("Skill4.SData", sealed)])],
    );
    let id = open(&state, &sah).unwrap().id;
    let at = entry(&state, id, r"Character\Skill4.SData");
    let table = block_on(open_table(&state, id, at)).unwrap().table_id;
    let targets = format_targets(&state, table).unwrap();
    let ids: Vec<&str> = targets.targets.iter().map(|t| t.id).collect();
    assert_eq!(ids, ["ep4", "ep5", "ep6", "ep8-db"]);

    let out = dir.path().join("out");
    std::fs::create_dir_all(&out).unwrap();
    let to = FormatTo::NewFile {
        dir: Some(out.clone()),
        base: None,
    };
    let made = change_format(&state, table, "ep4", &to, false).unwrap();
    assert!(made.lost.is_empty(), "{:?}", made.lost);
    let written = std::fs::read(&made.written[0].path).unwrap();
    assert!(made.written[0].path.ends_with("Skill.SData"));
    assert!(
        SkillFile::parse(&written).is_err(),
        "Episode 4's 3 levels, not 15"
    );
    assert!(open_file(&state, &made.written[0].path).is_ok());
    let dry = change_format(&state, table, "ep4", &FormatTo::Client, true).unwrap();
    assert!(dry.lost.is_empty() && dry.staged.is_none());
}
