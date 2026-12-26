//! A cloned costume's own files: a record of its own in the costume table, one new row per covered part in the list
//! of each body that wears it, and copies of the files those rows name, all in the client's change list as one action
//! with the copy's row.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use studio_formats::file_name::decode_ansi;
use studio_formats::legacy::looks::{COSTUMES, EP8_COSTUMES};
use studio_formats::sdata::envelope;
use studio_formats::tables::looks::costume_rows;
use studio_formats::tables::models::{int, tables};

use super::super::changes::{self, Change};
use super::super::changes_tests::{kept, seen};
use super::super::clone_own::hold;
use super::super::glb_replace::{self, Made};
use super::lists::{body_list, names_of, read_table};
use super::*;
use crate::commands::clone::{Cloned, Copy, clone};
use crate::commands::legacy_stage::tests::{Opened, character, list, mlt_rows};
use crate::commands::tables::{redo, seen_of, undo};

const ITEMS: &str = r"Item\Item.SData";
const HUMF_LOWER: &str = r"Character\Human\humf_lower.MLT";
const ELMR_LOWER: &str = r"Character\Elf\elmr_lower.MLT";
const HUMF_HELMET: &str = r"Character\Human\humf_helmet.MLT";
const ELMR_HELMET: &str = r"Character\Elf\elmr_helmet.MLT";
const LISTS: [&str; 4] = [HUMF_LOWER, ELMR_LOWER, HUMF_HELMET, ELMR_HELMET];
/// The costume item of the small client: the row after its two swords and its armour.
const COSTUME: usize = 3;
const NONE: u32 = u32::MAX;

/// `Item\DualLayerClothes.SData` as Episode 6 keeps it: a count, then each record's index and six rows.
fn costumes(records: &[(u16, [u16; 6])]) -> Vec<u8> {
    let mut plain = (records.len() as u32).to_le_bytes().to_vec();
    for (index, parts) in records {
        plain.extend(index.to_le_bytes());
        plain.extend(parts.iter().flat_map(|p| p.to_le_bytes()));
    }
    envelope::seal(&plain).unwrap()
}

/// `BinarySData\DBDualLayerClothesData.SData` as Episode 8 keeps the same records: a table of whole numbers.
fn db_costumes(records: &[(u16, [u16; 6])]) -> Vec<u8> {
    let columns = ["id", "top", "hand", "bottom", "shoe", "empty", "helmet"];
    let mut out = vec![0; 0x80];
    out.extend((columns.len() as u32).to_le_bytes());
    for name in columns {
        out.push(name.len() as u8);
        out.extend(name.encode_utf16().flat_map(u16::to_le_bytes));
    }
    out.extend((records.len() as u32).to_le_bytes());
    for (index, parts) in records {
        out.extend(i64::from(*index).to_le_bytes());
        out.extend(parts.iter().flat_map(|p| i64::from(*p).to_le_bytes()));
    }
    out
}

/// The small client with a costume item of model 3, worn by Human and Elf Fighters and Archers, of whom a Human
/// man (`humf`) and an Elf man (`elmr`) have lists. Costume 3 covers the legs with row 2 and the head with row 1, and leaves the rest
/// bare. The Elf's lower row names no texture, and the Human's helmet list is two rows shorter than the Elf's.
struct Closet {
    o: Opened,
    items: u64,
    /// The costume table this client has.
    costumes: &'static str,
}

impl Closet {
    fn new() -> Self {
        Self::of(&[(1, [1, 0, 1, 0, 0, 0]), (3, [0, 0, 2, 0, 0, 1])])
    }

    fn of(records: &[(u16, [u16; 6])]) -> Self {
        Self::with(COSTUMES, costumes(records))
    }

    /// The same client with Episode 8's costume table in place of the older one.
    fn ep8() -> Self {
        let records = [(1, [1, 0, 1, 0, 0, 0]), (3, [0, 0, 2, 0, 0, 1])];
        Self::with(EP8_COSTUMES, db_costumes(&records))
    }

    fn with(costumes: &'static str, table: Vec<u8>) -> Self {
        let dds = || b"DDS ".to_vec();
        let more = vec![
            (costumes, table),
            (
                HUMF_LOWER,
                mlt_rows(
                    &["lo.3DC", "lo_c.3DC"],
                    &["lo.dds"],
                    &[(0, NONE), (0, 0), (1, 0)],
                ),
            ),
            (
                ELMR_LOWER,
                mlt_rows(&["ello.3DC"], &[], &[(0, NONE), (0, NONE), (0, NONE)]),
            ),
            (
                HUMF_HELMET,
                mlt_rows(&["hat.3DC"], &["hat.dds"], &[(NONE, NONE), (0, 0)]),
            ),
            (
                ELMR_HELMET,
                mlt_rows(
                    &["elhat.3DC"],
                    &["hat.dds"],
                    &[(0, 0), (0, 0), (0, 0), (0, 0)],
                ),
            ),
            (r"Character\Human\3DC\lo.3DC", character()),
            (r"Character\Human\3DC\lo_c.3DC", character()),
            (r"Character\Human\3DC\hat.3DC", character()),
            (r"Character\Human\DDS\lo.dds", dds()),
            (r"Character\Human\DDS\hat.dds", dds()),
            (r"Character\Elf\3DC\ello.3DC", character()),
            (r"Character\Elf\3DC\elhat.3DC", character()),
            (r"Character\Elf\DDS\hat.dds", dds()),
        ];
        let o = Opened::with(Some(3), more);
        let items = o.table(ITEMS);
        Self { o, items, costumes }
    }

    /// The file at `path` of the client gets other bytes in the change list, as a save of it from a tab stages them.
    fn replace(&self, path: &str, bytes: Vec<u8>) {
        self.stage(vec![(path, bytes)]);
    }

    /// The files at these paths put into the change list as one change: in place of the client's, or new.
    fn stage(&self, files: Vec<(&str, Vec<u8>)>) {
        let archive = self.o.state.archive(self.o.id).unwrap();
        let work = changes::work_of(&self.o.state, &archive).unwrap();
        let entry = |path: &str| {
            (0..archive.pack.entries().len())
                .find(|&i| archive.pack.display_name(i).eq_ignore_ascii_case(path))
        };
        let made: Vec<Made> = (files.into_iter())
            .map(|(path, bytes)| Made {
                path: path.to_owned(),
                entry: entry(path),
                bytes,
            })
            .collect();
        glb_replace::stage(&work, &archive, self.o.id, &made).unwrap();
    }

    /// A value typed into row `at` of the items, as the table's editor sets it.
    fn set(&self, at: usize, field: &str, text: &str) {
        let row = vec![Step::Field("items".to_owned()), Step::Index(at)];
        let edit = RowsEdit::Set {
            row,
            edits: vec![value(field, text)],
        };
        with_doc(&self.o.state, self.items, |doc| {
            doc.session.edit_rows(&[edit]).unwrap();
            Ok(())
        })
        .unwrap();
    }

    /// A copy of the costume that shares its files, with `edits` typed for it.
    fn clone_plain(&self, edits: &[FieldEdit]) -> CommandResult<Cloned> {
        let items = list("items");
        let of = Copy {
            table_id: self.items,
            list: &items,
            like: Some(150 << 8),
            key: None,
            copy: COSTUME,
            name: "Red Robe",
            edits,
            over: None,
        };
        let seen = with_doc(&self.o.state, self.items, |doc| Ok(seen_of(doc, None))).unwrap();
        clone(&self.o.state, &of, &seen, &[], None)
    }

    fn skin(&self, texture: Option<&str>, mesh: Option<&str>) -> Skin {
        Skin {
            tables: Vec::new(),
            seen: seen(&self.o.state, self.o.id),
            texture: texture.map(str::to_owned),
            mesh: mesh.map(str::to_owned),
            expect: None,
        }
    }

    fn clone(&self, skin: &Skin) -> CommandResult<Cloned> {
        self.clone_with(&[], skin)
    }

    fn clone_with(&self, edits: &[FieldEdit], skin: &Skin) -> CommandResult<Cloned> {
        let items = list("items");
        let of = Copy {
            table_id: self.items,
            list: &items,
            like: Some(150 << 8),
            key: None,
            copy: COSTUME,
            name: "Blue Robe",
            edits,
            over: None,
        };
        let seen = with_doc(&self.o.state, self.items, |doc| Ok(seen_of(doc, None))).unwrap();
        clone(&self.o.state, &of, &seen, &[], Some(skin))
    }

    fn table(&self, path: &str) -> std::sync::Arc<studio_formats::tables::TableDocument> {
        let archive = self.o.state.archive(self.o.id).unwrap();
        (read_table(&self.o.state, &archive, self.o.id, path).unwrap()).unwrap()
    }

    /// A list as the client has it now: its mesh names, its texture names and each row's mesh and texture.
    fn listed(&self, path: &str) -> (Vec<String>, Vec<String>, Vec<(i64, i64)>) {
        let d = self.table(path);
        let entries = tables(&d.schema, &d.root, "entries").unwrap();
        let pair = |e| {
            (
                int(&d.schema, e, "mesh").unwrap(),
                int(&d.schema, e, "texture").unwrap(),
            )
        };
        (
            names_of(&d, "meshes").unwrap(),
            names_of(&d, "textures").unwrap(),
            entries.iter().map(pair).collect(),
        )
    }

    /// The costume table as the client has it now: each record's index and rows.
    fn records(&self) -> Vec<(i64, [usize; 6])> {
        let d = self.table(self.costumes);
        (tables(&d.schema, &d.root, "records").unwrap().iter())
            .map(|r| {
                let index = int(&d.schema, r, "index").unwrap();
                let rows = costume_rows(&d.schema, &d.root, index as usize).unwrap();
                (index, rows.unwrap())
            })
            .collect()
    }

    fn models(&self) -> Vec<String> {
        with_doc(&self.o.state, self.items, |doc| {
            let view = (doc.session).view_sorted(&list("items"), 0, 100, "", &[], None)?;
            let model = view.columns.iter().position(|c| c.key == "model").unwrap();
            Ok(view
                .rows
                .iter()
                .map(|r| r.cells[model].text.clone())
                .collect())
        })
        .unwrap()
    }

    /// The change list: the files it adds and the files it replaces, each by its path.
    fn changes(&self) -> (Vec<String>, Vec<String>) {
        let (mut added, mut replaced) = (Vec::new(), Vec::new());
        for s in kept(&self.o.state, self.o.id).changes {
            match &s.change {
                Change::Add { path, .. } => added.push(decode_ansi(path)),
                Change::Replace { path, .. } => replaced.push(decode_ansi(path)),
                _ => {}
            }
        }
        (added, replaced)
    }

    /// Everything a refused copy must leave as it was.
    fn all(&self) -> impl PartialEq + std::fmt::Debug {
        (
            self.models(),
            self.records(),
            LISTS.map(|l| self.listed(l)),
            self.changes(),
        )
    }
}

fn ends(paths: &[String], with: &str) -> bool {
    (paths.iter()).any(|p| p.to_ascii_lowercase().ends_with(&with.to_ascii_lowercase()))
}

#[test]
fn a_costume_is_offered_its_table_how_many_lists_draw_it_and_one_ending() {
    let c = Closet::new();
    let offer = offer(&c.o.state, c.items, &list("items"), COSTUME).unwrap();
    assert_eq!((offer.naming, offer.record), ("ending", 3));
    // No list is opened as a table for a costume.
    assert!(offer.lists.is_empty());
    assert_eq!(
        offer.costume,
        Some(CostumeWords {
            table: COSTUMES.to_owned(),
            lists: 4,
            left: 253,
        })
    );
    // Each body's own files, once: four meshes, and three textures (the Elf's legs are drawn without one).
    assert_eq!((offer.meshes, offer.textures), (4, 3));
    assert_eq!(
        (offer.mesh_new.as_str(), offer.texture_new.as_deref()),
        ("2", Some("2"))
    );
    // The bodies with no list at all are told, in one line.
    assert_eq!(offer.notes.len(), 1, "{:?}", offer.notes);
    assert!(
        offer.notes[0].contains("not in this client"),
        "{:?}",
        offer.notes
    );
    // Looking changed nothing.
    assert_eq!(c.changes(), (Vec::new(), Vec::new()));
}

#[test]
fn a_copy_gets_a_record_of_its_own_a_row_in_each_list_and_its_files_as_one_action() {
    let c = Closet::new();
    let before = c.all();
    let made = c.clone(&c.skin(Some("2"), Some("2"))).unwrap();

    // The first number no record has is the copy's, and its Model names it.
    assert_eq!(c.models(), ["1", "7", "0", "3", "2"]);
    // The copy's record: the bare parts stay bare, the legs and the head get the row after each part's longest list.
    assert_eq!(
        c.records(),
        [
            (1, [1, 0, 1, 0, 0, 0]),
            (3, [0, 0, 2, 0, 0, 1]),
            (2, [0, 0, 3, 0, 0, 4]),
        ]
    );
    // Each list's new row is a copy of the original's that names the new files.
    let (meshes, textures, rows) = c.listed(HUMF_LOWER);
    assert_eq!(meshes, ["lo.3DC", "lo_c.3DC", "lo_c_2.3DC"]);
    assert_eq!(textures, ["lo.dds", "lo_2.dds"]);
    assert_eq!(rows, [(0, -1), (0, 0), (1, 0), (2, 1)]);
    // A body drawn without a texture stays so.
    let (meshes, textures, rows) = c.listed(ELMR_LOWER);
    assert_eq!(meshes, ["ello.3DC", "ello_2.3DC"]);
    assert!(textures.is_empty());
    assert_eq!(rows, [(0, -1), (0, -1), (0, -1), (1, -1)]);
    // The shorter helmet list is filled with empty rows, so that row 4 is this costume on both bodies.
    let (meshes, textures, rows) = c.listed(HUMF_HELMET);
    assert_eq!(meshes, ["hat.3DC", "hat_2.3DC"]);
    assert_eq!(textures, ["hat.dds", "hat_2.dds"]);
    assert_eq!(rows, [(-1, -1), (0, 0), (-1, -1), (-1, -1), (1, 1)]);
    let (meshes, _, rows) = c.listed(ELMR_HELMET);
    assert_eq!(meshes, ["elhat.3DC", "elhat_2.3DC"]);
    assert_eq!(rows[4], (1, 1));

    // Seven new files, each beside the one it copies, and the five tables each in place of the client's.
    let (added, replaced) = c.changes();
    assert_eq!(added.len(), 7, "{added:?}");
    for file in [
        r"Human\3DC\lo_c_2.3DC",
        r"Human\DDS\lo_2.dds",
        r"Human\3DC\hat_2.3DC",
        r"Human\DDS\hat_2.dds",
        r"Elf\3DC\ello_2.3DC",
        r"Elf\3DC\elhat_2.3DC",
        r"Elf\DDS\hat_2.dds",
    ] {
        assert!(ends(&added, file), "{file}: {added:?}");
    }
    assert_eq!(replaced.len(), 5, "{replaced:?}");
    for file in LISTS.iter().chain([&COSTUMES]) {
        assert!(ends(&replaced, file), "{file}: {replaced:?}");
    }
    // No list was opened as a table.
    assert!(made.linked.is_empty());
    assert_eq!(c.o.state.tables().len(), 1);

    // One Undo takes the row, the record, every list's rows and every file back; Redo puts them back.
    let after = c.all();
    undo(&c.o.state, c.items).unwrap();
    assert!(c.all() == before);
    redo(&c.o.state, c.items).unwrap();
    assert!(c.all() == after);
}

#[test]
fn a_copy_with_its_own_textures_alone_keeps_the_meshes_of_the_original() {
    let c = Closet::new();
    c.clone(&c.skin(Some("b"), None)).unwrap();
    let (meshes, textures, rows) = c.listed(HUMF_LOWER);
    assert_eq!(meshes, ["lo.3DC", "lo_c.3DC"]);
    assert_eq!(textures, ["lo.dds", "lo_b.dds"]);
    assert_eq!(rows[3], (1, 1));
    // The Elf's legs name no texture: its row is a plain copy.
    assert_eq!(c.listed(ELMR_LOWER).2[3], (0, -1));
    let (added, replaced) = c.changes();
    assert_eq!((added.len(), replaced.len()), (3, 5), "{added:?}");
}

#[test]
fn looking_at_a_costume_copy_writes_nothing() {
    let c = Closet::new();
    let before = c.all();
    let main = list("items");
    let skin = c.skin(Some("2"), Some("2"));
    let held = hold(&c.o.state, c.items, &skin.seen).unwrap();
    let looked = ready(&c.o.state, &held, (c.items, &main, COSTUME), &skin, false).unwrap();
    assert_eq!((looked.plan.entry, looked.plan.files), (2, 7));
    assert!(looked.plan.lists.is_empty());
    let lines = looked.plan.lines.join("\n");
    assert!(
        lines.contains("gets costume 2, a copy of costume 3"),
        "{lines}"
    );
    assert!(lines.contains("lower: row 3 in 2 lists"), "{lines}");
    assert!(lines.contains("helmet: row 4 in 2 lists"), "{lines}");
    assert!(lines.contains("7 files are copied"), "{lines}");
    assert!(
        lines.contains("1 list is filled with empty rows"),
        "{lines}"
    );
    assert!(lines.contains("252 costume numbers are left"), "{lines}");
    // A preview reads no file and makes none.
    assert!(looked.files().iter().all(|f| f.bytes.is_empty()));
    assert!(looked.files().iter().all(|f| f.entry.is_none()));
    drop(held);
    assert!(c.all() == before);
}

#[test]
fn a_refused_costume_look_changes_no_table_and_no_file() {
    let c = Closet::new();
    let before = c.all();
    let refused = |skin: &Skin| c.clone(skin).unwrap_err().message;
    assert!(refused(&c.skin(None, Some("  "))).contains("Type an ending"));
    assert!(refused(&c.skin(None, Some("a/b"))).contains("a/b"));
    // The number the form showed is another now.
    let mut old = c.skin(None, Some("2"));
    old.expect = Some(7);
    assert!(refused(&old).contains("changed meanwhile"));
    // A model typed for the copy: its own files give it one.
    let typed = [value("model", "9")];
    assert!(c.clone_with(&typed, &c.skin(None, Some("2"))).is_err());
    // A value that decides who wears it: the rows are made for the original's bodies.
    let typed = [value("family", "1")];
    let other = c.clone_with(&typed, &c.skin(None, Some("2"))).unwrap_err();
    assert!(
        other.message.contains("take Family out"),
        "{}",
        other.message
    );
    assert!(c.all() == before);
}

#[test]
fn a_list_or_the_costume_table_open_in_a_tab_refuses_the_copy() {
    for path in [HUMF_HELMET, COSTUMES] {
        let c = Closet::new();
        let before = c.all();
        c.o.table(path);
        let refused = c.clone(&c.skin(None, Some("2"))).unwrap_err().message;
        assert!(refused.contains("save and close it"), "{refused}");
        assert!(refused.contains(path), "{refused}");
        assert!(c.all() == before);
    }
}

#[test]
fn a_costume_table_with_no_number_left_refuses_the_copy() {
    // Every number an item's Model can name but one has a record: that one is the copy's.
    let mut records: Vec<(u16, [u16; 6])> = (1..=255)
        .filter(|n| *n != 200)
        .map(|n| (n, [0, 0, 2, 0, 0, 1]))
        .collect();
    let last = Closet::of(&records);
    last.clone(&last.skin(None, Some("2"))).unwrap();
    assert_eq!(last.models()[4], "200");
    // With that one taken too there is none.
    records.push((200, [0, 0, 2, 0, 0, 1]));
    let full = Closet::of(&records);
    let before = full.all();
    let offered = offer(&full.o.state, full.items, &list("items"), COSTUME).unwrap_err();
    assert!(offered.message.contains("none left"), "{}", offered.message);
    let refused = full.clone(&full.skin(None, Some("2"))).unwrap_err();
    assert!(refused.message.contains("none left"), "{}", refused.message);
    assert!(full.all() == before);
}

#[test]
fn a_costume_that_draws_nothing_or_has_no_record_has_no_file_to_copy() {
    // Costume 3 names rows no list has.
    let empty = Closet::of(&[(3, [0, 0, 9, 0, 0, 9])]);
    let why = offer(&empty.o.state, empty.items, &list("items"), COSTUME).unwrap_err();
    assert!(why.message.contains("draws nothing"), "{}", why.message);
    let before = empty.all();
    let why = empty.clone(&empty.skin(None, Some("2"))).unwrap_err();
    assert!(why.message.contains("draws nothing"), "{}", why.message);
    assert!(empty.all() == before);
    // The item's model has no record.
    let none = Closet::of(&[(1, [0, 0, 2, 0, 0, 1])]);
    let why = offer(&none.o.state, none.items, &list("items"), COSTUME).unwrap_err();
    assert!(why.message.contains("has no record 3"), "{}", why.message);
}

#[test]
fn files_that_cannot_be_put_into_the_change_list_take_the_copy_back() {
    let c = Closet::new();
    let before = c.all();
    super::tests::FAIL_READ.with(|f| f.set(true));
    let refused = c.clone(&c.skin(Some("2"), Some("2")));
    super::tests::FAIL_READ.with(|f| f.set(false));
    assert!(refused.is_err());
    assert!(c.all() == before);
    // And the same copy is made once the read works.
    assert!(c.clone(&c.skin(Some("2"), Some("2"))).is_ok());
}

#[test]
fn a_second_copy_takes_the_place_of_the_first_ones_tables_and_undo_brings_them_back() {
    let c = Closet::new();
    c.clone(&c.skin(Some("2"), Some("2"))).unwrap();
    let first = c.all();
    // The second copy of the same costume: the next number, the next rows, the next ending.
    let offer = offer(&c.o.state, c.items, &list("items"), COSTUME).unwrap();
    assert_eq!(offer.mesh_new, "3");
    c.clone(&c.skin(Some("3"), Some("3"))).unwrap();
    assert_eq!(c.records()[3], (4, [0, 0, 4, 0, 0, 5]));
    assert_eq!(c.models()[5], "4");
    let (added, replaced) = c.changes();
    // Each table is in the change list once, as the second copy left it.
    assert_eq!((added.len(), replaced.len()), (14, 5), "{replaced:?}");
    // Undo of the second copy leaves the first whole.
    undo(&c.o.state, c.items).unwrap();
    assert!(c.all() == first);
}

#[test]
fn undo_and_redo_refuse_whole_when_a_list_of_the_costume_was_changed_again() {
    let other = || {
        mlt_rows(
            &["lo.3DC"],
            &[],
            &[(0, NONE), (0, NONE), (0, NONE), (0, NONE)],
        )
    };
    // Undo: the Human's lower list was saved again from its tab since the copy.
    let c = Closet::new();
    c.clone(&c.skin(Some("2"), Some("2"))).unwrap();
    c.replace(HUMF_LOWER, other());
    let after = c.all();
    let refused = undo(&c.o.state, c.items).unwrap_err().message;
    assert!(refused.contains("humf_lower.MLT"), "{refused}");
    assert!(refused.contains("changed again"), "{refused}");
    // Nothing went: not the row, not the record, not a file.
    assert!(c.all() == after);
    assert_eq!(c.models().len(), 5);

    // Redo: the costume table got another change between Undo and Redo.
    let c = Closet::new();
    c.clone(&c.skin(Some("2"), Some("2"))).unwrap();
    undo(&c.o.state, c.items).unwrap();
    c.replace(
        COSTUMES,
        costumes(&[(3, [0, 0, 2, 0, 0, 1]), (2, [0, 0, 1, 0, 0, 0])]),
    );
    let after = c.all();
    let refused = redo(&c.o.state, c.items).unwrap_err().message;
    assert!(refused.contains("DualLayerClothes.SData"), "{refused}");
    assert!(c.all() == after);
    assert_eq!(c.models().len(), 4);
}

#[test]
fn a_table_opened_or_a_wearer_changed_after_the_look_was_looked_at_refuses_the_copy() {
    let c = Closet::new();
    let main = list("items");
    let skin = c.skin(None, Some("2"));
    let look = || {
        let held = hold(&c.o.state, c.items, &skin.seen).unwrap();
        ready(&c.o.state, &held, (c.items, &main, COSTUME), &skin, true).unwrap()
    };
    let still =
        |looked: &Ready| looked.still(&c.o.state, &c.o.state.tables(), (c.items, &main, COSTUME));
    let looked = look();
    assert!(still(&looked).is_ok());
    // A list of the costume is opened in a tab meanwhile: its rows would be written under it.
    c.o.table(ELMR_HELMET);
    let opened = still(&looked).unwrap_err().message;
    assert!(opened.contains("elmr_helmet.MLT"), "{opened}");
    assert!(
        opened.contains("opened in the studio meanwhile"),
        "{opened}"
    );

    // Who wears the costume is changed meanwhile: the rows were made for the bodies of before.
    let c = Closet::new();
    let skin = c.skin(None, Some("2"));
    let held = hold(&c.o.state, c.items, &skin.seen).unwrap();
    let looked = ready(&c.o.state, &held, (c.items, &main, COSTUME), &skin, true).unwrap();
    drop(held);
    c.set(COSTUME, "family", "1");
    let moved = looked.still(&c.o.state, &c.o.state.tables(), (c.items, &main, COSTUME));
    assert!(moved.unwrap_err().message.contains("changed meanwhile"));

    // Another costume item is given the number the copy was to get: it would draw the copy's costume.
    let c = Closet::new();
    c.clone_plain(&[]).unwrap();
    let skin = c.skin(None, Some("2"));
    let held = hold(&c.o.state, c.items, &skin.seen).unwrap();
    let looked = ready(&c.o.state, &held, (c.items, &main, COSTUME), &skin, true).unwrap();
    drop(held);
    assert_eq!(looked.plan.entry, 2);
    c.set(COSTUME + 1, "model", "2");
    let taken = looked.still(&c.o.state, &c.o.state.tables(), (c.items, &main, COSTUME));
    assert!(taken.unwrap_err().message.contains("changed meanwhile"));
}

#[test]
fn a_costume_number_an_item_names_already_is_not_given_to_the_copy() {
    // Record 1 is gone, and a costume item names it all the same: that item would draw the copy's costume.
    let c = Closet::of(&[(3, [0, 0, 2, 0, 0, 1])]);
    c.clone_plain(&[value("model", "1")]).unwrap();
    assert_eq!(c.models(), ["1", "7", "0", "3", "1"]);
    let offered = offer(&c.o.state, c.items, &list("items"), COSTUME).unwrap();
    assert_eq!(offered.costume.map(|w| w.left), Some(253));
    c.clone(&c.skin(None, Some("2"))).unwrap();
    assert_eq!(c.models()[5], "2");
    assert_eq!(c.records()[1].0, 2);
}

#[test]
fn a_row_number_another_record_names_already_is_passed_over() {
    // Costume 1 names lower row 3, which no list has yet: the copy's lower row must not become it.
    let c = Closet::of(&[(1, [0, 0, 3, 0, 0, 0]), (3, [0, 0, 2, 0, 0, 1])]);
    c.clone(&c.skin(None, Some("2"))).unwrap();
    assert_eq!(c.records()[2], (2, [0, 0, 4, 0, 0, 4]));
    // Row 3 is an empty row in both lower lists, so costume 1 draws nothing new there.
    let (_, _, rows) = c.listed(HUMF_LOWER);
    assert_eq!((rows.len(), rows[3]), (5, (-1, -1)));
    assert_eq!(c.listed(ELMR_LOWER).2[3], (-1, -1));
}

#[test]
fn a_list_that_waits_as_a_new_file_asks_for_the_client_to_be_saved_first() {
    let c = Closet::new();
    // A Human woman wears the costume too, and the small client has no list of hers: one is put into the change
    // list.
    let body = studio_formats::tables::looks::Body {
        race: 0,
        job: 0,
        sex: 1,
    };
    let path = body_list(body, "lower").unwrap();
    assert!(!LISTS.contains(&path.as_str()));
    c.replace(&path, mlt_rows(&["lo.3DC"], &[], &[(0, NONE)]));
    let why = offer(&c.o.state, c.items, &list("items"), COSTUME)
        .unwrap_err()
        .message;
    assert!(why.contains("save the client first"), "{why}");
    let why = c.clone(&c.skin(None, Some("2"))).unwrap_err().message;
    assert!(why.contains("save the client first"), "{why}");
}

#[test]
fn an_episode_8_costume_table_gets_the_record_in_its_own_form() {
    let c = Closet::ep8();
    let before = c.all();
    let offered = offer(&c.o.state, c.items, &list("items"), COSTUME).unwrap();
    assert_eq!(
        offered.costume.map(|w| w.table),
        Some(EP8_COSTUMES.to_owned())
    );
    c.clone(&c.skin(Some("2"), Some("2"))).unwrap();
    // Read back from the file the change list has for it now, as the game's own table of whole numbers.
    assert_eq!(
        c.records(),
        [
            (1, [1, 0, 1, 0, 0, 0]),
            (3, [0, 0, 2, 0, 0, 1]),
            (2, [0, 0, 3, 0, 0, 4]),
        ]
    );
    let (added, replaced) = c.changes();
    assert_eq!((added.len(), replaced.len()), (7, 5), "{replaced:?}");
    assert!(ends(&replaced, EP8_COSTUMES), "{replaced:?}");
    undo(&c.o.state, c.items).unwrap();
    assert!(c.all() == before);
}

#[test]
fn a_second_copy_that_fails_at_its_files_leaves_the_first_whole() {
    let c = Closet::new();
    c.clone(&c.skin(Some("2"), Some("2"))).unwrap();
    let first = c.all();
    // The lists are in the change list already: the failed copy's files took their place and must give it back.
    super::tests::FAIL_READ.with(|f| f.set(true));
    let refused = c.clone(&c.skin(Some("3"), Some("3")));
    super::tests::FAIL_READ.with(|f| f.set(false));
    assert!(refused.is_err());
    assert!(c.all() == first);
    // Redo and Undo of both copies, in turn, end where they began.
    c.clone(&c.skin(Some("3"), Some("3"))).unwrap();
    let second = c.all();
    undo(&c.o.state, c.items).unwrap();
    assert!(c.all() == first);
    redo(&c.o.state, c.items).unwrap();
    assert!(c.all() == second);
    undo(&c.o.state, c.items).unwrap();
    undo(&c.o.state, c.items).unwrap();
    assert_eq!(c.changes(), (Vec::new(), Vec::new()));
    assert_eq!(c.models(), ["1", "7", "0", "3"]);
}

#[test]
fn a_row_number_past_255_is_given_as_a_costumes_record_counts_further() {
    // The Human's helmet list is 300 rows long: the head's new row is 300, which an armour's model could not name.
    let c = Closet::new();
    let rows: Vec<(u32, u32)> = (0..300)
        .map(|n| if n == 1 { (0, 0) } else { (NONE, NONE) })
        .collect();
    c.replace(HUMF_HELMET, mlt_rows(&["hat.3DC"], &["hat.dds"], &rows));
    c.clone(&c.skin(None, Some("2"))).unwrap();
    assert_eq!(c.records()[2], (2, [0, 0, 3, 0, 0, 300]));
    assert_eq!(c.listed(ELMR_HELMET).2.len(), 301);
    assert_eq!(c.listed(HUMF_HELMET).2[300], (1, 0));
}

#[test]
fn files_an_undo_left_in_the_list_are_found_there_by_redo_though_a_later_copy_wrote_them_again() {
    let c = Closet::new();
    let saved = || {
        with_doc(&c.o.state, c.items, |doc| {
            doc.session.mark_saved();
            Ok(())
        })
        .unwrap();
    };
    c.clone(&c.skin(Some("2"), Some("2"))).unwrap();
    c.clone(&c.skin(Some("3"), Some("3"))).unwrap();
    let (both, files) = (c.all(), c.changes());
    // The item table is saved with both copies: its saved file names both costumes, so their files stay.
    saved();
    for _ in 0..2 {
        let said = undo(&c.o.state, c.items).unwrap();
        let note = said.files_note.unwrap_or_default();
        assert!(note.contains("stay in the client's change list"), "{note}");
    }
    assert_eq!(c.models(), ["1", "7", "0", "3"]);
    assert_eq!(c.changes(), files);
    // The first copy's tables are in the list as the second left them: its Redo steps the rows alone.
    redo(&c.o.state, c.items).unwrap();
    redo(&c.o.state, c.items).unwrap();
    assert!(c.all() == both);

    // One copy, its files left by Undo, and a list of it saved again from its tab before Redo.
    let c = Closet::new();
    c.clone(&c.skin(Some("2"), Some("2"))).unwrap();
    with_doc(&c.o.state, c.items, |doc| {
        doc.session.mark_saved();
        Ok(())
    })
    .unwrap();
    undo(&c.o.state, c.items).unwrap();
    let rows = [(0, NONE), (0, 0), (1, 0), (1, 0), (0, NONE)];
    c.replace(
        HUMF_LOWER,
        mlt_rows(&["lo.3DC", "lo_c.3DC"], &["lo.dds"], &rows),
    );
    redo(&c.o.state, c.items).unwrap();
    assert_eq!(c.models().len(), 5);
    assert_eq!(c.listed(HUMF_LOWER).2.len(), 5);
}

#[test]
fn files_taken_out_in_the_change_list_are_not_put_back_in_part() {
    // Both copies' files are undone in the change list itself, as one change.
    let c = Closet::new();
    let untouched = c.all();
    c.clone(&c.skin(Some("2"), Some("2"))).unwrap();
    c.clone(&c.skin(Some("3"), Some("3"))).unwrap();
    let both = c.all();
    let first = kept(&c.o.state, c.o.id).changes[0].id;
    changes::undo(&c.o.state, c.o.id, first).unwrap();
    assert_eq!(c.changes(), (Vec::new(), Vec::new()));
    // Undo of the second copy takes its row back and puts none of the first copy's tables in again: those would
    // name files that are gone.
    undo(&c.o.state, c.items).unwrap();
    assert_eq!(c.changes(), (Vec::new(), Vec::new()));
    undo(&c.o.state, c.items).unwrap();
    assert!(c.all() == untouched);
    // Redo makes each copy whole again, in turn.
    redo(&c.o.state, c.items).unwrap();
    let (added, replaced) = c.changes();
    assert_eq!((added.len(), replaced.len()), (7, 5));
    redo(&c.o.state, c.items).unwrap();
    assert!(c.all() == both);

    // The second copy undone, then the first one's files taken out in the list: the second cannot be put back on
    // top of them.
    undo(&c.o.state, c.items).unwrap();
    let first = kept(&c.o.state, c.o.id).changes[0].id;
    changes::undo(&c.o.state, c.o.id, first).unwrap();
    let gone = c.all();
    let refused = redo(&c.o.state, c.items).unwrap_err().message;
    assert!(refused.contains("make the copy again"), "{refused}");
    assert!(c.all() == gone);
}

#[test]
fn files_left_by_undo_and_then_taken_out_of_the_list_are_put_back_by_redo() {
    let c = Closet::new();
    c.clone(&c.skin(Some("2"), Some("2"))).unwrap();
    let made = c.all();
    with_doc(&c.o.state, c.items, |doc| {
        doc.session.mark_saved();
        Ok(())
    })
    .unwrap();
    let said = undo(&c.o.state, c.items).unwrap();
    assert!(
        said.files_note
            .is_some_and(|n| n.contains("stay in the client's change list"))
    );
    // As that note says they can be, the files are undone in the change list.
    let first = kept(&c.o.state, c.o.id).changes[0].id;
    changes::undo(&c.o.state, c.o.id, first).unwrap();
    assert_eq!(c.changes(), (Vec::new(), Vec::new()));
    // Redo does not bring the row back alone, naming a costume that is gone: the record, the rows and the files
    // come with it.
    redo(&c.o.state, c.items).unwrap();
    assert!(c.all() == made);
}

#[test]
fn a_change_the_copy_was_only_grouped_with_is_not_put_back_once_it_is_gone() {
    let c = Closet::new();
    // Two changes of the user's own, each a list of the costume with a new file beside it.
    let lower = mlt_rows(
        &["lo.3DC", "lo_c.3DC", "spare.3DC"],
        &["lo.dds"],
        &[(0, NONE), (0, 0), (1, 0)],
    );
    let helmet = mlt_rows(
        &["elhat.3DC", "spare.3DC"],
        &["hat.dds"],
        &[(0, 0), (0, 0), (0, 0), (0, 0)],
    );
    c.stage(vec![
        (HUMF_LOWER, lower),
        (r"Character\Human\DDS\mine.dds", b"DDS1".to_vec()),
    ]);
    c.stage(vec![
        (ELMR_HELMET, helmet),
        (r"Character\Elf\DDS\mine.dds", b"DDS2".to_vec()),
    ]);
    // The copy writes both lists again, so the two changes and its own become one in the change list.
    c.clone(&c.skin(None, Some("2"))).unwrap();
    assert_eq!(c.changes().0.len(), 2 + 4);
    // All of it is undone there, the user's new files too.
    let first = kept(&c.o.state, c.o.id).changes[0].id;
    changes::undo(&c.o.state, c.o.id, first).unwrap();
    assert_eq!(c.changes(), (Vec::new(), Vec::new()));
    // Undo of the copy takes its row back, and puts nothing into the list that has no bytes any more.
    undo(&c.o.state, c.items).unwrap();
    assert_eq!(c.changes(), (Vec::new(), Vec::new()));
    assert_eq!(c.models(), ["1", "7", "0", "3"]);
}
