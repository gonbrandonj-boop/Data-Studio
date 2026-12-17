//! Only what changed: the statements of it, run by SQLite itself, make the two sides equal; a script that does not find
//! what it was made for changes nothing.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::path::PathBuf;

use rusqlite::Connection as Db;

use super::changes::Count;
use super::tests::{OLD, Studio, held, made, text};
use super::{Against, Form};

/// A studio with two files: the server's as it is (`there.db`) and the one that was changed (`now.db`), connected as 1
/// and 0.
fn two(there: &str, now: &str) -> (Studio, PathBuf, PathBuf) {
    let s = Studio::new();
    let (a, b) = (s.path("now.db"), s.path("there.db"));
    made(&a, OLD);
    made(&b, OLD);
    made(&a, now);
    made(&b, there);
    assert_eq!((s.file(&a), s.file(&b)), (0, 1));
    (s, a, b)
}

const THERE: Against = Against::Connection { index: 1 };

fn count(table: &str, changed: u64, added: u64, removed: u64, whole: bool) -> Count {
    Count {
        table: table.into(),
        changed,
        added,
        removed,
        whole,
    }
}

/// The rows of `held` without their order: a row added goes last, wherever the other side has it.
fn sorted(path: &std::path::Path) -> Vec<String> {
    let mut rows = held(path);
    rows.sort();
    rows
}

#[test]
fn the_changes_make_the_two_sides_equal() {
    let (s, now, there) = two(
        "",
        "UPDATE Mobs SET MobName = 'Wölf', HP = NULL WHERE MobID = 1;
         DELETE FROM MobItems WHERE MobID = 1 AND ItemOrder = 2;
         INSERT INTO MobItems VALUES (2, 2, 65536);
         UPDATE ProductList SET ProductCode = 'B7' WHERE ProductCode = 'a1';
         UPDATE ProductList SET BuyCost = 11 WHERE ProductCode = 'A1';",
    );
    let found = s.differences(0, THERE);
    assert_eq!(
        found.tables,
        [
            count("MobItems", 0, 1, 1, false),
            count("Mobs", 1, 0, 0, false),
            // A key that changed is a row removed and a row added.
            count("ProductList", 1, 1, 1, false),
        ]
    );
    let done = s.changes(0, THERE, Form::Sqlite, "diff.sql").unwrap();
    assert_eq!((done.files, done.tables, done.rows), (1, 3, 6));
    let script = text(&done.path);
    // Only the columns that differ are set, and `a1` is not `A1`.
    assert!(script.contains(
        "UPDATE \"main\".\"Mobs\" SET \"MobName\" = 'Wölf', \"HP\" = NULL WHERE \"MobID\" = 1;"
    ));
    assert!(script.contains(
        "UPDATE \"main\".\"ProductList\" SET \"BuyCost\" = 11 WHERE \"ProductCode\" = 'A1';"
    ));
    made(&there, &script);
    assert_eq!(sorted(&there), sorted(&now));

    let same = s.differences(0, THERE);
    assert!(same.tables.is_empty());
    let none = s.changes(0, THERE, Form::Sqlite, "none.sql").unwrap();
    assert_eq!((none.files, none.rows), (0, 0));
    assert_eq!(none.notes, ["Nothing differs: no file was written"]);
    assert!(!s.path("none.sql").exists());
    let none = s.each(0, Some(THERE), Form::Sqlite).unwrap();
    assert!(none.files == 0 && !none.path.exists());
}

/// A number the database gives is its own in every copy: rows are found by the item, and a new row gets a new number.
#[test]
fn numbers_the_database_gives_are_left_to_it() {
    let (s, now, there) = two(
        "INSERT INTO Items VALUES (50, 2000, 'Only there', 1);
         UPDATE Items SET RowID = 99 WHERE ItemID = 1002;",
        "UPDATE Items SET Grade = 9 WHERE ItemID = 1002;
         INSERT INTO Items VALUES (99, 3000, 'New', 1);",
    );
    let done = s.changes(0, THERE, Form::Sqlite, "diff.sql").unwrap();
    assert_eq!(
        s.differences(0, THERE).tables,
        [count("Items", 1, 1, 1, false)]
    );
    made(&there, &text(&done.path));
    let names = |path: &std::path::Path| {
        let db = Db::open(path).unwrap();
        let sql = "SELECT group_concat(ItemID || ItemName || coalesce(Grade, '-')) FROM (SELECT * FROM Items ORDER BY ItemID)";
        db.query_row(sql, (), |r| r.get::<_, String>(0)).unwrap()
    };
    assert_eq!(names(&there), names(&now));
    let db = Db::open(&there).unwrap();
    let number = |item: i64| -> i64 {
        db.query_row("SELECT RowID FROM Items WHERE ItemID = ?1", [item], |r| {
            r.get(0)
        })
        .unwrap()
    };
    assert_eq!((number(1002), number(3000)), (99, 100));
}

/// Rows removed first, then changed in an order the index allows, then added: a value one row gives up is free for the
/// next. Rows that trade values have no such order, and that is said before a file is written.
#[test]
fn a_unique_value_goes_from_row_to_row() {
    let table = "CREATE TABLE Slots (id INT NOT NULL PRIMARY KEY, code TEXT NOT NULL UNIQUE);";
    let (s, now, there) = two(
        &format!("{table} INSERT INTO Slots VALUES (1, 'a'), (2, 'b'), (3, 'c'), (4, 'd');"),
        &format!(
            "{table} INSERT INTO Slots VALUES (1, 'b'), (2, 'c'), (3, 'x'), (5, 'd'), (6, 'a');"
        ),
    );
    let done = s.changes(0, THERE, Form::Sqlite, "diff.sql").unwrap();
    made(&there, &text(&done.path));
    assert_eq!(sorted(&there), sorted(&now));
    made(
        &now,
        "UPDATE Slots SET code = 'z' WHERE id = 1; UPDATE Slots SET code = 'b' WHERE id = 2; UPDATE Slots SET code = 'c' WHERE id = 1;",
    );
    let e = s.changes(0, THERE, Form::Sqlite, "ring.sql").unwrap_err();
    assert!(
        e.message.starts_with("Slots: rows trade values"),
        "{}",
        e.message
    );
    assert!(!s.path("ring.sql").exists() && s.leftovers().is_empty());
}

/// Nothing tells the rows apart: the table is emptied and filled again, and only when its rows are not the same ones.
#[test]
fn a_table_without_a_key_is_filled_again() {
    let table = "CREATE TABLE Log (a INT, b TEXT);";
    let (s, now, there) = two(
        &format!("{table} INSERT INTO Log VALUES (1, 'x'), (1, 'x'), (2, NULL);"),
        &format!("{table} INSERT INTO Log VALUES (2, NULL), (1, 'x'), (1, 'x');"),
    );
    assert!(
        s.differences(0, THERE).tables.is_empty(),
        "only the order differs"
    );
    made(&now, "INSERT INTO Log VALUES (2, '');");
    let found = s.differences(0, THERE);
    assert_eq!(found.tables, [count("Log", 0, 4, 3, true)]);
    assert!(found.notes[0].contains("emptied and filled again"));
    let done = s.changes(0, THERE, Form::Sqlite, "diff.sql").unwrap();
    let script = text(&done.path);
    assert!(script.contains("-- Nothing tells the rows of Log apart"));
    made(&there, &script);
    assert_eq!(held(&there), held(&now));

    // With a column only the server has, filling it again would lose that: it is left, and named.
    made(
        &there,
        "ALTER TABLE Log ADD COLUMN note TEXT; DELETE FROM Log WHERE a = 2;",
    );
    let found = s.differences(0, THERE);
    assert!(found.tables.is_empty());
    assert!(
        found.notes.iter().any(|n| n.contains("would lose note")),
        "{:?}",
        found.notes
    );
}

/// What only one side has is named; nothing is made or dropped.
#[test]
fn tables_and_columns_of_one_side_are_named() {
    let (s, _, there) = two(
        "CREATE TABLE Server (x INT); ALTER TABLE Mobs ADD COLUMN Boss INT DEFAULT 3; UPDATE Mobs SET Boss = 1;",
        "CREATE TABLE Mine (x INT); ALTER TABLE Mobs ADD COLUMN Pet INT; UPDATE Mobs SET Pet = 1, HP = 5;",
    );
    let done = s.changes(0, THERE, Form::Sqlite, "diff.sql").unwrap();
    for words in [
        "The table Mine is only in now: it is not made",
        "The table Server is only in there: it stays as it is",
        "The column Pet of Mobs is only in now",
        "The column Boss of Mobs is only in there",
    ] {
        let told = done.notes.iter().any(|n| n.starts_with(words));
        assert!(told, "{words}: {:?}", done.notes);
    }
    made(&there, &text(&done.path));
    assert!(held(&there).contains(
        &"Mobs: Integer(1) | Text([87, 111, 108, 102]) | Integer(5) | Integer(1)".to_owned()
    ));
}

/// The server changed after it was compared: a row of the file is not there any more, so the whole file fails and
/// nothing of it stays.
#[test]
fn a_script_that_finds_another_database_changes_nothing() {
    let (s, _, there) = two("", "UPDATE Mobs SET HP = 7; DELETE FROM ProductList;");
    let done = s.changes(0, THERE, Form::Sqlite, "diff.sql").unwrap();
    made(&there, "DELETE FROM ProductList WHERE ProductCode = 'a1';");
    let before = held(&there);
    let db = Db::open(&there).unwrap();
    let e = db.execute_batch(&text(&done.path)).unwrap_err();
    assert!(
        e.to_string().contains("a row to change is not there"),
        "{e}"
    );
    drop(db);
    assert_eq!(held(&there), before);
}

/// The file as it was first saved, edited since: the changes fit the database it came from.
#[test]
fn a_saved_file_knows_what_changed_in_it() {
    let s = Studio::new();
    let server = s.path("server.db");
    made(&server, OLD);
    let at = s.file(&server);
    let saved = s.full(at, Form::Database, "saved.db").unwrap().path;
    let file = s.file(&saved);
    made(
        &saved,
        "UPDATE Items SET ItemName = '', Grade = 65536 WHERE ItemID = 1001;
         DELETE FROM Mobs WHERE MobID = 2; INSERT INTO MobItems VALUES (3, 1, 4294967295);",
    );
    let done = s
        .changes(file, Against::Original, Form::Sqlite, "diff.sql")
        .unwrap();
    assert_eq!((done.tables, done.rows), (3, 3));
    made(&server, &text(&done.path));
    assert_eq!(sorted(&server), sorted(&saved));

    // The server's own column is as the file says it was: past its range is refused, not cut.
    let each = || s.each(file, Some(Against::Original), Form::SqlServer);
    let e = each().unwrap_err();
    let words = "MobItems, row 1 (MobID 3, ItemOrder 1), Grade: 4294967295 is outside";
    assert!(e.message.starts_with(words), "{}", e.message);
    assert!(s.leftovers().is_empty());
    made(&saved, "UPDATE MobItems SET Grade = 9 WHERE MobID = 3;");
    let each = each().unwrap();
    assert_eq!(each.files, 3);
    let items = text(&each.path.join("01-Items.sql"));
    let change =
        "UPDATE [dbo].[Items] SET [ItemName] = N'', [Grade] = 65536 WHERE [ItemID] = 1001;";
    assert!(items.contains(change), "{items}");
}
