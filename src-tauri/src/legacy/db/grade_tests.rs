//! On the fake database: after a Set Grade every changed grade is picked,
//! however far past the differences the window shows; a new bag is a grade no client item, no database item and
//! no drop holds, and the plan and the save check it again.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use studio_formats::sdata::envelope;
use studio_formats::sdata::item::{EP54_RECORD, ItemFile, ItemRecord};

use super::fake_db::{Fixture, Table, drops, fixture_of, items, mobs, one, pick, pick_of};
use super::grades;
use super::save::{ClientSide, save_bag};
use super::script::Target;
use super::sync::{self, Compared, Pick};
use crate::legacy::setup::Engine;

/// Items per type in [`many`]: a type holds 255 at most.
const PER_TYPE: usize = 250;

/// An Episode 5 `Item.SData` of `n` items (type 1 + i / 250, type id 1 + i % 250, level 11), and the fake's `Items`
/// holding each at level 99: one value of every row differs.
fn many(n: usize) -> (Vec<u8>, Table) {
    let mut groups: Vec<Vec<ItemRecord>> = Vec::new();
    let mut rows = Vec::new();
    for i in 0..n {
        let (kind, id) = (1 + i / PER_TYPE, 1 + i % PER_TYPE);
        let mut fixed = vec![0u8; EP54_RECORD];
        (fixed[0], fixed[1], fixed[4], fixed[14], fixed[15]) = (kind as u8, id as u8, 11, 1, 1);
        let name = format!("I{i}");
        if groups.len() < kind {
            groups.push(Vec::new());
        }
        groups[kind - 1].push(ItemRecord {
            texts: [[name.as_bytes(), b"\0"].concat(), Vec::new()],
            fixed,
        });
        let row = [
            (i + 1).to_string(),
            (kind * 1000 + id).to_string(),
            name,
            kind.to_string(),
            id.to_string(),
            "99".into(),
        ];
        let zeros = std::iter::repeat_n("0".to_owned(), 9);
        rows.push(row.into_iter().chain(zeros).map(Some).collect());
    }
    let file = ItemFile {
        record: EP54_RECORD,
        groups,
    };
    let mut table = items();
    table.rows = rows;
    (envelope::seal(&file.write()).unwrap(), table)
}

/// The picks of the Grade values of `keys` that `compared` shows, as the window takes them after a Set Grade.
fn grade_picks(compared: &Compared, keys: &[String]) -> Vec<Pick> {
    (compared.differences.iter())
        .filter(|d| d.column == "Grade" && keys.contains(&d.key))
        .map(pick_of)
        .collect()
}

/// More values differ than the window shows (3,000): the grades just set on the last three items are still shown and
/// picked, and saved.
#[test]
fn after_a_set_grade_past_the_shown_differences_every_grade_is_picked() {
    let _one = one();
    let (client, table) = many(3_002);
    let f = fixture_of(
        "Item",
        "Item.SData",
        client,
        "items",
        vec![table, mobs(), drops()],
    );
    let keys = ["12250", "13001", "13002"].map(String::from);
    grades::set_grade(&f.state, f.table, &super::edit_tests::shown(&keys, 0), "7").unwrap();

    let plain = sync::compared(&f.state, f.table, 0).unwrap();
    assert_eq!((plain.total, plain.differences.len()), (3_005, 3_000));
    assert!(grade_picks(&plain, &keys).is_empty(), "past the shown");

    let kept = sync::compared_keeping(&f.state, f.table, 0, &keys).unwrap();
    assert_eq!(kept.total, 3_005);
    assert_eq!(
        kept.differences.len(),
        3_005,
        "the first 3,000, and every value of those three rows past them"
    );
    let picks = grade_picks(&kept, &keys);
    assert_eq!(picks.len(), 3);

    f.writing(true);
    let plan = sync::plan(&f.state, f.table, 0, &picks, None).unwrap();
    assert_eq!(plan.statements.len(), 3);
    let saved = save_bag(
        &f.state,
        f.table,
        0,
        &picks,
        &plan.token,
        None,
        &ClientSide::Whole,
    )
    .unwrap();
    assert_eq!(saved.rows, 3);
    for key in &keys {
        assert_eq!(f.db_value(key, "Grade").as_deref(), Some("7"));
    }
    assert_eq!(f.db_value("12249", "Grade").as_deref(), Some("0"));
}

/// The fake's item `item` holds `grade` in the database, as another writer may make it.
fn hold(f: &Fixture, item: &str, grade: &str) {
    let mut db = f.db.lock().unwrap();
    let table = (db.tables.iter_mut()).find(|t| t.name == "Items").unwrap();
    let (id, at) = (table.at("ItemID"), table.at("Grade"));
    let row = (table.rows.iter_mut())
        .find(|r| r[id].as_deref() == Some(item))
        .unwrap();
    row[at] = Some(grade.into());
}

/// A new bag skips the grades the database's items hold, not only the client's and the drops'; a database item that
/// takes the new bag's grade after it was chosen stops its plan and its save, and nothing is sent.
#[test]
fn a_new_bag_is_a_grade_no_item_of_the_database_holds() {
    let _one = one();
    let client = super::fake_db::ep5_items_of(&[b"Sword", b"Axe", b"Bow"]);
    let f = fixture_of(
        "Item",
        "Item.SData",
        client,
        "items",
        vec![items(), mobs(), drops()],
    );
    hold(&f, "1002", "1");
    let found = grades::grades(&f.state, f.table, 0).unwrap();
    assert!(found.bags.is_empty(), "the client's items have grade 0");
    assert_eq!(
        found.free, 3,
        "1 and 2 are the database's (1002, 1003), 5 and 6 the drops'"
    );

    let keys = ["1001".to_owned()];
    grades::set_grade(&f.state, f.table, &super::edit_tests::shown(&keys, 0), "3").unwrap();
    f.writing(true);
    let picks = vec![pick(&f, "1001", "Grade")];
    let plan = sync::plan_bag(&f.state, f.table, 0, &picks, None, Some(3)).unwrap();
    hold(&f, "1003", "3");
    for refused in [
        sync::plan_bag(&f.state, f.table, 0, &picks, None, Some(3)).unwrap_err(),
        save_bag(
            &f.state,
            f.table,
            0,
            &picks,
            &plan.token,
            Some(3),
            &ClientSide::Whole,
        )
        .unwrap_err(),
    ] {
        assert!(
            refused.message.contains(
                "Grade 3 is not a new bag any more: 1 item of the database holds it (1003)"
            ),
            "{}",
            refused.message
        );
    }
    assert!(f.writes().0.is_empty(), "nothing was sent");
    assert!(f.list().changes.is_empty(), "nothing was staged");

    hold(&f, "1003", "2");
    let plan = sync::plan_bag(&f.state, f.table, 0, &picks, None, Some(3)).unwrap();
    save_bag(
        &f.state,
        f.table,
        0,
        &picks,
        &plan.token,
        Some(3),
        &ClientSide::Whole,
    )
    .unwrap();
    assert_eq!(f.db_value("1001", "Grade").as_deref(), Some("3"));

    let more = ["1002".to_owned()];
    grades::set_grade(&f.state, f.table, &super::edit_tests::shown(&more, 0), "3").unwrap();
    let picks = vec![pick(&f, "1002", "Grade")];
    assert!(
        sync::plan_bag(&f.state, f.table, 0, &picks, None, Some(3)).is_ok(),
        "1001 holds 3 in both: it is the bag's own"
    );
    let refused = sync::plan_bag(&f.state, f.table, 0, &picks, None, Some(2))
        .unwrap_err()
        .message;
    assert!(refused.contains("Grade 2 is not a new bag"), "{refused}");
}

/// Who drops a grade: each drop place that names it, by monster, with its rate and the monster's name; a grade
/// nobody drops is an empty list, and grade 0, an empty place, is refused.
#[test]
fn the_monsters_that_drop_a_grade() {
    let _one = one();
    let f = fixture_of(
        "Item",
        "Item.SData",
        super::fake_db::ep5_items(),
        "items",
        vec![items(), mobs(), drops()],
    );
    let of = |grade| {
        let found = grades::droppers(&f.state, f.table, 0, grade).unwrap();
        assert!(!found.more);
        (found.places.into_iter())
            .map(|d| (d.mob, d.name, d.place, d.rate))
            .collect::<Vec<_>>()
    };
    let one = |mob, name: &str, place, rate: &str| (mob, Some(name.to_owned()), place, rate.into());
    assert_eq!(of(5), [one(1, "Wolf", 1, "100"), one(2, "Bear", 1, "10")]);
    assert_eq!(of(6), [one(1, "Wolf", 2, "50")]);
    let names = |f: &Fixture| {
        let db = f.db.lock().unwrap();
        let sent = (db.sent.iter()).filter(|(s, _)| s.contains("FROM [dbo].[Mobs]"));
        sent.cloned().collect::<Vec<_>>()
    };
    let asked = names(&f);
    assert_eq!(
        asked.last().unwrap(),
        &(
            "SELECT CAST([MobID] AS nvarchar(max)), CAST([MobName] AS nvarchar(max)) FROM [dbo].[Mobs] WHERE \
             CAST([MobID] AS nvarchar(max)) IN (@P1)"
                .to_owned(),
            vec![super::Value::Text("1".into())]
        ),
        "the one monster found, not the whole table"
    );
    assert!(of(7).is_empty());
    assert_eq!(names(&f).len(), asked.len(), "nobody to name");
    let refused = grades::droppers(&f.state, f.table, 0, 0).unwrap_err();
    assert!(refused.message.contains("empty"), "{}", refused.message);

    f.db.lock().unwrap().tables[1].rows.remove(1);
    assert_eq!(of(5)[1], (2, None, 1, "10".into()), "no row in Mobs");
    assert!(grades::droppers(&f.state, f.table, 0, 5).unwrap().named);

    {
        let mut db = f.db.lock().unwrap();
        let mobs = &mut db.tables[1];
        let at = mobs.at("MobName");
        mobs.columns.remove(at);
        mobs.rows.iter_mut().for_each(|r| drop(r.remove(at)));
    }
    assert!(!grades::droppers(&f.state, f.table, 0, 5).unwrap().named);
    assert_eq!(
        of(5),
        [(1, None, 1, "100".into()), (2, None, 1, "10".into())],
        "a Mobs without names still says who drops it"
    );
    assert!(f.writes().0.is_empty() && f.writes().1.is_empty());
}

/// The read of a grade's drop places, in each dialect's own words, the grade as a parameter.
#[test]
fn the_read_of_a_grades_drops_in_each_dialect() {
    let column = |name: &str| super::browse::DbColumn {
        name: name.into(),
        kind: "smallint".into(),
        identity: false,
    };
    let columns = ["MobID", "ItemOrder", "DropRate", "Grade"].map(column);
    let [mob, order, rate, grade] = &columns;
    let read = |engine, schema| {
        let target = Target::of(engine, engine, schema);
        grades::drops_read(&target, "MobItems", &[mob, order, rate], grade)
    };
    assert_eq!(
        read(Engine::SqlServer, "dbo"),
        "SELECT CAST([MobID] AS nvarchar(max)), CAST([ItemOrder] AS nvarchar(max)), CAST([DropRate] AS nvarchar(max)) \
         FROM [dbo].[MobItems] WHERE CAST([Grade] AS nvarchar(max)) = @P1 ORDER BY [MobItems].[MobID], \
         [MobItems].[ItemOrder] OFFSET 0 ROWS FETCH NEXT 5001 ROWS ONLY"
    );
    assert_eq!(
        read(Engine::Postgres, "ps_gamedefs"),
        "SELECT \"MobID\"::text, \"ItemOrder\"::text, \"DropRate\"::text FROM \"ps_gamedefs\".\"MobItems\" WHERE \
         \"Grade\"::text = $1::text ORDER BY \"MobItems\".\"MobID\", \"MobItems\".\"ItemOrder\" LIMIT 5001"
    );
}
