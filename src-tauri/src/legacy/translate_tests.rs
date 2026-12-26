//! The translator's sheet in an open client ([`super::translate`]): a table's languages beside each other, and typed
//! texts going into the change list as one change, into each language's own file and no other, or not at all.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::collections::BTreeMap;

use studio_formats::sdata::envelope;
use studio_formats::sdata::item::{EP54_RECORD, ItemFile, ItemRecord};
use studio_formats::tables::Step;

use super::changes_tests::kept;
use super::route::ep8_tests::{ep8, names};
use super::route::tests::{client_of, entry};
use super::route::{self};
use super::tables_tests::{DATA, GER, USA, ep8_client, f, opened, replaces, table};
use super::translate::{Checked, Sheet, TextEdit, apply, sheet};
use crate::commands::tables::with_edit;
use crate::state::AppState;

const ITEMS: &str = r"Item\Item.SData";

/// What the sheet showed of each language.
fn seen(sheet: &Sheet) -> BTreeMap<usize, String> {
    (sheet.languages.iter().map(|l| (l.entry, l.seen.clone()))).collect()
}

/// The text of language `at` in the sheet's first row.
fn first(sheet: &Sheet, at: usize) -> &str {
    sheet.languages[at].texts[0].as_deref().unwrap()
}

fn edit(sheet: &Sheet, language: usize, text: &str) -> TextEdit {
    TextEdit {
        entry: sheet.languages[language].entry,
        id: sheet.cells[0].id.clone(),
        text: text.to_owned(),
    }
}

fn put(state: &AppState, id: u64, at: usize, sheet: &Sheet, edits: &[TextEdit]) -> Checked {
    apply(state, id, at, edits, &seen(sheet), true).unwrap()
}

#[test]
fn a_tables_languages_stand_beside_each_other_under_one_name() {
    let dir = tempfile::tempdir().unwrap();
    let (state, id) = opened(dir.path(), &ep8_client());
    let found = sheet(&state, id, entry(&state, id, DATA)).unwrap();
    let languages: Vec<&str> = found
        .languages
        .iter()
        .map(|l| l.language.as_str())
        .collect();
    assert_eq!(languages, ["USA", "GER"]);
    assert_eq!(found.cells.len(), 1, "{:?}", found.cells);
    assert_eq!((first(&found, 0), first(&found, 1)), ("Wolf", "Wolf (de)"));
    assert_eq!(found.languages[1].bytes, [9]);
    assert!(
        found
            .languages
            .iter()
            .all(|l| l.locked.is_empty() && l.read_only.is_none())
    );
    // Asked by one of its text files, it is the same sheet.
    let by_text = sheet(&state, id, entry(&state, id, GER)).unwrap();
    assert_eq!(seen(&by_text), seen(&found));
}

#[test]
fn a_typed_text_goes_into_its_languages_file_alone_as_one_change() {
    let dir = tempfile::tempdir().unwrap();
    let (state, id) = opened(dir.path(), &ep8_client());
    let (data, usa, ger) = (
        entry(&state, id, DATA),
        entry(&state, id, USA),
        entry(&state, id, GER),
    );
    let before = |at| route::bytes_now(&state, id, at).unwrap();
    let (data_was, usa_was) = (before(data), before(usa));
    let found = sheet(&state, id, data).unwrap();

    // A check stages nothing and says what would change.
    let typed = [edit(&found, 1, "Wolf (neu)")];
    let checked = apply(&state, id, data, &typed, &seen(&found), false).unwrap();
    assert!(
        checked.refused.is_empty() && checked.staged.is_none(),
        "{:?}",
        checked.refused
    );
    assert_eq!(checked.changes.len(), 1);
    let change = &checked.changes[0];
    assert_eq!(
        (change.before.as_str(), change.after.as_str()),
        ("Wolf (de)", "Wolf (neu)")
    );
    assert_eq!((change.bytes_before, change.bytes_after), (9, 10));
    assert!(replaces(&kept(&state, id)).is_empty());

    let done = put(&state, id, data, &found, &typed);
    assert!(
        done.refused.is_empty() && done.staged.is_some(),
        "{:?}",
        done.refused
    );
    let staged: Vec<usize> = replaces(&kept(&state, id))
        .into_iter()
        .map(|(e, _)| e)
        .collect();
    assert_eq!(staged, [ger]);
    assert_eq!((before(data), before(usa)), (data_was, usa_was));
    let again = sheet(&state, id, data).unwrap();
    assert_eq!((first(&again, 0), first(&again, 1)), ("Wolf", "Wolf (neu)"));

    // The same text typed again changes nothing and stages nothing.
    let same = put(&state, id, data, &again, &[edit(&again, 1, "Wolf (neu)")]);
    assert!(same.refused.is_empty() && same.staged.is_none() && same.changes.is_empty());
}

#[test]
fn a_letter_the_page_cannot_hold_refuses_every_language_and_stages_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let (state, id) = opened(dir.path(), &ep8_client());
    let data = entry(&state, id, DATA);
    let found = sheet(&state, id, data).unwrap();
    // English's text is fine; German's has a letter Western European has no byte for.
    let typed = [edit(&found, 0, "Grey wolf"), edit(&found, 1, "Wi\u{142}k")];
    let done = put(&state, id, data, &found, &typed);
    assert_eq!(done.refused.len(), 1, "{:?}", done.refused);
    assert!(
        done.refused[0].why.contains('\u{142}'),
        "{}",
        done.refused[0].why
    );
    assert!(done.staged.is_none() && done.files.is_empty());
    assert!(replaces(&kept(&state, id)).is_empty());
    let again = sheet(&state, id, data).unwrap();
    assert_eq!((first(&again, 0), first(&again, 1)), ("Wolf", "Wolf (de)"));
}

#[test]
fn texts_typed_on_a_sheet_that_is_no_longer_the_files_are_refused() {
    let dir = tempfile::tempdir().unwrap();
    let (state, id) = opened(dir.path(), &ep8_client());
    let data = entry(&state, id, DATA);
    let old = sheet(&state, id, data).unwrap();
    let first_change = put(&state, id, data, &old, &[edit(&old, 1, "Wolf (eins)")]);
    assert!(first_change.staged.is_some());
    // One text sent twice in one change is refused whole, and nothing more is staged for it.
    let fresh = sheet(&state, id, data).unwrap();
    let both = [edit(&fresh, 1, "Wolf (a)"), edit(&fresh, 1, "Wolf (b)")];
    let twice = put(&state, id, data, &fresh, &both);
    assert_eq!(twice.refused.len(), 1, "{:?}", twice.refused);
    assert!(twice.refused[0].why.contains("sent twice") && twice.staged.is_none());
    assert_eq!(first(&sheet(&state, id, data).unwrap(), 1), "Wolf (eins)");
    // The sheet read before that change is not what German's file is now.
    let late = put(&state, id, data, &old, &[edit(&old, 1, "Wolf (zwei)")]);
    assert_eq!(late.refused.len(), 1);
    assert!(
        late.refused[0].why.contains("changed since"),
        "{}",
        late.refused[0].why
    );
    assert_eq!(first(&sheet(&state, id, data).unwrap(), 1), "Wolf (eins)");
    // English was not touched by it, and still takes a text from the old sheet.
    let english = put(&state, id, data, &old, &[edit(&old, 0, "Grey wolf")]);
    assert!(
        english.refused.is_empty() && english.staged.is_some(),
        "{:?}",
        english.refused
    );
}

#[test]
fn a_language_open_as_a_table_with_unsaved_changes_is_not_written_under_it() {
    let dir = tempfile::tempdir().unwrap();
    let (state, id) = opened(dir.path(), &ep8_client());
    let data = entry(&state, id, DATA);
    let found = sheet(&state, id, data).unwrap();
    let open = table(&state, id, GER);
    let name = [f("monsters"), Step::Index(0), f("display_name")];
    with_edit(&state, open.table_id, |doc| {
        Ok(doc.session.set(&name, "Typed in the table")?)
    })
    .unwrap();
    let done = put(&state, id, data, &found, &[edit(&found, 1, "Wolf (neu)")]);
    assert_eq!(done.refused.len(), 1);
    assert!(
        done.refused[0].why.contains("not saved"),
        "{}",
        done.refused[0].why
    );
    assert!(replaces(&kept(&state, id)).is_empty());
}

/// An Episode 5 `Item.SData` with two items of group 1.
fn old_items() -> Vec<u8> {
    let item = |name: &[u8], id: u8| {
        let mut fixed = vec![0u8; EP54_RECORD];
        (fixed[0], fixed[1], fixed[14], fixed[15]) = (1, id, 1, 1);
        ItemRecord {
            texts: [[name, b"\0"].concat(), b"A blade\0".to_vec()],
            fixed,
        }
    };
    let file = ItemFile {
        record: EP54_RECORD,
        groups: vec![vec![item(b"Sword", 1), item(b"Axe", 2)]],
    };
    envelope::seal(&file.write()).unwrap()
}

#[test]
fn an_older_clients_table_is_a_sheet_of_one_language_and_takes_texts_the_same_way() {
    let dir = tempfile::tempdir().unwrap();
    let (state, id) = opened(dir.path(), &[("Item", vec![("Item.SData", old_items())])]);
    let items = entry(&state, id, ITEMS);
    let found = sheet(&state, id, items).unwrap();
    assert_eq!(found.languages.len(), 1);
    assert_eq!(found.languages[0].language, "");
    // Two items, each a name and a description, found by group and number.
    let names: Vec<(&str, &str)> = (found.cells.iter())
        .map(|c| (c.record.as_str(), c.field.as_str()))
        .collect();
    assert_eq!(names.len(), 4, "{names:?}");
    assert_eq!(
        names,
        [
            ("1:1", "name"),
            ("1:1", "description"),
            ("1:2", "name"),
            ("1:2", "description")
        ]
    );
    let sword = (found.cells.iter())
        .position(|c| c.field == "name")
        .unwrap();
    assert_eq!(found.languages[0].texts[sword].as_deref(), Some("Sword"));
    let typed = TextEdit {
        entry: items,
        id: found.cells[sword].id.clone(),
        text: "Schwert".to_owned(),
    };
    let done = put(&state, id, items, &found, &[typed]);
    assert!(
        done.refused.is_empty() && done.staged.is_some(),
        "{:?}",
        done.refused
    );
    let again = sheet(&state, id, items).unwrap();
    assert_eq!(again.languages[0].texts[sword].as_deref(), Some("Schwert"));
    // Every other text is what it was.
    let others = |s: &Sheet| -> Vec<Option<String>> {
        let texts = s.languages[0].texts.iter().enumerate();
        texts
            .filter(|(i, _)| *i != sword)
            .map(|(_, t)| t.clone())
            .collect()
    };
    assert_eq!(others(&again), others(&found));
}

/// A monster text file with a row for each of `rows`.
fn names_of(rows: &[(i64, &str)]) -> Vec<u8> {
    let mut out = names(b"");
    // The header, then the count and the rows.
    out.truncate(out.len() - (4 + 8 + 4));
    out.extend_from_slice(&(rows.len() as u32).to_le_bytes());
    for (id, name) in rows {
        out.extend_from_slice(&id.to_le_bytes());
        out.extend_from_slice(&(name.len() as u32).to_le_bytes());
        out.extend_from_slice(name.as_bytes());
    }
    out
}

/// A client's languages: each folder's name with its files, by name.
type Languages = Vec<(&'static str, Vec<(&'static str, Vec<u8>)>)>;

/// Five monsters in three languages: German lacks a row, has an empty name, English's own name and another mark;
/// French has only the first.
fn three_languages() -> Languages {
    let ids: Vec<[i64; 5]> = (0..5).map(|id| [id, 100, 1, 0, 1]).collect();
    let ids: Vec<&[i64]> = ids.iter().map(|r| r.as_slice()).collect();
    let data = ep8(&["id", "hp", "level", "only_ep8", "image"], &ids);
    let usa = [
        (0, "Wolf"),
        (1, "Bear"),
        (2, "{name}'s fox"),
        (3, "Owl"),
        (4, "Stag"),
    ];
    let ger = [
        (0, "Wolf (de)"),
        (1, ""),
        (2, "Fuchs von {wer}"),
        (3, "Owl"),
    ];
    vec![(
        "BinarySData",
        vec![
            ("DBMonsterData.SData", data),
            ("DBMonsterText_USA.SData", names_of(&usa)),
            ("DBMonsterText_GER.SData", names_of(&ger)),
            ("DBMonsterText_FRC.SData", names_of(&[(0, "Loup")])),
        ],
    )]
}

#[test]
fn every_language_of_a_table_is_a_column_and_a_record_without_a_row_takes_a_text() {
    let dir = tempfile::tempdir().unwrap();
    let (state, id) = opened(dir.path(), &three_languages());
    let data = entry(&state, id, DATA);
    let found = sheet(&state, id, data).unwrap();
    let languages: Vec<&str> = found
        .languages
        .iter()
        .map(|l| l.language.as_str())
        .collect();
    assert_eq!(languages, ["USA", "FRC", "GER"]);
    assert_eq!(found.cells.len(), 5);
    let german: Vec<&str> = found.languages[2]
        .texts
        .iter()
        .map(|t| t.as_deref().unwrap())
        .collect();
    assert_eq!(german, ["Wolf (de)", "", "Fuchs von {wer}", "Owl", ""]);
    assert_eq!(found.languages[0].marks[&2], ["{name}"]);
    assert_eq!(found.languages[2].marks[&2], ["{wer}"]);
    // Monster 4 has no row in German's file: a name typed for it is taken, and French's file is not touched.
    let french = route::bytes_now(&state, id, found.languages[1].entry).unwrap();
    let typed = TextEdit {
        entry: found.languages[2].entry,
        id: found.cells[4].id.clone(),
        text: "Hirsch".to_owned(),
    };
    let done = put(&state, id, data, &found, &[typed]);
    assert!(
        done.refused.is_empty() && done.staged.is_some(),
        "{:?}",
        done.refused
    );
    let again = sheet(&state, id, data).unwrap();
    assert_eq!(again.languages[2].texts[4].as_deref(), Some("Hirsch"));
    assert_eq!(again.languages[2].texts[..4], found.languages[2].texts[..4]);
    assert_eq!(
        route::bytes_now(&state, id, found.languages[1].entry).unwrap(),
        french
    );
}

/// Writes the made-up three-language client into the folder `STUDIO_SCRATCH_CLIENT` names, to look at the sheet's
/// languages in the window. Nothing seen with it is a run on a real Episode 8 client.
#[test]
#[ignore = "writes a made-up client into the folder STUDIO_SCRATCH_CLIENT names"]
fn a_made_up_client_of_three_languages_for_the_window() {
    let dir = std::env::var_os("STUDIO_SCRATCH_CLIENT").expect("STUDIO_SCRATCH_CLIENT is not set");
    let sah = client_of(std::path::Path::new(&dir), &three_languages());
    assert!(sah.is_file());
}

const MESSAGES: &str = r"Sys\sysmsg-uni.txt";

/// A message file as the clients ship it: UTF-16 with its mark, CR LF, tabs between a number and its text.
fn message_file(text: &str) -> Vec<u8> {
    let units = text.encode_utf16().flat_map(u16::to_le_bytes);
    [0xFF, 0xFE].into_iter().chain(units).collect()
}

const MESSAGE_TEXT: &str = "// system\r\n1\t\t\"Hello <name>\"\r\n2\t\"say \"hi\"\"\r\n\r\n3     \t\"Level {lv}\\nreached\"\r\n";

#[test]
fn the_message_file_is_a_sheet_and_a_typed_message_changes_its_own_line_alone() {
    let dir = tempfile::tempdir().unwrap();
    let files = vec![("Sys", vec![("sysmsg-uni.txt", message_file(MESSAGE_TEXT))])];
    let (state, id) = opened(dir.path(), &files);
    let at = entry(&state, id, MESSAGES);
    let found = sheet(&state, id, at).unwrap();
    let only = &found.languages[0];
    assert_eq!((found.languages.len(), only.language.as_str()), (1, ""));
    assert!(only.page.starts_with("UTF-16"), "{}", only.page);
    let ids: Vec<&str> = found.cells.iter().map(|c| c.id.as_str()).collect();
    assert_eq!(ids, ["1", "2", "3"]);
    // The line with a quote inside its text is shown and cannot be typed into.
    assert_eq!(only.locked.keys().copied().collect::<Vec<_>>(), [1]);
    assert_eq!(only.marks[&0], ["<name>"]);
    assert_eq!(only.marks[&2], ["{lv}", "\\n"]);
    // Two bytes a letter in this file.
    assert_eq!(only.bytes[0], 24);

    let typed = |n: usize, text: &str| TextEdit {
        entry: at,
        id: found.cells[n].id.clone(),
        text: text.to_owned(),
    };
    // A quote, and a text for the locked line, refuse the change whole.
    let bad = put(
        &state,
        id,
        at,
        &found,
        &[typed(0, "Hi \"you\""), typed(2, "fine")],
    );
    assert_eq!(bad.refused.len(), 1, "{:?}", bad.refused);
    assert!(bad.staged.is_none() && replaces(&kept(&state, id)).is_empty());
    let locked = put(&state, id, at, &found, &[typed(1, "x")]);
    assert_eq!(locked.refused.len(), 1);

    // Any letter is held: the file is UTF-16. Every other line keeps its bytes.
    let new = "Witaj <name> \u{142}\u{d55c}";
    let done = put(&state, id, at, &found, &[typed(0, new)]);
    assert!(
        done.refused.is_empty() && done.staged.is_some(),
        "{:?}",
        done.refused
    );
    assert_eq!(done.changes[0].bytes_after, 2 * new.encode_utf16().count());
    let now = route::bytes_now(&state, id, at).unwrap();
    assert_eq!(
        now,
        message_file(&MESSAGE_TEXT.replace("Hello <name>", new))
    );
    let again = sheet(&state, id, at).unwrap();
    assert_eq!(again.languages[0].texts[0].as_deref(), Some(new));
    assert_eq!(again.languages[0].texts[1..], only.texts[1..]);
    // The file says its own encoding, so another code page for the client is the same sheet: a text typed beside
    // it before the page was chosen still goes in.
    route::page_of::choose(&state, id, Some("windows-1252")).unwrap();
    let after = sheet(&state, id, at).unwrap();
    assert_eq!(after.languages[0].seen, again.languages[0].seen);
    assert!(!after.languages[0].page_unsure);
    let kept = put(&state, id, at, &again, &[typed(2, "Level {lv}")]);
    assert!(
        kept.refused.is_empty() && kept.staged.is_some(),
        "{:?}",
        kept.refused
    );
}

#[test]
fn a_message_file_without_a_mark_is_read_in_the_text_page_and_says_when_nobody_chose_it() {
    let dir = tempfile::tempdir().unwrap();
    // Two bytes that are one Korean letter in 949 and two letters in windows-1252, and not UTF-8.
    let bytes = b"1\t\"\xC0\xCC\"\r\n".to_vec();
    let files = vec![("Sys", vec![("sysmsg-uni.txt", bytes.clone())])];
    let (state, id) = opened(dir.path(), &files);
    let at = entry(&state, id, MESSAGES);
    let korean = sheet(&state, id, at).unwrap();
    let only = &korean.languages[0];
    // Nothing chose a page: the text files' fallback reads it, as the text tab does, and the sheet says so.
    assert_eq!(only.texts[0].as_deref(), Some("\u{c774}"));
    assert!(only.page_unsure, "{}", only.page);

    route::page_of::choose(&state, id, Some("windows-1252")).unwrap();
    let western = sheet(&state, id, at).unwrap();
    let chosen = &western.languages[0];
    assert_eq!(chosen.texts[0].as_deref(), Some("\u{c0}\u{cc}"));
    assert!(!chosen.page_unsure);
    assert_ne!(chosen.seen, only.seen, "the same bytes in another page");

    // A text typed beside the first reading is not put into the second: nothing is staged, the file is as it was.
    let typed = TextEdit {
        entry: at,
        id: korean.cells[0].id.clone(),
        text: "\u{d55c}".to_owned(),
    };
    let late = put(&state, id, at, &korean, &[typed]);
    assert_eq!(late.refused.len(), 1, "{:?}", late.refused);
    assert!(late.refused[0].why.contains("changed since"));
    assert!(late.staged.is_none());
    assert_eq!(route::bytes_now(&state, id, at).unwrap(), bytes);

    // Typed beside the page it is read in, a letter of that page is written in it and every other byte stays.
    let typed = TextEdit {
        entry: at,
        id: western.cells[0].id.clone(),
        text: "\u{e9}".to_owned(),
    };
    let done = put(&state, id, at, &western, &[typed]);
    assert!(
        done.refused.is_empty() && done.staged.is_some(),
        "{:?}",
        done.refused
    );
    assert_eq!(
        route::bytes_now(&state, id, at).unwrap(),
        b"1\t\"\xE9\"\r\n"
    );
}
