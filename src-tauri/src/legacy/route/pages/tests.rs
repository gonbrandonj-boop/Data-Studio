//! The advice for open tables, and several tables' page changed at once.
#![allow(clippy::unwrap_used)]

use std::path::Path;

use studio_formats::tables::Step;
use tauri::async_runtime::block_on;

use super::super::archived_sdata;
use super::super::tests::{client_of, entry, item_names, item_sdata_named, state};
use super::{TYPED, advice_of, put_pages, set_pages, texts_of};
use crate::commands::legacy_open::open;
use crate::commands::table_files::open_file;
use crate::commands::tables::{open_table, set_code_page, with_doc};
use crate::state::AppState;

/// 기사의검, a knight's sword.
const KOREAN: &[u8] = b"\xB1\xE2\xBB\xE7\xC0\xC7\xB0\xCB";
/// `Mär` in Western European; its `ä` is half a Korean letter.
const GERMAN: &[u8] = b"M\xE4r";

/// Two item tables of one old client, one named in Korean, one in German.
fn two_tables(dir: &Path) -> (AppState, u64, u64) {
    let state = state(&dir.join("profile"));
    let files = vec![
        ("Item.SData", item_sdata_named(KOREAN)),
        ("Item (2).SData", item_sdata_named(GERMAN)),
    ];
    let client = client_of(&dir.join("EP6"), &[("Item", files)]);
    let id = open(&state, &client).unwrap().id;
    let table = |path| {
        let at = entry(&state, id, path);
        block_on(open_table(&state, id, at)).unwrap().table_id
    };
    let (korean, german) = (table(r"Item\Item.SData"), table(r"Item\Item (2).SData"));
    (state, korean, german)
}

fn page(state: &AppState, id: u64) -> &'static str {
    with_doc(state, id, |doc| Ok(doc.session.code_page.label())).unwrap()
}

#[test]
fn the_advice_names_the_pages_that_fit_and_changes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let (state, korean, german) = two_tables(dir.path());
    let said = [korean, german].map(|id| advice_of(&state, id).unwrap());
    assert!(advice_of(&state, 999).is_none(), "closed meanwhile");
    assert_eq!(
        said.iter().map(|a| a.table_id).collect::<Vec<_>>(),
        [korean, german]
    );
    let pages = |at: usize| {
        said[at]
            .fits
            .iter()
            .flat_map(|f| f.pages.clone())
            .collect::<Vec<_>>()
    };
    assert!(pages(0).contains(&"EUC-KR"), "{said:?}");
    assert_eq!(pages(1)[0], "windows-1252");
    assert!(
        said.iter()
            .all(|a| a.texts == 1 && !a.fixed && a.problem.is_none())
    );
    assert_eq!(
        (page(&state, korean), page(&state, german)),
        ("windows-1252", "windows-1252")
    );
}

/// The plan's proof: a text that does not survive the change stops that table and is named; the other one changes.
#[test]
fn a_text_that_does_not_survive_the_change_stops_its_table_and_is_named() {
    let dir = tempfile::tempdir().unwrap();
    let (state, korean, german) = two_tables(dir.path());
    let before = (
        texts_of(&state, korean).unwrap(),
        texts_of(&state, german).unwrap(),
    );
    let files =
        || ["data.sah", "data.saf"].map(|f| std::fs::read(dir.path().join("EP6").join(f)).unwrap());
    let client = files();

    let done = set_pages(&state, &[korean, german], "EUC-KR").unwrap();
    assert_eq!(done[0].why, None);
    let why = done[1].why.as_deref().unwrap();
    assert!(why.contains("“Mär”"), "{why}");
    assert_eq!(item_names(&state, korean), ["기사의검", "기사의검"]);
    assert_eq!(item_names(&state, german), ["Mär", "Mär"]);
    assert_eq!(
        (page(&state, korean), page(&state, german)),
        ("EUC-KR", "windows-1252")
    );

    // The bytes are those of before, the files too, and no table has an edit to save.
    assert_eq!(
        (
            texts_of(&state, korean).unwrap(),
            texts_of(&state, german).unwrap()
        ),
        before
    );
    assert!(files() == client);
    for id in [korean, german] {
        assert!(!with_doc(&state, id, |doc| Ok(doc.session.dirty())).unwrap());
    }
}

/// The Undo of a change of several tables gives each its own page back, or changes none and names the one in the way.
#[test]
fn the_pages_of_several_tables_go_back_together_or_not_at_all() {
    let dir = tempfile::tempdir().unwrap();
    let (state, korean, german) = two_tables(dir.path());
    let pages = |a: &str, b: &str| [(korean, a.to_owned()), (german, b.to_owned())];
    let now = || (page(&state, korean), page(&state, german));
    set_pages(&state, &[korean], "EUC-KR").unwrap();
    set_pages(&state, &[german], "windows-1254").unwrap();
    put_pages(&state, &pages("windows-1252", "windows-1252")).unwrap();
    assert_eq!(now(), ("windows-1252", "windows-1252"));
    put_pages(&state, &pages("EUC-KR", "windows-1254")).unwrap();
    assert_eq!(now(), ("EUC-KR", "windows-1254"));

    type_name(&state, german, "Axe");
    let why = put_pages(&state, &pages("windows-1252", "windows-1252")).unwrap_err();
    assert!(
        why.message.starts_with("No table was changed. "),
        "{}",
        why.message
    );
    assert!(why.message.ends_with(TYPED), "{}", why.message);
    assert_eq!(now(), ("EUC-KR", "windows-1254"));
}

fn name_of_first() -> [Step; 3] {
    let field = |f: &str| Step::Field(f.to_owned());
    [field("items"), Step::Index(0), field("name_text")]
}

/// An open table taken for a table document by its name: its texts are shown from their bytes, and no file is read
/// again.
fn table_doc(dir: &Path) -> (AppState, u64) {
    let state = state(&dir.join("profile"));
    let files = vec![("Item.SData", item_sdata_named(b"Club"))];
    let client = client_of(&dir.join("EP6"), &[("Item", files)]);
    let archive = open(&state, &client).unwrap().id;
    let at = entry(&state, archive, r"Item\Item.SData");
    let id = block_on(open_table(&state, archive, at)).unwrap().table_id;
    with_doc(&state, id, |doc| {
        "item table".clone_into(&mut doc.title);
        assert!(!archived_sdata(doc));
        Ok(())
    })
    .unwrap();
    type_name(&state, id, "Bow");
    mark_saved(&state, id);
    (state, id)
}

fn mark_saved(state: &AppState, id: u64) {
    with_doc(state, id, |doc| {
        doc.session.mark_saved();
        Ok(())
    })
    .unwrap();
}

fn type_name(state: &AppState, id: u64, name: &str) {
    with_doc(state, id, |doc| {
        Ok(doc.session.set(&name_of_first(), name)?)
    })
    .unwrap();
}

/// One rule for every table: what was typed and is not saved keeps the table's page, whether the table is an old
/// client's file or a table document.
#[test]
fn a_table_with_unsaved_edits_keeps_them_and_its_page() {
    let dir = tempfile::tempdir().unwrap();
    let (state, korean, _) = two_tables(&dir.path().join("a"));
    let (other, plain) = table_doc(&dir.path().join("b"));
    for (state, id) in [(&state, korean), (&other, plain)] {
        type_name(state, id, "Axe");
        let done = set_pages(state, &[id], "EUC-KR").unwrap();
        assert_eq!(done[0].why.as_deref(), Some(TYPED));
        assert_eq!(page(state, id), "windows-1252");
        assert!(with_doc(state, id, |doc| Ok(doc.session.dirty())).unwrap());
    }
}

/// Undo and Redo outlive a save, and hold bytes: one that only reads in the page the table has keeps it there.
#[test]
fn undo_and_redo_that_would_not_read_in_the_new_page_keep_the_table_in_its_own() {
    let dir = tempfile::tempdir().unwrap();
    let (state, id) = table_doc(dir.path());
    type_name(&state, id, "Axe");
    mark_saved(&state, id);
    assert_eq!(set_pages(&state, &[id], "EUC-KR").unwrap()[0].why, None);
    assert_eq!(
        set_pages(&state, &[id], "windows-1252").unwrap()[0].why,
        None
    );
    type_name(&state, id, "Mär");
    type_name(&state, id, "Axe");
    mark_saved(&state, id);
    let why = set_pages(&state, &[id], "EUC-KR").unwrap().remove(0).why;
    assert_eq!(why.as_deref(), Some(TYPED));
    // The same from the Redo side.
    with_doc(&state, id, |doc| {
        while doc.session.undo()? {}
        doc.session.mark_saved();
        Ok(())
    })
    .unwrap();
    let why = set_pages(&state, &[id], "EUC-KR").unwrap().remove(0).why;
    assert_eq!(why.as_deref(), Some(TYPED));
    assert_eq!(page(&state, id), "windows-1252");
}

/// A step that reads in both pages, but as another letter: Redo would bring back a letter nobody typed.
#[test]
fn a_step_that_reads_as_another_letter_keeps_the_table_in_its_page() {
    let dir = tempfile::tempdir().unwrap();
    let (state, id) = table_doc(dir.path());
    type_name(&state, id, "é");
    with_doc(&state, id, |doc| Ok(doc.session.undo()?)).unwrap();
    assert!(!with_doc(&state, id, |doc| Ok(doc.session.dirty())).unwrap());
    let why = set_pages(&state, &[id], "windows-1251")
        .unwrap()
        .remove(0)
        .why;
    assert_eq!(why.as_deref(), Some(TYPED));
    // The same letter in both: nothing is in the way.
    let why = set_pages(&state, &[id], "windows-1254")
        .unwrap()
        .remove(0)
        .why;
    assert_eq!(why, None);
}

/// The project's page: a table with edits keeps its own and is named, the others change.
#[test]
fn the_projects_page_leaves_a_table_with_edits_in_its_own() {
    let dir = tempfile::tempdir().unwrap();
    let (state, korean, german) = two_tables(dir.path());
    let done = set_code_page(&state, "windows-1254").unwrap();
    assert_eq!((done.changed, done.kept), (vec![korean, german], None));
    type_name(&state, korean, "Axe");
    let done = set_code_page(&state, "windows-1251").unwrap();
    assert_eq!(done.code_page, "windows-1251");
    assert_eq!(done.changed, [german]);
    assert_eq!(
        done.kept.unwrap(),
        "The code page is now windows-1251, but 1 table keeps its page: Item\\Item.SData. It has edits that are not \
         saved, or that Undo and Redo still hold: save it first, then close it and open it again."
    );
    assert_eq!(
        (page(&state, korean), page(&state, german)),
        ("windows-1254", "windows-1251")
    );
    // Saved, its Undo still holds what was typed; a table document is kept by the same rule.
    mark_saved(&state, korean);
    let (other, plain) = table_doc(&dir.path().join("b"));
    type_name(&other, plain, "Axe");
    for (state, id) in [(&state, korean), (&other, plain)] {
        let done = set_code_page(state, "EUC-KR").unwrap();
        assert!(!done.changed.contains(&id) && done.kept.is_some());
        assert!(with_doc(state, id, |doc| Ok(doc.session.can_undo())).unwrap());
    }
}

/// An archive's `.SData` is read again in its new page, which would empty Undo.
#[test]
fn an_archives_old_table_is_not_read_again_over_its_undo() {
    let dir = tempfile::tempdir().unwrap();
    let (state, korean, _) = two_tables(dir.path());
    type_name(&state, korean, "Axe");
    mark_saved(&state, korean);
    let why = set_pages(&state, &[korean], "EUC-KR")
        .unwrap()
        .remove(0)
        .why;
    assert_eq!(why.as_deref(), Some(TYPED));
    assert!(with_doc(&state, korean, |doc| Ok(doc.session.can_undo())).unwrap());
}

/// A file on the disk keeps the page it was opened with; its texts are advised on from its own bytes all the same.
#[test]
fn an_sdata_file_on_the_disk_keeps_its_page_and_says_so() {
    let dir = tempfile::tempdir().unwrap();
    let state = state(&dir.path().join("profile"));
    let path = dir.path().join("Item.SData");
    std::fs::write(&path, item_sdata_named(KOREAN)).unwrap();
    let id = open_file(&state, &path).unwrap().table_id;
    let said = [advice_of(&state, id).unwrap()];
    assert!(said[0].fixed && said[0].texts == 1, "{said:?}");
    let done = set_pages(&state, &[id, 999], "EUC-KR").unwrap();
    assert!(
        done[0].why.as_deref().unwrap().contains("open it again"),
        "{done:?}"
    );
    assert!(done[1].why.is_some(), "a table that is not open");
    assert_eq!(page(&state, id), "windows-1252");
    assert!(set_pages(&state, &[id], "klingon").is_err());
}

/// A table read again in another page is saved in that page, not in the page it was first read in (the form kept
/// from its opening carries that one): its staged file is the one made without that form.
#[test]
fn a_table_read_again_in_another_page_is_saved_in_it() {
    let dir = tempfile::tempdir().unwrap();
    let (state, korean, _) = two_tables(dir.path());
    let done = set_pages(&state, &[korean], "EUC-KR").unwrap();
    assert_eq!(done[0].why, None, "{done:?}");
    type_name(&state, korean, "검");
    let made = crate::legacy::changes_table::client_bytes(&state, korean)
        .unwrap()
        .unwrap()
        .own;
    crate::commands::tables::stage(&state, korean).unwrap();
    let (archive, at) = with_doc(&state, korean, |doc| Ok((doc.archive_id, doc.entry))).unwrap();
    assert_eq!(super::super::bytes_now(&state, archive, at).unwrap(), made);
}
