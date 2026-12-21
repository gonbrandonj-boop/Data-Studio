//! On the fake database ([`super::fake_db`]): a row the client's table holds and the database lacks is added by a
//! review as one `INSERT` in the save's transaction, modelled on the row it was copied from, read back, and taken
//! back by the undo script; and each way it is refused sends nothing. The statement is run on a real SQLite file too.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use studio_formats::tables::Step;

use super::fake_db::{Fixture, Table, ep5_items, fixture_of, items, one};
use super::rows::{Addable, More, RowAdd};
use super::save::{ClientSide, save_review};
use super::sync;
use super::{Txn, Value};
use crate::commands::tables::with_edit;
use crate::legacy::setup::Engine;

/// The fake's `Items` without its Bow (1003, the id a new item of the client takes), and with two columns the
/// client's file has no value for: `Bonus` (5 for the Sword) and `Note`.
fn items_with_more() -> Table {
    let mut t = items();
    t.rows.truncate(2);
    t.columns.extend([("Bonus", "int"), ("Note", "varchar")]);
    for (row, more) in t.rows.iter_mut().zip([("5", Some("old")), ("6", None)]) {
        row.extend([Some(more.0.to_owned()), more.1.map(str::to_owned)]);
    }
    t
}

fn fixture() -> Fixture {
    let tables = vec![items_with_more()];
    fixture_of("Item", "Item.SData", ep5_items(), "items", tables)
}

/// A new item in the client's table, named `name`: a copy of the Sword (row 0) when `copy`, else an empty one of its
/// type. Its row.
fn new_item(f: &Fixture, name: &str, copy: bool) -> usize {
    let list = [Step::Field(f.list.into())];
    let sword = Some(1 << 8 | 1);
    with_edit(&f.state, f.table, |doc| {
        let plan = doc.session.new_row_plan(&list, sword)?;
        let source = copy.then_some(0);
        Ok(doc
            .session
            .create_row(&list, sword, Some(plan.id), source, name)?)
    })
    .unwrap()
}

fn add(key: &str, like: Option<&str>) -> RowAdd {
    RowAdd {
        key: key.into(),
        like: like.map(str::to_owned),
    }
}

fn more(adds: &[RowAdd]) -> More<'_> {
    More { mobs: &[], adds }
}

/// The fake's row of item `key`, by column.
fn held(f: &Fixture, key: &str) -> Vec<(String, Option<String>)> {
    let rows = f.db_rows("Items", "ItemID", key);
    let [row] = rows.as_slice() else {
        panic!("{} rows of item {key}", rows.len());
    };
    let db = f.db.lock().unwrap();
    let names = db.table("Items").columns.iter().map(|c| c.0.to_owned());
    names.zip(row.iter().cloned()).collect()
}

fn value(row: &[(String, Option<String>)], column: &str) -> Option<String> {
    row.iter().find(|c| c.0 == column).unwrap().1.clone()
}

#[test]
fn a_copied_row_is_added_like_the_row_it_was_copied_from() {
    let _one = one();
    let f = fixture();
    let row = new_item(&f, "Dagger", true);
    let beside = sync::beside(&f.state, f.table, 0, &[row]).unwrap();
    assert_eq!(beside.missing, [row]);
    let offered = Addable {
        row,
        key: "1003".into(),
        like: Some("1001".into()),
    };
    assert_eq!(beside.adds, [offered]);
    assert_eq!(beside.unpaired, ["Bonus", "Note"]);

    // The plan: one INSERT, nothing sent. The key and the client's values are the client's, the rest the Sword's.
    let adds = [add("1003", Some("1001"))];
    let plan = sync::plan_review(&f.state, f.table, 0, &[], None, None, more(&adds)).unwrap();
    assert_eq!((plan.rows, plan.values, plan.added), (1, 1, 1));
    let shown = &plan.statements[0];
    assert!(
        shown.starts_with("INSERT INTO [dbo].[Items] ([ItemID], [ItemName], "),
        "{shown}"
    );
    assert!(!shown.contains("RowID"), "the database numbers it: {shown}");
    assert!(
        plan.script.contains("N'Dagger'") || plan.script.contains("'Dagger'"),
        "{}",
        plan.script
    );
    assert_eq!(f.writes(), (Vec::new(), Vec::new()));

    // Writing off: refused. On: one transaction, read back, and the client's file staged with it.
    let whole = ClientSide::Whole;
    let save =
        |token: &str| save_review(&f.state, f.table, 0, &[], token, None, &whole, more(&adds));
    assert_eq!(save(&plan.token).unwrap_err().code, "read_only");
    f.writing(true);
    let saved = save(&plan.token).unwrap();
    assert_eq!((saved.rows, saved.staged), (1, true));
    assert_eq!(f.writes().1, [Txn::Begin, Txn::Commit]);
    let (new, sword) = (held(&f, "1003"), held(&f, "1001"));
    assert_eq!(value(&new, "ItemName").as_deref(), Some("Dagger"));
    assert_eq!(value(&new, "TypeID").as_deref(), Some("3"));
    assert_eq!(value(&new, "Reqlevel"), value(&sword, "Reqlevel"));
    assert_eq!(value(&new, "Bonus").as_deref(), Some("5"));
    assert_eq!(value(&new, "Note").as_deref(), Some("old"));
    assert_ne!(value(&new, "RowID"), value(&sword, "RowID"));

    // The undo script removes that row, and only while it holds what was written.
    let undo = std::fs::read_to_string(saved.undo.unwrap()).unwrap();
    assert!(
        undo.contains("DELETE FROM [dbo].[Items] WHERE [ItemID] = @P1 AND "),
        "{undo}"
    );
    assert!(
        undo.contains("Each DELETE removes the row that save added."),
        "{undo}"
    );

    // Now the database has the row: the same plan is no plan any more, and a second add is refused.
    let again = sync::plan_review(&f.state, f.table, 0, &[], None, None, more(&adds)).unwrap_err();
    assert!(
        again.message.contains("has a row 1003 already"),
        "{}",
        again.message
    );
    assert!(
        sync::beside(&f.state, f.table, 0, &[row])
            .unwrap()
            .adds
            .is_empty()
    );
}

#[test]
fn a_row_with_no_model_leaves_the_other_columns_to_the_database() {
    let _one = one();
    let f = fixture();
    let row = new_item(&f, "Club", false);
    let beside = sync::beside(&f.state, f.table, 0, &[row]).unwrap();
    assert_eq!(
        (beside.adds.len(), beside.adds[0].like.as_deref()),
        (1, None)
    );
    let adds = [add(&beside.adds[0].key, None)];
    let plan = sync::plan_review(&f.state, f.table, 0, &[], None, None, more(&adds)).unwrap();
    let shown = &plan.statements[0];
    assert!(
        !shown.contains("Bonus") && !shown.contains("Note"),
        "{shown}"
    );
    f.writing(true);
    let left = ClientSide::Left;
    let saved = save_review(
        &f.state,
        f.table,
        0,
        &[],
        &plan.token,
        None,
        &left,
        more(&adds),
    )
    .unwrap();
    assert_eq!((saved.rows, saved.staged), (1, false));
    let new = held(&f, "1003");
    assert_eq!(value(&new, "ItemName").as_deref(), Some("Club"));
    assert_eq!((value(&new, "Bonus"), value(&new, "Note")), (None, None));
    assert!(
        f.list().changes.is_empty() && f.dirty(),
        "the client's file was left"
    );
}

#[test]
fn an_add_that_cannot_be_right_sends_nothing() {
    let _one = one();
    let f = fixture();
    new_item(&f, "Dagger", true);
    f.writing(true);
    let refused = |adds: &[RowAdd]| {
        let e = sync::plan_review(&f.state, f.table, 0, &[], None, None, more(adds)).unwrap_err();
        assert_eq!(e.code, "invalid_input");
        e.message
    };
    // A row the database has, a row the client has not, the same row twice, a model that is no row.
    assert!(refused(&[add("1001", None)]).contains("has a row 1001 already"));
    assert!(refused(&[add("1009", None)]).contains("the client's table has no such row"));
    let twice = [add("1003", None), add("1003", None)];
    assert!(refused(&twice).contains("added twice"));
    assert!(refused(&[add("1003", Some("1009"))]).contains("has no row 1009 to take"));

    // A plan made with one model is not the plan with another: its token sends nothing.
    let (sword, axe) = ([add("1003", Some("1001"))], [add("1003", Some("1002"))]);
    let plan = sync::plan_review(&f.state, f.table, 0, &[], None, None, more(&sword)).unwrap();
    let left = ClientSide::Left;
    save_review(
        &f.state,
        f.table,
        0,
        &[],
        &plan.token,
        None,
        &left,
        more(&axe),
    )
    .unwrap_err();
    assert_eq!(f.writes(), (Vec::new(), Vec::new()));

    // The database refuses the INSERT: rolled back, and the typed row is still in the table.
    f.db.lock().unwrap().refuse = true;
    let whole = ClientSide::Whole;
    let e = save_review(
        &f.state,
        f.table,
        0,
        &[],
        &plan.token,
        None,
        &whole,
        more(&sword),
    );
    assert!(e.unwrap_err().message.contains("CHECK constraint"));
    assert_eq!(f.writes().1, [Txn::Begin, Txn::Rollback]);
    assert!(f.db_rows("Items", "ItemID", "1003").is_empty());
    assert!(f.list().changes.is_empty() && f.dirty());
}

/// The new row and a value of another row go in one transaction, the row first; and the statement, in SQLite's
/// dialect, runs on a real SQLite file.
#[test]
fn a_new_row_goes_with_picked_values_and_its_statement_runs_on_sqlite() {
    let _one = one();
    let f = fixture();
    new_item(&f, "Dagger", true);
    f.set(0, "required_level", "70");
    f.writing(true);
    let picks = [super::fake_db::pick(&f, "1001", "Reqlevel")];
    let adds = [add("1003", Some("1001"))];
    let plan = sync::plan_review(&f.state, f.table, 0, &picks, None, None, more(&adds)).unwrap();
    assert_eq!((plan.rows, plan.values, plan.added), (2, 2, 1));
    assert!(plan.statements[0].starts_with("INSERT") && plan.statements[1].starts_with("UPDATE"));
    let whole = ClientSide::Whole;
    save_review(
        &f.state,
        f.table,
        0,
        &picks,
        &plan.token,
        None,
        &whole,
        more(&adds),
    )
    .unwrap();
    assert_eq!(f.db_value("1001", "Reqlevel").as_deref(), Some("70"));
    // The model was read before the save: the new row holds the Sword's level as the client's new row does.
    assert_eq!(f.db_value("1003", "Reqlevel").as_deref(), Some("11"));
    let sent = f.writes().0;
    assert!(matches!(sent[0].1[0], Value::Int(1003)), "{:?}", sent[0]);

    // The same add as a script for SQLite, run by SQLite itself.
    let f = fixture();
    new_item(&f, "Dagger", true);
    let lite = sync::plan_review(
        &f.state,
        f.table,
        0,
        &[],
        Some(Engine::Sqlite),
        None,
        more(&adds),
    );
    let script = lite.unwrap().script;
    let db = rusqlite::Connection::open_in_memory().unwrap();
    let columns: Vec<String> = (items_with_more().columns.iter())
        .map(|(name, kind)| match *name {
            "RowID" => "RowID INTEGER PRIMARY KEY AUTOINCREMENT".to_owned(),
            name => format!("{name} {kind}"),
        })
        .collect();
    db.execute_batch(&format!("CREATE TABLE Items ({})", columns.join(", ")))
        .unwrap();
    db.execute_batch(&script).unwrap();
    let read = "SELECT ItemName, TypeID, Bonus, Note, RowID FROM Items WHERE ItemID = 1003";
    let row: (String, i64, i64, String, i64) = db
        .query_row(read, (), |r| {
            Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?))
        })
        .unwrap();
    assert_eq!(row, ("Dagger".to_owned(), 3, 5, "old".to_owned(), 1));
}
