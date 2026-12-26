//! A typed value is written only into the row it was typed for. The page names a row by its place in the list, and a
//! place can hold another row by the time the value arrives: rows were removed and added (the count can be the same
//! again), an Undo ran, another window part edited the table. The check is made under the same lock as the write, on
//! what the page saw ([`Seen`]): a refusal changes nothing, and the value typed for a row that did not move is taken
//! whatever else changed.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::path::Path;

use studio_formats::sdata::item::{EP64_RECORD, ItemFile, ItemRecord};
use studio_formats::tables::Step;
use studio_formats::tables::session::CellKind;

use super::{
    Seen, batch, clear_labelled, insert_like_seen, paste_labelled, remove_rows_seen, rows_labelled,
    seen_of, set, with_doc,
};
use crate::commands::table_files::open_file;
use crate::error::CommandError;
use crate::state::AppState;
use studio_formats::tables::session::{Block, Span};

fn state(dir: &Path) -> AppState {
    let mut state = AppState::default();
    state.profile = Some(dir.join("profile"));
    state
}

/// Sword 1:1, Axe 1:2 and Bow 1:3, of required level 11, 12 and 13.
fn items() -> Vec<u8> {
    let item = |name: &[u8], id: u8| {
        let mut fixed = vec![0u8; EP64_RECORD];
        (fixed[0], fixed[1], fixed[4], fixed[14], fixed[15]) = (1, id, 10 + id, 1, 1);
        ItemRecord {
            texts: [[name, b"\0"].concat(), vec![0]],
            fixed,
        }
    };
    let file = ItemFile {
        record: EP64_RECORD,
        groups: vec![vec![item(b"Sword", 1), item(b"Axe", 2), item(b"Bow", 3)]],
    };
    file.write()
}

fn opened(state: &AppState, dir: &Path) -> u64 {
    let path = dir.join("Item.SData");
    std::fs::write(&path, items()).unwrap();
    open_file(state, &path).unwrap().table_id
}

fn list() -> Vec<Step> {
    vec![Step::Field("items".to_owned())]
}

fn cell(row: usize, field: &str) -> Vec<Step> {
    vec![
        Step::Field("items".to_owned()),
        Step::Index(row),
        Step::Field(field.to_owned()),
    ]
}

/// The text each row shows in `field`, in the list's order.
fn shown(state: &AppState, table: u64, field: &str) -> Vec<String> {
    with_doc(state, table, |doc| {
        let view = doc.session.view_sorted(&list(), 0, 100, "", &[], None)?;
        let at = view.columns.iter().position(|c| c.key == field).unwrap();
        Ok(view.rows.iter().map(|r| r.cells[at].text.clone()).collect())
    })
    .unwrap()
}

/// What the page saw when the editor of a value showing `old` opened.
fn seen(state: &AppState, table: u64, old: &str) -> Seen {
    with_doc(state, table, |doc| Ok(seen_of(doc, Some(old)))).unwrap()
}

fn counters(state: &AppState, table: u64) -> (u64, u64, bool) {
    with_doc(state, table, |doc| {
        let s = &doc.session;
        Ok((s.revision(), s.shape(), s.dirty()))
    })
    .unwrap()
}

fn code(refused: Result<super::TableState, CommandError>) -> &'static str {
    refused.expect_err("the stale value was written").code
}

#[test]
fn a_value_typed_for_a_row_is_refused_once_another_row_sits_at_its_place_with_the_row_count_the_same()
 {
    let dir = tempfile::tempdir().unwrap();
    let state = state(dir.path());
    let table = opened(&state, dir.path());
    assert_eq!(shown(&state, table, "required_level"), ["11", "12", "13"]);
    // The editor opens on the Sword's level.
    let typed_for = seen(&state, table, "11");

    // Meanwhile the Sword is removed and another row added: three rows again, the Axe at place 0.
    remove_rows_seen(&state, table, &list(), &[0], None).unwrap();
    insert_like_seen(&state, table, &list(), (None, Some(1), None), &[], None).unwrap();
    let before = shown(&state, table, "required_level");
    assert_eq!(before.len(), 3, "the count the page compares is the same");
    assert_eq!(before[0], "12", "the Axe sits where the Sword was");
    let was = counters(&state, table);

    let refused = set(&state, table, &cell(0, "required_level"), "70", &typed_for);
    assert_eq!(code(refused), "rows_moved");
    assert_eq!(
        shown(&state, table, "required_level"),
        before,
        "nothing was written"
    );
    assert_eq!(
        counters(&state, table),
        was,
        "a refusal counts as no change"
    );
}

#[test]
fn a_value_typed_over_one_that_changed_meanwhile_is_refused_and_names_what_is_there_now() {
    let dir = tempfile::tempdir().unwrap();
    let state = state(dir.path());
    let table = opened(&state, dir.path());
    let level = cell(0, "required_level");
    let typed_for = seen(&state, table, "11");
    // Another part of the window (a pull from the database, another pane) sets it to 20.
    let other = seen(&state, table, "11");
    set(&state, table, &level, "20", &other).unwrap();
    let was = counters(&state, table);

    let refused = set(&state, table, &level, "70", &typed_for).unwrap_err();
    assert_eq!(refused.code, "value_changed");
    assert!(
        refused.message.contains("nothing was changed"),
        "{}",
        refused.message
    );
    assert_eq!(shown(&state, table, "required_level"), ["20", "12", "13"]);
    assert_eq!(counters(&state, table), was);
}

#[test]
fn a_value_typed_while_another_cell_was_written_is_taken_its_row_did_not_move() {
    let dir = tempfile::tempdir().unwrap();
    let state = state(dir.path());
    let table = opened(&state, dir.path());
    // Tab from one cell to the next: the second editor opens before the first commit is in.
    let first = seen(&state, table, "11");
    let second = seen(&state, table, "12");
    set(&state, table, &cell(0, "required_level"), "70", &first).unwrap();
    set(&state, table, &cell(1, "required_level"), "71", &second).unwrap();
    assert_eq!(shown(&state, table, "required_level"), ["70", "71", "13"]);
}

/// A row's values taken across from another client are written on the bare revision the row was read at: any
/// change of the table since refuses them, where a row's place alone would let them through.
#[test]
fn values_written_on_a_bare_revision_are_refused_once_anything_of_the_table_changed() {
    let dir = tempfile::tempdir().unwrap();
    let state = state(dir.path());
    let table = opened(&state, dir.path());
    let row = vec![Step::Field("items".to_owned()), Step::Index(0)];
    let edits = [studio_formats::tables::session::FieldEdit {
        path: vec![Step::Field("required_level".to_owned())],
        text: "50".to_owned(),
    }];
    let read_at = Seen::Revision(counters(&state, table).0);
    let by_place = seen_now(&state, table);
    // Another value of the table changes after the row was read.
    let first = seen(&state, table, "12");
    set(&state, table, &cell(1, "required_level"), "71", &first).unwrap();
    let was = counters(&state, table);
    let refused = super::set_fields(&state, table, &row, &edits, Some(&read_at)).unwrap_err();
    assert_eq!(refused.code, "conflict", "{}", refused.message);
    assert_eq!(shown(&state, table, "required_level"), ["11", "71", "13"]);
    assert_eq!(counters(&state, table), was);
    // The same write named by its row's place is taken: its row did not move. That is the typed cell's rule, and
    // why a reviewed transfer does not use it.
    super::set_fields(&state, table, &row, &edits, Some(&by_place)).unwrap();
    assert_eq!(shown(&state, table, "required_level"), ["50", "71", "13"]);
    // Read again, the bare revision is taken.
    let again = Seen::Revision(counters(&state, table).0);
    let edits = [studio_formats::tables::session::FieldEdit {
        path: vec![Step::Field("required_level".to_owned())],
        text: "51".to_owned(),
    }];
    super::set_fields(&state, table, &row, &edits, Some(&again)).unwrap();
    assert_eq!(shown(&state, table, "required_level"), ["51", "71", "13"]);
}

#[test]
fn rows_taken_out_and_put_back_by_undo_still_refuse_what_was_typed_before_and_take_it_typed_again()
{
    let dir = tempfile::tempdir().unwrap();
    let state = state(dir.path());
    let table = opened(&state, dir.path());
    let level = cell(0, "required_level");
    let typed_for = seen(&state, table, "11");
    remove_rows_seen(&state, table, &list(), &[0], None).unwrap();
    with_doc(&state, table, |doc| Ok(doc.session.undo()?)).unwrap();
    assert_eq!(shown(&state, table, "required_level"), ["11", "12", "13"]);

    // The rows moved twice; whether they are the same again is not looked into.
    assert_eq!(
        code(set(&state, table, &level, "70", &typed_for)),
        "rows_moved"
    );
    let again = seen(&state, table, "11");
    set(&state, table, &level, "70", &again).unwrap();
    assert_eq!(shown(&state, table, "required_level"), ["70", "12", "13"]);
}

#[test]
fn a_view_says_which_rows_it_shows_and_only_a_change_of_rows_moves_that() {
    let dir = tempfile::tempdir().unwrap();
    let state = state(dir.path());
    let table = opened(&state, dir.path());
    let view = |state: &AppState| {
        with_doc(state, table, |doc| {
            let v = doc.session.view_sorted(&list(), 0, 1, "", &[], None)?;
            Ok((v.table_revision, v.shape))
        })
        .unwrap()
    };
    let (revision, shape) = view(&state);
    assert_eq!((revision, shape), {
        let (r, s, _) = counters(&state, table);
        (r, s)
    });
    let level = cell(2, "required_level");
    set(&state, table, &level, "40", &seen(&state, table, "13")).unwrap();
    assert_eq!(view(&state), (revision + 1, shape), "a value moves no row");
    remove_rows_seen(&state, table, &list(), &[2], None).unwrap();
    let (now, moved) = view(&state);
    assert_eq!(now, revision + 2);
    assert_ne!(moved, shape, "a row removed moves the rows");
}

#[test]
fn what_a_cell_shows_types_back_as_no_change() {
    let dir = tempfile::tempdir().unwrap();
    let state = state(dir.path());
    let table = opened(&state, dir.path());
    with_doc(&state, table, |doc| {
        let view = doc.session.view_sorted(&list(), 0, 100, "", &[], None)?;
        let mut tried = 0;
        for row in &view.rows {
            for (column, shown) in view.columns.iter().zip(&row.cells) {
                // A list, a record or a struct opens its own page: nothing is typed into its cell.
                let typed = !matches!(
                    shown.kind,
                    CellKind::List | CellKind::Record | CellKind::Struct | CellKind::Fixed
                );
                if !shown.editable || shown.absent || !typed {
                    continue;
                }
                let path = cell(row.index, &column.key);
                assert!(
                    doc.session.holds(&path, &shown.text),
                    "{} of row {} shows {:?}, which typed back would change it",
                    column.key,
                    row.index,
                    shown.text
                );
                tried += 1;
            }
        }
        assert!(tried > 50, "only {tried} cells were tried");
        Ok(())
    })
    .unwrap();
}

#[test]
fn the_page_must_say_what_it_saw() {
    use serde_json::{from_value, json};
    assert!(
        from_value::<Seen>(json!(null)).is_err(),
        "no value is refused"
    );
    assert!(from_value::<Seen>(json!({})).is_err());
    assert!(
        from_value::<Seen>(json!({ "revision": 3 })).is_err(),
        "the rows' count is not optional"
    );
    assert!(matches!(
        from_value::<Seen>(json!(7)),
        Ok(Seen::Revision(7))
    ));
    let rows = from_value::<Seen>(json!({ "revision": 3, "shape": 1, "old": "11" }));
    assert!(matches!(
        rows,
        Ok(Seen::Rows {
            revision: 3,
            shape: 1,
            ..
        })
    ));
}

/// What the page saw of the table as it is now, for an edit of many rows.
fn seen_now(state: &AppState, table: u64) -> Seen {
    with_doc(state, table, |doc| Ok(seen_of(doc, None))).unwrap()
}

/// The place of `field` among the view's columns, and every column in the view's order.
fn column(state: &AppState, table: u64, field: &str) -> (usize, Vec<usize>) {
    with_doc(state, table, |doc| {
        let view = doc.session.view_sorted(&list(), 0, 100, "", &[], None)?;
        let at = view.columns.iter().position(|c| c.key == field).unwrap();
        Ok((at, (0..view.columns.len()).collect()))
    })
    .unwrap()
}

#[test]
fn rows_named_by_their_place_in_the_list_are_taken_while_only_values_changed_and_refused_once_rows_moved()
 {
    let dir = tempfile::tempdir().unwrap();
    let state = state(dir.path());
    let table = opened(&state, dir.path());
    let read = seen_now(&state, table);

    // Another part of the window changes a value: no row moved, so the rows the page named are the same rows.
    let fresh = seen(&state, table, "12");
    set(&state, table, &cell(1, "required_level"), "20", &fresh).unwrap();
    batch(
        &state,
        table,
        &list(),
        &[0],
        "required_level",
        "=50",
        Some(&read),
    )
    .unwrap();
    assert_eq!(shown(&state, table, "required_level"), ["50", "20", "13"]);

    // The Sword is removed and another row added: three rows again, the Axe at place 0.
    let read = seen_now(&state, table);
    remove_rows_seen(&state, table, &list(), &[0], None).unwrap();
    insert_like_seen(&state, table, &list(), (None, Some(1), None), &[], None).unwrap();
    let before = shown(&state, table, "name");
    let was = counters(&state, table);
    assert_eq!(before.len(), 3);

    let removed = remove_rows_seen(&state, table, &list(), &[0], Some(&read));
    assert_eq!(
        removed.expect_err("the Axe was removed for the Sword").code,
        "rows_moved"
    );
    let changed = batch(
        &state,
        table,
        &list(),
        &[0],
        "required_level",
        "=99",
        Some(&read),
    );
    assert_eq!(
        changed.expect_err("the Axe was changed for the Sword").code,
        "rows_moved"
    );
    let copied = insert_like_seen(
        &state,
        table,
        &list(),
        (None, Some(0), None),
        &[],
        Some(&read),
    );
    assert_eq!(
        copied.expect_err("the Axe was copied for the Sword").code,
        "rows_moved"
    );
    assert_eq!(shown(&state, table, "name"), before, "no row went or came");
    assert_eq!(
        shown(&state, table, "required_level")[0],
        "20",
        "the Axe's level is its own"
    );
    assert_eq!(
        counters(&state, table),
        was,
        "a refusal counts as no change"
    );

    // Named again on the list as it is, the same commands are taken.
    let read = seen_now(&state, table);
    remove_rows_seen(&state, table, &list(), &[0], Some(&read)).unwrap();
    assert_eq!(shown(&state, table, "name").len(), 2);
}

#[test]
fn cells_named_by_their_place_on_screen_are_refused_in_a_sorted_or_filtered_list_once_any_value_changed()
 {
    let dir = tempfile::tempdir().unwrap();
    let state = state(dir.path());
    let table = opened(&state, dir.path());
    let (level, columns) = column(&state, table, "required_level");
    let first = Block {
        top: 0,
        left: level,
        rows: 1,
        cols: 1,
    };
    let by_level: &[(&str, bool)] = &[("required_level", false)]; // lowest first
    let paste = |filter: &str, sort: &[(&str, bool)], text: &str, read: &Seen| {
        paste_labelled(
            &state,
            table,
            &list(),
            filter,
            sort,
            first,
            text,
            &columns,
            Some(read),
            None,
        )
    };

    // The list as it is: a value changed elsewhere moves no row of it, so the first row on screen is still the Sword.
    let read = seen_now(&state, table);
    let fresh = seen(&state, table, "13");
    set(&state, table, &cell(2, "required_level"), "33", &fresh).unwrap();
    paste("", &[], "40", &read).unwrap();
    assert_eq!(shown(&state, table, "required_level"), ["40", "12", "33"]);

    // Sorted by level the Axe (12) is first. Its level becomes 90 elsewhere: the first row on screen is another now.
    let read = seen_now(&state, table);
    let fresh = seen(&state, table, "12");
    set(&state, table, &cell(1, "required_level"), "90", &fresh).unwrap();
    let before = shown(&state, table, "required_level");
    let was = counters(&state, table);
    assert_eq!(
        paste("", by_level, "1", &read)
            .expect_err("pasted into another row")
            .code,
        "rows_moved"
    );
    assert_eq!(
        paste("Sword", &[], "1", &read)
            .expect_err("pasted into a filtered list read before")
            .code,
        "rows_moved"
    );
    let cleared = clear_labelled(
        &state,
        table,
        &list(),
        "",
        by_level,
        first,
        &columns,
        Some(&read),
        None,
    );
    assert_eq!(
        cleared.expect_err("cleared in another row").code,
        "rows_moved"
    );
    let rows = rows_labelled(
        &state,
        table,
        &list(),
        "",
        by_level,
        &[Span { top: 0, rows: 1 }],
        Some(&read),
        None,
    );
    assert_eq!(
        rows.expect_err("another row was named for a later command")
            .code,
        "rows_moved"
    );
    assert_eq!(
        shown(&state, table, "required_level"),
        before,
        "nothing was written"
    );
    assert_eq!(
        counters(&state, table),
        was,
        "a refusal counts as no change"
    );

    // Read again, the sorted list takes the paste: its first row is the one of level 33.
    let read = seen_now(&state, table);
    paste("", by_level, "1", &read).unwrap();
    assert_eq!(shown(&state, table, "required_level"), ["40", "90", "1"]);
}
