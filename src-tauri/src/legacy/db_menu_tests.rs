//! Episode 8's
//! BinarySData tables read in their client have a Format menu, as the same files opened from the disk do. Episode 8's own
//! form is ticked; every other form goes by Save a copy; none changes in place, so Save never asks about another form
//! and auto-save is not held. An old client's `Item.SData` keeps its menu. Read with its text file, such a table is a source as the same files from the disk are,
//! nothing greyed, and Save a copy gives the same bytes.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use studio_formats::sdata::envelope;
use studio_formats::sdata::item::ItemFile;
use studio_formats::tables::Step;

use super::changes_tests::kept;
use super::format_tests::ep5_items;
use super::route::ep8_tests::{ep8, monsters, names};
use super::route::tests::{client_of, state};
use super::tables_tests::table as open_entry;
use crate::commands::legacy_open::open;
use crate::commands::table_files::open_file;
use crate::commands::table_format::switch::{How, MenuItem, format_menu, said, switch_format};
use crate::commands::table_format::{FormatResult, FormatTo, change_format, format_targets};
use crate::commands::tables::{info, with_doc, with_edit};
use crate::state::AppState;

/// A text file of one row: its key cells, then its texts.
fn texts(columns: &[&str], keys: &[i64], strings: &[&str]) -> Vec<u8> {
    let mut out = ep8(columns, &[]);
    out.truncate(out.len() - 4);
    out.extend_from_slice(&1u32.to_le_bytes());
    keys.iter()
        .for_each(|k| out.extend_from_slice(&k.to_le_bytes()));
    for text in strings {
        out.extend_from_slice(&(text.len() as u32).to_le_bytes());
        out.extend_from_slice(text.as_bytes());
    }
    out
}

/// A client's folder and its files, as [`client_of`] takes them.
type Folder = (&'static str, Vec<(&'static str, Vec<u8>)>);

/// An Episode 8 client's folders: its items, monsters and skills, each with its English texts; its clothes, which have
/// none; and an Episode 5 `Item.SData` beside them.
fn folders() -> Vec<Folder> {
    let item = ["itemtype", "itemtypeid"];
    let skill = ["id", "skilllevel"];
    vec![
        (
            "BinarySData",
            vec![
                (
                    "DBItemData.SData",
                    ep8(
                        &[&item[..], &["level", "casttime"]].concat(),
                        &[&[1, 1, 3, 0]],
                    ),
                ),
                (
                    "DBItemText_USA.SData",
                    texts(
                        &[&item[..], &["itemname", "text"]].concat(),
                        &[1, 1],
                        &["Sword", ""],
                    ),
                ),
                ("DBMonsterData.SData", monsters()),
                ("DBMonsterText_USA.SData", names(b"Wolf")),
                (
                    "DBSkillData.SData",
                    ep8(
                        &[&skill[..], &["image", "tacticzonebound"]].concat(),
                        &[&[1, 1, 300, 0]],
                    ),
                ),
                (
                    "DBSkillText_USA.SData",
                    texts(
                        &[&skill[..], &["name", "text"]].concat(),
                        &[1, 1],
                        &["Slash", "Hits."],
                    ),
                ),
                (
                    "DBDualLayerClothesData.SData",
                    ep8(
                        &["id", "top", "hand", "bottom", "shoe", "empty", "helmet"],
                        &[&[5, 1, 2, 3, 4, 0, 5]],
                    ),
                ),
            ],
        ),
        ("Item", vec![("Item.SData", ep5_items())]),
    ]
}

/// The client of [`folders`] in `dir`, open in a new state.
fn opened(dir: &std::path::Path) -> (AppState, u64) {
    let state = state(&dir.join("profile"));
    let client = client_of(&dir.join("EP8"), &folders());
    let id = open(&state, &client).unwrap().id;
    (state, id)
}

fn ids(items: &[MenuItem], keep: impl Fn(&MenuItem) -> bool) -> Vec<&'static str> {
    items.iter().filter(|i| keep(i)).map(|i| i.id).collect()
}

#[test]
fn an_episode_8_clients_db_tables_have_a_menu_with_their_own_ticked_and_the_others_by_save_a_copy()
{
    let dir = tempfile::tempdir().unwrap();
    let (state, id) = opened(dir.path());
    for path in [
        r"BinarySData\DBItemData.SData",
        r"BinarySData\DBMonsterData.SData",
        r"BinarySData\DBSkillData.SData",
        r"BinarySData\DBDualLayerClothesData.SData",
    ] {
        let table = open_entry(&state, id, path).table_id;
        // The Format button and More's Format entry; More's info row names the format.
        let shown = with_doc(&state, table, |doc| Ok(info(table, doc))).unwrap();
        assert!(shown.formats, "{path}: no Format menu");
        assert_eq!(
            shown.format, ".SData of an old client, Episode 8's BinarySData",
            "{path}"
        );

        let menu = format_menu(&state, table).unwrap().items;
        assert_eq!(ids(&menu, |i| i.current), ["ep8-db"], "{path}: {menu:?}");
        assert!(ids(&menu, |_| true).len() > 1, "{path}: {menu:?}");
        assert!(menu.iter().all(|i| i.how == How::Copy), "{path}: {menu:?}");
        // A source as the same files from the disk are, so nothing is greyed.
        assert!(menu.iter().all(|i| i.reason.is_none()), "{path}: {menu:?}");
        // Nothing changes it in place, in the words the same files from the disk get; so Save asks nothing and
        // auto-save is not held.
        let error = switch_format(&state, table, "ep6", true, None).unwrap_err();
        assert!(
            error.message.contains("use Save a copy"),
            "{path}: {}",
            error.message
        );
        assert_eq!(said(&state, table), None, "{path}");
    }
}

#[test]
fn an_old_clients_item_sdata_keeps_its_menu_beside_episode_8s_tables() {
    let dir = tempfile::tempdir().unwrap();
    let (state, id) = opened(dir.path());
    let table = open_entry(&state, id, r"Item\Item.SData").table_id;
    let shown = with_doc(&state, table, |doc| Ok(info(table, doc))).unwrap();
    assert_eq!(shown.format, ".SData of an old client");
    // 81 bytes a record in the envelope is Episode 5's form alone; Episode 4's, plain, is Save a copy's.
    let menu = format_menu(&state, table).unwrap().items;
    assert_eq!(ids(&menu, |i| i.current), ["ep5"]);
    assert_eq!(ids(&menu, |i| i.how == How::Copy), ["ep4", "ep8-db"]);
    assert!(menu.iter().all(|i| i.reason.is_none()), "{menu:?}");
    assert_eq!(said(&state, table), None);
}

/// A client's DBItemData read with its text file, with an unsaved edit, saved as Episode 6's Item.SData by
/// Save a copy gives the bytes, and the lists, that the same two files opened from the disk with the same edit give;
/// it is offered the same formats, none into the client, and nothing goes into the client.
#[test]
fn a_clients_dbitemdata_saves_a_copy_in_another_format_as_its_files_from_the_disk_do() {
    let dir = tempfile::tempdir().unwrap();
    let (state, id) = opened(dir.path());
    let table = open_entry(&state, id, r"BinarySData\DBItemData.SData").table_id;
    let disk = dir.path().join("disk");
    std::fs::create_dir_all(&disk).unwrap();
    for (name, bytes) in &folders()[0].1 {
        std::fs::write(disk.join(name), bytes).unwrap();
    }
    let file = open_file(&state, &disk.join("DBItemData.SData"))
        .unwrap()
        .table_id;
    let level = [
        Step::Field("items".to_owned()),
        Step::Index(0),
        Step::Field("required_level".to_owned()),
    ];
    for t in [table, file] {
        with_edit(&state, t, |doc| Ok(doc.session.set(&level, "70")?)).unwrap();
    }
    let targets = |t: u64| format_targets(&state, t).unwrap();
    let ids = |t: u64| -> Vec<&str> { targets(t).targets.iter().map(|f| f.id).collect() };
    assert_eq!(ids(table), ids(file));
    assert_eq!(
        targets(table).client,
        None,
        "no format goes into the client"
    );

    let save = |t: u64, out: &str| -> FormatResult {
        let out = dir.path().join(out);
        std::fs::create_dir_all(&out).unwrap();
        let to = FormatTo::NewFile {
            dir: Some(out),
            base: None,
        };
        change_format(&state, t, "ep6", &to, false).unwrap()
    };
    let (client, from_disk) = (save(table, "from client"), save(file, "from disk"));
    assert_eq!(
        (&client.lost, &client.filled),
        (&from_disk.lost, &from_disk.filled)
    );
    let bytes = |r: &FormatResult| std::fs::read(&r.written[0].path).unwrap();
    assert_eq!(bytes(&client), bytes(&from_disk));
    let made = ItemFile::parse(&envelope::open(&bytes(&client)).unwrap()).unwrap();
    let (_, sword) = made.keyed().find(|(key, _)| *key == 0x0101).unwrap();
    assert_eq!(sword.fixed[4..6], 70u16.to_le_bytes(), "the edit is in it");
    assert!(kept(&state, id).changes.is_empty(), "nothing in the client");
    let into = change_format(&state, table, "ep6", &FormatTo::Client, false);
    assert!(into.is_err(), "as from the disk");
    assert!(kept(&state, id).changes.is_empty(), "nothing staged");
}
