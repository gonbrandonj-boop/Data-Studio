//! The advice for open tables, and several tables' page changed at once.
#![allow(clippy::unwrap_used)]

use std::path::Path;

use studio_formats::tables::Step;
use tauri::async_runtime::block_on;

use super::super::archived_sdata;
use super::super::tests::{client_of, entry, item_names, item_sdata_named, state};
use super::{PageFrom, TYPED, Told, advice_of, change, free, give, put_pages, set_pages, texts_of};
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
    // The Undo says where each page had come from, and the table has it from there again; the Redo's is by hand.
    let from = |id| with_doc(&state, id, |doc| Ok(doc.page_told.from)).unwrap();
    assert_eq!(
        (from(korean), from(german)),
        (PageFrom::Table, PageFrom::Table)
    );
    let told = [(PageFrom::ClientTexts, false), (PageFrom::Default, false)];
    put_pages(&state, &pages("windows-1252", "windows-1252"), Some(&told)).unwrap();
    assert_eq!(now(), ("windows-1252", "windows-1252"));
    assert_eq!(
        (from(korean), from(german)),
        (PageFrom::ClientTexts, PageFrom::Default)
    );
    let short = put_pages(&state, &pages("EUC-KR", "EUC-KR"), Some(&told[..1])).unwrap_err();
    assert!(
        short.message.starts_with("No table was changed"),
        "{}",
        short.message
    );
    assert_eq!(now(), ("windows-1252", "windows-1252"));
    put_pages(&state, &pages("EUC-KR", "windows-1254"), None).unwrap();
    assert_eq!(now(), ("EUC-KR", "windows-1254"));
    assert_eq!(
        (from(korean), from(german)),
        (PageFrom::Table, PageFrom::Table)
    );

    type_name(&state, german, "Axe");
    // One that has the page already keeps where it came from when another refuses: none is changed, in nothing.
    let why = put_pages(&state, &pages("EUC-KR", "windows-1252"), Some(&told)).unwrap_err();
    assert!(why.message.starts_with("No table was changed. "));
    assert_eq!(from(korean), PageFrom::Table);
    let why = put_pages(&state, &pages("windows-1252", "windows-1252"), None).unwrap_err();
    assert!(
        why.message.starts_with("No table was changed. "),
        "{}",
        why.message
    );
    assert!(why.message.ends_with(TYPED), "{}", why.message);
    assert_eq!(now(), ("EUC-KR", "windows-1254"));
}

/// An Undo that would give a table back what its texts told is refused once a page was chosen for its client since:
/// that page comes first now, and the table keeps the one it has.
#[test]
fn an_undo_is_refused_once_the_clients_page_was_chosen_since() {
    let dir = tempfile::tempdir().unwrap();
    let (state, korean, _) = two_tables(dir.path());
    set_pages(&state, &[korean], "EUC-KR").unwrap();
    let archive = with_doc(&state, korean, |doc| Ok(doc.archive_id)).unwrap();
    let back = [(korean, "windows-1252".to_owned())];
    let told = [(PageFrom::Default, false)];
    crate::legacy::route::page_of::choose(&state, archive, Some("GBK")).unwrap();
    let why = put_pages(&state, &back, Some(&told)).unwrap_err();
    assert!(why.message.contains("was changed since"), "{}", why.message);
    assert_eq!(page(&state, korean), "EUC-KR");
    // With the choice taken away again it goes back as it was.
    crate::legacy::route::page_of::choose(&state, archive, None).unwrap();
    put_pages(&state, &back, Some(&told)).unwrap();
    assert_eq!(page(&state, korean), "windows-1252");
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

/// A file on the disk is read again from the bytes it was opened with, as an archive's is: its names follow the page,
/// and the file is not written.
#[test]
fn an_sdata_file_on_the_disk_is_read_again_in_the_page_chosen_for_it() {
    let dir = tempfile::tempdir().unwrap();
    let state = state(&dir.path().join("profile"));
    let path = dir.path().join("Item.SData");
    let written = item_sdata_named(KOREAN);
    std::fs::write(&path, &written).unwrap();
    let id = open_file(&state, &path).unwrap().table_id;
    let said = [advice_of(&state, id).unwrap()];
    assert!(!said[0].fixed && said[0].texts == 1, "{said:?}");
    // One name tells no page: it opens as it always did.
    assert_eq!(page(&state, id), "windows-1252");
    let done = set_pages(&state, &[id, 999], "EUC-KR").unwrap();
    assert_eq!(done[0].why, None, "{done:?}");
    assert!(done[1].why.is_some(), "a table that is not open");
    assert_eq!(page(&state, id), "EUC-KR");
    assert_eq!(item_names(&state, id), ["기사의검", "기사의검"]);
    assert!(set_pages(&state, &[id], "klingon").is_err());
    assert!(std::fs::read(&path).unwrap() == written);
    // With an edit typed in it, it keeps the page the edit was typed in.
    type_name(&state, id, "검");
    let why = set_pages(&state, &[id], "windows-1252")
        .unwrap()
        .remove(0)
        .why;
    assert_eq!(why.as_deref(), Some(TYPED));
    assert_eq!(page(&state, id), "EUC-KR");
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

/// The page and where it came from.
fn page_and_from(state: &AppState, id: u64) -> (&'static str, PageFrom) {
    with_doc(state, id, |doc| {
        Ok((doc.session.code_page.label(), doc.page_told.from))
    })
    .unwrap()
}

/// What a client's new page gives its tables ([`super::client_changed`]).
const OF_CLIENT: Told = Told {
    from: PageFrom::Client,
    unsure: false,
};

/// A client's page that was on its way to a table when a page was chosen for the table by hand comes too late: the
/// table was looked at ([`free`]), then given its page by hand, and only then is the client's page put in.
#[test]
fn a_late_client_page_does_not_replace_one_chosen_by_hand_while_the_table_was_read() {
    let dir = tempfile::tempdir().unwrap();
    let (state, korean, _) = two_tables(dir.path());
    let late = studio_formats::tables::text::CodePage::from_label("GBK").unwrap();
    let looked_at = free(&state, korean, late).unwrap().unwrap();
    assert_eq!(set_pages(&state, &[korean], "EUC-KR").unwrap()[0].why, None);
    let done = change(&state, korean, late, looked_at, OF_CLIENT);
    assert_eq!(
        page_and_from(&state, korean),
        ("EUC-KR", PageFrom::Table),
        "the late page was {}",
        if done.is_ok() { "put in" } else { "refused" }
    );
}

/// The same for a table picked to take the client's page before the choice by hand, and not looked at yet.
#[test]
fn a_late_client_page_does_not_replace_one_chosen_by_hand_after_the_tables_were_picked() {
    let dir = tempfile::tempdir().unwrap();
    let (state, korean, _) = two_tables(dir.path());
    let late = studio_formats::tables::text::CodePage::from_label("GBK").unwrap();
    // What `client_changed` picks: its tables with no page of their own, before any is given the client's.
    let picked = vec![(korean, "Item.SData".to_owned(), late, OF_CLIENT)];
    assert_eq!(set_pages(&state, &[korean], "EUC-KR").unwrap()[0].why, None);
    give(&state, picked);
    assert_eq!(page_and_from(&state, korean), ("EUC-KR", PageFrom::Table));
}

/// The two calls as the window makes them, each on its own thread: whichever ends last, a page chosen for the table by
/// hand comes before its client's. Only a table whose choice by hand was taken is asked.
#[test]
fn a_choice_by_hand_and_the_clients_page_at_once_leave_the_choice_by_hand() {
    let dir = tempfile::tempdir().unwrap();
    let (state, korean, _) = two_tables(dir.path());
    let archive = with_doc(&state, korean, |doc| Ok(doc.archive_id)).unwrap();
    let mut lost = 0;
    for _ in 0..200 {
        // As it opens, with no page chosen for it nor for its client.
        crate::legacy::route::page_of::choose(&state, archive, None).unwrap();
        let back = [(korean, "windows-1252".to_owned())];
        put_pages(&state, &back, Some(&[(PageFrom::Default, false)])).unwrap();
        let together = std::sync::Barrier::new(2);
        let taken = std::thread::scope(|scope| {
            scope.spawn(|| {
                together.wait();
                crate::legacy::route::page_of::choose(&state, archive, Some("GBK")).unwrap();
            });
            together.wait();
            let done = set_pages(&state, &[korean], "EUC-KR").unwrap();
            done[0].why.is_none()
        });
        lost += usize::from(taken && page_and_from(&state, korean) != ("EUC-KR", PageFrom::Table));
    }
    assert_eq!(lost, 0, "choices by hand replaced, of 200");
}

/// Texts that fit more than one page, or too few to settle one, are told apart by reading them: the advice gives, for
/// each page that fits, a name of the table as that page shows it. The bytes are a made-up table's one name.
#[test]
fn the_advice_shows_a_real_name_in_each_page_that_fits() {
    let dir = tempfile::tempdir().unwrap();
    let state = state(&dir.path().join("profile"));
    let path = dir.path().join("Item.SData");
    let name = b"\xC8\xAB\xC4\xDC\xBB\xD6\xB8\xB4\xC9\xF1\xCB\xAE\x28\x32\x35\x35\x29";
    std::fs::write(&path, item_sdata_named(name)).unwrap();
    let info = open_file(&state, &path).unwrap();
    assert!(info.page_unsure, "one name does not tell the page");
    let said = advice_of(&state, info.table_id).unwrap();
    let sent = serde_json::to_value(&said).unwrap();
    let fits = sent["fits"].as_array().unwrap();
    assert!(!fits.is_empty(), "{sent}");
    for fit in fits {
        let label = fit["pages"][0].as_str().unwrap();
        let page = studio_formats::tables::text::CodePage::from_label(label).unwrap();
        let shown = page.decode_exact(name).unwrap();
        assert!(
            fit.to_string().contains(&shown),
            "{label} would show {shown}: {sent}"
        );
    }
}
