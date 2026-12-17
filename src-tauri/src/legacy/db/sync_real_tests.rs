//! On a throwaway SQL Server copy, opt-in as the connection check (`STUDIO_LEGACY_MSSQL` =
//! `host:port`, set for the run only): Windows sign-in, `PS_GameDefs_Test` only, read only. Writing is never switched
//! on, so no statement that changes the database can leave (`Session::write`); none is made. Browse counts the old
//! server's tables; "Use this value" brings the copy's values into a client's table, which is never saved. With
//! `STUDIO_LEGACY_SAMPLES` set too, a real Episode 5 client's own tables are compared, read in place.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::sync::atomic::AtomicBool;

use tauri::async_runtime::block_on;

use super::browse;
use super::fake_db::pick_of;
use super::script::{self, Target};
use super::sync::{self, Pick};
use super::tests::ONE;
use super::{Security, connect, disconnect, lock};
use crate::commands::legacy_open::open;
use crate::commands::tables::{open_table, with_doc};
use crate::legacy::setup::{Connection, Engine};
use crate::state::AppState;

/// The one database these tests may open.
const COPY: &str = "PS_GameDefs_Test";

/// The rows of the copy's tables (counted on it, read only, 2026-12-11).
const COUNTS: [(&str, u64); 5] = [
    ("Items", 23_787),
    ("Mobs", 3_088),
    ("MobItems", 27_792),
    ("Skills", 6_168),
    ("ProductList", 546),
];

pub(super) fn copy() -> Option<Connection> {
    let Some(place) = std::env::var_os("STUDIO_LEGACY_MSSQL") else {
        eprintln!("STUDIO_LEGACY_MSSQL is not set: the real SQL Server check is skipped");
        return None;
    };
    let place = place.to_string_lossy().into_owned();
    let (host, port) = place
        .rsplit_once(':')
        .expect("STUDIO_LEGACY_MSSQL is host:port");
    Some(Connection {
        engine: Engine::SqlServer,
        host: host.into(),
        port: port.parse().expect("a port number"),
        database: COPY.into(),
        user: String::new(),
    })
}

/// Connects the client open as `id` to the copy, read only, as Connect does.
pub(super) fn connected(state: &AppState, id: u64, connection: Connection) {
    let words = connect(
        state,
        id,
        connection,
        None,
        super::engine,
        Security::Checked,
        &AtomicBool::new(false),
        |_| {},
        || {},
    );
    eprintln!("{}", words.unwrap().unwrap());
}

/// Browse: each of the old server's tables counts its rows, a page holds them as text, a monster's drops and a grade's
/// items are found by a filter, and every row of the item mall makes a script in both dialects.
#[test]
fn browse_counts_the_owners_copy_and_filters_drops_and_grades() {
    let Some(connection) = copy() else { return };
    let _one = ONE
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let dir = tempfile::tempdir().unwrap();
    let (state, id) = super::tests::opened(dir.path());
    connected(&state, id, connection);
    let (_, session) = super::opened(&state, id, 0).unwrap();
    let mut s = lock(&session);
    assert!(!s.writing());
    for (table, rows) in COUNTS {
        let page = browse::page(&mut s, table, None, 100, 50).unwrap();
        eprintln!(
            "{table}: {} rows, {} columns",
            page.total,
            page.columns.len()
        );
        assert_eq!(page.total, rows, "{table}");
        assert_eq!(page.rows.len(), 50);
        assert!(page.rows.iter().all(|r| r.len() == page.columns.len()));
    }
    let drops = browse::page(&mut s, "MobItems", Some(("MobID", "1")), 0, 50).unwrap();
    let mob = drops
        .columns
        .iter()
        .position(|c| c.name == "MobID")
        .unwrap();
    assert!(drops.total > 0 && drops.rows.iter().all(|r| r[mob].as_deref() == Some("1")));
    let grade = browse::page(&mut s, "Items", Some(("Grade", "1")), 0, 10).unwrap();
    eprintln!(
        "drops of mob 1: {}; items of grade 1: {}",
        drops.total, grade.total
    );

    let table = browse::table_of(&s, "productlist").unwrap();
    let columns = browse::columns(&mut s, &table).unwrap();
    let rows = browse::rows(&mut s, &table, &columns).unwrap();
    for to in [Engine::SqlServer, Engine::Postgres] {
        let target = Target::of(Engine::SqlServer, to, "dbo");
        let statements = script::inserts(&target, &table, &columns, &rows).unwrap();
        let text = script::render(to, &[], &statements).unwrap();
        let made = match to {
            Engine::SqlServer => text.matches("EXEC sp_executesql").count(),
            Engine::Postgres => text.matches("\nINSERT INTO ").count(),
            Engine::Sqlite => unreachable!("only SQL Server and PostgreSQL are written here"),
        };
        assert_eq!(made, 546, "{to:?}");
        assert!(
            !text.contains("RowID") && !text.contains("rowid"),
            "the identity is left out"
        );
    }
    drop(s);
    disconnect(&state, id).unwrap();
}

/// "Use this value" from the copy into a made Episode 5 item table (items 1001 and 1002): its values come in as one
/// Undo step and then match the copy's; a save's plan shows its statements and sends nothing. Never saved.
#[test]
fn use_this_value_from_the_owners_copy() {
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

    let compared = sync::compared(&state, table, 0).unwrap();
    eprintln!(
        "{}: {} client rows, {} database rows, {} values differ, not compared: {:?}",
        compared.table,
        compared.client_rows,
        compared.database_rows,
        compared.total,
        compared.not_compared
    );
    assert_eq!((compared.client_rows, compared.database_rows), (2, 23_787));
    let picks: Vec<Pick> = (compared.differences.iter())
        .filter(|d| d.no_import.is_none())
        .map(pick_of)
        .collect();
    assert!(!picks.is_empty());
    let plan = sync::plan(&state, table, 0, &picks, None).unwrap();
    assert!(!plan.writing && plan.rows == 2, "{:?}", plan.statements);
    eprintln!("{}", plan.statements.join("\n"));

    let after = sync::import(&state, table, 0, &picks).unwrap();
    assert!(after.dirty && after.can_undo);
    let again = sync::compared(&state, table, 0).unwrap();
    assert!(
        again.differences.iter().all(|d| d.no_import.is_some()),
        "{:?}",
        again.differences
    );
    with_doc(&state, table, |doc| Ok(doc.session.undo()?)).unwrap();
    assert_eq!(
        sync::compared(&state, table, 0).unwrap().total,
        compared.total,
        "one Undo step"
    );
    disconnect(&state, id).unwrap();
}

/// With a real Episode 5 client too: its items, monsters, skills and item mall beside the copy's tables, read in
/// place; the values of one row of each come in and match the copy's. Nothing is saved.
#[test]
fn the_owners_episode_5_tables_beside_the_copy() {
    let Some(connection) = copy() else { return };
    let Some(samples) = crate::legacy::real_tests::samples() else {
        eprintln!("STUDIO_LEGACY_SAMPLES is not set: the client's tables are not compared");
        return;
    };
    let _one = ONE
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let dir = tempfile::tempdir().unwrap();
    let state = crate::legacy::route::tests::state(&dir.path().join("profile"));
    let id = open(&state, &samples.join("EP5").join("data.sah"))
        .unwrap()
        .id;
    connected(&state, id, connection);
    let archive = state.archive(id).unwrap();
    for wanted in ["item.sdata", "monster.sdata", "skill.sdata", "cash.sdata"] {
        let found = (0..archive.pack.entries().len()).find(|&i| {
            let name = archive.pack.display_name(i).to_lowercase();
            (name == wanted || name.ends_with(&format!("\\{wanted}"))) && !name.contains("npcskill")
        });
        let Some(entry) = found else {
            eprintln!("EP5 has no {wanted}");
            continue;
        };
        let table = block_on(open_table(&state, id, entry)).unwrap().table_id;
        let compared = sync::compared(&state, table, 0).unwrap();
        eprintln!(
            "{}: {} client rows, {} database rows, {} values differ, {} rows only in the client, problems {:?}",
            archive.pack.display_name(entry),
            compared.client_rows,
            compared.database_rows,
            compared.total,
            compared.only_client_count,
            compared.problems.iter().take(3).collect::<Vec<_>>()
        );
        let mut by_column = std::collections::BTreeMap::<&str, usize>::new();
        for d in &compared.differences {
            *by_column.entry(&d.column).or_default() += 1;
        }
        let mut by_column: Vec<_> = by_column.into_iter().collect();
        by_column.sort_by_key(|c| std::cmp::Reverse(c.1));
        eprintln!(
            "  most (of the first shown): {:?}",
            &by_column[..by_column.len().min(8)]
        );
        eprintln!("  for example: {:?}", compared.differences.first());
        assert!(compared.client_rows > 0 && compared.database_rows > 0);
        let first = compared
            .differences
            .iter()
            .find(|d| d.no_import.is_none() && d.no_write.is_none());
        if let Some(d) = first {
            let key = d.key.clone();
            let picks: Vec<Pick> = (compared.differences.iter())
                .filter(|e| e.key == key && e.no_import.is_none())
                .map(pick_of)
                .collect();
            sync::import(&state, table, 0, &picks).unwrap();
            let again = sync::compared(&state, table, 0).unwrap();
            assert!(
                again
                    .differences
                    .iter()
                    .all(|e| e.key != key || e.no_import.is_some()),
                "{key}"
            );
        }
    }
    drop(archive);
    disconnect(&state, id).unwrap();
}
