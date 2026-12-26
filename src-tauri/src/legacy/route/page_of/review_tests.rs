//! What a review of the code-page work found, each as a test that failed before its fix: a reader that still took the
//! client's page for one table's, a choice by hand that was said and not kept, a choice kept under one name and looked
//! up under another, an import that never said its page was a guess, and two tables of one text file that came apart.
//! Every file here is made up: no game's file was read.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::path::{Path, PathBuf};

use studio_formats::tables::Step;

use super::super::tests::{entry, item_sdata_named, state};
use super::report_tests::{
    BOTH, CASH, CHINESE, DATA, GER, KOREAN, USA, cash_named, f, languages, loose, monster_files,
    names_file, now, stored, table, texts, told,
};
use super::*;
use crate::commands::legacy_open::open;
use crate::commands::table_files::open_file;
use crate::commands::tables::{ImportChoices, close_table, import_plan, stage, with_edit};
use crate::legacy::pairs::{self, PairKind};
use crate::legacy::pairs_tests::{QUEST_FILE, experience, experience_in, fixture, npc_quest};
use crate::legacy::route::pages::{
    put_pages, reset_pages, set_pages, set_project_page, set_table_page,
};
use crate::legacy::route::tests::client_of;
use crate::legacy::translations::report;
use crate::state::TableDoc;

/// Eight names in French, as Windows-1252 holds them.
const FRENCH: [&str; 8] = [
    "Épée du chevalier",
    "Potion de guérison",
    "Bouclier de la forêt",
    "Arbalète du chasseur",
    "Créature des marais",
    "Maître des ténèbres",
    "Gardien de la tour brisée",
    "Élixir de rapidité",
];

/// Four names in Russian: too few to settle a page.
const RUSSIAN: [&str; 4] = ["Меч рыцаря", "Зелье", "Щит леса", "Арбалет"];

/// A name only a Central European page has the letters for.
const CZECH: &str = "Žluťoučký kůň";

/// Every text the pair shows in row `row` of its quests: the client's, and the server's.
fn quest_row(pair: u64, row: usize) -> (Vec<String>, Vec<String>) {
    let grid = pairs::view(pair, &[f("quests")], 0, 100, false).unwrap();
    let at = grid.grid.rows.iter().position(|r| r.index == row).unwrap();
    let client = grid.grid.rows[at].cells.iter().map(|c| c.text.clone());
    let server = grid.server[at].iter().map(|c| c.text.clone());
    (client.collect(), server.collect())
}

/// The pairing with a server's file reads the client's quest table in the page that table has, here one chosen for it
/// by hand, on both sides: the two files are one table's, and a text typed there is written in that page.
#[test]
fn the_pairing_reads_a_clients_quests_in_the_page_of_that_table() {
    let name = stored("EUC-KR", &KOREAN[..1]).remove(0);
    let file = npc_quest(2, |file| file.quests[0].texts[0].clone_from(&name)).write();
    let made = fixture(file.clone(), file, false);
    let at = entry(&made.state, made.id, QUEST_FILE);
    let set = set_table_page(&made.state, made.id, at, Some("EUC-KR")).unwrap();
    assert_eq!((&set.code_page[..], set.from), ("EUC-KR", PageFrom::Table));
    let opened = pairs::open(&made.state, made.id, PairKind::NpcQuest).unwrap();
    let (client, server) = quest_row(opened.pair, 0);
    assert!(client.iter().any(|t| t == KOREAN[0]), "client: {client:?}");
    assert!(server.iter().any(|t| t == KOREAN[0]), "server: {server:?}");
    pairs::close(opened.pair);
}

/// A page chosen by hand that is the page the table shows already: undone, it is the texts' again; done again, it is
/// by hand again and kept, so the table opens in it by hand the next time.
#[test]
fn a_choice_by_hand_done_again_for_the_page_a_table_shows_is_by_hand_and_kept() {
    let dir = tempfile::tempdir().unwrap();
    let (state, path, info) = loose(dir.path(), &stored("GBK", &CHINESE));
    let id = info.table_id;
    assert_eq!(told(&info), ("GBK", PageFrom::Texts, false));
    assert_eq!(set_pages(&state, &[id], "GBK").unwrap()[0].why, None);
    assert_eq!(now(&state, id), ("GBK", PageFrom::Table));
    let page = [(id, "GBK".to_owned())];
    put_pages(&state, &page, Some(&[(PageFrom::Texts, false)])).unwrap();
    assert_eq!(now(&state, id), ("GBK", PageFrom::Texts), "undone");
    assert_eq!(put_pages(&state, &page, None).unwrap(), None);
    assert_eq!(now(&state, id), ("GBK", PageFrom::Table), "done again");
    close_table(&state, id, true).unwrap();
    let again = open_file(&state, &path).unwrap();
    assert_eq!(told(&again), ("GBK", PageFrom::Table, false), "kept");
}

/// The files of a made-up Episode 8 monster table in a folder on the disk; the data file's path, and the second
/// language's.
fn loose_languages(dir: &Path, first: &[Vec<u8>], other: &[Vec<u8>]) -> (PathBuf, PathBuf) {
    std::fs::create_dir_all(dir).unwrap();
    for (name, bytes) in monster_files(first, other) {
        std::fs::write(dir.join(name), bytes).unwrap();
    }
    (
        dir.join("DBMonsterData.SData"),
        dir.join("DBMonsterText_GER.SData"),
    )
}

/// A table on the disk opened by its text file keeps the page chosen for it: the choice is that text file's, and is
/// found again when the same file is opened.
#[test]
fn a_page_chosen_for_a_table_opened_by_its_text_file_is_kept_for_that_file() {
    let dir = tempfile::tempdir().unwrap();
    let state = state(&dir.path().join("profile"));
    let one = |label: &str, names: &[&str]| stored(label, &names[..1]);
    let (_, ger) = loose_languages(
        &dir.path().join("files"),
        &one("GBK", &CHINESE),
        &one("EUC-KR", &KOREAN),
    );
    let opened = open_file(&state, &ger).unwrap();
    assert_ne!(opened.page_from, PageFrom::Table);
    let id = opened.table_id;
    let set = set_pages(&state, &[id], "EUC-KR").unwrap();
    assert_eq!((&set[0].why, &set[0].not_kept), (&None, &None));
    close_table(&state, id, true).unwrap();
    let again = open_file(&state, &ger).unwrap();
    assert_eq!(told(&again), ("EUC-KR", PageFrom::Table, false));
    let names = texts(&state, again.table_id, "monsters", "display_name", "");
    assert_eq!(names[0], KOREAN[0]);
}

/// Two language files of one table on the disk each keep their own page: a choice for one neither replaces nor drops
/// the other's.
#[test]
fn a_page_chosen_for_one_language_file_on_the_disk_leaves_the_others_choice() {
    let dir = tempfile::tempdir().unwrap();
    let state = state(&dir.path().join("profile"));
    let one = |label: &str, names: &[&str]| stored(label, &names[..1]);
    let (data, ger) = loose_languages(
        &dir.path().join("files"),
        &one("GBK", &CHINESE),
        &one("EUC-KR", &KOREAN),
    );
    let choose = |path: &Path, label: &str| {
        let id = open_file(&state, path).unwrap().table_id;
        let set = set_pages(&state, &[id], label).unwrap();
        assert_eq!((&set[0].why, &set[0].not_kept), (&None, &None));
        close_table(&state, id, true).unwrap();
    };
    // The data file opens with the first language's texts: the choice is for those.
    choose(&data, "GBK");
    choose(&ger, "EUC-KR");
    let first = open_file(&state, &data).unwrap();
    assert_eq!(told(&first), ("GBK", PageFrom::Table, false));
    close_table(&state, first.table_id, true).unwrap();
    let second = open_file(&state, &ger).unwrap();
    assert_eq!(told(&second), ("EUC-KR", PageFrom::Table, false));
}

const TEXTS_ONLY: ImportChoices = ImportChoices {
    format: None,
    header: None,
    mapping: None,
    add: false,
};

/// A language file whose own texts do not settle its page is read in the open table's, and the plan says that this is
/// a guess, with the page: before, nothing said so, and the texts went in as that page's letters.
#[test]
fn the_import_of_a_language_file_that_tells_no_page_says_its_page_is_a_guess() {
    let dir = tempfile::tempdir().unwrap();
    let french = stored("windows-1252", &FRENCH);
    let (state, id) = languages(dir.path(), &french, &french);
    let open = table(&state, id, USA);
    assert_eq!(open.code_page, "windows-1252");
    let file = dir.path().join("DBMonsterText_GER.SData");
    std::fs::write(&file, names_file(&stored("windows-1251", &RUSSIAN))).unwrap();
    let list = [f("monsters")];
    let plan = import_plan(&state, open.table_id, &list, &file, &TEXTS_ONLY).unwrap();
    assert_eq!(plan.code_page.as_deref(), Some("windows-1252"));
    assert!(plan.page_unsure, "four names tell no page");
    // One that tells its page is read in it, and that is no guess.
    std::fs::write(&file, names_file(&stored("EUC-KR", &KOREAN))).unwrap();
    let plan = import_plan(&state, open.table_id, &list, &file, &TEXTS_ONLY).unwrap();
    assert_eq!(
        (plan.code_page.as_deref(), plan.page_unsure),
        (Some("EUC-KR"), false)
    );
}

/// A page chosen by hand for a language file on the disk is the page its import reads it in, whatever its own texts
/// would say.
#[test]
fn the_import_reads_a_language_file_in_the_page_chosen_for_it_by_hand() {
    let dir = tempfile::tempdir().unwrap();
    let french = stored("windows-1252", &FRENCH);
    let (state, id) = languages(dir.path(), &french, &french);
    let open = table(&state, id, USA);
    let (_, ger) = loose_languages(
        &dir.path().join("files"),
        &french,
        &stored("windows-1250", &[CZECH]),
    );
    let of_file = open_file(&state, &ger).unwrap().table_id;
    assert_eq!(
        set_pages(&state, &[of_file], "windows-1250").unwrap()[0].why,
        None
    );
    close_table(&state, of_file, true).unwrap();
    let list = [f("monsters")];
    let plan = import_plan(&state, open.table_id, &list, &ger, &TEXTS_ONLY).unwrap();
    assert_eq!(
        (plan.code_page.as_deref(), plan.page_unsure),
        (Some("windows-1250"), false)
    );
    assert_eq!(plan.sample[0][1], CZECH, "{:?}", plan.skipped);
}

/// Two made-up item tables of one old client, the first named in Korean; the client and the first table, open.
fn korean_items(dir: &Path) -> (AppState, u64, u64, usize) {
    let state = state(&dir.join("profile"));
    let name = stored("EUC-KR", &KOREAN[..1]).remove(0);
    let files = vec![("Item.SData", item_sdata_named(&name))];
    let client = client_of(&dir.join("EP6"), &[("Item", files)]);
    let id = open(&state, &client).unwrap().id;
    let at = entry(&state, id, r"Item\Item.SData");
    let open = table(&state, id, r"Item\Item.SData").table_id;
    (state, id, open, at)
}

/// A choice that the open table took and the client's setup could not keep is an answer that says so, not a refusal
/// that says nothing was changed: the table shows the page, by hand.
#[test]
fn a_choice_the_setup_could_not_keep_is_said_and_not_refused() {
    let dir = tempfile::tempdir().unwrap();
    let (state, id, open, at) = korean_items(dir.path());
    // The setup does not read: nothing can be kept in it.
    let work = crate::legacy::setup::work_of(&state, id).unwrap();
    std::fs::create_dir_all(&work).unwrap();
    std::fs::write(work.join("setup.json"), b"{ this is no setup").unwrap();
    let set = set_table_page(&state, id, at, Some("EUC-KR")).unwrap();
    assert_eq!(set.tables.len(), 1);
    assert_eq!(set.tables[0].why, None);
    assert!(set.tables[0].not_kept.is_some(), "{:?}", set.tables);
    assert_eq!(now(&state, open), ("EUC-KR", PageFrom::Table));
    // With no table of it open nothing changed at all: that is refused, in words.
    close_table(&state, open, true).unwrap();
    assert!(set_table_page(&state, id, at, Some("GBK")).is_err());
}

/// An Episode 8 table open twice, from its data file and from its text file, is one text file's: a page chosen for
/// one, or taken back from one, is the other's too, and both are told.
#[test]
fn a_page_chosen_for_one_of_two_open_tables_of_one_text_file_is_the_others_too() {
    let dir = tempfile::tempdir().unwrap();
    let one = stored("EUC-KR", &KOREAN[..1]);
    let (state, id) = languages(dir.path(), &one, &one);
    let (data, text) = (
        table(&state, id, DATA).table_id,
        table(&state, id, USA).table_id,
    );
    assert_ne!(data, text);
    let set = set_pages(&state, &[data], "EUC-KR").unwrap();
    assert_eq!(set[0].why, None);
    assert_eq!(now(&state, data), ("EUC-KR", PageFrom::Table));
    assert_eq!(now(&state, text), ("EUC-KR", PageFrom::Table), "the other");
    let told: Vec<u64> = set.iter().map(|c| c.table_id).collect();
    assert_eq!(told, [data, text], "both are told, the asked one first");
    let reset = reset_pages(&state, &[text]);
    assert_eq!(reset[0].why, None);
    for of in [data, text] {
        assert_ne!(now(&state, of).1, PageFrom::Table, "table {of}");
    }
    let told: Vec<u64> = reset.iter().map(|c| c.table_id).collect();
    assert_eq!(told, [text, data]);
}

/// A table whose file has a page kept by hand, and which does not show it (it kept its own for its edits when the
/// choice was made), is not given its client's page: the choice by hand comes first, also for that table.
#[test]
fn a_clients_page_leaves_a_table_whose_file_has_a_page_kept_by_hand() {
    let dir = tempfile::tempdir().unwrap();
    let (state, id, open, at) = korean_items(dir.path());
    // Kept for the file without the open table taking it, as a table that refused it for its edits leaves it.
    choose_table(&state, id, at, CodePage::from_label("EUC-KR").ok()).unwrap();
    let before = now(&state, open);
    assert_ne!(before.1, PageFrom::Table);
    let done = choose(&state, id, Some("GBK")).unwrap();
    assert!(!done.changed.contains(&open), "{:?}", done.changed);
    assert_eq!(now(&state, open), before);
}

/// Two choices for one table at once, a page by hand and Automatic: whichever ends last, what the table shows and what
/// is kept for it say the same.
#[test]
fn two_choices_for_one_table_at_once_leave_the_table_and_what_is_kept_agreeing() {
    let dir = tempfile::tempdir().unwrap();
    let (state, id, open, at) = korean_items(dir.path());
    let mut apart = 0;
    for _ in 0..200 {
        let together = std::sync::Barrier::new(2);
        std::thread::scope(|scope| {
            scope.spawn(|| {
                together.wait();
                set_pages(&state, &[open], "EUC-KR").unwrap();
            });
            together.wait();
            reset_pages(&state, &[open]);
        });
        let by_hand = now(&state, open).1 == PageFrom::Table;
        let kept = of_table(&state, id, at).from == PageFrom::Table;
        apart += usize::from(by_hand != kept);
    }
    assert_eq!(apart, 0, "of 200");
}

/// A row added in one language goes into another language's file in that file's page. When that page is only a guess
/// (the file's own texts do not settle one), the save says so and names the file.
#[test]
fn a_save_that_adds_a_row_to_a_language_file_of_a_guessed_page_says_so() {
    let dir = tempfile::tempdir().unwrap();
    let mut other = stored("windows-1251", &RUSSIAN[..2]);
    other.extend((2..8).map(|n| format!("Monster {n}").into_bytes()));
    let (state, id) = languages(dir.path(), &stored("windows-1252", &FRENCH), &other);
    let french = table(&state, id, USA).table_id;
    assert_eq!(now(&state, french).0, "windows-1252");
    with_edit(&state, french, |doc| {
        let at = doc.session.insert_row(&[f("monsters")], None, None)?;
        let name = [f("monsters"), Step::Index(at), f("display_name")];
        Ok(doc.session.set(&name, "Épée neuve")?)
    })
    .unwrap();
    let staged = stage(&state, french).unwrap();
    let said: Vec<&str> = staged.warnings.iter().map(|w| &w.message[..]).collect();
    assert!(
        said.iter()
            .any(|w| w.contains("DBMonsterText_GER.SData") && w.contains("guess")),
        "{said:?}"
    );
}

/// A name written the same in two languages whose files are in two pages has other bytes in each: it is the same
/// text, and the report counts it as never translated.
#[test]
fn the_translations_report_counts_a_text_that_is_the_same_in_another_page() {
    let dir = tempfile::tempdir().unwrap();
    let (mut chinese, mut korean) = (CHINESE, KOREAN);
    (chinese[0], korean[0]) = (BOTH, BOTH);
    let (state, id) = languages(
        dir.path(),
        &stored("GBK", &chinese),
        &stored("EUC-KR", &korean),
    );
    let found = report(&state, id, entry(&state, id, DATA), None)
        .unwrap()
        .unwrap();
    assert_eq!(found.others[0].gaps.same, 1, "{:?}", found.others[0].gaps);
}

/// What draws a row's model keeps a client's table once read. A page chosen for that table by hand since is another
/// reading of it: the names are the new page's, not the kept ones.
#[test]
fn a_table_kept_for_drawing_is_read_again_once_its_page_was_chosen_by_hand() {
    let dir = tempfile::tempdir().unwrap();
    let (state, id, open, at) = korean_items(dir.path());
    close_table(&state, open, true).unwrap();
    let archive = state.archive(id).unwrap();
    let names = |state: &AppState| {
        let read =
            crate::commands::legacy_stage::client_table(state, &archive, id, r"Item\Item.SData");
        format!("{:?}", read.unwrap().unwrap().root)
    };
    // A name is held as the bytes of its text, and shown so by `{:?}`.
    let korean = format!("String({:?})", KOREAN[0].as_bytes());
    assert!(!names(&state).contains(&korean));
    set_table_page(&state, id, at, Some("EUC-KR")).unwrap();
    let read_again = names(&state);
    assert!(read_again.contains(&korean), "{read_again}");
}

/// What a save of the table `id` says, first to last, after `edit`.
fn said_by_a_save(state: &AppState, id: u64, edit: impl FnOnce(&mut TableDoc)) -> Vec<String> {
    with_edit(state, id, |doc| {
        edit(doc);
        Ok(())
    })
    .unwrap();
    let staged = stage(state, id).unwrap();
    staged.warnings.into_iter().map(|w| w.message).collect()
}

/// A new monster of the open table, named `name`.
fn add_monster(doc: &mut TableDoc, name: &str) {
    let list = [f("monsters")];
    let at = doc.session.insert_row(&list, None, None).unwrap();
    let field = [f("monsters"), Step::Index(at), f("display_name")];
    doc.session.set(&field, name).unwrap();
}

/// The window shows the first thing a save says and counts the rest: the guess of a code page is that one, before what
/// the save did to the other languages' rows.
#[test]
fn the_guess_of_a_code_page_is_the_first_thing_a_save_says() {
    let dir = tempfile::tempdir().unwrap();
    let mut other = stored("windows-1251", &RUSSIAN[..2]);
    other.extend((2..8).map(|n| format!("Monster {n}").into_bytes()));
    let (state, id) = languages(dir.path(), &stored("windows-1252", &FRENCH), &other);
    let french = table(&state, id, USA).table_id;
    let said = said_by_a_save(&state, french, |doc| add_monster(doc, "New"));
    assert!(said.len() > 1, "{said:?}");
    assert!(said[0].contains("is a guess"), "{said:?}");
}

/// A save that only removes a row writes no new row's texts into the other language's file, and does not say it did.
#[test]
fn a_save_that_removes_a_row_does_not_say_a_new_rows_texts_were_written() {
    let dir = tempfile::tempdir().unwrap();
    let mut other = stored("windows-1251", &RUSSIAN[..2]);
    other.extend((2..8).map(|n| format!("Monster {n}").into_bytes()));
    let (state, id) = languages(dir.path(), &stored("windows-1252", &FRENCH), &other);
    let french = table(&state, id, USA).table_id;
    let said = said_by_a_save(&state, french, |doc| {
        doc.session.remove_rows(&[f("monsters")], &[7]).unwrap();
    });
    assert!(said[0].contains("DBMonsterText_GER.SData"), "{said:?}");
    assert!(!said.iter().any(|w| w.contains("written")), "{said:?}");
}

/// A language file whose texts do tell a page, with a row left in another language: the save does not say that its
/// texts tell none.
#[test]
fn a_save_into_a_file_with_a_row_in_another_language_says_its_texts_tell_the_page() {
    let dir = tempfile::tempdir().unwrap();
    let mut other = stored("GBK", &CHINESE);
    other[7] = stored("EUC-KR", &KOREAN[2..3]).remove(0);
    let (state, id) = languages(dir.path(), &stored("windows-1252", &FRENCH), &other);
    let german = opens_in(&state, id, entry(&state, id, GER)).unwrap();
    assert_eq!(german.0.label(), "GBK");
    assert_eq!((german.1.from, german.1.unsure), (PageFrom::Texts, true));
    let french = table(&state, id, USA).table_id;
    let said = said_by_a_save(&state, french, |doc| add_monster(doc, "New"));
    assert!(
        said[0].contains("DBMonsterText_GER.SData (GBK)"),
        "{said:?}"
    );
    assert!(!said.iter().any(|w| w.contains("do not tell")), "{said:?}");
}

/// Bytes that are no kept choices, over the file that keeps those of table files on the disk; or of a client.
fn spoil(file: &Path) {
    std::fs::write(file, b"{ this is no list of choices").unwrap();
}

/// The kept choices of table files do not read: Automatic cannot take one away, and says so.
#[test]
fn automatic_says_when_the_kept_choice_could_not_be_taken_away() {
    let dir = tempfile::tempdir().unwrap();
    let (state, _, info) = loose(dir.path(), &stored("GBK", &CHINESE));
    set_pages(&state, &[info.table_id], "EUC-KR").unwrap();
    spoil(&dir.path().join("profile").join("table-pages.json"));
    let reset = reset_pages(&state, &[info.table_id]);
    assert_eq!(reset[0].why, None);
    let why = reset[0].not_kept.as_deref().unwrap_or_default();
    assert!(why.contains("cannot be read"), "{reset:?}");
}

/// The kept choices of table files do not read: the project's page leaves an open file alone, since it may have one.
#[test]
fn the_projects_page_leaves_a_file_whose_kept_choice_cannot_be_read() {
    let dir = tempfile::tempdir().unwrap();
    let (state, path, info) = loose(dir.path(), &stored("GBK", &CHINESE));
    set_pages(&state, &[info.table_id], "EUC-KR").unwrap();
    close_table(&state, info.table_id, true).unwrap();
    spoil(&dir.path().join("profile").join("table-pages.json"));
    let id = open_file(&state, &path).unwrap().table_id;
    assert_eq!(now(&state, id), ("GBK", PageFrom::Texts));
    let page = CodePage::from_label("windows-1251").unwrap();
    let done = set_project_page(&state, page);
    assert_eq!(done.changed, Vec::<u64>::new());
    assert_eq!(now(&state, id), ("GBK", PageFrom::Texts));
}

/// The kept choices of table files do not read: a file that may have a page chosen by hand opens in what its texts
/// say, marked as one that may be shown wrong, as a client's table is. A file opened while they read is not marked.
#[test]
fn a_table_file_opened_while_its_kept_choices_cannot_be_read_is_unsure() {
    let dir = tempfile::tempdir().unwrap();
    let (state, path, info) = loose(dir.path(), &stored("GBK", &CHINESE));
    assert_eq!(told(&info), ("GBK", PageFrom::Texts, false));
    set_pages(&state, &[info.table_id], "EUC-KR").unwrap();
    close_table(&state, info.table_id, true).unwrap();
    spoil(&dir.path().join("profile").join("table-pages.json"));
    let again = open_file(&state, &path).unwrap();
    assert_eq!(told(&again), ("GBK", PageFrom::Texts, true));
}

/// A client's setup does not read: a table of it that may have a page kept by hand opens in what its texts say, marked
/// as one that may be shown wrong, and the project's page leaves it alone. Once the setup reads again, the kept page
/// is the table's.
#[test]
fn a_clients_table_whose_kept_choice_cannot_be_read_is_unsure_and_left_alone() {
    let dir = tempfile::tempdir().unwrap();
    let profile = dir.path().join("profile");
    let files = vec![("Cash.SData", cash_named(&stored("GBK", &CHINESE)))];
    let client = client_of(&dir.path().join("EP6"), &[("data", files)]);
    let setup = {
        let state = state(&profile);
        let id = open(&state, &client).unwrap().id;
        set_table_page(&state, id, entry(&state, id, CASH), Some("Big5")).unwrap();
        crate::legacy::setup::work_of(&state, id)
            .unwrap()
            .join("setup.json")
    };
    let good = std::fs::read(&setup).unwrap();
    spoil(&setup);
    // The studio started again, over the setup that does not read.
    let state = state(&profile);
    let id = open(&state, &client).unwrap().id;
    let at = entry(&state, id, CASH);
    let info = table(&state, id, CASH);
    assert_eq!(told(&info), ("GBK", PageFrom::Texts, true));
    assert!(opens_in(&state, id, at).unwrap().1.unsure);
    let page = CodePage::from_label("windows-1251").unwrap();
    assert_eq!(set_project_page(&state, page).changed, Vec::<u64>::new());
    assert_eq!(now(&state, info.table_id), ("GBK", PageFrom::Texts));
    std::fs::write(&setup, good).unwrap();
    let again = opens_in(&state, id, at).unwrap();
    assert_eq!((again.0.label(), again.1.unsure), ("Big5", false));
}

/// A project with a page of its own is open, and a language file whose texts settle another is imported: it is read in
/// the project's, and the plan says that this may be wrong. A page that shows the same letters is not another.
#[test]
fn the_import_says_when_the_projects_page_is_not_the_one_the_files_texts_tell() {
    let dir = tempfile::tempdir().unwrap();
    let french = stored("windows-1252", &FRENCH);
    let (state, id) = languages(dir.path(), &french, &french);
    let file = dir.path().join("DBMonsterText_GER.SData");
    std::fs::write(&file, names_file(&stored("EUC-KR", &KOREAN))).unwrap();
    let project = |label: &str| {
        let manifest = crate::project::ProjectManifest {
            format_version: crate::project::MANIFEST_VERSION,
            name: "p".to_owned(),
            client_root: dir.path().join("EP8"),
            archives: Vec::new(),
            text_code_page: Some(label.to_owned()),
            created_ms: 0,
            modified_ms: 0,
        };
        let dir = dir.path().join("project");
        crate::commands::project::set_open(&state, &crate::project::Project { dir, manifest })
            .unwrap();
    };
    let plan = || {
        // Another project closes the open tables.
        let open = table(&state, id, USA).table_id;
        let plan = import_plan(&state, open, &[f("monsters")], &file, &TEXTS_ONLY).unwrap();
        (plan.code_page.unwrap(), plan.page_unsure)
    };
    project("windows-1251");
    assert_eq!(plan(), ("windows-1251".to_owned(), true));
    project("EUC-KR");
    assert_eq!(plan(), ("EUC-KR".to_owned(), false));
    std::fs::write(&file, names_file(&french)).unwrap();
    project("windows-1254");
    assert_eq!(
        plan(),
        ("windows-1254".to_owned(), false),
        "the same letters"
    );
}

/// The data file's table and the text file's table of one client, open and both in a page chosen by hand; the second
/// has an edit that is not saved.
fn two_by_hand(dir: &Path) -> (AppState, u64, u64, u64) {
    let one = stored("EUC-KR", &KOREAN[..1]);
    let (state, id) = languages(dir, &one, &one);
    let data = table(&state, id, DATA).table_id;
    let text = table(&state, id, USA).table_id;
    set_pages(&state, &[data], "EUC-KR").unwrap();
    (state, id, data, text)
}

/// Two open tables of one text file, one given back to Automatic while the other has edits and keeps its page: the
/// choice is the file's and stays kept for the other, and the table that was given back says so.
#[test]
fn automatic_for_one_of_two_tables_keeps_the_choice_the_other_still_has() {
    let dir = tempfile::tempdir().unwrap();
    let (state, id, data, text) = two_by_hand(dir.path());
    with_edit(&state, text, |doc| {
        add_monster(doc, "New");
        Ok(())
    })
    .unwrap();
    let at = entry(&state, id, DATA);
    let kept = || {
        let now = of_table(&state, id, at);
        (now.page.label(), now.from)
    };
    let check = |said: &[crate::legacy::route::pages::PageChange]| {
        assert_eq!((said[0].table_id, &said[0].why), (data, &None), "{said:?}");
        let why = said[0].not_kept.as_deref().unwrap_or_default();
        assert!(why.contains("still kept"), "{said:?}");
        assert!(said[1].why.is_some(), "{said:?}");
        assert_ne!(now(&state, data).1, PageFrom::Table);
        assert_eq!(now(&state, text), ("EUC-KR", PageFrom::Table));
        assert_eq!(kept(), ("EUC-KR", PageFrom::Table));
    };
    check(&reset_pages(&state, &[data]));
    // The same from the client's own list of tables.
    set_pages(&state, &[data], "EUC-KR").unwrap();
    check(&set_table_page(&state, id, at, None).unwrap().tables);
}

/// Undo gives two tables of one text file two pages, one of them by hand: the file has one choice, the one by hand,
/// whichever table is named last. Nor does the Undo of one table take away the choice another still shows.
#[test]
fn an_undo_over_two_tables_of_one_text_file_keeps_the_page_by_hand() {
    let dir = tempfile::tempdir().unwrap();
    let (state, id, data, text) = two_by_hand(dir.path());
    let at = entry(&state, id, DATA);
    let kept = || {
        let now = of_table(&state, id, at);
        (now.page.label(), now.from)
    };
    let was = |id: u64, label: &str| (id, label.to_owned());
    let (by_hand, plain) = ((PageFrom::Table, false), (PageFrom::Default, false));
    let pages = [was(data, "EUC-KR"), was(text, "windows-1252")];
    assert_eq!(
        put_pages(&state, &pages, Some(&[by_hand, plain])).unwrap(),
        None
    );
    assert_eq!(kept(), ("EUC-KR", PageFrom::Table));
    set_pages(&state, &[data], "EUC-KR").unwrap();
    let pages = [was(text, "windows-1252")];
    put_pages(&state, &pages, Some(&[plain])).unwrap();
    assert_eq!(now(&state, data), ("EUC-KR", PageFrom::Table));
    assert_eq!(kept(), ("EUC-KR", PageFrom::Table));
}

/// A client and a server with one made-up quest file, its first quest named in Korean, and the client's entry of it.
fn korean_quests() -> (crate::legacy::pairs_tests::Fixture, usize) {
    let name = stored("EUC-KR", &KOREAN[..1]).remove(0);
    let file = npc_quest(2, |file| file.quests[0].texts[0].clone_from(&name)).write();
    let made = fixture(file.clone(), file, false);
    let at = entry(&made.state, made.id, QUEST_FILE);
    (made, at)
}

/// The page and the guess a pair's answer tells the window, by the names the window reads.
fn page_told(state: &pairs::PairState) -> (String, bool) {
    let sent = serde_json::to_value(state).unwrap();
    let page = sent["codePage"].as_str().unwrap_or("not told").to_owned();
    (page, sent["pageUnsure"].as_bool().unwrap_or_default())
}

/// The pairing says which page its texts are read and written in, and when that is a guess.
#[test]
fn the_pairing_says_its_page_and_whether_it_is_a_guess() {
    let (made, at) = korean_quests();
    let opened = pairs::open(&made.state, made.id, PairKind::NpcQuest).unwrap();
    assert_eq!(page_told(&opened.state), ("windows-1252".to_owned(), true));
    pairs::close(opened.pair);
    set_table_page(&made.state, made.id, at, Some("EUC-KR")).unwrap();
    let opened = pairs::open(&made.state, made.id, PairKind::NpcQuest).unwrap();
    assert_eq!(page_told(&opened.state), ("EUC-KR".to_owned(), false));
    pairs::close(opened.pair);
}

/// A pair that is open while a page is chosen for its table: without edits it is read again in that page the next time
/// it is asked for, as the same pair.
#[test]
fn a_page_chosen_after_a_pair_was_opened_is_the_pairs_when_it_has_no_edits() {
    let (made, at) = korean_quests();
    let first = pairs::open(&made.state, made.id, PairKind::NpcQuest).unwrap();
    set_table_page(&made.state, made.id, at, Some("EUC-KR")).unwrap();
    let again = pairs::open(&made.state, made.id, PairKind::NpcQuest).unwrap();
    assert_eq!(again.pair, first.pair);
    let (client, server) = quest_row(again.pair, 0);
    assert!(client.iter().any(|t| t == KOREAN[0]), "client: {client:?}");
    assert!(server.iter().any(|t| t == KOREAN[0]), "server: {server:?}");
    assert_eq!(page_told(&again.state), ("EUC-KR".to_owned(), false));
    pairs::close(again.pair);
}

/// A file the studio itself writes anew keeps the page chosen for it by hand: a backup put in its place is the same
/// table as its user sees it, and opens in the page they chose.
#[test]
fn a_backup_put_back_keeps_the_page_chosen_for_its_file() {
    let dir = tempfile::tempdir().unwrap();
    let (state, path, info) = loose(dir.path(), &stored("GBK", &CHINESE));
    let backup = dir.path().join("Cash.SData.bak");
    std::fs::write(&backup, cash_named(&stored("GBK", &CHINESE[1..]))).unwrap();
    set_pages(&state, &[info.table_id], "EUC-KR").unwrap();
    crate::commands::table_backups::put_back(&state, info.table_id, &backup, false).unwrap();
    assert_eq!(
        std::fs::read(&path).unwrap(),
        std::fs::read(&backup).unwrap()
    );
    let again = open_file(&state, &path).unwrap();
    assert_eq!(told(&again), ("EUC-KR", PageFrom::Table, false));
}

/// So does a paired save that writes the server's file, and the Undo that puts it back.
#[test]
fn a_paired_save_into_the_servers_file_keeps_the_page_chosen_for_that_file() {
    let (made, _) = korean_quests();
    let server = made.data.join("NpcQuest.SData");
    let opened = open_file(&made.state, &server).unwrap();
    set_pages(&made.state, &[opened.table_id], "EUC-KR").unwrap();
    close_table(&made.state, opened.table_id, true).unwrap();
    let pair = pairs::open(&made.state, made.id, PairKind::NpcQuest)
        .unwrap()
        .pair;
    pairs::set(pair, pairs::Side::Both, &experience(0, 0), "42").unwrap();
    let before = made.server_file();
    pairs::save(&made.state, pair).unwrap();
    pairs::close(pair);
    assert_ne!(made.server_file(), before);
    let again = open_file(&made.state, &server).unwrap();
    assert_eq!(told(&again), ("EUC-KR", PageFrom::Table, false));
    close_table(&made.state, again.table_id, true).unwrap();
}

/// A value used from the other side is that side's text as the pair read it then. The table gets another page and the
/// pair is read again with its edits: the used value is not put into tables read in the new page, where its letters
/// would be other bytes. It is named among what was left, and used again it is the server's bytes.
#[test]
fn a_value_used_before_a_page_was_chosen_is_not_put_into_tables_read_in_the_new_page() {
    use studio_formats::sdata::npc_quest::NpcQuestFile;
    let name = stored("EUC-KR", &KOREAN[..1]).remove(0);
    let client = npc_quest(1, |_| ()).write();
    let server = npc_quest(1, |q| q.groups[0][0].texts[0].clone_from(&name)).write();
    let made = fixture(client, server, false);
    let at = entry(&made.state, made.id, QUEST_FILE);
    let opened = pairs::open(&made.state, made.id, PairKind::NpcQuest).unwrap();
    let found = &opened.state.differences[0];
    let mut path = found.list.clone();
    path.extend([Step::Index(found.row.unwrap()), Step::Field("name".into())]);
    let used = pairs::use_value(opened.pair, pairs::Side::Server, &path).unwrap();
    assert_eq!((used.edits.len(), used.all), (1, 0));
    set_table_page(&made.state, made.id, at, Some("EUC-KR")).unwrap();
    let kept = pairs::renew(&made.state, opened.pair, true).unwrap();
    assert_eq!(kept.edits.len(), 0, "{:?}", kept.left);
    assert_eq!(kept.left.len(), 1);
    assert!(kept.left[0].contains("code page"), "{:?}", kept.left);
    assert_eq!(kept.all, 1, "the two sides differ as the files do");
    pairs::use_value(opened.pair, pairs::Side::Server, &path).unwrap();
    pairs::save(&made.state, opened.pair).unwrap();
    let saved = NpcQuestFile::parse(&made.client_file()).unwrap();
    let got = &saved.groups[0][0].texts[0];
    let plain = |text: &[u8]| text.strip_suffix(&[0]).unwrap_or(text).to_vec();
    assert_eq!(plain(got), plain(&name));
    pairs::close(opened.pair);
}

/// A pair with edits keeps them when a page is chosen for its table: its save is refused in words that say so, asked
/// for again it says so too, and once read again with its edits it is saved.
#[test]
fn a_page_chosen_after_a_pair_was_edited_refuses_its_save_until_it_is_read_again() {
    let (made, at) = korean_quests();
    let pair = pairs::open(&made.state, made.id, PairKind::NpcQuest)
        .unwrap()
        .pair;
    pairs::set(pair, pairs::Side::Both, &experience(0, 0), "42").unwrap();
    let before = (made.server_file(), made.client_file());
    set_table_page(&made.state, made.id, at, Some("EUC-KR")).unwrap();
    let refused = pairs::save(&made.state, pair).unwrap_err();
    assert!(refused.message.contains("code page"), "{refused:?}");
    assert_eq!((made.server_file(), made.client_file()), before);
    let kept = pairs::renew(&made.state, pair, true).unwrap();
    assert_eq!((kept.edits.len(), kept.stale), (1, None));
    // Another page while it is edited, and the pair asked for before it is saved.
    set_table_page(&made.state, made.id, at, None).unwrap();
    let asked = pairs::open(&made.state, made.id, PairKind::NpcQuest).unwrap();
    assert_eq!((asked.pair, asked.state.edits.len()), (pair, 1));
    let why = asked.state.stale.unwrap_or_default();
    assert!(why.contains("code page"), "{why}");
    pairs::renew(&made.state, pair, true).unwrap();
    pairs::save(&made.state, pair).unwrap();
    assert_eq!(experience_in(&made.server_file(), 0, 0), 42);
    pairs::close(pair);
}
