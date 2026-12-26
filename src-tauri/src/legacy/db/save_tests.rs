//! On the fake database ([`super::fake_db`]): scripts go through the export
//! guard; a commit whose answer is lost keeps the staged file and says the outcome is unknown; a one-column
//! key is taken whole; a value changed after the plan is not overwritten; a connection lost before the commit
//! puts everything back; the item mall pairs with `ProductList`.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use studio_formats::sdata::cash::{CashFile, CashRecord, HEAD};
use studio_formats::sdata::envelope;

use super::fake_db::{Fixture, Table, fixture, fixture_of, items, one, pick};
use super::rows::More;
use super::save::save;
use super::sync;
use super::{Txn, Value};
use crate::legacy::setup::{ConnectionState, Engine, setup_of};

/// Both script writers refuse a path inside the open client's folder, and write nothing there; elsewhere they write.
#[test]
fn a_script_into_an_open_clients_folder_is_refused_and_writes_nothing() {
    let _one = one();
    let f = fixture();
    f.set(0, "required_level", "70");
    let into = f.client.join("Items-sqlserver.sql");
    let refused =
        super::script::export(&f.state, f.id, 0, "Items", Engine::SqlServer, &into).unwrap_err();
    assert!(
        refused.message.contains("old client's folder"),
        "{}",
        refused.message
    );
    let plan = f.client.join("plan.sql");
    let picks = [pick(&f, "1001", "Reqlevel")];
    let refused = sync::write_plan(
        &f.state,
        f.table,
        0,
        &picks,
        Engine::Postgres,
        &plan,
        More::default(),
    )
    .unwrap_err();
    assert!(
        refused.message.contains("old client's folder"),
        "{}",
        refused.message
    );
    assert!(!into.exists() && !plan.exists(), "nothing written there");

    let out = f.dir.path().join("out");
    let rows = super::script::export(
        &f.state,
        f.id,
        0,
        "Items",
        Engine::SqlServer,
        &out.join("Items.sql"),
    )
    .unwrap();
    assert_eq!(rows, 3);
    sync::write_plan(
        &f.state,
        f.table,
        0,
        &picks,
        Engine::Postgres,
        &out.join("plan.sql"),
        More::default(),
    )
    .unwrap();

    // A script that is there is never written over: the second export of the same plan is refused, and the file
    // keeps every byte it had, the line added to it since too.
    let kept = out.join("plan.sql");
    let mut was = std::fs::read(&kept).unwrap();
    assert!(!was.is_empty());
    was.extend(b"-- run on the test server\n");
    std::fs::write(&kept, &was).unwrap();
    let refused = sync::write_plan(
        &f.state,
        f.table,
        0,
        &picks,
        Engine::Postgres,
        &kept,
        More::default(),
    )
    .unwrap_err();
    assert!(
        refused.message.contains("is there already")
            && refused.message.contains("Nothing was written"),
        "{}",
        refused.message
    );
    assert_eq!(std::fs::read(&kept).unwrap(), was);
}

/// COMMIT reaches the database and the connection drops before its answer: the database holds the values, so the words
/// never say it was left as it was. The client's file stays staged, the save's script is kept as unconfirmed, and the
/// connection is closed.
#[test]
fn a_commit_whose_answer_is_lost_keeps_the_staged_file_and_says_so() {
    let _one = one();
    let f = fixture();
    f.set(0, "required_level", "70");
    f.writing(true);
    f.db.lock().unwrap().drop_at_commit = true;
    let picks = [pick(&f, "1001", "Reqlevel")];
    let plan = sync::plan(&f.state, f.table, 0, &picks, None).unwrap();

    let lost = save(&f.state, f.table, 0, &picks, &plan.token).unwrap_err();
    assert_eq!(lost.code, "unconfirmed", "{}", lost.message);
    assert!(
        lost.message.contains("cannot tell whether"),
        "{}",
        lost.message
    );
    assert!(!lost.message.contains("left as it was"), "{}", lost.message);
    assert_eq!(
        f.db_value("1001", "Reqlevel").as_deref(),
        Some("70"),
        "it did commit"
    );
    assert_eq!(f.writes().1, [Txn::Begin, Txn::Commit]);
    assert_eq!(f.list().changes.len(), 1, "the client's file stays staged");
    assert!(!f.dirty());
    let mut scripts = f.scripts();
    scripts.sort();
    // The save's script, and beside it what takes the save back: the database may hold the values.
    assert!(
        scripts.len() == 2
            && scripts[0].ends_with("-unconfirmed-undo.sql")
            && scripts[1].ends_with("-unconfirmed.sql"),
        "{scripts:?}"
    );
    for kept in &scripts {
        assert!(lost.message.contains(kept), "{}", lost.message);
    }
    let undo = std::fs::read_to_string(f.work().join("database").join(&scripts[0])).unwrap();
    // The old value again (11), in the row 1001 finds, only while it still holds the value the save wrote (70).
    assert!(
        undo.contains(
            "EXEC sp_executesql N'UPDATE [dbo].[Items] SET [Reqlevel] = @P1 WHERE [ItemID] = @P2 AND [Reqlevel] = @P3', \
             N'@P1 bigint, @P2 bigint, @P3 bigint', @P1 = 11, @P2 = 1001, @P3 = 70;"
        ),
        "{undo}"
    );
    assert!(undo.contains("the studio never runs it"), "{undo}");
    assert!(!undo.contains("NOT taken back"), "{undo}");
    let view = setup_of(&f.state, f.id).unwrap();
    assert_eq!(view.connections[0].state, ConnectionState::Offline);
}

/// A commit whose answer was lost is sent once. The studio sends nothing after it: the connection is closed, and the
/// same save asked again, as a second try would ask it, is refused before any statement. Only the person, connected
/// again and having looked, can save again.
#[test]
fn a_commit_whose_answer_was_lost_is_never_sent_again_by_the_studio() {
    let _one = one();
    let f = fixture();
    f.set(0, "required_level", "70");
    f.writing(true);
    f.db.lock().unwrap().drop_at_commit = true;
    let picks = [pick(&f, "1001", "Reqlevel")];
    let plan = sync::plan(&f.state, f.table, 0, &picks, None).unwrap();
    let lost = save(&f.state, f.table, 0, &picks, &plan.token).unwrap_err();
    assert_eq!(lost.code, "unconfirmed", "{}", lost.message);
    let sent = f.writes();
    assert_eq!(sent.1, [Txn::Begin, Txn::Commit]);

    // The database would take it now: nothing reaches it all the same.
    f.db.lock().unwrap().drop_at_commit = false;
    for _ in 0..3 {
        let again = save(&f.state, f.table, 0, &picks, &plan.token).unwrap_err();
        assert_ne!(again.code, "unconfirmed", "{}", again.message);
    }
    let after = f.writes();
    assert_eq!(after.0.len(), sent.0.len(), "no statement was sent again");
    assert_eq!(
        after.1, sent.1,
        "no transaction was begun or committed again"
    );
    let view = setup_of(&f.state, f.id).unwrap();
    assert_eq!(view.connections[0].state, ConnectionState::Offline);

    // One place sends COMMIT, and the transaction it ends is run from one place, once, with no loop around it.
    let source = include_str!("save.rs");
    assert_eq!(source.matches("Txn::Commit").count(), 1);
    assert_eq!(source.matches("run(&mut s, planned)").count(), 1);
    let around = &source[source.find("let ran = run(&mut s, planned);").unwrap() - 600..];
    let around = &around[..around.find("tracing::info!").unwrap()];
    for line in around.lines().map(str::trim_start) {
        let looped = ["loop ", "loop{", "while ", "for "]
            .iter()
            .any(|w| line.starts_with(w));
        assert!(
            !looped && !line.contains("retry"),
            "around the save's one transaction: {line}"
        );
    }
}

/// The connection drops at the UPDATE, before any commit: the rollback cannot be sent, so the connection is closed and
/// the database rolls back itself. The change list is put back and the words end each sentence.
#[test]
fn a_connection_lost_before_the_commit_puts_everything_back_and_closes_it() {
    let _one = one();
    let f = fixture();
    f.set(0, "required_level", "70");
    f.writing(true);
    f.db.lock().unwrap().drop_at_write = true;
    let picks = [pick(&f, "1001", "Reqlevel")];
    let plan = sync::plan(&f.state, f.table, 0, &picks, None).unwrap();

    let refused = save(&f.state, f.table, 0, &picks, &plan.token)
        .unwrap_err()
        .message;
    assert!(refused.contains("reset (fake). "), "{refused}");
    assert!(refused.contains("left as it was"), "{refused}");
    assert!(f.list().changes.is_empty(), "put back");
    assert!(f.dirty());
    assert_eq!(f.cell(0, "required_level"), "70");
    assert!(f.scripts().is_empty());
    let view = setup_of(&f.state, f.id).unwrap();
    assert_eq!(view.connections[0].state, ConnectionState::Offline);
}

/// A Disconnect while a save runs (here just after its UPDATE) stops it before the commit: it
/// is rolled back, the client's change list is put back, and the table keeps its values.
#[test]
fn a_disconnect_during_a_save_stops_it_before_the_commit() {
    let _one = one();
    let f = fixture();
    f.set(0, "required_level", "70");
    f.writing(true);
    let work = crate::legacy::setup::work_of(&f.state, f.id).unwrap();
    let disconnect = move || super::close(&work, &super::tests::windows());
    f.db.lock().unwrap().at_write = Some(Box::new(disconnect));
    let picks = [pick(&f, "1001", "Reqlevel")];
    let plan = sync::plan(&f.state, f.table, 0, &picks, None).unwrap();
    let before = f.db_value("1001", "Reqlevel");

    let refused = save(&f.state, f.table, 0, &picks, &plan.token)
        .unwrap_err()
        .message;
    assert!(refused.contains("disconnected"), "{refused}");
    assert!(refused.contains("left as it was"), "{refused}");
    assert_eq!(f.db_value("1001", "Reqlevel"), before);
    assert_eq!(f.writes().1, [Txn::Begin, Txn::Rollback]);
    assert!(f.list().changes.is_empty(), "put back");
    assert!(f.dirty());
    assert_eq!(f.cell(0, "required_level"), "70");
}

/// Another writer changes the value after the plan was checked and before the UPDATE: the UPDATE matches the value shown
/// too, so it changes no row and the save rolls back; the other writer's value stays.
#[test]
fn a_value_changed_after_the_plan_is_not_overwritten() {
    let _one = one();
    let f = fixture();
    f.set(0, "required_level", "70");
    f.writing(true);
    let picks = [pick(&f, "1001", "Reqlevel")];
    let plan = sync::plan(&f.state, f.table, 0, &picks, None).unwrap();
    assert!(
        plan.statements[0].starts_with(
            "UPDATE [dbo].[Items] SET [Reqlevel] = @P1 WHERE [ItemID] = @P2 AND CAST([Reqlevel] AS nvarchar(max)) = @P3"
        ),
        "{:?}",
        plan.statements
    );
    f.db.lock().unwrap().at_begin = Some(("Items", 0, "Reqlevel", "12"));

    let refused = save(&f.state, f.table, 0, &picks, &plan.token)
        .unwrap_err()
        .message;
    assert!(refused.contains("changed 0 rows"), "{refused}");
    assert_eq!(f.db_value("1001", "Reqlevel").as_deref(), Some("12"));
    assert_eq!(f.writes().1, [Txn::Begin, Txn::Rollback]);
    assert!(f.list().changes.is_empty() && f.dirty());
    assert_eq!(f.cell(0, "required_level"), "70");
}

/// An Episode 5 `Cash.SData`: products "A" (Potion, 100, item 100001 x1) and "A/B" (Elixir, 250, item 100002 x2).
fn ep5_cash() -> Vec<u8> {
    let product = |name: &[u8], code: &[u8], price: u32, item: u32, count: u8| {
        let mut head = [0u8; HEAD];
        head[12..16].copy_from_slice(&price.to_le_bytes());
        head[16..20].copy_from_slice(&item.to_le_bytes());
        head[20] = count;
        CashRecord {
            head,
            texts: [
                [name, b"\0"].concat(),
                [code, b"\0"].concat(),
                b"\0".to_vec(),
            ],
        }
    };
    let file = CashFile {
        products: vec![
            product(b"Potion", b"A", 100, 100_001, 1),
            product(b"Elixir", b"A/B", 250, 100_002, 2),
        ],
    };
    envelope::seal(&file.write().unwrap()).unwrap()
}

fn products() -> Table {
    Table::new(
        "ProductList",
        &[
            ("RowID", "int"),
            ("ProductName", "varchar"),
            ("ProductCode", "varchar"),
            ("BuyCost", "int"),
            ("ItemID1", "int"),
            ("ItemCount1", "tinyint"),
        ],
        &[
            &["1", "Potion", "A", "100", "100001", "1"],
            &["2", "Elixir", "A/B", "200", "100005", "3"],
        ],
    )
}

fn cash() -> Fixture {
    fixture_of(
        "Item",
        "Cash.SData",
        ep5_cash(),
        "products",
        vec![items(), products()],
    )
}

/// The item mall pairs with `ProductList` by its code, taken whole: "A/B" is its own row, never "A". Its first item
/// comes in as one Undo step; its price is saved into "A/B" only.
#[test]
fn the_item_mall_pairs_by_its_whole_code() {
    let _one = one();
    let f = cash();
    let compared = sync::compared(&f.state, f.table, 0).unwrap();
    let differ: Vec<(&str, &str, &str, &str)> = (compared.differences.iter())
        .map(|d| {
            (
                d.key.as_str(),
                d.column.as_str(),
                d.client.as_str(),
                d.database.as_str(),
            )
        })
        .collect();
    assert_eq!(
        differ,
        [
            ("A/B", "BuyCost", "250", "200"),
            ("A/B", "ItemID1", "100002", "100005"),
            ("A/B", "ItemCount1", "2", "3"),
        ]
    );
    assert!(
        compared
            .differences
            .iter()
            .all(|d| d.no_import.is_none() && d.no_write.is_none())
    );

    let items = [pick(&f, "A/B", "ItemID1"), pick(&f, "A/B", "ItemCount1")];
    assert!(sync::import(&f.state, f.table, 0, &items).unwrap().can_undo);
    let after = sync::compared(&f.state, f.table, 0).unwrap();
    assert_eq!(after.differences.len(), 1, "{:?}", after.differences);

    f.writing(true);
    let price = [pick(&f, "A/B", "BuyCost")];
    let plan = sync::plan(&f.state, f.table, 0, &price, None).unwrap();
    save(&f.state, f.table, 0, &price, &plan.token).unwrap();
    let db = f.db.lock().unwrap();
    assert_eq!(
        db.value("ProductList", "ProductCode", "A/B", "BuyCost")
            .as_deref(),
        Some("250")
    );
    assert_eq!(
        db.value("ProductList", "ProductCode", "A", "BuyCost")
            .as_deref(),
        Some("100")
    );
    let update = db
        .sent
        .iter()
        .find(|(s, _)| s.starts_with("UPDATE"))
        .unwrap();
    assert_eq!(update.1[..2], [Value::Int(250), Value::Text("A/B".into())]);
}
