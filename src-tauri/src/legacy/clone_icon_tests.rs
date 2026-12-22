//! A cloned item's own icon ([`super`]): a free icon of the sheet gets the original's picture and the copy names it,
//! as one action that one Undo takes back; a sheet changed again since is left as it is; refused, nothing changes.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use studio_formats::tables::session::FieldEdit;
use studio_formats::texture::import::{Image, Stored};
use studio_formats::texture::legacy_write::{Own as Kind, write_new};
use studio_formats::texture::region::{Rect, crop, read_level0};
use tauri::async_runtime::block_on;

use super::super::changes::{self, Change};
use super::super::changes_tests::{kept, seen};
use super::super::clone_skin::Skin;
use super::super::glb_replace::{self, Made};
use super::super::icon_sheet::{SheetCell, replace_icon};
use super::*;
use crate::commands::clone::{Cloned, Copy, Own, clone_with};
use crate::commands::legacy_stage::tests::{Opened, list};
use crate::commands::tables::{TableState, redo, seen_of, undo};

const ITEMS: &str = r"Item\Item.SData";
const SHEET: &str = r"interface\icon\01.dds";
const RED: [u8; 4] = [255, 0, 0, 255];
const BLUE: [u8; 4] = [0, 0, 255, 255];
/// A pixel of the sheet as the small client has it: every icon one colour, which is no picture.
const GREY: [u8; 4] = [0x80; 4];

/// The small client with its item table open: two swords, both of icon 6 of `01.dds`, a sheet of four icons across
/// and two down, each one pixel; and an armour whose sheet the client has not got.
struct Shop {
    o: Opened,
    items: u64,
    dir: tempfile::TempDir,
}

impl Shop {
    fn new() -> Self {
        let o = Opened::new();
        let items = o.table(ITEMS);
        Self {
            o,
            items,
            dir: tempfile::tempdir().unwrap(),
        }
    }

    /// The same with a sheet of icons two pixels a side, one colour each, which waits in the change list: an icon
    /// painted since holds a picture, and the others none.
    fn wide() -> Self {
        let s = Self::new();
        let archive = s.o.state.archive(s.o.id).unwrap();
        let work = changes::work_of(&s.o.state, &archive).unwrap();
        let entry = (0..archive.pack.entries().len())
            .find(|&i| archive.pack.display_name(i).eq_ignore_ascii_case(SHEET))
            .unwrap();
        let made = [Made {
            path: SHEET.to_owned(),
            entry: Some(entry),
            bytes: crate::commands::legacy_stage::tests::tga(8, 4),
        }];
        glb_replace::stage(&work, &archive, s.o.id, &made).unwrap();
        s
    }

    fn own(&self) -> OwnIcon {
        OwnIcon {
            seen: seen(&self.o.state, self.o.id),
            expect: None,
            blank: None,
        }
    }

    /// A copy of row `copy` of the items, with `edits` typed and what `own` asks.
    fn clone(&self, copy: usize, edits: &[FieldEdit], own: Own) -> CommandResult<Cloned> {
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
        clone_with(&self.o.state, &of, &seen, &[], own)
    }

    fn with_icon(&self, copy: usize) -> CommandResult<Cloned> {
        let icon = self.own();
        self.clone(
            copy,
            &[],
            Own {
                skin: None,
                icon: Some(&icon),
            },
        )
    }

    /// The icons of the items, in order.
    fn icons(&self) -> Vec<String> {
        with_doc(&self.o.state, self.items, |doc| {
            let view = (doc.session).view_sorted(&list("items"), 0, 100, "", &[], None)?;
            let icon = view.columns.iter().position(|c| c.key == "icon").unwrap();
            Ok(view
                .rows
                .iter()
                .map(|r| r.cells[icon].text.clone())
                .collect())
        })
        .unwrap()
    }

    /// Icon `value` of the sheet (its place: four across) painted one colour, as the icon picker does it.
    fn paint(&self, value: u32, colour: [u8; 4]) {
        // Two colours: a picture, not a fill.
        let picture = Image {
            width: 2,
            height: 2,
            stored: Stored::Rgba(vec![[colour, colour, colour, [0, 0, 0, 255]].concat()]),
            kind: "PNG".into(),
        };
        let file = self.dir.path().join(format!("{value}.png"));
        std::fs::write(&file, write_new(Kind::Png, &picture).unwrap().bytes).unwrap();
        let cell = SheetCell {
            file: "01.dds".into(),
            fallback: None,
            columns: 4,
            column: (value - 1) % 4,
            row: (value - 1) / 4,
        };
        let seen = seen(&self.o.state, self.o.id);
        block_on(replace_icon(
            &self.o.state,
            self.o.id,
            cell,
            &file,
            Some(&seen),
        ))
        .unwrap();
    }

    /// The changes of the sheet in the client's change list: each one's number, and the eight icons of its copy.
    fn sheets(&self) -> Vec<(u64, Vec<[u8; 4]>)> {
        let archive = self.o.state.archive(self.o.id).unwrap();
        let work = changes::work_of(&self.o.state, &archive).unwrap();
        let list = kept(&self.o.state, self.o.id);
        (list.changes.iter())
            .filter_map(|s| match &s.change {
                Change::Replace { path, copy, .. } => {
                    let name = studio_formats::file_name::decode_ansi(path);
                    assert!(
                        name.to_ascii_lowercase()
                            .ends_with(&SHEET.to_ascii_lowercase()),
                        "{name}"
                    );
                    let bytes = std::fs::read(work.join("changes").join(&copy.file)).unwrap();
                    Some((s.id, icons_of(&bytes)))
                }
                _ => None,
            })
            .collect()
    }

    fn state(&self) -> TableState {
        with_doc(&self.o.state, self.items, |doc| {
            Ok(crate::commands::tables::state_of(&doc.session))
        })
        .unwrap()
    }
}

/// The first pixel of each of the eight icons of a sheet of four across and two down.
fn icons_of(sheet: &[u8]) -> Vec<[u8; 4]> {
    let (w, h, rgba) = read_level0(sheet).unwrap();
    assert_eq!(w, h * 2);
    (0..8)
        .map(|i| {
            let at = Rect::icon((w, h), 4, (i % 4, i / 4)).unwrap();
            let icon = crop(&rgba, w, at).unwrap();
            [icon[0], icon[1], icon[2], icon[3]]
        })
        .collect()
}

fn value(field: &str, text: &str) -> FieldEdit {
    FieldEdit {
        path: vec![Step::Field(field.to_owned())],
        text: text.to_owned(),
    }
}

#[test]
fn the_first_icon_no_item_uses_is_offered_and_one_with_no_picture_first() {
    let s = Shop::new();
    let offer = offer(&s.o.state, s.items, &list("items"), 0).unwrap();
    // Both swords draw icon 6; the sheet holds eight, and the second sheet of the type is not in this client.
    assert_eq!((offer.current, offer.value, offer.free), (6, 1, 7));
    assert!(offer.blank);
    assert!(
        offer
            .sheet
            .to_ascii_lowercase()
            .ends_with(&SHEET.to_ascii_lowercase())
    );
    assert_eq!((offer.cell.column, offer.cell.row), (0, 0));
    assert_eq!((offer.from.column, offer.from.row), (1, 1));
    // The armour's sheet is not in the client: it has no picture to copy.
    let none = super::offer(&s.o.state, s.items, &list("items"), 2).unwrap_err();
    assert!(
        none.message
            .contains(r"interface\icon\17.dds is not in this client"),
        "{}",
        none.message
    );
    // An icon that holds a picture nobody draws is passed over while one with none is left.
    let s = Shop::wide();
    s.paint(1, RED);
    let next = super::offer(&s.o.state, s.items, &list("items"), 0).unwrap();
    assert_eq!((next.value, next.blank, next.free), (2, true, 7));
    // With a picture in every one that is free, the first is taken and said to hold one.
    for value in [2, 3, 4, 5, 7, 8] {
        s.paint(value, BLUE);
    }
    let full = super::offer(&s.o.state, s.items, &list("items"), 0).unwrap();
    assert_eq!((full.value, full.blank, full.free), (1, false, 7));
    let icon = s.own();
    let held = super::super::clone_own::hold(&s.o.state, s.items, &icon.seen).unwrap();
    let plan = ready(
        &s.o.state,
        &held,
        (s.items, &list("items"), 0),
        &icon,
        false,
    )
    .unwrap()
    .plan;
    drop(held);
    assert!(
        plan.lines.iter().any(|l| l.contains("is written over it")),
        "{:?}",
        plan.lines
    );
    // Looking changed nothing: the sheet's change is the last icon painted here.
    assert_eq!(s.sheets().len(), 1);
    assert!(!s.state().dirty);
}

#[test]
fn the_copy_names_an_icon_of_its_own_that_holds_the_originals_picture_and_undo_takes_it_back() {
    let s = Shop::wide();
    // The original's icon was given a picture before, which waits in the change list.
    s.paint(6, RED);
    let earlier = s.sheets();
    assert_eq!(earlier[0].1[5], RED);
    let made = s.with_icon(0).unwrap();
    assert_eq!(s.icons(), ["6", "6", "1", "6"]);
    assert_eq!(made.linked.len(), 0);
    // One change of the sheet: icon 1 holds the picture now, icon 6 still does, the others are as they were.
    let now = s.sheets();
    assert_eq!(now.len(), 1);
    assert_ne!(now[0].0, earlier[0].0);
    assert_eq!(now[0].1, [RED, GREY, GREY, GREY, GREY, RED, GREY, GREY]);
    assert!(made.changes.is_some());
    // Undo: the row goes, and the sheet is the earlier change again, with its own bytes.
    undo(&s.o.state, s.items).unwrap();
    assert_eq!(s.icons(), ["6", "6", "6"]);
    assert_eq!(s.sheets(), earlier);
    // Redo: both are back; and Undo once more.
    let again = redo(&s.o.state, s.items).unwrap();
    assert_eq!(again.files_note, None);
    assert_eq!(s.icons(), ["6", "6", "1", "6"]);
    assert_eq!(s.sheets(), now);
    undo(&s.o.state, s.items).unwrap();
    assert_eq!(s.sheets(), earlier);
    assert!(!s.state().dirty);
}

#[test]
fn a_sheet_with_no_change_before_has_none_after_undo() {
    let s = Shop::new();
    // The swords' icon is given a picture inside the copy's own step only: the list was empty before.
    s.with_icon(0).unwrap();
    assert_eq!(s.sheets().len(), 1);
    undo(&s.o.state, s.items).unwrap();
    assert!(s.sheets().is_empty());
    assert!(kept(&s.o.state, s.o.id).changes.is_empty());
    redo(&s.o.state, s.items).unwrap();
    assert_eq!(s.sheets().len(), 1);
}

#[test]
fn a_sheet_changed_again_since_is_left_as_it_is_by_undo_and_redo() {
    let s = Shop::wide();
    s.paint(6, RED);
    s.with_icon(0).unwrap();
    // The copy's icon is given its own picture, and another icon one too: the sheet's change is a later one now.
    s.paint(1, BLUE);
    s.paint(3, BLUE);
    let later = s.sheets();
    assert_eq!(later[0].1, [BLUE, GREY, BLUE, GREY, GREY, RED, GREY, GREY]);
    let said = undo(&s.o.state, s.items).unwrap();
    assert_eq!(s.icons(), ["6", "6", "6"]);
    assert_eq!(s.sheets(), later, "nothing painted since is lost");
    assert!(said.files_note.is_some_and(|n| n.contains("changed again")));
    let said = redo(&s.o.state, s.items).unwrap();
    assert_eq!(s.icons(), ["6", "6", "1", "6"]);
    assert_eq!(s.sheets(), later);
    assert!(said.files_note.is_some_and(|n| n.contains("changed again")));
}

#[test]
fn a_refused_icon_changes_nothing() {
    let s = Shop::wide();
    s.paint(6, RED);
    let before = (s.icons(), s.sheets(), s.state().revision);
    let icon = s.own();
    let own = Own {
        skin: None,
        icon: Some(&icon),
    };
    // An icon typed for the copy that gets one of its own.
    let typed = s.clone(0, &[value("icon", "3")], own).unwrap_err();
    assert!(typed.message.contains("take Icon out"), "{}", typed.message);
    // Another icon than the form showed.
    let other = OwnIcon {
        expect: Some(4),
        ..s.own()
    };
    let moved = (s.clone(
        0,
        &[],
        Own {
            skin: None,
            icon: Some(&other),
        },
    ))
    .unwrap_err();
    assert!(
        moved.message.contains("changed meanwhile"),
        "{}",
        moved.message
    );
    // A row whose sheet the client has not got.
    let none = s.clone(2, &[], own).unwrap_err();
    assert!(
        none.message.contains("is not in this client"),
        "{}",
        none.message
    );
    // The client as the page saw it is another one.
    let stale = OwnIcon {
        seen: "00".repeat(32),
        expect: None,
        blank: None,
    };
    assert!(
        (s.clone(
            0,
            &[],
            Own {
                skin: None,
                icon: Some(&stale)
            }
        ))
        .is_err()
    );
    assert_eq!((s.icons(), s.sheets(), s.state().revision), before);
}

#[test]
fn a_copy_that_cannot_be_tied_to_its_files_puts_the_earlier_change_of_the_sheet_back() {
    let s = Shop::wide();
    s.paint(6, RED);
    let before = (s.icons(), s.sheets());
    super::super::clone_skin::tests::FAIL_READ.with(|f| f.set(true));
    let refused = s.with_icon(0);
    super::super::clone_skin::tests::FAIL_READ.with(|f| f.set(false));
    assert!(refused.is_err());
    // The row is gone again, and the earlier change of the sheet is in the list with its copy.
    assert_eq!((s.icons(), s.sheets()), before);
    assert!(!s.state().can_undo);
    assert!(s.with_icon(0).is_ok());
}

#[test]
fn files_of_its_own_and_an_icon_of_its_own_are_one_action() {
    let s = Shop::new();
    let itm = s.o.table(r"Item\01.ITM");
    let skin = Skin {
        tables: vec![itm],
        seen: seen(&s.o.state, s.o.id),
        texture: Some("blue.dds".to_owned()),
        mesh: None,
        expect: None,
    };
    let icon = s.own();
    let own = Own {
        skin: Some(&skin),
        icon: Some(&icon),
    };
    let made = s.clone(0, &[], own).unwrap();
    assert_eq!(made.linked.len(), 1);
    let list = kept(&s.o.state, s.o.id);
    let kinds: Vec<&str> = (list.changes.iter())
        .map(|c| match &c.change {
            Change::Add { .. } => "add",
            Change::Replace { .. } => "replace",
            _ => "other",
        })
        .collect();
    assert_eq!(kinds, ["add", "replace"]);
    assert_eq!(s.icons(), ["6", "6", "1", "6"]);
    // One Undo, from the model list: the row, the list's entry, the new texture and the sheet's change.
    undo(&s.o.state, itm).unwrap();
    assert_eq!(s.icons(), ["6", "6", "6"]);
    assert!(kept(&s.o.state, s.o.id).changes.is_empty());
    redo(&s.o.state, s.items).unwrap();
    assert_eq!(kept(&s.o.state, s.o.id).changes.len(), 2);
}

/// The change list, after checking that every copy it names is in its folder with the bytes it was kept with.
fn list_with_copies(s: &Shop) -> Vec<changes::Staged> {
    let archive = s.o.state.archive(s.o.id).unwrap();
    let work = changes::work_of(&s.o.state, &archive).unwrap();
    let list = kept(&s.o.state, s.o.id).changes;
    for copy in list.iter().filter_map(|c| c.change.copy()) {
        let bytes = std::fs::read(work.join("changes").join(&copy.file)).unwrap();
        assert_eq!(
            hex::encode(studio_formats::crypto::sha256(&bytes)),
            copy.sha256,
            "{}",
            copy.file
        );
    }
    list
}

#[test]
fn two_copies_with_icons_in_one_sheet_are_undone_one_after_the_other() {
    let s = Shop::wide();
    s.paint(6, RED);
    let before = list_with_copies(&s);
    // The first copy: a texture of its own and an icon of its own, one change of two files.
    let itm = s.o.table(r"Item\01.ITM");
    let skin = Skin {
        tables: vec![itm],
        seen: seen(&s.o.state, s.o.id),
        texture: Some("blue.dds".to_owned()),
        mesh: None,
        expect: None,
    };
    let icon = s.own();
    let both = Own {
        skin: Some(&skin),
        icon: Some(&icon),
    };
    s.clone(0, &[], both).unwrap();
    let first = list_with_copies(&s);
    assert_eq!(first.len(), 2);
    // The second copy's icon goes into the same sheet: its change takes the place of the first one's.
    s.with_icon(1).unwrap();
    assert_eq!(s.icons(), ["6", "6", "1", "2", "6"]);
    let second = list_with_copies(&s);
    assert_eq!(
        s.sheets()[0].1,
        [RED, RED, GREY, GREY, GREY, RED, GREY, GREY]
    );
    // Undo takes the second copy back and leaves the first one's files exactly as they were kept.
    undo(&s.o.state, s.items).unwrap();
    assert_eq!(s.icons(), ["6", "6", "1", "6"]);
    assert_eq!(list_with_copies(&s), first);
    redo(&s.o.state, s.items).unwrap();
    assert_eq!(list_with_copies(&s), second);
    undo(&s.o.state, s.items).unwrap();
    // And then the first.
    undo(&s.o.state, s.items).unwrap();
    assert_eq!(s.icons(), ["6", "6", "6"]);
    assert_eq!(list_with_copies(&s), before);
}

/// The first change of the client's list marked as one that no longer finds its file, as a client changed outside
/// leaves it: it stays in the list with its copy, and gives the sheet no bytes.
fn lose_first(s: &Shop) {
    let archive = s.o.state.archive(s.o.id).unwrap();
    let work = changes::work_of(&s.o.state, &archive).unwrap();
    let mut list = kept(&s.o.state, s.o.id);
    list.changes[0].lost = Some("its file is not where it was".to_owned());
    changes::write(&work, &list).unwrap();
}

#[test]
fn a_lost_change_of_the_sheet_is_no_reason_to_drop_the_one_that_holds_the_pictures() {
    let s = Shop::wide();
    lose_first(&s);
    // Painted after that: the change that gives the sheet its bytes, beside the lost one.
    s.paint(6, RED);
    let before = list_with_copies(&s);
    assert_eq!(before.len(), 2);
    assert!(before[0].lost.is_some() && before[1].lost.is_none());
    // A copy that cannot be tied to its files puts that change back with its own bytes.
    super::super::clone_skin::tests::FAIL_READ.with(|f| f.set(true));
    let refused = s.with_icon(0);
    super::super::clone_skin::tests::FAIL_READ.with(|f| f.set(false));
    assert!(refused.is_err());
    assert_eq!(list_with_copies(&s), before);
    // And so does Undo, with nothing to say of it.
    s.with_icon(0).unwrap();
    assert_eq!(list_with_copies(&s).len(), 2);
    let said = undo(&s.o.state, s.items).unwrap();
    assert_eq!(said.files_note, None);
    assert_eq!(list_with_copies(&s), before);
    let said = redo(&s.o.state, s.items).unwrap();
    assert_eq!(said.files_note, None);
    assert_eq!(s.icons(), ["6", "6", "1", "6"]);
    assert_eq!(list_with_copies(&s).len(), 2);
}

#[test]
fn a_sheet_change_taken_out_by_hand_does_not_keep_undo_from_bringing_the_earlier_one_back() {
    let s = Shop::wide();
    s.paint(6, RED);
    let earlier = s.sheets();
    s.with_icon(0).unwrap();
    let made = s.sheets();
    // The user undoes the sheet's change in the change list itself: the list has none of the sheet.
    changes::undo(&s.o.state, s.o.id, made[0].0).unwrap();
    assert!(s.sheets().is_empty());
    // Undo of the copy: the sheet is as it was before the copy, and nothing newer was left alone.
    let said = undo(&s.o.state, s.items).unwrap();
    assert_eq!(said.files_note, None);
    assert_eq!(s.sheets(), earlier);
    // Redo: the copy and its picture are back together.
    let said = redo(&s.o.state, s.items).unwrap();
    assert_eq!(said.files_note, None);
    assert_eq!(s.icons(), ["6", "6", "1", "6"]);
    assert_eq!(s.sheets(), made);
}

#[test]
fn redo_after_the_files_stayed_says_nothing_of_a_file_changed_again() {
    let s = Shop::wide();
    s.paint(6, RED);
    s.with_icon(0).unwrap();
    let made = list_with_copies(&s);
    // The item table is saved with the copy in it: Undo leaves the sheet's change in the list.
    with_doc(&s.o.state, s.items, |doc| {
        doc.session.mark_saved();
        Ok(())
    })
    .unwrap();
    let said = undo(&s.o.state, s.items).unwrap();
    assert!(
        said.files_note
            .is_some_and(|n| n.contains("stay in the client's change list"))
    );
    assert_eq!(list_with_copies(&s), made);
    // Redo finds it there: it is the step's own, not one changed again.
    let said = redo(&s.o.state, s.items).unwrap();
    assert_eq!(said.files_note, None);
    assert_eq!(list_with_copies(&s), made);
}

#[test]
fn undo_is_refused_while_the_sheet_is_open_in_a_tab() {
    let s = Shop::wide();
    s.with_icon(0).unwrap();
    let made = (s.icons(), list_with_copies(&s));
    let archive = s.o.state.archive(s.o.id).unwrap();
    let entry = (0..archive.pack.entries().len())
        .find(|&i| archive.pack.display_name(i).eq_ignore_ascii_case(SHEET))
        .unwrap();
    let tab = block_on(crate::commands::textures::open_texture(
        &s.o.state, s.o.id, entry,
    ))
    .unwrap();
    let refused = undo(&s.o.state, s.items).unwrap_err();
    assert!(
        refused.message.contains("is open in the studio"),
        "{}",
        refused.message
    );
    assert_eq!((s.icons(), list_with_copies(&s)), made);
    assert!(s.state().can_undo);
    // Closed, Undo goes through.
    s.o.state.textures().remove(&tab.texture_id);
    undo(&s.o.state, s.items).unwrap();
    assert_eq!(s.icons(), ["6", "6", "6"]);
}

#[test]
fn an_icon_painted_since_the_form_showed_it_empty_refuses_the_copy() {
    let s = Shop::wide();
    let shown = offer(&s.o.state, s.items, &list("items"), 0).unwrap();
    assert!(shown.blank);
    let before = (s.icons(), s.sheets());
    // The form showed icon 1 as holding no picture; every icon but the swords' got one since, so 1 is still the
    // one the copy would get, and it is no longer empty.
    for value in [1, 2, 3, 4, 5, 7, 8] {
        s.paint(value, BLUE);
    }
    let painted = (s.icons(), s.sheets());
    assert_ne!(painted, before);
    let own = OwnIcon {
        expect: Some(shown.value),
        blank: Some(true),
        ..s.own()
    };
    let icon = Own {
        skin: None,
        icon: Some(&own),
    };
    let refused = s.clone(0, &[], icon).unwrap_err();
    assert!(
        refused.message.contains("changed meanwhile"),
        "{}",
        refused.message
    );
    assert_eq!((s.icons(), s.sheets()), painted);
}

#[test]
fn redo_onto_a_sheet_painted_after_undo_says_that_the_copys_icon_may_lack_its_picture() {
    let s = Shop::wide();
    s.paint(6, RED);
    s.with_icon(0).unwrap();
    undo(&s.o.state, s.items).unwrap();
    // Painted while the copy was undone: this change of the sheet has no picture in the copy's icon.
    s.paint(3, BLUE);
    let painted = s.sheets();
    assert_eq!(painted[0].1[0], GREY);
    let said = redo(&s.o.state, s.items).unwrap();
    // The newer pictures stay; the copy is back and names its icon, and the user is told to look at it.
    assert_eq!(s.icons(), ["6", "6", "1", "6"]);
    assert_eq!(s.sheets(), painted);
    assert!(
        said.files_note
            .is_some_and(|n| n.contains("changed again") && n.contains("without its picture"))
    );
}
