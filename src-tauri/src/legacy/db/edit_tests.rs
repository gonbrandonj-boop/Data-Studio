//! On the fake database ([`super::fake_db`]): a monster's drop places set and cleared, its own
//! values checked against the catalog's types, and grades set on many items as one paired save.
//! Each through the save of Browse: the plan's token, Writing on, one transaction, every row read back, a difference rolled
//! back.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use super::edit::{self, Edit};
use super::fake_db::{Fixture, drops, ep5_items_of, fixture_of, items, mobs, one, pick_of};
use super::grades;
use super::save::save;
use super::sync::{self, Pick};
use super::{READ_ONLY, Txn, Value};
use crate::legacy::setup::{ConnectionState, setup_of};

fn monsters() -> Fixture {
    let client = ep5_items_of(&[b"Sword", b"Axe"]);
    fixture_of(
        "Item",
        "Item.SData",
        client,
        "items",
        vec![items(), mobs(), drops()],
    )
}

fn drop(place: u8, grade: &str, rate: &str) -> Edit {
    Edit::Drop {
        place,
        grade: grade.into(),
        rate: rate.into(),
    }
}

fn value(column: &str, value: &str) -> Edit {
    Edit::Value {
        column: column.into(),
        value: value.into(),
    }
}

/// Monster `mob`'s place `place` in the fake: its grade and rate, one per row.
fn place(f: &Fixture, mob: &str, place: &str) -> Vec<(Option<String>, Option<String>)> {
    (f.db_rows("MobItems", "MobID", mob).into_iter())
        .filter(|r| r[2].as_deref() == Some(place))
        .map(|r| (r[3].clone(), r[4].clone()))
        .collect()
}

fn some(grade: &str, rate: &str) -> Vec<(Option<String>, Option<String>)> {
    vec![(Some(grade.into()), Some(rate.into()))]
}

/// Set into an empty place (its row grade 0, rate 0, as the copy keeps one) updates that row, matching the values shown;
/// a read-back difference rolls it back and nothing changes; then the save commits and keeps its script.
#[test]
fn a_drop_set_into_an_empty_place_updates_its_row() {
    let _one = one();
    let f = monsters();
    let shown = edit::monster(&f.state, f.id, 0, 1).unwrap();
    assert_eq!(shown.drops.len(), 9);
    assert_eq!(
        (shown.drops[2].place, shown.drops[2].grade.as_deref()),
        (3, Some("0"))
    );
    f.writing(true);
    let edits = [drop(3, "6", "25")];
    let plan = edit::plan(&f.state, f.id, 0, 1, &edits, None).unwrap();
    assert_eq!(
        plan.statements,
        [
            "UPDATE [dbo].[MobItems] SET [Grade] = @P1, [DropRate] = @P2 WHERE [MobID] = @P3 AND [ItemOrder] = @P4 AND \
             CAST([Grade] AS nvarchar(max)) = @P5 AND CAST([DropRate] AS nvarchar(max)) = @P6   -- @P1 = 6, @P2 = 25, \
             @P3 = 1, @P4 = 3, @P5 = N'0', @P6 = N'0'"
        ]
    );

    f.db.lock().unwrap().trigger = Some(("DropRate", "24"));
    let refused = edit::save(&f.state, f.id, 0, 1, &edits, &plan.token)
        .unwrap_err()
        .message;
    assert!(
        refused.contains("DropRate holds 24 where 25 was written"),
        "{refused}"
    );
    assert!(refused.contains("left as it was"), "{refused}");
    assert_eq!(place(&f, "1", "3"), some("0", "0"));
    assert_eq!(f.writes().1, [Txn::Begin, Txn::Rollback]);
    assert!(f.scripts().is_empty());

    f.db.lock().unwrap().trigger = None;
    let saved = edit::save(&f.state, f.id, 0, 1, &edits, &plan.token).unwrap();
    assert_eq!((saved.rows, saved.staged), (1, false));
    assert_eq!(place(&f, "1", "3"), some("6", "25"));
    assert_eq!(f.writes().1[2..], [Txn::Begin, Txn::Commit]);
    assert!(saved.script.unwrap().starts_with(f.work().join("database")));
    assert!(f.list().changes.is_empty(), "no client file is staged");
}

/// A place with no row at all is inserted, keyed by MobID and ItemOrder: MobItems only. A read-back
/// difference rolls the insert back.
#[test]
fn a_drop_set_into_a_place_without_a_row_inserts_it() {
    let _one = one();
    let f = monsters();
    f.writing(true);
    let edits = [drop(4, "6", "7")];
    let plan = edit::plan(&f.state, f.id, 0, 2, &edits, None).unwrap();
    assert_eq!(
        plan.statements,
        [
            "INSERT INTO [dbo].[MobItems] ([MobID], [ItemOrder], [Grade], [DropRate]) VALUES (@P1, @P2, @P3, @P4)   -- \
             @P1 = 2, @P2 = 4, @P3 = 6, @P4 = 7"
        ]
    );
    f.db.lock().unwrap().trigger = Some(("Grade", "9"));
    let refused = edit::save(&f.state, f.id, 0, 2, &edits, &plan.token)
        .unwrap_err()
        .message;
    assert!(
        refused.contains("Grade holds 9 where 6 was written"),
        "{refused}"
    );
    assert_eq!(f.db_rows("MobItems", "MobID", "2").len(), 1, "rolled back");

    f.db.lock().unwrap().trigger = None;
    let saved = edit::save(&f.state, f.id, 0, 2, &edits, &plan.token).unwrap();
    assert_eq!(place(&f, "2", "4"), some("6", "7"));
    assert_eq!(f.db_rows("MobItems", "MobID", "2").len(), 2);
    // What takes it back removes that row, and only while it holds what was written; its script says so.
    let undo = std::fs::read_to_string(saved.undo.unwrap()).unwrap();
    assert!(
        undo.contains(
            "EXEC sp_executesql N'DELETE FROM [dbo].[MobItems] WHERE [MobID] = @P1 AND [ItemOrder] = @P2 AND \
             [Grade] = @P3 AND [DropRate] = @P4', N'@P1 bigint, @P2 bigint, @P3 bigint, @P4 bigint', @P1 = 2, \
             @P2 = 4, @P3 = 6, @P4 = 7;"
        ),
        "{undo}"
    );
    assert!(
        undo.contains("Each DELETE removes the row that save added"),
        "{undo}"
    );
}

/// Clear sets a place's grade and rate to 0 and keeps its row; a place with no row is refused, nothing sent; a place
/// the game does not read, or one changed twice, too.
#[test]
fn a_drop_clear_empties_the_place_and_keeps_its_row() {
    let _one = one();
    let f = monsters();
    f.writing(true);
    for (edits, words) in [
        (vec![Edit::Clear { place: 5 }], "place 5 has no row"),
        (vec![drop(10, "1", "1")], "places 1 to 9"),
        (vec![drop(0, "1", "1")], "places 1 to 9"),
        (vec![drop(1, "1", "1"), Edit::Clear { place: 1 }], "twice"),
        (vec![drop(1, "70000", "1")], "70000 is outside"),
    ] {
        let refused = edit::plan(&f.state, f.id, 0, 2, &edits, None)
            .unwrap_err()
            .message;
        assert!(refused.contains(words), "{refused}");
    }

    let edits = [Edit::Clear { place: 1 }];
    let plan = edit::plan(&f.state, f.id, 0, 1, &edits, None).unwrap();
    assert!(
        plan.statements[0]
            .starts_with("UPDATE [dbo].[MobItems] SET [Grade] = @P1, [DropRate] = @P2 WHERE"),
        "{:?}",
        plan.statements
    );
    assert!(
        plan.statements[0]
            .ends_with("@P1 = 0, @P2 = 0, @P3 = 1, @P4 = 1, @P5 = N'5', @P6 = N'100'")
    );
    f.db.lock().unwrap().trigger = Some(("Grade", "5"));
    assert!(edit::save(&f.state, f.id, 0, 1, &edits, &plan.token).is_err());
    assert_eq!(place(&f, "1", "1"), some("5", "100"), "rolled back");

    f.db.lock().unwrap().trigger = None;
    edit::save(&f.state, f.id, 0, 1, &edits, &plan.token).unwrap();
    assert_eq!(place(&f, "1", "1"), some("0", "0"));
    assert_eq!(
        f.db_rows("MobItems", "MobID", "1").len(),
        9,
        "no row removed"
    );
    let sent = f.db.lock().unwrap().sent.clone();
    assert!(sent.iter().all(|(s, _)| !s.starts_with("DELETE")));
}

/// A monster's own values: a value of the wrong type, out of its column's range, of a column the catalog lacks, or the
/// key, is refused before the plan page; Writing off and a value changed since the plan refuse the save; a read-back
/// difference rolls back; then the values are saved as one UPDATE.
#[test]
fn a_monster_value_out_of_range_is_refused_before_the_plan() {
    let _one = one();
    let f = monsters();
    for (edits, words) in [
        (
            vec![value("AI", "300")],
            "AI: 300 is outside 0 to 255, the range of tinyint",
        ),
        (vec![value("HP", "lots")], "HP: lots is not a whole number"),
        (vec![value("Exp", "40000")], "outside -32768 to 32767"),
        (vec![value("Speed", "1")], "Mobs has no column Speed"),
        (vec![value("MobID", "9")], "MobID finds the row"),
        (vec![value("RowID", "9")], "numbers itself"),
        (Vec::new(), "Change a value first"),
    ] {
        let refused = edit::plan(&f.state, f.id, 0, 1, &edits, None)
            .unwrap_err()
            .message;
        assert!(refused.contains(words), "{refused}");
    }
    assert!(
        edit::plan(&f.state, f.id, 0, 9, &[value("HP", "1")], None).is_err(),
        "no monster 9"
    );
    assert_eq!(f.writes(), (Vec::new(), Vec::new()));

    let edits = [value("HP", "150"), value("ai", "3")];
    let plan = edit::plan(&f.state, f.id, 0, 1, &edits, None).unwrap();
    assert_eq!(
        plan.statements,
        [
            "UPDATE [dbo].[Mobs] SET [HP] = @P1, [AI] = @P2 WHERE [MobID] = @P3 AND CAST([HP] AS nvarchar(max)) = @P4 \
             AND CAST([AI] AS nvarchar(max)) = @P5   -- @P1 = 150, @P2 = 3, @P3 = 1, @P4 = N'100', @P5 = N'1'"
        ]
    );
    let refused = edit::save(&f.state, f.id, 0, 1, &edits, &plan.token).unwrap_err();
    assert_eq!((refused.code, &*refused.message), ("read_only", READ_ONLY));
    f.writing(true);
    f.db.lock().unwrap().trigger = Some(("HP", "149"));
    assert!(edit::save(&f.state, f.id, 0, 1, &edits, &plan.token).is_err());
    assert_eq!(
        f.db.lock()
            .unwrap()
            .value("Mobs", "MobID", "1", "HP")
            .as_deref(),
        Some("100")
    );
    f.db.lock().unwrap().trigger = None;

    f.db.lock().unwrap().at_begin = Some(("Mobs", 0, "AI", "2"));
    let plan2 = edit::plan(&f.state, f.id, 0, 1, &edits, None).unwrap();
    assert_eq!(plan2.token, plan.token);
    let refused = edit::save(&f.state, f.id, 0, 1, &edits, &plan.token)
        .unwrap_err()
        .message;
    assert!(refused.contains("changed 0 rows"), "{refused}");
    let stale = edit::save(&f.state, f.id, 0, 1, &edits, &plan.token)
        .unwrap_err()
        .message;
    assert!(
        stale.contains("changed since this save was shown"),
        "{stale}"
    );

    let plan = edit::plan(&f.state, f.id, 0, 1, &edits, None).unwrap();
    edit::save(&f.state, f.id, 0, 1, &edits, &plan.token).unwrap();
    let db = f.db.lock().unwrap();
    assert_eq!(db.value("Mobs", "MobID", "1", "HP").as_deref(), Some("150"));
    assert_eq!(db.value("Mobs", "MobID", "1", "AI").as_deref(), Some("3"));
    assert_eq!(db.value("Mobs", "MobID", "2", "HP").as_deref(), Some("300"));
}

fn three() -> Fixture {
    let client = ep5_items_of(&[b"Sword", b"Axe", b"Bow"]);
    fixture_of(
        "Item",
        "Item.SData",
        client,
        "items",
        vec![items(), mobs(), drops()],
    )
}

/// The picks of the grades that differ for `keys`.
fn grade_picks(f: &Fixture, keys: &[&str]) -> Vec<Pick> {
    let compared = sync::compared(&f.state, f.table, 0).unwrap();
    (compared.differences.iter())
        .filter(|d| d.column == "Grade" && keys.contains(&d.key.as_str()))
        .map(pick_of)
        .collect()
}

/// `keys` as a window sends them that shows grade `was` for each.
pub(super) fn shown(keys: &[String], was: i64) -> Vec<(String, i64)> {
    keys.iter().map(|k| (k.clone(), was)).collect()
}

fn bags(f: &Fixture) -> Vec<(i64, Vec<String>)> {
    let grades = grades::grades(&f.state, f.table, 0).unwrap();
    (grades.bags.into_iter())
        .map(|b| (b.grade, b.items.into_iter().map(|i| i.key).collect()))
        .collect()
}

/// Bulk Set Grade over three items: one Undo step in the client's table, then one plan page and one transaction of
/// three UPDATEs, the client's file staged once; a read-back difference rolls all three back and puts the file back.
#[test]
fn a_bulk_grade_over_three_items_is_one_transaction() {
    let _one = one();
    let f = three();
    let keys = ["1001", "1002", "1003"].map(String::from);
    assert!(bags(&f).is_empty(), "the client's items have grade 0");
    let state = grades::set_grade(&f.state, f.table, &shown(&keys, 0), "7").unwrap();
    assert!(state.dirty && state.can_undo);
    assert_eq!(bags(&f), [(7, keys.to_vec())]);
    crate::commands::tables::with_doc(&f.state, f.table, |doc| Ok(doc.session.undo()?)).unwrap();
    assert!(bags(&f).is_empty(), "one Undo step");
    grades::set_grade(&f.state, f.table, &shown(&keys, 0), "7").unwrap();

    f.writing(true);
    let picks = grade_picks(&f, &["1001", "1002", "1003"]);
    assert_eq!(picks.len(), 3);
    let plan = sync::plan(&f.state, f.table, 0, &picks, None).unwrap();
    assert_eq!(plan.statements.len(), 3);
    f.db.lock().unwrap().trigger = Some(("Grade", "8"));
    let refused = save(&f.state, f.table, 0, &picks, &plan.token)
        .unwrap_err()
        .message;
    assert!(
        refused.contains("Grade holds 8 where 7 was written"),
        "{refused}"
    );
    assert_eq!(
        f.db_value("1003", "Grade").as_deref(),
        Some("2"),
        "rolled back"
    );
    assert!(f.list().changes.is_empty() && f.dirty());
    assert_eq!(bags(&f), [(7, keys.to_vec())], "the typed grades stay");

    f.db.lock().unwrap().trigger = None;
    let saved = save(&f.state, f.table, 0, &picks, &plan.token).unwrap();
    assert_eq!((saved.rows, saved.staged), (3, true));
    let (writes, steps) = f.writes();
    assert_eq!(steps, [Txn::Begin, Txn::Rollback, Txn::Begin, Txn::Commit]);
    assert_eq!(writes.len(), 6, "three UPDATEs in each transaction");
    assert_eq!(f.list().changes.len(), 1, "the client's file staged once");
    for key in keys {
        assert_eq!(f.db_value(&key, "Grade").as_deref(), Some("7"));
    }
}

/// A new bag: the smallest grade no client item, no database item and no drop holds; items moved into it are saved as their grade; emptying
/// a bag gives its items grade 0. A grade the database's column cannot hold is refused before the plan page.
#[test]
fn a_grade_into_a_new_bag() {
    let _one = one();
    let f = three();
    let grades = grades::grades(&f.state, f.table, 0).unwrap();
    assert_eq!(grades.dropped, [5, 6], "the grades monster drops name");
    assert_eq!(grades.free, 1);
    let keys = ["1001".to_owned(), "1002".to_owned()];
    grades::set_grade(&f.state, f.table, &shown(&keys, 0), "1").unwrap();
    assert_eq!(bags(&f), [(1, keys.to_vec())]);
    assert_eq!(
        grades::grades(&f.state, f.table, 0).unwrap().free,
        3,
        "2 is the database's 1003's"
    );

    f.writing(true);
    let picks = grade_picks(&f, &["1001", "1002"]);
    let plan = sync::plan(&f.state, f.table, 0, &picks, None).unwrap();
    f.db.lock().unwrap().trigger = Some(("Grade", "0"));
    assert!(save(&f.state, f.table, 0, &picks, &plan.token).is_err());
    assert_eq!(f.db_value("1001", "Grade").as_deref(), Some("0"));
    assert!(f.list().changes.is_empty());
    f.db.lock().unwrap().trigger = None;
    save(&f.state, f.table, 0, &picks, &plan.token).unwrap();
    assert_eq!(f.db_value("1002", "Grade").as_deref(), Some("1"));

    grades::set_grade(&f.state, f.table, &shown(&keys, 1), "0").unwrap();
    assert!(bags(&f).is_empty(), "the bag is empty");
    let late = grades::set_grade(&f.state, f.table, &shown(&keys, 1), "3").unwrap_err();
    assert!(late.message.contains("has grade 0 now, not 1"));
    let refused = grades::set_grade(&f.state, f.table, &shown(&keys, 0), "x")
        .unwrap_err()
        .message;
    assert!(refused.contains("not a grade"), "{refused}");
    let refused = grades::set_grade(&f.state, f.table, &[], "3")
        .unwrap_err()
        .message;
    assert!(refused.contains("Pick the items first"), "{refused}");

    grades::set_grade(&f.state, f.table, &shown(&keys[..1], 0), "40000").unwrap();
    let picks = grade_picks(&f, &["1001"]);
    let refused = sync::plan(&f.state, f.table, 0, &picks, None)
        .unwrap_err()
        .message;
    assert!(
        refused.contains("40000 is outside -32768 to 32767"),
        "{refused}"
    );
    let sent = f.db.lock().unwrap().sent.clone();
    let updates = sent.iter().filter(|(s, _)| s.starts_with("UPDATE")).count();
    assert_eq!(updates, 4, "the two of each save, nothing more");
    assert!(!sent.iter().any(|(_, p)| p.contains(&Value::Int(40000))));
}

/// A link that dies outside a save's statements leaves no dead session open, so the window can offer Connect… again.
#[test]
fn a_connection_lost_at_a_read_or_a_begin_counts_as_closed() {
    let _one = one();
    let edits = [value("HP", "600")];
    for at_begin in [false, true] {
        let f = monsters();
        f.writing(true);
        let token = edit::plan(&f.state, f.id, 0, 1, &edits, None);
        let token = token.unwrap().token;
        if at_begin {
            f.db.lock().unwrap().drop_at_begin = true;
            edit::save(&f.state, f.id, 0, 1, &edits, &token).unwrap_err();
        } else {
            f.db.lock().unwrap().dropped = true;
            edit::plan(&f.state, f.id, 0, 1, &edits, None).unwrap_err();
        }
        let view = setup_of(&f.state, f.id).unwrap();
        assert_eq!(view.connections[0].state, ConnectionState::Offline);
        let closed = edit::monster(&f.state, f.id, 0, 101).unwrap_err();
        assert_eq!(closed.code, "offline");
    }
}
