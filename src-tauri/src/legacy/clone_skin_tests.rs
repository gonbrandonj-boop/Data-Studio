//! A cloned item's own look: an entry of its own in the model list, copies of the original's files in the client's
//! change list and the copy's model, made as one action that one Undo takes back; refused, nothing changes.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use studio_formats::file_name::decode_ansi;
use studio_formats::tables::models::{int, tables};
use studio_formats::tables::session::FieldEdit;

use super::super::changes::{self, Change};
use super::super::changes_tests::{copies, kept, seen};
use super::lists::names_of;
use super::*;
use crate::commands::clone::{Cloned, Copy, clone};
use crate::commands::legacy_stage::target;
use crate::commands::legacy_stage::tests::{Opened, list};
use crate::commands::tables::{redo, seen_of, undo};

thread_local! {
    /// Makes the read of the change list after the new files went in fail, for this test's thread.
    pub(in crate::legacy) static FAIL_READ: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

const ITEMS: &str = r"Item\Item.SData";
const LIST: &str = r"Item\01.ITM";

/// The small client, with its item table and the swords' model list open.
struct Shop {
    o: Opened,
    items: u64,
    itm: u64,
}

impl Shop {
    fn new() -> Self {
        let o = Opened::new();
        let (items, itm) = (o.table(ITEMS), o.table(LIST));
        Self { o, items, itm }
    }

    fn skin(&self, texture: Option<&str>, mesh: Option<&str>) -> Skin {
        Skin {
            tables: vec![self.itm],
            seen: seen(&self.o.state, self.o.id),
            texture: texture.map(str::to_owned),
            mesh: mesh.map(str::to_owned),
            expect: None,
        }
    }

    /// A copy of row `copy` of the items, with `edits` typed and the look `skin`.
    fn clone(&self, copy: usize, edits: &[FieldEdit], skin: &Skin) -> CommandResult<Cloned> {
        let items = list("items");
        let of = Copy {
            table_id: self.items,
            list: &items,
            like: Some(1 << 8),
            key: None,
            copy,
            name: "Blue Sword",
            edits,
            over: None,
        };
        let seen = with_doc(&self.o.state, self.items, |doc| Ok(seen_of(doc, None))).unwrap();
        clone(&self.o.state, &of, &seen, &[], Some(skin))
    }

    /// The model list as it is: its mesh names, its texture names and each entry's mesh and texture.
    fn listed(&self) -> (Vec<String>, Vec<String>, Vec<(i64, i64)>) {
        with_doc(&self.o.state, self.itm, |doc| {
            let d = &doc.session.doc;
            let entries = tables(&d.schema, &d.root, "entries").unwrap();
            let pair = |e| {
                (
                    int(&d.schema, e, "mesh").unwrap(),
                    int(&d.schema, e, "texture").unwrap(),
                )
            };
            Ok((
                names_of(d, "meshes")?,
                names_of(d, "textures")?,
                entries.iter().map(pair).collect(),
            ))
        })
        .unwrap()
    }

    /// The models of the items, in order: the two swords, a copy after them, then the armour.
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

    /// The files the change list adds: each one's path and the bytes of its copy.
    fn added(&self) -> Vec<(String, Vec<u8>)> {
        let archive = self.o.state.archive(self.o.id).unwrap();
        let work = changes::work_of(&self.o.state, &archive).unwrap();
        let adds = kept(&self.o.state, self.o.id).changes;
        (adds.iter())
            .filter_map(|s| match &s.change {
                Change::Add { path, copy } => Some((
                    decode_ansi(path),
                    std::fs::read(work.join("changes").join(&copy.file)).unwrap(),
                )),
                _ => None,
            })
            .collect()
    }

    fn revisions(&self) -> [u64; 2] {
        [self.items, self.itm]
            .map(|t| with_doc(&self.o.state, t, |doc| Ok(doc.session.revision())).unwrap())
    }
}

fn ends(path: &str, with: &str) -> bool {
    path.to_ascii_lowercase()
        .ends_with(&with.to_ascii_lowercase())
}

#[test]
fn the_form_is_offered_the_rows_list_and_names_not_taken() {
    let s = Shop::new();
    let offer = offer(&s.o.state, s.items, &list("items"), 0).unwrap();
    assert_eq!((offer.lists[0].list.as_str(), offer.record), (LIST, 1));
    assert_eq!((offer.lists.len(), offer.naming), (1, "name"));
    assert_eq!(
        (offer.mesh.as_str(), offer.texture.as_deref()),
        ("sword.3DO", Some("sword.dds"))
    );
    assert_eq!(
        (offer.mesh_new.as_str(), offer.texture_new.as_deref()),
        ("sword_2.3DO", Some("sword_2.dds"))
    );
    // A model the list has no entry for.
    let none = offer_err(&s, 1);
    assert!(none.contains("no mesh for model 7"), "{none}");
}

fn offer_err(s: &Shop, row: usize) -> String {
    offer(&s.o.state, s.items, &list("items"), row)
        .unwrap_err()
        .message
}

#[test]
fn a_copy_with_its_own_texture_is_one_action_over_the_tables_and_the_files() {
    let s = Shop::new();
    let made = s.clone(0, &[], &s.skin(Some("sword_2.dds"), None)).unwrap();

    // The list got a name and an entry that keeps the original's mesh; the copy names the entry.
    let (meshes, textures, entries) = s.listed();
    assert_eq!(meshes, ["other.3DO", "sword.3DO"]);
    assert_eq!(textures, ["sword.dds", "sword_2.dds"]);
    assert_eq!(entries, [(0, -1), (1, 0), (1, 1)]);
    assert_eq!(s.models(), ["1", "7", "2", "0"]);
    assert_eq!(made.value, 2);
    // The file is in the change list, a copy of the original's bytes.
    let added = s.added();
    assert_eq!(added.len(), 1);
    assert!(ends(&added[0].0, r"Item\DDS\sword_2.dds"), "{}", added[0].0);
    assert_eq!(added[0].1, b"DDS ");
    assert!(made.changes.is_some());
    // Both tables are parts of the one action, which also changed the client's files.
    let group = made
        .state
        .undo_group
        .expect("the copy is a part of an action");
    assert_eq!(group.name, "Clone as Blue Sword");
    assert_eq!(
        (group.tables.len(), group.archives.clone()),
        (2, vec![s.o.id])
    );
    assert_eq!(made.linked.len(), 1);
    assert_eq!(made.linked[0].table_id, s.itm);
    // The copy is drawn by its mesh, white, and told why: its texture waits for the client's save.
    let drawn = target(&s.o.state, s.items, &list("items"), 2, &[], None).unwrap();
    assert!(
        (drawn.notes.iter()).any(|n| n.contains("sword_2.dds is a new file in the change list")),
        "{:?}",
        drawn.notes
    );

    // One Undo, from either table, takes the row, the entry and the file back.
    undo(&s.o.state, s.itm).unwrap();
    assert_eq!(s.models(), ["1", "7", "0"]);
    assert_eq!(s.listed().1, ["sword.dds"]);
    assert_eq!(s.listed().2.len(), 2);
    assert!(s.added().is_empty());
    assert!(
        copies(&s.o.state, s.o.id).is_empty(),
        "the copy is gone too"
    );
    // Redo puts all of it back, the file's bytes too.
    redo(&s.o.state, s.items).unwrap();
    assert_eq!(s.models(), ["1", "7", "2", "0"]);
    assert_eq!(s.listed().1, ["sword.dds", "sword_2.dds"]);
    assert_eq!(s.added(), added);
}

#[test]
fn a_copy_with_its_own_mesh_and_texture_adds_both_files_as_one_change() {
    let s = Shop::new();
    s.clone(0, &[], &s.skin(Some("blue.DDS"), Some("blue.3do")))
        .unwrap();
    let (meshes, textures, entries) = s.listed();
    assert_eq!(meshes, ["other.3DO", "sword.3DO", "blue.3do"]);
    assert_eq!(textures, ["sword.dds", "blue.DDS"]);
    assert_eq!(entries[2], (2, 1));
    let added = s.added();
    assert_eq!(added.len(), 2);
    assert!(added.iter().any(|(p, _)| ends(p, r"Item\3DO\blue.3do")));
    assert!(
        added
            .iter()
            .any(|(p, b)| ends(p, r"Item\DDS\blue.DDS") && b == b"DDS ")
    );
    // One change of the list: its Undo there takes both files.
    let list = kept(&s.o.state, s.o.id).changes;
    let first = list[0].id;
    assert!(list.iter().all(|c| c.with == Some(first)), "{list:?}");

    // A copy of the copy, before the client is saved: its files are copies of files that are new themselves.
    let again = s.skin(Some("red.dds"), Some("red.3do"));
    s.clone(2, &[], &again).unwrap();
    assert_eq!(s.added().len(), 4);
    assert_eq!(s.listed().2[3], (3, 2));
    assert_eq!(s.models(), ["1", "7", "2", "3", "0"]);
}

#[test]
fn a_refused_look_changes_no_table_and_no_file() {
    let s = Shop::new();
    let before = s.revisions();
    let refused = |texture: Option<&str>, mesh: Option<&str>| {
        let why = s.clone(0, &[], &s.skin(texture, mesh)).unwrap_err().message;
        assert_eq!(s.revisions(), before, "{why}");
        assert!(s.added().is_empty(), "{why}");
        assert!(copies(&s.o.state, s.o.id).is_empty(), "{why}");
        why
    };
    assert!(refused(None, None).contains("Choose which file"));
    assert!(refused(Some("SWORD.DDS"), None).contains("names SWORD.DDS already"));
    assert!(refused(Some("sword_2.tga"), None).contains("must end in .dds"));
    assert!(refused(Some("  "), None).contains("Type a name"));
    assert!(refused(Some("schwert\u{e4}.dds"), None).contains("plain letters"));
    assert!(refused(Some(r"x\y.dds"), None).contains("without a folder"));
    assert!(refused(None, Some("other.3DO")).contains("names other.3DO already"));
    // The form showed another entry than the list would get now.
    let mut stale = s.skin(Some("sword_2.dds"), None);
    stale.expect = Some(5);
    assert!(
        s.clone(0, &[], &stale)
            .unwrap_err()
            .message
            .contains("changed meanwhile")
    );
    assert_eq!(s.revisions(), before);
    // The client's index is not the one the form read.
    let mut other = s.skin(Some("sword_2.dds"), None);
    other.seen = "00".repeat(32);
    assert!(s.clone(0, &[], &other).is_err());
    // A row that names no entry of the list.
    let none = s
        .clone(1, &[], &s.skin(Some("sword_2.dds"), None))
        .unwrap_err();
    assert!(
        none.message.contains("no mesh for model 7"),
        "{}",
        none.message
    );
    assert_eq!(s.revisions(), before);
    assert!(s.added().is_empty());
}

#[test]
fn a_copy_the_item_table_refuses_takes_the_list_back_as_it_was() {
    let s = Shop::new();
    let before = s.revisions();
    // A value the item table does not take: the list has its part by then.
    let level = [FieldEdit {
        path: list("required_level"),
        text: "a lot".to_owned(),
    }];
    let refused = s.clone(0, &level, &s.skin(Some("sword_2.dds"), None));
    assert!(refused.is_err());
    // The list's table is exactly as it was: what the form read of it is still good.
    assert_eq!(s.revisions()[1], before[1]);
    assert_eq!(s.listed().1, ["sword.dds"]);
    assert_eq!(s.models(), ["1", "7", "0"]);
    assert!(s.added().is_empty());
    with_doc(&s.o.state, s.itm, |doc| {
        assert!(!doc.session.can_undo());
        Ok(())
    })
    .unwrap();
}

#[test]
fn a_look_is_looked_at_and_nothing_is_changed() {
    let s = Shop::new();
    let items = list("items");
    let skin = s.skin(Some("sword_2.dds"), Some("sword_2.3DO"));
    let held = super::super::clone_own::hold(&s.o.state, s.items, &skin.seen).unwrap();
    let plan = ready(&s.o.state, &held, (s.items, &items, 0), &skin, false)
        .unwrap()
        .plan;
    // The list is held for the look only.
    drop(held);
    assert_eq!((&plan.lists[..], plan.entry), (&[LIST.to_owned()][..], 2));
    assert_eq!(plan.lines.len(), 3);
    assert!(
        plan.lines[0].contains("01.ITM gets model 2"),
        "{}",
        plan.lines[0]
    );
    assert!(plan.lines[1].contains(r"Item\3DO\sword.3DO is copied as Item\3DO\sword_2.3DO"));
    // Nothing was changed, and the list is free again: the copy itself can be made.
    assert!(s.added().is_empty());
    assert!(!with_doc(&s.o.state, s.itm, |doc| Ok(doc.session.can_undo())).unwrap());
    s.clone(0, &[], &skin).unwrap();
    assert_eq!(s.added().len(), 2);
}

#[test]
fn a_model_typed_for_a_copy_with_its_own_look_is_refused_in_plain_words() {
    let s = Shop::new();
    let before = s.revisions();
    let model = [FieldEdit {
        path: list("model"),
        text: "0".to_owned(),
    }];
    let refused = s
        .clone(0, &model, &s.skin(Some("sword_2.dds"), None))
        .unwrap_err();
    assert!(
        refused.message.contains("take Model out"),
        "{}",
        refused.message
    );
    assert_eq!(s.revisions(), before);
    assert!(s.added().is_empty());
}

#[test]
fn files_that_cannot_be_tied_to_the_action_leave_the_list_and_every_table_goes_back() {
    let s = Shop::new();
    let before = s.revisions();
    FAIL_READ.with(|f| f.set(true));
    let refused = s.clone(0, &[], &s.skin(Some("blue.dds"), Some("blue.3do")));
    FAIL_READ.with(|f| f.set(false));
    assert!(refused.is_err());
    // The tables are exactly as they were, the item table too; the list and its folder of copies are empty again.
    assert_eq!(s.revisions(), before);
    assert_eq!(s.models(), ["1", "7", "0"]);
    assert_eq!(s.listed().2.len(), 2);
    assert!(s.added().is_empty());
    assert!(copies(&s.o.state, s.o.id).is_empty());
    for table in [s.items, s.itm] {
        assert!(!with_doc(&s.o.state, table, |doc| Ok(doc.session.can_undo())).unwrap());
    }
    // And the same copy can be made right after.
    s.clone(0, &[], &s.skin(Some("blue.dds"), Some("blue.3do")))
        .unwrap();
    assert_eq!(s.added().len(), 2);
}

#[test]
fn both_files_come_back_with_their_own_bytes_on_redo_and_the_entry_shown_is_the_one_made() {
    let s = Shop::new();
    // The form sends the entry its preview showed.
    let mut skin = s.skin(Some("blue.dds"), Some("blue.3do"));
    skin.expect = Some(2);
    s.clone(0, &[], &skin).unwrap();
    let mut made = s.added();
    made.sort();
    let mesh = &made.iter().find(|(p, _)| ends(p, "blue.3do")).unwrap().1;
    assert!(mesh.len() > 4 && mesh != b"DDS ", "the mesh's own bytes");
    undo(&s.o.state, s.items).unwrap();
    assert!(s.added().is_empty());
    redo(&s.o.state, s.itm).unwrap();
    let mut again = s.added();
    again.sort();
    assert_eq!(again, made);
}

#[test]
fn undo_leaves_the_files_in_the_list_when_a_table_was_saved_with_them() {
    let s = Shop::new();
    s.clone(0, &[], &s.skin(Some("blue.dds"), None)).unwrap();
    let added = s.added();
    // The list's table is saved with its new model: its saved file names blue.dds.
    with_doc(&s.o.state, s.itm, |doc| {
        doc.session.mark_saved();
        Ok(())
    })
    .unwrap();
    let said = undo(&s.o.state, s.items).unwrap();
    assert!(
        said.files_note
            .is_some_and(|n| n.contains("stay in the client's change list"))
    );
    // The tables are back, the list's now unsaved; the file stays, so the saved list names a file that is there.
    assert_eq!(s.models(), ["1", "7", "0"]);
    assert_eq!(s.listed().1, ["sword.dds"]);
    assert!(with_doc(&s.o.state, s.itm, |doc| Ok(doc.session.dirty())).unwrap());
    assert_eq!(s.added(), added);
    // Redo finds the file there and adds none twice.
    let said = redo(&s.o.state, s.items).unwrap();
    assert_eq!(said.files_note, None);
    assert_eq!(s.models(), ["1", "7", "2", "0"]);
    assert_eq!(s.added(), added);
}

#[test]
fn a_file_taken_out_of_the_list_by_hand_does_not_block_undo() {
    let s = Shop::new();
    s.clone(0, &[], &s.skin(Some("blue.dds"), Some("blue.3do")))
        .unwrap();
    // The user undoes the new files in the change list itself: both go, as one change.
    let first = kept(&s.o.state, s.o.id).changes[0].id;
    changes::undo(&s.o.state, s.o.id, first).unwrap();
    assert!(s.added().is_empty());
    // Undo in a table still takes the tables' steps back, and Redo puts the files in again.
    undo(&s.o.state, s.items).unwrap();
    assert_eq!(s.models(), ["1", "7", "0"]);
    assert_eq!(s.listed().2.len(), 2);
    redo(&s.o.state, s.items).unwrap();
    assert_eq!(s.added().len(), 2);
    assert_eq!(s.models(), ["1", "7", "2", "0"]);
}

#[test]
fn a_copy_written_over_a_row_gets_its_own_look_too() {
    let s = Shop::new();
    let items = list("items");
    let skin = s.skin(Some("blue.dds"), None);
    // Over the second sword (1:2), which keeps its number.
    let of = Copy {
        table_id: s.items,
        list: &items,
        like: None,
        key: None,
        copy: 0,
        name: "Blue Sword",
        edits: &[],
        over: Some(crate::commands::clone::Over {
            row: 1,
            key: (1 << 8) | 2,
        }),
    };
    let seen = with_doc(&s.o.state, s.items, |doc| Ok(seen_of(doc, None))).unwrap();
    let made = clone(&s.o.state, &of, &seen, &[], Some(&skin)).unwrap();
    assert_eq!(made.value, 1);
    assert_eq!(s.models(), ["1", "2", "0"]);
    assert_eq!(s.added().len(), 1);
    undo(&s.o.state, s.items).unwrap();
    assert_eq!(s.models(), ["1", "7", "0"]);
    assert!(s.added().is_empty());
}

#[test]
fn undo_leaves_the_files_when_the_list_was_saved_with_a_later_edit_that_is_undone_first() {
    let s = Shop::new();
    s.clone(0, &[], &s.skin(Some("blue.dds"), None)).unwrap();
    let added = s.added();
    // A later edit of the list, saved with the new model, then undone: the list is unsaved, and its saved file
    // still names blue.dds.
    with_doc(&s.o.state, s.itm, |doc| {
        let edit = FieldEdit {
            path: vec![Step::Field("bytes".to_owned())],
            text: "other.dds".to_owned(),
        };
        doc.session
            .edit_rows(&[RowsEdit::Add {
                list: vec![Step::Field("textures".to_owned())],
                duplicate: None,
                edits: vec![edit],
            }])
            .map_err(|e| refuse(e.to_string()))?;
        doc.session.mark_saved();
        Ok(())
    })
    .unwrap();
    undo(&s.o.state, s.itm).unwrap();
    assert!(with_doc(&s.o.state, s.itm, |doc| Ok(doc.session.dirty())).unwrap());
    undo(&s.o.state, s.itm).unwrap();
    assert_eq!(s.models(), ["1", "7", "0"]);
    assert_eq!(s.added(), added);
    // A second Undo and Redo of the copy leave the one file as it is.
    redo(&s.o.state, s.items).unwrap();
    undo(&s.o.state, s.items).unwrap();
    assert_eq!(s.added(), added);
}

#[test]
fn a_file_that_came_back_by_redo_has_its_own_bytes_after_it_was_taken_out_by_hand() {
    let s = Shop::new();
    s.clone(0, &[], &s.skin(Some("blue.dds"), Some("blue.3do")))
        .unwrap();
    let mut made = s.added();
    made.sort();
    let first = kept(&s.o.state, s.o.id).changes[0].id;
    changes::undo(&s.o.state, s.o.id, first).unwrap();
    undo(&s.o.state, s.items).unwrap();
    redo(&s.o.state, s.items).unwrap();
    let mut again = s.added();
    again.sort();
    assert_eq!(again, made);
}
