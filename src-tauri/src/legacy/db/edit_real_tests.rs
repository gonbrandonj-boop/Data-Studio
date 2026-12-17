//! On a throwaway SQL Server copy, opt-in as the connection check (`STUDIO_LEGACY_MSSQL` =
//! `host:port`, set for the run only): Windows sign-in, `PS_GameDefs_Test` only, read only. Writing is never switched
//! on, so no statement that changes the database can leave (`Session::write`); none is made. Counts the drop places and
//! the grades in use, reads a monster as its editor shows it, plans a drop change without sending it, and reads the
//! grades beside a made Episode 5 item table.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use tauri::async_runtime::block_on;

use super::edit::{self, Edit};
use super::sync_real_tests::{connected, copy};
use super::tests::ONE;
use super::{Session, grades, lock};
use crate::commands::legacy_open::open;
use crate::commands::tables::open_table;

/// What the copy holds (counted on it, read only, 2026-12-12): its drop rows and places, the places held twice, the
/// rows of grade 0, the monsters with drops, and the grades the drops and the items use.
const COUNTS: [(&str, &str, &str); 9] = [
    ("rows", "SELECT COUNT_BIG(*) FROM [dbo].[MobItems]", "27792"),
    (
        "places",
        "SELECT COUNT_BIG(*) FROM (SELECT DISTINCT [MobID], [ItemOrder] FROM [dbo].[MobItems]) p",
        "27792",
    ),
    (
        "places held twice",
        "SELECT COUNT_BIG(*) FROM (SELECT [MobID] FROM [dbo].[MobItems] GROUP BY [MobID], [ItemOrder] HAVING \
         COUNT_BIG(*) > 1) p",
        "0",
    ),
    (
        "places outside 1 to 9",
        "SELECT COUNT_BIG(*) FROM [dbo].[MobItems] WHERE [ItemOrder] NOT BETWEEN 1 AND 9",
        "0",
    ),
    (
        "empty places (grade 0)",
        "SELECT COUNT_BIG(*) FROM [dbo].[MobItems] WHERE [Grade] = 0",
        "22170",
    ),
    (
        "monsters with drops",
        "SELECT COUNT_BIG(DISTINCT [MobID]) FROM [dbo].[MobItems]",
        "3088",
    ),
    (
        "grades drops name",
        "SELECT COUNT_BIG(DISTINCT [Grade]) FROM [dbo].[MobItems] WHERE [Grade] <> 0",
        "197",
    ),
    (
        "grades items have",
        "SELECT COUNT_BIG(DISTINCT [Grade]) FROM [dbo].[Items] WHERE [Grade] <> 0",
        "394",
    ),
    (
        "grades drops name that no item has",
        "SELECT COUNT_BIG(DISTINCT [Grade]) FROM [dbo].[MobItems] m WHERE [Grade] <> 0 AND NOT EXISTS (SELECT 1 FROM \
         [dbo].[Items] i WHERE i.[Grade] = m.[Grade])",
        "120",
    ),
];

/// The one value `sql` counts, read as text.
fn count(s: &mut Session, sql: &str) -> String {
    let text = (sql.replacen("SELECT ", "SELECT CAST(", 1)).replacen(
        " FROM ",
        " AS nvarchar(max)) FROM ",
        1,
    );
    let rows = s.read(&text, &[]).unwrap();
    rows[0][0].clone().unwrap_or_default()
}

/// The drop places and grades of the copy, counted; monster 1 as its editor shows it, and a drop change planned (shown
/// only: Writing stays off and nothing is sent).
#[test]
fn the_owners_drop_places_and_grades() {
    let Some(connection) = copy() else { return };
    let _one = ONE
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let dir = tempfile::tempdir().unwrap();
    let (state, id) = super::tests::opened(dir.path());
    connected(&state, id, connection);
    {
        let (_, session) = super::opened(&state, id, 0).unwrap();
        let mut s = lock(&session);
        for (what, sql, expected) in COUNTS {
            let found = count(&mut s, sql);
            eprintln!("MobItems, {what}: {found}");
            assert_eq!(found, expected, "{what}");
        }
    }
    let monster = edit::monster(&state, id, 0, 1).unwrap();
    let used: Vec<String> = (monster.drops.iter())
        .filter(|d| d.grade.as_deref().is_some_and(|g| g != "0"))
        .map(|d| format!("{} {:?} {:?}", d.place, d.grade, d.rate))
        .collect();
    eprintln!(
        "Monster 1: {} columns, drops {used:?}",
        monster.columns.len()
    );
    assert_eq!((monster.columns.len(), monster.drops.len()), (70, 9));
    assert!(
        monster.drops.iter().all(|d| d.grade.is_some()),
        "all nine rows"
    );

    let last = monster.drops[8].clone();
    let edits = [Edit::Drop {
        place: 9,
        grade: last.grade.clone().unwrap(),
        rate: "1".into(),
    }];
    let plan = edit::plan(&state, id, 0, 1, &edits, None).unwrap();
    eprintln!("{}", plan.statements[0]);
    assert!(!plan.writing && plan.statements[0].starts_with("UPDATE [dbo].[MobItems]"));
    let refused = edit::save(&state, id, 0, 1, &edits, &plan.token).unwrap_err();
    assert_eq!(refused.code, "read_only");
    let after = edit::monster(&state, id, 0, 1).unwrap();
    assert_eq!(after.drops[8].rate, last.rate, "nothing was sent");
    let _ = super::disconnect(&state, id);
}

/// The grades beside a made Episode 5 item table: its two items have none, the drops name the copy's 197, and the new
/// bag is a grade no database item holds either.
#[test]
fn the_owners_grades_beside_an_item_table() {
    let Some(connection) = copy() else { return };
    let _one = ONE
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let dir = tempfile::tempdir().unwrap();
    let state = crate::legacy::route::tests::state(&dir.path().join("profile"));
    let sah = crate::legacy::route::tests::client_of(
        &dir.path().join("EP5"),
        &[("Item", vec![("Item.SData", super::fake_db::ep5_items())])],
    );
    let id = open(&state, &sah).unwrap().id;
    let entry = crate::legacy::route::tests::entry(&state, id, r"Item\Item.SData");
    let table = block_on(open_table(&state, id, entry)).unwrap().table_id;
    connected(&state, id, connection);
    let found = grades::grades(&state, table, 0).unwrap();
    eprintln!(
        "{} bags, {} grades dropped, the first free {}",
        found.bags.len(),
        found.dropped.len(),
        found.free
    );
    assert_eq!((found.bags.len(), found.dropped.len()), (0, 197));
    assert!(!found.dropped.contains(&found.free));
    let (_, session) = super::opened(&state, id, 0).unwrap();
    let held = format!(
        "SELECT COUNT_BIG(*) FROM [dbo].[Items] WHERE [Grade] = {}",
        found.free
    );
    assert_eq!(
        count(&mut lock(&session), &held),
        "0",
        "no database item holds the new bag (review 2, I-2)"
    );
    let _ = super::disconnect(&state, id);
}
