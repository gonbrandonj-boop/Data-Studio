//! The list's banner is made from what the list holds; after
//! a kill the note counts only what reached the client; the Undo of a lost replacement looks at its own file;
//! and a change into a folder the list deletes is refused before any number is reserved or anything copied,
//! with the words a file gets.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::cell::Cell;
use std::rc::Rc;

use studio_formats::sah::Edit;

use super::changes::{Target, create_folder, delete, rename, undo, view};
use super::changes_more2_tests::{EARLIER_TWIN, node, save_then_kill};
use super::changes_more3_tests::another_program;
use super::changes_tests::{Opened, kept};
use super::import::{COPY_HOOK, import, import_plan, replace};
use super::tests::refusal;

/// Found again a second time, the list's banner holds one note, not two joined; once
/// the lost change is undone, the empty list has no banner, on the screen or in the list on the disk.
#[test]
fn m1_the_banner_says_what_the_list_holds_now() {
    let o = Opened::new(false);
    delete(&o.state, o.id, &o.seen(), &[EARLIER_TWIN], &[]).unwrap();
    save_then_kill(&o);
    let first = view(&o.state, o.id).unwrap();
    let banner = first.refused.unwrap_or_default();
    assert_eq!(
        banner.matches("data.sah has changed").count(),
        1,
        "{banner}"
    );
    assert!(banner.contains("1 no longer find"), "{banner}");

    // Another program renumbers the files: the list is found again once more.
    let id = another_program(&o, &[Edit::DeleteFile { entry: 0 }]);
    let second = view(&o.state, id).unwrap();
    let banner = second.refused.unwrap_or_default();
    assert_eq!(
        banner.matches("data.sah has changed").count(),
        1,
        "{banner}"
    );
    assert_eq!(second.rows.len(), 1, "{:?}", second.rows);

    let undone = undo(&o.state, id, second.rows[0].id).unwrap();
    assert!(undone.rows.is_empty(), "{:?}", undone.rows);
    assert_eq!(undone.refused, None);
    assert_eq!(view(&o.state, id).unwrap().refused, None);
    assert_eq!(kept(&o.state, id).refused, None);
}

/// After a kill, the note counts only the changes that reached the client, and names apart the
/// one that went with the folder the save deleted.
#[test]
fn m2_after_a_kill_the_note_counts_only_what_reached_the_client() {
    let o = Opened::new(false);
    let s = o.seen();
    let empty = node(&o.state, o.id, "Empty");
    import(
        &o.state,
        o.id,
        &s,
        empty,
        &[o.file("x.bin", b"XX")],
        &[],
        None,
    )
    .unwrap();
    rename(&o.state, o.id, &s, Target::File(0), "read.txt").unwrap();
    // The earlier twin's delete is lost once found again (another letter case), so the list keeps a row.
    delete(&o.state, o.id, &s, &[EARLIER_TWIN], &[empty]).unwrap();
    save_then_kill(&o);
    let found = view(&o.state, o.id).unwrap();
    assert_eq!(found.rows.len(), 1, "{:?}", found.rows);
    let banner = found.refused.unwrap_or_default();
    assert!(
        banner.contains("2 change(s) it holds already went from the list"),
        "{banner}"
    );
    assert!(banner.contains("1 more went with"), "{banner}");
    assert!(banner.contains("Add Data\\Empty\\x.bin"), "{banner}");
    assert!(banner.contains("1 no longer find"), "{banner}");
}

/// Once the list deletes a folder or a file, the import plan, an import and a Replace into it are refused before a
/// number is reserved or any copy starts.
#[test]
fn m4_an_import_or_replace_into_what_the_list_deletes_is_refused_before_any_copy() {
    let o = Opened::new(false);
    let s = o.seen();
    let (item, three) = (node(&o.state, o.id, "Item"), node(&o.state, o.id, "3DO"));
    delete(&o.state, o.id, &s, &[0], &[item]).unwrap();
    let next = kept(&o.state, o.id).next;
    let started = Rc::new(Cell::new(0));
    let counted = Rc::clone(&started);
    COPY_HOOK.with(|h| *h.borrow_mut() = Some(Box::new(move || counted.set(counted.get() + 1))));
    let file = o.file("y.bin", b"YY");
    for (folder, words) in [
        (
            item,
            "Data\\Item is deleted in the change list: undo the delete first",
        ),
        (
            three,
            "Data\\Item\\3DO is in the folder Data\\Item, which is deleted in the change list: undo that delete first",
        ),
    ] {
        let plan = import_plan(&o.state, o.id, &s, folder, std::slice::from_ref(&file));
        assert_eq!(refusal(plan), words);
        let imported = import(
            &o.state,
            o.id,
            &s,
            folder,
            std::slice::from_ref(&file),
            &[],
            None,
        );
        assert_eq!(refusal(imported), words);
    }
    let why = refusal(replace(&o.state, o.id, &s, 4, &file));
    assert!(why.contains("which is deleted in the change list"), "{why}");
    let why = refusal(replace(&o.state, o.id, &s, 0, &file));
    assert_eq!(
        why,
        "Data\\readme.txt is deleted in the change list: undo the delete first"
    );
    COPY_HOOK.with(|h| *h.borrow_mut() = None);
    assert_eq!(started.get(), 0, "no copy started");
    assert_eq!(kept(&o.state, o.id).next, next, "no number was reserved");
    assert_eq!(o.texts().len(), 2, "{:?}", o.texts());
}

/// A new folder with the name of a folder the list deletes, or a rename onto that name, gets the words a file
/// gets.
#[test]
fn m4_a_deleted_folders_name_gets_the_words_a_file_gets() {
    let o = Opened::new(false);
    let s = o.seen();
    let (empty, item) = (node(&o.state, o.id, "Empty"), node(&o.state, o.id, "Item"));
    delete(&o.state, o.id, &s, &[], &[empty]).unwrap();
    let words = "Data\\Empty is deleted in the change list: undo the delete first";
    assert_eq!(
        refusal(create_folder(&o.state, o.id, &s, 0, "Empty")),
        words
    );
    assert_eq!(
        refusal(rename(&o.state, o.id, &s, Target::Folder(item), "Empty")),
        words
    );
    assert_eq!(o.texts().len(), 1, "{:?}", o.texts());
}
