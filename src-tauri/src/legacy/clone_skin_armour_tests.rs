//! A cloned armour piece's own look: one model of its own in the part's list of every body that wears it, the same
//! number in each, copies of each body's files in the client's change list, and the copy's model, as one action.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use studio_formats::file_name::decode_ansi;
use studio_formats::tables::models::{int, tables};

use super::super::changes::{self, Change};
use super::super::changes_tests::{kept, seen};
use super::super::clone_own::hold;
use super::super::glb_replace::{self, Made};
use super::lists::names_of;
use super::*;
use crate::commands::clone::{Cloned, Copy, clone};
use crate::commands::legacy_stage::tests::{Opened, list};
use crate::commands::tables::{redo, seen_of, undo};

const ITEMS: &str = r"Item\Item.SData";
const HUMF: &str = r"Character\Human\humf_upper.MLT";
const ELMR: &str = r"Character\Elf\elmr_upper.MLT";
/// The upper armour of the small client: model 0, worn by Human and Elf Fighters and Archers.
const ARMOUR: usize = 2;

/// The small client with its item table and the two upper lists it has open: a Human woman's (`up.3DC`, drawn white)
/// and an Elf's (`el.3DC`). The other two bodies that wear the armour have no list there.
struct Wardrobe {
    o: Opened,
    items: u64,
    humf: u64,
    elmr: u64,
}

impl Wardrobe {
    fn new() -> Self {
        let o = Opened::new();
        let (items, humf, elmr) = (o.table(ITEMS), o.table(HUMF), o.table(ELMR));
        Self {
            o,
            items,
            humf,
            elmr,
        }
    }

    fn skin(&self, texture: Option<&str>, mesh: Option<&str>) -> Skin {
        Skin {
            tables: vec![self.humf, self.elmr],
            seen: seen(&self.o.state, self.o.id),
            texture: texture.map(str::to_owned),
            mesh: mesh.map(str::to_owned),
            expect: None,
        }
    }

    /// A copy of the armour with the look `skin`.
    fn clone(&self, skin: &Skin) -> CommandResult<Cloned> {
        self.clone_with(&[], skin)
    }

    /// The same with `edits` typed for the copy.
    fn clone_with(&self, edits: &[FieldEdit], skin: &Skin) -> CommandResult<Cloned> {
        let items = list("items");
        let of = Copy {
            table_id: self.items,
            list: &items,
            like: Some(17 << 8),
            key: None,
            copy: ARMOUR,
            name: "Blue Plate",
            edits,
            over: None,
        };
        let seen = with_doc(&self.o.state, self.items, |doc| Ok(seen_of(doc, None))).unwrap();
        clone(&self.o.state, &of, &seen, &[], Some(skin))
    }

    /// A copy of the armour that shares the original's files, with `edits` typed for it.
    fn clone_plain(&self, edits: &[FieldEdit]) -> CommandResult<Cloned> {
        let items = list("items");
        let of = Copy {
            table_id: self.items,
            list: &items,
            like: Some(17 << 8),
            key: None,
            copy: ARMOUR,
            name: "Blue Plate",
            edits,
            over: None,
        };
        let seen = with_doc(&self.o.state, self.items, |doc| Ok(seen_of(doc, None))).unwrap();
        clone(&self.o.state, &of, &seen, &[], None)
    }

    /// A list as it is: its mesh names, its texture names and each row's mesh and texture.
    fn listed(&self, table: u64) -> (Vec<String>, Vec<String>, Vec<(i64, i64)>) {
        with_doc(&self.o.state, table, |doc| {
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

    /// Rows added to, or values set in, an open list, as its editor does.
    fn edit(&self, table: u64, parts: &[RowsEdit]) {
        with_doc(&self.o.state, table, |doc| {
            doc.session.edit_rows(parts).unwrap();
            Ok(())
        })
        .unwrap();
    }

    /// A new file of the client, waiting in its change list.
    fn stage(&self, path: &str, bytes: &[u8]) {
        let archive = self.o.state.archive(self.o.id).unwrap();
        let work = changes::work_of(&self.o.state, &archive).unwrap();
        let made = [Made {
            path: path.to_owned(),
            entry: None,
            bytes: bytes.to_vec(),
        }];
        glb_replace::stage(&work, &archive, self.o.id, &made).unwrap();
    }

    /// Everything a refused copy must leave as it was.
    fn all(&self) -> impl PartialEq + std::fmt::Debug {
        (
            self.models(),
            self.listed(self.humf),
            self.listed(self.elmr),
            self.added(),
        )
    }
}

fn ends(path: &str, with: &str) -> bool {
    path.to_ascii_lowercase()
        .ends_with(&with.to_ascii_lowercase())
}

fn set(row: usize, field: &str, text: &str) -> RowsEdit {
    RowsEdit::Set {
        row: vec![Step::Field("entries".to_owned()), Step::Index(row)],
        edits: vec![value(field, text)],
    }
}

#[test]
fn an_armour_is_offered_the_lists_of_the_bodies_that_wear_it_and_one_ending() {
    let w = Wardrobe::new();
    let offer = offer(&w.o.state, w.items, &list("items"), ARMOUR).unwrap();
    let lists: Vec<&str> = offer.lists.iter().map(|l| l.list.as_str()).collect();
    assert_eq!(lists, [HUMF, ELMR]);
    assert_eq!((offer.naming, offer.record), ("ending", 0));
    // A mesh per body, no texture; the ending is free for both.
    assert_eq!((offer.meshes, offer.textures), (2, 0));
    assert_eq!(
        (offer.mesh.as_str(), offer.texture.as_deref()),
        ("up.3DC", None)
    );
    assert_eq!(
        (offer.mesh_new.as_str(), offer.texture_new.as_deref()),
        ("2", None)
    );
    // The two bodies whose list the client lacks are told, not opened.
    assert_eq!(offer.notes.len(), 2, "{:?}", offer.notes);
    assert!(
        offer
            .notes
            .iter()
            .all(|n| n.contains("is not in this client"))
    );
    assert!(offer.notes.iter().any(|n| n.starts_with("huwf_upper.MLT")));
    // An ending a list's names already have is not the one offered.
    w.edit(
        w.elmr,
        &[add_to("meshes", None, vec![value("bytes", "el_2.3DC")])],
    );
    let offer = super::offer(&w.o.state, w.items, &list("items"), ARMOUR).unwrap();
    assert_eq!(offer.mesh_new, "3");
}

#[test]
fn a_copy_with_its_own_meshes_is_one_action_over_every_list_and_the_files() {
    let w = Wardrobe::new();
    let made = w.clone(&w.skin(None, Some("2"))).unwrap();

    // Each list got its own file's name and model 1, a copy of model 0 that names it; the copy names model 1.
    let (meshes, _, entries) = w.listed(w.humf);
    assert_eq!(meshes, ["up.3DC", "up2.3DC", "up_2.3DC"]);
    assert_eq!(entries, [(0, -1), (2, -1)]);
    let (meshes, _, entries) = w.listed(w.elmr);
    assert_eq!(meshes, ["el.3DC", "el_2.3DC"]);
    assert_eq!(entries, [(0, -1), (1, -1)]);
    assert_eq!(w.models(), ["1", "7", "0", "1"]);
    // A file per body, each beside the one it copies.
    let added = w.added();
    assert_eq!(added.len(), 2, "{added:?}");
    assert!(
        added
            .iter()
            .any(|(p, _)| ends(p, r"Character\Human\3DC\up_2.3DC"))
    );
    assert!(
        added
            .iter()
            .any(|(p, _)| ends(p, r"Character\Elf\3DC\el_2.3DC"))
    );
    // The three tables and the client's files are one action.
    let group = made
        .state
        .undo_group
        .expect("the copy is a part of an action");
    assert_eq!(
        (group.tables.len(), group.archives.clone()),
        (3, vec![w.o.id])
    );
    let linked: Vec<u64> = made.linked.iter().map(|l| l.table_id).collect();
    assert_eq!(linked, [w.humf, w.elmr]);

    // One Undo, from a list, takes the row, both models and both files back; Redo puts them back.
    undo(&w.o.state, w.elmr).unwrap();
    assert_eq!(w.models(), ["1", "7", "0"]);
    assert_eq!(w.listed(w.humf).2.len(), 1);
    assert_eq!(w.listed(w.elmr).0, ["el.3DC"]);
    assert!(w.added().is_empty());
    redo(&w.o.state, w.items).unwrap();
    assert_eq!(w.models(), ["1", "7", "0", "1"]);
    assert_eq!(w.listed(w.humf).2.len(), 2);
    assert_eq!(w.added(), added);
}

#[test]
fn a_shorter_list_is_filled_with_empty_rows_so_the_model_is_one_number_on_every_body() {
    let w = Wardrobe::new();
    // The Human list is longer by two models, and its model 0 has a texture, a file that waits in the change list.
    w.stage(r"Character\Human\DDS\plate.dds", b"DDS1");
    w.edit(
        w.humf,
        &[
            add_to("entries", Some(0), Vec::new()),
            add_to("entries", Some(0), Vec::new()),
            add_to("textures", None, vec![value("bytes", "plate.dds")]),
            set(0, "texture", "0"),
        ],
    );
    let skin = w.skin(Some("b"), Some("b"));
    // Looked at first: the model is the number after the longest list, and nothing is changed by looking.
    let before = w.all();
    let held = hold(&w.o.state, w.items, &skin.seen).unwrap();
    let plan = ready(
        &w.o.state,
        &held,
        (w.items, &list("items"), ARMOUR),
        &skin,
        false,
    )
    .unwrap()
    .plan;
    drop(held);
    assert_eq!(plan.entry, 3);
    assert!(
        plan.lines[0].starts_with("2 lists get model 3"),
        "{:?}",
        plan.lines
    );
    let said = |what: &str| plan.lines.iter().any(|l| l.contains(what));
    assert!(
        said("elmr_upper.MLT gets 2 empty rows first"),
        "{:?}",
        plan.lines
    );
    assert!(
        said("elmr_upper.MLT names no texture file for model 0"),
        "{:?}",
        plan.lines
    );
    assert!(
        said("huwf_upper.MLT is not in this client"),
        "{:?}",
        plan.lines
    );
    assert!(w.all() == before);

    w.clone(&skin).unwrap();
    let (meshes, textures, entries) = w.listed(w.humf);
    assert_eq!(meshes[2], "up_b.3DC");
    assert_eq!(textures, ["plate.dds", "plate_b.dds"]);
    assert_eq!(entries, [(0, 0), (0, -1), (0, -1), (2, 1)]);
    // The Elf's list: two rows that draw nothing, then model 3, white as its original is.
    let (meshes, textures, entries) = w.listed(w.elmr);
    assert_eq!(meshes, ["el.3DC", "el_b.3DC"]);
    assert!(textures.is_empty());
    assert_eq!(entries, [(0, -1), (-1, -1), (-1, -1), (1, -1)]);
    assert_eq!(w.models(), ["1", "7", "0", "3"]);
    // The texture's copy has the bytes of the file that waits.
    let added = w.added();
    assert_eq!(
        added.len(),
        4,
        "the staged texture, its copy and two meshes: {added:?}"
    );
    let copy = added
        .iter()
        .find(|(p, _)| ends(p, r"Character\Human\DDS\plate_b.dds"));
    assert_eq!(copy.unwrap().1, b"DDS1");

    // Undo takes the copy's rows and files, and leaves what was there before it.
    undo(&w.o.state, w.items).unwrap();
    assert!(w.all() == before);
}

#[test]
fn a_refused_armour_look_changes_no_table_and_no_file() {
    let w = Wardrobe::new();
    let before = w.all();
    let refused = |skin: &Skin| w.clone(skin).unwrap_err().message;
    assert!(refused(&w.skin(None, Some("  "))).contains("Type an ending"));
    assert!(refused(&w.skin(None, Some("a/b"))).contains("a/b"));
    // No list of this armour names a texture.
    let none = refused(&w.skin(Some("2"), None));
    assert!(
        none.contains("No list names a texture file for model 0"),
        "{none}"
    );
    // A list of a body that wears it is not open for the copy.
    let mut one = w.skin(None, Some("2"));
    one.tables = vec![w.humf];
    let closed = refused(&one);
    assert!(closed.contains("elmr_upper.MLT"), "{closed}");
    // The model the form showed is another now.
    let mut old = w.skin(None, Some("2"));
    old.expect = Some(7);
    assert!(refused(&old).contains("changed meanwhile"));
    // A value typed for the copy that decides who wears it: the lists are those of the original's bodies.
    for (field, title) in [("family", "Family"), ("special", "Use")] {
        let typed = [value(field, "1")];
        let other = (w.clone_with(&typed, &w.skin(None, Some("2")))).unwrap_err();
        assert!(
            other.message.contains(&format!("take {title} out")),
            "{}",
            other.message
        );
    }
    assert!(w.all() == before);
    // Without files of its own the same value is the copy's own business.
    let level = [value("family", "1")];
    assert!(Wardrobe::new().clone_plain(&level).is_ok());
}

#[test]
fn the_model_is_past_the_list_of_a_body_that_does_not_wear_the_armour_too() {
    let w = Wardrobe::new();
    // Only Humans wear it now (family 0), and the Elf's list, which gets nothing, is the longest of the part.
    w.edit(
        w.items,
        &[RowsEdit::Set {
            row: vec![Step::Field("items".to_owned()), Step::Index(ARMOUR)],
            edits: vec![value("family", "0")],
        }],
    );
    let rows: Vec<RowsEdit> = (0..4)
        .map(|_| add_to("entries", Some(0), Vec::new()))
        .collect();
    w.edit(w.elmr, &rows);
    let elf = w.listed(w.elmr);
    let mut skin = w.skin(None, Some("2"));
    skin.tables = vec![w.humf];
    let made = w.clone(&skin).unwrap();
    // Model 5 on every body: the Human list is filled up to it, the Elf's stays as it is.
    assert_eq!(w.models(), ["1", "7", "0", "5"]);
    assert_eq!(
        w.listed(w.humf).2,
        [(0, -1), (-1, -1), (-1, -1), (-1, -1), (-1, -1), (2, -1)]
    );
    assert!(w.listed(w.elmr) == elf);
    assert_eq!(made.linked.len(), 1);
    assert_eq!(w.added().len(), 1);
}

#[test]
fn a_list_changed_after_the_look_was_looked_at_refuses_the_copy() {
    let w = Wardrobe::new();
    let main = list("items");
    let skin = w.skin(None, Some("2"));
    let held = hold(&w.o.state, w.items, &skin.seen).unwrap();
    let looked = ready(&w.o.state, &held, (w.items, &main, ARMOUR), &skin, true).unwrap();
    assert!(
        looked
            .still(&w.o.state, &w.o.state.tables(), (w.items, &main, ARMOUR))
            .is_ok()
    );
    assert_eq!((looked.plan.files, looked.plan.lists.len()), (2, 2));
    // The Elf's list gets a row meanwhile: the model looked at is not the one the copy would get.
    w.edit(w.elmr, &[add_to("entries", Some(0), Vec::new())]);
    let now = looked.still(&w.o.state, &w.o.state.tables(), (w.items, &main, ARMOUR));
    assert!(now.unwrap_err().message.contains("changed meanwhile"));
}

#[test]
fn a_model_number_past_what_an_item_can_name_is_refused_and_every_list_goes_back() {
    // The last number an item can name is still given.
    let fits = Wardrobe::new();
    let rows: Vec<RowsEdit> = (0..254)
        .map(|_| add_to("entries", Some(0), Vec::new()))
        .collect();
    fits.edit(fits.humf, &rows);
    fits.clone(&fits.skin(None, Some("2"))).unwrap();
    assert_eq!(fits.models()[3], "255");
    assert_eq!(fits.listed(fits.elmr).2.len(), 256);
    let w = Wardrobe::new();
    // The Human list is as long as an item's model can count.
    let rows: Vec<RowsEdit> = (0..255)
        .map(|_| add_to("entries", Some(0), Vec::new()))
        .collect();
    w.edit(w.humf, &rows);
    assert_eq!(w.listed(w.humf).2.len(), 256);
    let before = w.all();
    let refused = w.clone(&w.skin(None, Some("2"))).unwrap_err();
    assert!(refused.message.contains("256"), "{}", refused.message);
    assert!(w.all() == before);
}

#[test]
fn files_that_cannot_be_tied_to_the_action_take_every_list_and_the_item_back() {
    let w = Wardrobe::new();
    let before = w.all();
    // The failure comes last: both lists and the item table have their rows by then.
    super::tests::FAIL_READ.with(|f| f.set(true));
    let refused = w.clone(&w.skin(None, Some("2")));
    super::tests::FAIL_READ.with(|f| f.set(false));
    assert!(refused.is_err());
    assert!(w.all() == before);
    assert_eq!(w.models(), ["1", "7", "0"]);
    assert!(w.added().is_empty());
    // And the same copy is made once the read works.
    assert!(w.clone(&w.skin(None, Some("2"))).is_ok());
}

#[test]
fn a_file_two_lists_name_is_copied_once_and_a_texture_takes_its_colour_mask() {
    let w = Wardrobe::new();
    w.stage(r"Character\Human\DDS\plate.dds", b"DDS1");
    w.stage(r"Character\Human\DDS\plate_M.dds", b"MASK");
    let archive = w.o.state.archive(w.o.id).unwrap();
    let work = changes::work_of(&w.o.state, &archive).unwrap();
    let before = changes::current(&archive, &work).unwrap();
    let client = Client {
        state: &w.o.state,
        archive: &archive,
        id: w.o.id,
        before: &before,
    };
    let old = r"Character\Human\DDS\plate.dds";
    // Where the game reads masks: the copy and its mask, once however many lists name the texture.
    let mut made = Gathered::default();
    for _ in 0..2 {
        let new = made
            .copy(&client, ("texture", true), (old, "plate_b.dds"), &[], true)
            .unwrap();
        assert_eq!(new, "plate_b.dds");
    }
    let files: Vec<(&str, &[u8])> = (made.files.iter())
        .map(|(to, _, bytes)| (to.as_str(), &bytes[..]))
        .collect();
    assert_eq!(
        files,
        [
            (r"Character\Human\DDS\plate_b.dds", &b"DDS1"[..]),
            (r"Character\Human\DDS\plate_b_M.dds", &b"MASK"[..]),
        ]
    );
    // Where it reads none, the file beside the texture is no part of the look.
    let mut plain = Gathered::default();
    plain
        .copy(
            &client,
            ("texture", false),
            (old, "plate_c.dds"),
            &[],
            false,
        )
        .unwrap();
    assert_eq!(plain.files.len(), 1);
    // A texture with no mask is not copied to where a mask of another file waits for it.
    w.stage(r"Character\Human\DDS\bare.dds", b"DDS2");
    w.stage(r"Character\Human\DDS\bare_d_M.dds", b"MASK");
    let before = changes::current(&archive, &work).unwrap();
    let client = Client {
        before: &before,
        ..client
    };
    let bare = r"Character\Human\DDS\bare.dds";
    let stray =
        Gathered::default().copy(&client, ("texture", true), (bare, "bare_d.dds"), &[], false);
    assert!(
        stray
            .unwrap_err()
            .message
            .contains("colour mask of bare_d.dds")
    );
    assert!(
        Gathered::default()
            .copy(
                &client,
                ("texture", false),
                (bare, "bare_d.dds"),
                &[],
                false
            )
            .is_ok()
    );
    // An ending that makes the copy the original's own colour mask.
    let mask =
        Gathered::default().copy(&client, ("texture", true), (old, "plate_M.dds"), &[], false);
    assert!(
        mask.unwrap_err()
            .message
            .contains("colour mask of plate.dds")
    );
    // A name a list has already is refused before any file is looked at.
    let taken = ["PLATE_D.DDS".to_owned()];
    let twice = plain.copy(
        &client,
        ("texture", false),
        (old, "plate_d.dds"),
        &taken,
        false,
    );
    assert!(
        twice
            .unwrap_err()
            .message
            .contains("names plate_d.dds already")
    );
}
