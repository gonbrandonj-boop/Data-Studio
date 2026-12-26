//! A table opened from an old client's archive through the built-in layout, edited and
//! saved, becomes one Replace in the client's change list, in the file's own form, differing from the file only at the
//! edit. data.sah and data.saf stay as they were until the list's save, after which the client reads the edit back. A
//! refused save stages nothing and keeps the edits; Undo of the change gives back the client's earlier bytes.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::path::{Path, PathBuf};

use studio_formats::sah::{Saf, Sah};
use studio_formats::sdata::envelope;
use studio_formats::sdata::item::{EP54_RECORD, ItemFile, ItemRecord};
use studio_formats::tables::Step;
use studio_formats::tables::session::ChangeKind;
use tauri::async_runtime::block_on;

use super::changes::{self, Change, ChangeList};
use super::changes_more1_tests::work;
use super::changes_tests::{AT, file_of, kept, seen};
use super::route::tests::{Folders, client_of, entry, state};
use super::save::{BEFORE_LET_GO, save};
use crate::commands::legacy_open::open;
use crate::commands::tables::{
    TableInfo, changes, close_table, open_table, revert, stage, undo, with_doc, with_edit,
};
use crate::state::AppState;

const ITEMS: &str = r"Item\Item.SData";

/// The bytes of an 81-byte record no field names, but the type's (0 and 14).
const UNNAMED: [usize; 26] = [
    34, 39, 40, 41, 42, 43, 44, 45, 46, 53, 54, 55, 56, 57, 58, 59, 60, 61, 62, 63, 64, 65, 66, 77,
    78, 79,
];

fn f(name: &str) -> Step {
    Step::Field(name.to_owned())
}

/// An Episode 5 `Item.SData` (81-byte records), enveloped: two items of group 1, levels `base` + 1 and `base` + 2;
/// bytes 14 and 15 repeat the type, as in every client's item, and the bytes no field names hold `id` * 16 + their
/// place's last digit.
fn ep5_items(base: u8) -> Vec<u8> {
    let item = |name: &[u8], id: u8| {
        let mut fixed = vec![0u8; EP54_RECORD];
        for at in UNNAMED {
            fixed[at] = id * 16 + (at % 10) as u8;
        }
        (fixed[0], fixed[1], fixed[4], fixed[14], fixed[15]) = (1, id, base + id, 1, 1);
        ItemRecord {
            texts: [[name, b"\0"].concat(), Vec::new()],
            fixed,
        }
    };
    let file = ItemFile {
        record: EP54_RECORD,
        groups: vec![vec![item(b"Sword", 1), item(b"Axe", 2)]],
    };
    envelope::seal(&file.write()).unwrap()
}

/// The client's data.sah and data.saf as they are on the disk now.
fn pair(sah: &Path) -> (Vec<u8>, Vec<u8>) {
    let saf = sah.with_file_name("data.saf");
    (std::fs::read(sah).unwrap(), std::fs::read(saf).unwrap())
}

fn plain(bytes: &[u8]) -> Vec<u8> {
    match envelope::is_enveloped(bytes) {
        true => envelope::open(bytes).unwrap(),
        false => bytes.to_vec(),
    }
}

/// The places where the plain bodies of `a` and `b` differ (both the same length).
fn differing(a: &[u8], b: &[u8]) -> Vec<usize> {
    let (a, b) = (plain(a), plain(b));
    assert_eq!(a.len(), b.len());
    (0..a.len()).filter(|&i| a[i] != b[i]).collect()
}

/// The text of the cell `column` of row `row` of the list `list`, as the grid shows it.
fn cell(state: &AppState, table: u64, list: &[Step], row: usize, column: &str) -> String {
    with_doc(state, table, |doc| {
        let view = doc.session.view(list, row, 1, "", None, None)?;
        let at = view.columns.iter().position(|c| c.key == column).unwrap();
        Ok(view.rows[0].cells[at].text.clone())
    })
    .unwrap()
}

fn set(state: &AppState, table: u64, path: &[Step], value: &str) {
    with_edit(state, table, |doc| Ok(doc.session.set(path, value)?)).unwrap();
}

/// The copy of the one Replace of entry `entry` in `list`.
fn replaced(state: &AppState, id: u64, list: &ChangeList, entry: usize) -> Vec<u8> {
    let copies: Vec<&changes::Imported> = (list.changes.iter())
        .filter_map(|s| match &s.change {
            Change::Replace { entry: e, copy, .. } if *e == entry => Some(copy),
            _ => None,
        })
        .collect();
    assert_eq!(copies.len(), 1, "{list:?}");
    std::fs::read(work(state, id).join("changes").join(&copies[0].file)).unwrap()
}

fn opened(state: &AppState, id: u64, path: &str) -> TableInfo {
    let info = block_on(open_table(state, id, entry(state, id, path))).unwrap();
    assert!(info.editable && info.read_only_reason.is_none(), "{info:?}");
    info
}

/// An Episode 5 item saved from its client is one Replace whose copy differs only at the edit; a second save
/// takes its place; a refused one stages nothing and keeps the edit; Undo gives back the client's own bytes; the
/// list's save writes the edit into the client, which reads it back; a copied item is staged too.
#[test]
fn an_episode_5_item_saved_from_its_client_stages_one_replace_until_the_list_is_saved() {
    let dir = tempfile::tempdir().unwrap();
    let state = state(&dir.path().join("profile"));
    let sealed = ep5_items(10);
    let sah = client_of(
        &dir.path().join("EP5"),
        &[("Item", vec![("Item.SData", sealed.clone())])],
    );
    let before = pair(&sah);
    let id = open(&state, &sah).unwrap().id;
    let at = entry(&state, id, ITEMS);
    let items = [f("items")];
    let level = [f("items"), Step::Index(1), f("required_level")];
    let table = opened(&state, id, ITEMS).table_id;
    set(&state, table, &level, "70");
    let staged = stage(&state, table).unwrap();
    assert!(!staged.state.dirty);
    let list = kept(&state, id);
    let copy = replaced(&state, id, &list, at);
    let changed = differing(&sealed, &copy);
    assert_eq!(changed.len(), 1);
    assert_eq!(plain(&copy)[changed[0]], 70);
    assert_eq!(
        pair(&sah),
        before,
        "data.sah and data.saf wait for the list's save"
    );

    // A second save takes the first one's place: still one Replace, with both edits.
    set(
        &state,
        table,
        &[f("items"), Step::Index(0), f("model")],
        "9",
    );
    let again = stage(&state, table).unwrap();
    assert!(
        again
            .warnings
            .iter()
            .any(|w| w.message.contains("takes the place"))
    );
    let list = kept(&state, id);
    assert_eq!(
        differing(&sealed, &replaced(&state, id, &list, at)).len(),
        2
    );

    // Refused: an attack range past its one byte stages nothing, and the edit stays in the table.
    let files = std::fs::read_dir(work(&state, id).join("changes"))
        .unwrap()
        .count();
    set(
        &state,
        table,
        &[f("items"), Step::Index(0), f("attack_range")],
        "256",
    );
    let why = stage(&state, table).unwrap_err();
    assert!(why.message.contains("attack_range is 256"), "{why:?}");
    assert_eq!(kept(&state, id), list);
    assert_eq!(
        std::fs::read_dir(work(&state, id).join("changes"))
            .unwrap()
            .count(),
        files
    );
    assert_eq!(cell(&state, table, &items, 0, "attack_range"), "256");
    assert!(with_doc(&state, table, |doc| Ok(doc.session.dirty())).unwrap());

    // Undo of the change, once the table is closed, gives back the client's own bytes.
    let change = list.changes[0].id;
    let open_now = changes::undo(&state, id, change).unwrap_err();
    assert!(
        open_now.message.contains("open in the studio"),
        "{open_now:?}"
    );
    close_table(&state, table, false).unwrap();
    changes::undo(&state, id, change).unwrap();
    assert!(kept(&state, id).changes.is_empty());
    assert_eq!(super::route::bytes_now(&state, id, at).unwrap(), sealed);
    let table = opened(&state, id, ITEMS).table_id;
    assert_eq!(cell(&state, table, &items, 1, "required_level"), "12");

    // The list's save writes the edit into the client, which reads it back.
    set(&state, table, &level, "71");
    stage(&state, table).unwrap();
    let copy = replaced(&state, id, &kept(&state, id), at);
    close_table(&state, table, false).unwrap();
    assert!(save(&state, id, &seen(&state, id), AT).unwrap().saved);
    assert_eq!(file_of(&sah, ITEMS.as_bytes()).unwrap(), copy);
    let table = opened(&state, id, ITEMS).table_id;
    assert_eq!(cell(&state, table, &items, 1, "required_level"), "71");

    // A copy of Sword is staged as an 81-byte record with every byte of Sword's but its key's.
    with_edit(&state, table, |doc| {
        Ok(doc.session.insert_row(&items, None, Some(0)).map(|_| ())?)
    })
    .unwrap();
    stage(&state, table).unwrap();
    let copy = ItemFile::parse(&plain(&replaced(&state, id, &kept(&state, id), at))).unwrap();
    assert_eq!(copy.record, EP54_RECORD);
    assert_eq!(copy.keyed().count(), 3);
    let (sword, new) = (&copy.groups[0][0], &copy.groups[0][2]);
    for at in UNNAMED {
        assert_eq!(new.fixed[at], sword.fixed[at], "byte {at}");
    }
    assert_eq!((new.fixed[0], new.fixed[1], new.fixed[14]), (1, 3, 1));
}

/// A save of a table whose entry the change list replaced since it opened is refused: nothing is staged over the
/// list's replacement, and the edits stay in the table.
#[test]
fn a_save_over_a_replacement_made_since_the_table_opened_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let state = state(&dir.path().join("profile"));
    let sah = client_of(
        &dir.path().join("EP5"),
        &[("Item", vec![("Item.SData", ep5_items(10))])],
    );
    let id = open(&state, &sah).unwrap().id;
    let table = opened(&state, id, ITEMS).table_id;
    set(
        &state,
        table,
        &[f("items"), Step::Index(1), f("required_level")],
        "70",
    );
    let other = dir.path().join("in").join("Item.SData");
    std::fs::create_dir_all(other.parent().unwrap()).unwrap();
    std::fs::write(&other, ep5_items(20)).unwrap();
    let at = entry(&state, id, ITEMS);
    super::import::replace(&state, id, &seen(&state, id), at, &other).unwrap();
    let list = kept(&state, id);
    let why = stage(&state, table).unwrap_err();
    assert!(
        why.message
            .contains("not the file this table was opened from"),
        "{why:?}"
    );
    assert_eq!(kept(&state, id), list);
    assert!(with_doc(&state, table, |doc| Ok(doc.session.dirty())).unwrap());
}

/// A table's file is made without the tables' lock held: an edit made meanwhile (here from inside the save) is not in
/// the staged file and stays unsaved, and the next save stages it; a save with nothing to save is refused at once.
#[test]
fn an_edit_made_while_a_table_is_saved_stays_unsaved() {
    let dir = tempfile::tempdir().unwrap();
    let state = state(&dir.path().join("profile"));
    let sah = client_of(
        &dir.path().join("EP5"),
        &[("Item", vec![("Item.SData", ep5_items(10))])],
    );
    let id = open(&state, &sah).unwrap().id;
    let at = entry(&state, id, ITEMS);
    let table = opened(&state, id, ITEMS).table_id;
    let level = [f("items"), Step::Index(1), f("required_level")];
    let model = [f("items"), Step::Index(0), f("model")];
    set(&state, table, &level, "70");
    let (staged, _, took) = super::changes_table::stage_converted(&state, table, |_, own| {
        set(&state, table, &model, "9");
        Ok((own.to_vec(), true))
    })
    .unwrap()
    .unwrap();
    assert!(took);
    assert!(
        staged.state.dirty,
        "the edit made during the save was taken for saved"
    );
    let first = replaced(&state, id, &kept(&state, id), at);
    let changed = differing(&ep5_items(10), &first);
    assert_eq!(
        changed.len(),
        1,
        "only the first edit is in the staged file"
    );
    assert_eq!(plain(&first)[changed[0]], 70);
    let again = stage(&state, table).unwrap();
    assert!(!again.state.dirty);
    let second = replaced(&state, id, &kept(&state, id), at);
    assert_eq!(differing(&first, &second).len(), 1);
    let why = stage(&state, table).unwrap_err();
    assert!(why.message.contains("no edits to save"), "{why:?}");
}

/// A save of a table changed into another format in place writes that format: the form kept for its next save is the
/// one the staged file is read in, so a save after Undo of the change writes the staged file's own form again.
#[test]
fn a_table_saved_in_a_switched_format_is_saved_in_it_after_undo() {
    use crate::commands::table_format::switch::switch_format;
    let dir = tempfile::tempdir().unwrap();
    let state = state(&dir.path().join("profile"));
    let sah = client_of(
        &dir.path().join("EP5"),
        &[("Item", vec![("Item.SData", ep5_items(10))])],
    );
    let id = open(&state, &sah).unwrap().id;
    let at = entry(&state, id, ITEMS);
    let table = opened(&state, id, ITEMS).table_id;
    let dry = switch_format(&state, table, "ep6", true, None).unwrap();
    switch_format(&state, table, "ep6", false, Some(dry.revision)).unwrap();
    stage(&state, table).unwrap();
    // The form kept is the one the staged file reads in.
    let staged = super::route::bytes_now(&state, id, at).unwrap();
    let archive = state.archive(id).unwrap();
    let store = studio_formats::tables::legacy_layout::store().unwrap();
    let (page, kept_form) = with_doc(&state, table, |doc| {
        Ok((doc.session.code_page, doc.read_as))
    })
    .unwrap();
    let now = |n: usize| super::route::bytes_now(&state, id, n);
    let form = super::route::open_table(&archive.pack, at, &staged, &store, page, &now)
        .unwrap()
        .1;
    if let Some((_, kept_form)) = kept_form {
        assert_eq!(format!("{kept_form:?}"), format!("{form:?}"));
    }
    undo(&state, table).unwrap();
    let made = super::changes_table::client_bytes(&state, table)
        .unwrap()
        .unwrap()
        .own;
    stage(&state, table).unwrap();
    assert_eq!(super::route::bytes_now(&state, id, at).unwrap(), made);
}

/// A save whose table was closed while its file was made is staged, and says so rather than failing.
#[test]
fn a_table_closed_while_it_is_saved_is_staged_and_says_so() {
    let dir = tempfile::tempdir().unwrap();
    let state = state(&dir.path().join("profile"));
    let sah = client_of(
        &dir.path().join("EP5"),
        &[("Item", vec![("Item.SData", ep5_items(10))])],
    );
    let id = open(&state, &sah).unwrap().id;
    let at = entry(&state, id, ITEMS);
    let table = opened(&state, id, ITEMS).table_id;
    set(
        &state,
        table,
        &[f("items"), Step::Index(1), f("required_level")],
        "70",
    );
    let (staged, _, _) = super::changes_table::stage_converted(&state, table, |_, own| {
        close_table(&state, table, false).unwrap();
        Ok((own.to_vec(), true))
    })
    .unwrap()
    .unwrap();
    assert!(!staged.state.dirty);
    assert!(
        staged.warnings.iter().any(|w| w.message.contains("closed")),
        "{:?}",
        staged.warnings
    );
    let copy = replaced(&state, id, &kept(&state, id), at);
    assert_eq!(differing(&ep5_items(10), &copy).len(), 1);
}

/// An item moved to another key in a client's tab is staged with every byte of its record and its texts,
/// its key's bytes (0, 1, 14 and 15) following the key; the other item stays as it was.
#[test]
fn an_item_moved_in_a_client_is_staged_with_every_byte() {
    let dir = tempfile::tempdir().unwrap();
    let state = state(&dir.path().join("profile"));
    let sealed = ep5_items(10);
    let sah = client_of(
        &dir.path().join("EP5"),
        &[("Item", vec![("Item.SData", sealed.clone())])],
    );
    let id = open(&state, &sah).unwrap().id;
    let table = opened(&state, id, ITEMS).table_id;
    set(
        &state,
        table,
        &[f("items"), Step::Index(0), f("key")],
        "261",
    );
    stage(&state, table).unwrap();
    let copy = replaced(&state, id, &kept(&state, id), entry(&state, id, ITEMS));
    let (was, now) = (
        ItemFile::parse(&plain(&sealed)).unwrap(),
        ItemFile::parse(&plain(&copy)).unwrap(),
    );
    let mut sword = was.groups[0][0].clone();
    sword.fixed[1] = 5;
    // Its empty description is no bytes in this made-up file. Written at its new key it is the NUL alone, as the
    // clients' own files store an empty text; the item that did not move keeps its bytes as they are.
    assert!(sword.texts[1].is_empty() && was.groups[0][1].texts[1].is_empty());
    sword.texts[1] = vec![0];
    assert_eq!(now.groups[0][4], sword);
    assert_eq!(now.groups[0][1], was.groups[0][1]);
    assert_eq!(now.keyed().count(), 2);
}

/// Replaced since the tab opened by bytes that no longer open as a table, the entry is refused in the same words,
/// not with the new bytes' decode error.
#[test]
fn a_save_over_a_replacement_that_does_not_open_says_it_is_not_the_file() {
    let dir = tempfile::tempdir().unwrap();
    let state = state(&dir.path().join("profile"));
    let sah = client_of(
        &dir.path().join("EP5"),
        &[("Item", vec![("Item.SData", ep5_items(10))])],
    );
    let id = open(&state, &sah).unwrap().id;
    let table = opened(&state, id, ITEMS).table_id;
    set(
        &state,
        table,
        &[f("items"), Step::Index(1), f("required_level")],
        "70",
    );
    let other = dir.path().join("in").join("Item.SData");
    std::fs::create_dir_all(other.parent().unwrap()).unwrap();
    std::fs::write(&other, b"not a table at all").unwrap();
    let at = entry(&state, id, ITEMS);
    super::import::replace(&state, id, &seen(&state, id), at, &other).unwrap();
    let list = kept(&state, id);
    let why = stage(&state, table).unwrap_err();
    assert!(
        why.message
            .contains("not the file this table was opened from"),
        "{why:?}"
    );
    assert_eq!(kept(&state, id), list);
    assert!(with_doc(&state, table, |doc| Ok(doc.session.dirty())).unwrap());
}

/// A client table opened while the list is saved, after its check of open files and before the client is let go,
/// is not dropped with its edits: nothing is saved, the client is open again and the table keeps its edit.
#[test]
fn a_table_opened_while_the_list_is_saved_keeps_its_edits() {
    let dir = tempfile::tempdir().unwrap();
    let state = state(&dir.path().join("profile"));
    let sah = client_of(
        &dir.path().join("EP5"),
        &[("Item", vec![("Item.SData", ep5_items(10))])],
    );
    let id = open(&state, &sah).unwrap().id;
    let table = opened(&state, id, ITEMS).table_id;
    set(
        &state,
        table,
        &[f("items"), Step::Index(1), f("required_level")],
        "70",
    );
    stage(&state, table).unwrap();
    close_table(&state, table, true).unwrap();
    let before = pair(&sah);
    BEFORE_LET_GO.with(|h| {
        *h.borrow_mut() = Some(Box::new(|state, id| {
            let table = opened(state, id, ITEMS).table_id;
            set(
                state,
                table,
                &[f("items"), Step::Index(0), f("required_level")],
                "33",
            );
        }));
    });
    let out = save(&state, id, &seen(&state, id), AT);
    BEFORE_LET_GO.with(|h| *h.borrow_mut() = None);
    let out = out.unwrap();
    assert!(
        !out.saved && out.message.contains("Nothing was saved"),
        "{}",
        out.message
    );
    assert_eq!(pair(&sah), before);
    assert_eq!(kept(&state, id).changes.len(), 1);
    let table = opened(&state, id, ITEMS).table_id;
    assert_eq!(
        cell(&state, table, &[f("items")], 0, "required_level"),
        "33"
    );
}

fn samples() -> Option<PathBuf> {
    let dir = std::env::var_os("STUDIO_LEGACY_SAMPLES").map(PathBuf::from);
    if dir.is_none() {
        panic!("STUDIO_LEGACY_SAMPLES is not set");
    }
    dir
}

/// The file at `path` in the archive of the sample client `client`, read from its data.saf into memory.
fn sample(samples: &Path, client: &str, path: &str) -> Vec<u8> {
    let dir = samples.join(client);
    let index = Sah::read(&dir.join("data.sah")).unwrap();
    let saf = Saf::open(&dir.join("data.saf")).unwrap();
    let (_, file) = (index.files().into_iter())
        .find(|(p, _)| String::from_utf8_lossy(p).eq_ignore_ascii_case(path))
        .unwrap();
    saf.read(file.offset, file.size).unwrap()
}

/// Real (`STUDIO_LEGACY_SAMPLES`): EP4's `Skill.SData` (3 levels a skill, its old rules by the file as opened)
/// and EP5's `Item.SData`, each read only from its client into memory and put in a small client in a temporary
/// folder, open editable from its archive; one value of each, edited and saved, is one Replace whose copy differs from
/// the file in one byte; data.sah and data.saf wait for the list's save, after which the client reads both edits back.
#[test]
#[ignore = "needs STUDIO_LEGACY_SAMPLES, the folder of the sample clients"]
fn episode_4_skills_and_episode_5_items_saved_from_a_client_change_one_byte_each() {
    let Some(samples) = samples() else { return };
    const SKILLS: &str = r"Character\Skill.SData";
    let files = [
        (SKILLS, sample(&samples, "EP4", SKILLS)),
        (ITEMS, sample(&samples, "EP5", ITEMS)),
    ];
    let dir = tempfile::tempdir().unwrap();
    let state = state(&dir.path().join("profile"));
    let folders: Vec<_> = (files.iter())
        .map(|(path, bytes)| {
            let (folder, name) = path.split_once('\\').unwrap();
            (folder, vec![(name, bytes.clone())])
        })
        .collect();
    let sah = client_of(&dir.path().join("EP45"), &folders as &Folders<'_>);
    let before = pair(&sah);
    let id = open(&state, &sah).unwrap().id;
    // A level-2 skill's SP cost; the middle item's required level.
    let cells = [
        (
            SKILLS,
            vec![f("skills"), Step::Index(0), f("levels")],
            1,
            "sp_cost",
        ),
        (ITEMS, vec![f("items")], 0, "required_level"),
    ];
    let mut edited = Vec::new();
    for ((path, list, row, column), (_, bytes)) in cells.into_iter().zip(&files) {
        let table = opened(&state, id, path).table_id;
        let errors = with_doc(&state, table, |doc| Ok(doc.session.validate())).unwrap();
        assert!(
            errors.iter().all(|i| i.severity != "error"),
            "{path}: problems in the grid"
        );
        let row = match path {
            ITEMS => {
                let count = with_doc(&state, table, |doc| {
                    Ok(doc.session.view(&list, 0, 1, "", None, None)?.count)
                });
                count.unwrap() / 2
            }
            _ => row,
        };
        let value: u64 = cell(&state, table, &list, row, column).parse().unwrap();
        let at = [list.clone(), vec![Step::Index(row), f(column)]].concat();
        set(&state, table, &at, &(value ^ 1).to_string());
        stage(&state, table).unwrap();
        let copy = replaced(&state, id, &kept(&state, id), entry(&state, id, path));
        assert_eq!(differing(bytes, &copy).len(), 1, "{path}");
        close_table(&state, table, false).unwrap();
        edited.push((path, list, row, column, value ^ 1, copy));
    }
    assert_eq!(kept(&state, id).changes.len(), 2);
    assert_eq!(
        pair(&sah),
        before,
        "data.sah and data.saf wait for the list's save"
    );
    assert!(save(&state, id, &seen(&state, id), AT).unwrap().saved);
    for (path, list, row, column, value, copy) in edited {
        assert!(file_of(&sah, path.as_bytes()).unwrap() == copy, "{path}");
        let table = opened(&state, id, path).table_id;
        assert_eq!(
            cell(&state, table, &list, row, column),
            value.to_string(),
            "{path}"
        );
    }
}

/// Roadmap B3: the changes since the last save of a table in an old client's archive are listed by their row and
/// field, each taken back as one undo step, refused for a list read before another edit, and none is left after a save.
#[test]
fn the_changes_of_a_clients_table_are_listed_reverted_and_gone_after_a_save() {
    let dir = tempfile::tempdir().unwrap();
    let state = state(&dir.path().join("profile"));
    let sah = client_of(
        &dir.path().join("EP5"),
        &[("Item", vec![("Item.SData", ep5_items(10))])],
    );
    let id = open(&state, &sah).unwrap().id;
    let table = opened(&state, id, ITEMS).table_id;
    let at = |row: usize, name: &str| vec![f("items"), Step::Index(row), f(name)];
    let listed = || changes(&state, table, 0, 10).unwrap();
    assert_eq!(listed().total, 0);

    set(&state, table, &at(1, "required_level"), "70");
    let old = listed();
    set(&state, table, &at(0, "model"), "9");
    let found = listed();
    let named: Vec<_> = (found.changes.iter())
        .map(|c| (c.row, c.field.as_str(), c.was.as_str(), c.now.as_str()))
        .collect();
    let both = [
        (Some(0), "model", "0", "9"),
        (Some(1), "required_level", "12", "70"),
    ];
    assert_eq!(named, both);
    assert_eq!(found.changes[1].name.as_deref(), Some("Axe"));

    let level = || Some((ChangeKind::Cell, at(1, "required_level")));
    revert(&state, table, old.revision, level()).unwrap_err();
    assert_eq!(listed().total, 2, "a refused revert changes nothing");
    let after = revert(&state, table, found.revision, level()).unwrap();
    assert!(after.dirty && after.can_undo);
    assert_eq!(listed().total, 1);
    undo(&state, table).unwrap();
    assert_eq!(listed().total, 2, "Undo brings the reverted edit back");

    assert!(!stage(&state, table).unwrap().state.dirty);
    assert_eq!(listed().total, 0);
    revert(&state, table, listed().revision, None).unwrap_err();
    assert_eq!(
        cell(&state, table, &[f("items")], 1, "required_level"),
        "70"
    );
}
