//! An Episode 8 table the studio has no form for, opened from the disk by the columns its file names, and saved over
//! its file with only the changed cell changed.
#![allow(clippy::unwrap_used)]

use studio_formats::tables::Step;

use super::old_forms_tests::state;
use crate::commands::table_files::{open_file, save_file};
use crate::commands::tables::with_edit;
use crate::legacy::tables_own_columns_tests::file;

#[test]
fn a_table_file_no_form_knows_opens_by_its_columns_and_saves_one_cell() {
    let dir = tempfile::tempdir().unwrap();
    let state = state(dir.path());
    let path = dir.path().join("MyOwnTable.SData");
    let columns = ["id", "grade", "bonus"];
    let bytes = file(&columns, &[&[1, 2, 3], &[4, 5, 6]]);
    std::fs::write(&path, &bytes).unwrap();

    let info = open_file(&state, &path).unwrap();
    assert!(info.editable, "{:?}", info.read_only_reason);
    assert_eq!(info.schema_id, "COLS");
    let cell = [
        Step::Field("records".to_owned()),
        Step::Index(0),
        Step::Field("grade".to_owned()),
    ];
    with_edit(&state, info.table_id, |doc| {
        Ok(doc.session.set(&cell, "9")?)
    })
    .unwrap();
    save_file(&state, info.table_id).unwrap();
    assert_eq!(
        std::fs::read(&path).unwrap(),
        file(&columns, &[&[1, 9, 3], &[4, 5, 6]])
    );
}

#[test]
fn a_file_that_is_no_table_by_its_columns_is_refused_with_what_it_holds() {
    let dir = tempfile::tempdir().unwrap();
    let state = state(dir.path());
    let path = dir.path().join("MyOwnTable.SData");
    // A column twice: which of the two a cell is, a name alone does not say.
    let bytes = file(&["id", "id"], &[&[1, 2]]);
    std::fs::write(&path, &bytes).unwrap();
    let why = open_file(&state, &path).unwrap_err().message;
    assert!(
        why.contains("names its own 2 columns (id, id)")
            && why.contains("it names the column id twice"),
        "{why}"
    );
    assert_eq!(std::fs::read(&path).unwrap(), bytes);
}

#[test]
fn a_save_over_a_file_that_got_other_columns_meanwhile_is_refused_and_leaves_it() {
    let dir = tempfile::tempdir().unwrap();
    let state = state(dir.path());
    let path = dir.path().join("MyOwnTable.SData");
    std::fs::write(&path, file(&["id", "grade"], &[&[1, 2]])).unwrap();
    let info = open_file(&state, &path).unwrap();
    let cell = [
        Step::Field("records".to_owned()),
        Step::Index(0),
        Step::Field("grade".to_owned()),
    ];
    with_edit(&state, info.table_id, |doc| {
        Ok(doc.session.set(&cell, "9")?)
    })
    .unwrap();
    // Another program wrote the file meanwhile.
    let other = file(&["id", "level"], &[&[1, 2]]);
    std::fs::write(&path, &other).unwrap();
    assert!(save_file(&state, info.table_id).is_err());
    assert_eq!(std::fs::read(&path).unwrap(), other);
}
