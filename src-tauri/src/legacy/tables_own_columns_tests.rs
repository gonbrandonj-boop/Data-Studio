//! An Episode 8 table the studio has no form for, in its client: it opens by the columns its file names, and a
//! changed cell is staged as the file with only that cell changed, which Undo takes back.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use studio_formats::tables::Step;

use super::changes::{self, Change};
use super::changes_more1_tests::work;
use super::changes_tests::kept;
use super::route::tests::entry;
use super::tables_tests::{ep8_client, f, opened, replaces, set, table};
use crate::commands::tables::{close_table, stage, with_doc};
use crate::state::AppState;

const MYSTERY: &str = r"BinarySData\DBMysteryData.SData";
const COLUMNS: [&str; 3] = ["zeta", "id", "bonus"];

/// An Episode 8 data file: a zeroed 128-byte header, the column names, the rows of 8-byte cells.
pub(crate) fn file(columns: &[&str], rows: &[&[i64]]) -> Vec<u8> {
    let mut out = vec![0u8; 128];
    out.extend((columns.len() as u32).to_le_bytes());
    for c in columns {
        out.push(c.len() as u8);
        out.extend(c.encode_utf16().flat_map(u16::to_le_bytes));
    }
    out.extend((rows.len() as u32).to_le_bytes());
    for r in rows {
        out.extend(r.iter().flat_map(|v| v.to_le_bytes()));
    }
    out
}

fn mystery() -> Vec<u8> {
    file(&COLUMNS, &[&[1, 10, -3], &[2, 20, 0]])
}

/// The grid's columns and the texts of its first rows.
fn grid(state: &AppState, table: u64) -> (Vec<String>, Vec<Vec<String>>) {
    with_doc(state, table, |doc| {
        let view = doc.session.view(&[f("records")], 0, 10, "", None, None)?;
        let columns = view.columns.iter().map(|c| c.key.clone()).collect();
        let rows = view.rows.iter();
        let texts = rows.map(|r| r.cells.iter().map(|c| c.text.clone()).collect());
        Ok((columns, texts.collect()))
    })
    .unwrap()
}

#[test]
fn a_table_no_form_knows_opens_by_its_columns_and_a_cell_is_staged_and_undone() {
    let dir = tempfile::tempdir().unwrap();
    let mut folders = ep8_client();
    folders[0].1.push(("DBMysteryData.SData", mystery()));
    let (state, id) = opened(dir.path(), &folders);
    let info = table(&state, id, MYSTERY);
    assert!(info.editable && info.read_only_reason.is_none(), "{info:?}");
    assert_eq!(info.schema_id, "COLS");
    let (columns, rows) = grid(&state, info.table_id);
    assert_eq!(columns, COLUMNS, "the file's order");
    assert_eq!(rows, [["1", "10", "-3"], ["2", "20", "0"]]);

    set(
        &state,
        info.table_id,
        &[f("records"), Step::Index(1), f("bonus")],
        "-77",
    );
    assert!(!stage(&state, info.table_id).unwrap().state.dirty);
    let list = kept(&state, id);
    let at = entry(&state, id, MYSTERY);
    assert_eq!(
        replaces(&list).iter().map(|r| r.0).collect::<Vec<_>>(),
        [at]
    );
    let copy = (list.changes.iter())
        .find_map(|s| match &s.change {
            Change::Replace { copy, .. } => Some(copy.file.clone()),
            _ => None,
        })
        .unwrap();
    let staged = std::fs::read(work(&state, id).join("changes").join(copy)).unwrap();
    assert_eq!(staged, file(&COLUMNS, &[&[1, 10, -3], &[2, 20, -77]]));

    close_table(&state, info.table_id, true).unwrap();
    let again = table(&state, id, MYSTERY);
    assert_eq!(grid(&state, again.table_id).1[1], ["2", "20", "-77"]);
    close_table(&state, again.table_id, true).unwrap();
    changes::undo(&state, id, list.changes[0].id).unwrap();
    let back = table(&state, id, MYSTERY);
    assert_eq!(grid(&state, back.table_id).1[1], ["2", "20", "0"]);
}

#[test]
fn a_row_is_added_and_one_taken_out_and_a_word_is_no_number() {
    let dir = tempfile::tempdir().unwrap();
    let mut folders = ep8_client();
    folders[0].1.push(("DBMysteryData.SData", mystery()));
    let (state, id) = opened(dir.path(), &folders);
    let info = table(&state, id, MYSTERY);
    let refused = crate::commands::tables::with_edit(&state, info.table_id, |doc| {
        Ok(doc
            .session
            .set(&[f("records"), Step::Index(0), f("id")], "ten")?)
    });
    assert!(refused.is_err(), "a cell holds a whole number");
    crate::commands::tables::with_edit(&state, info.table_id, |doc| {
        let at = doc.session.insert_row(&[f("records")], None, None)?;
        doc.session
            .set(&[f("records"), Step::Index(at), f("id")], "30")?;
        doc.session.remove_rows(&[f("records")], &[0])?;
        Ok(())
    })
    .unwrap();
    stage(&state, info.table_id).unwrap();
    close_table(&state, info.table_id, true).unwrap();
    let again = table(&state, id, MYSTERY);
    assert_eq!(
        grid(&state, again.table_id).1,
        [["2", "20", "0"], ["0", "30", "0"]]
    );
}
