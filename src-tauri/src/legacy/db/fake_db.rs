//! Fake old-server database (tests only): tables in `dbo` that run the studio's own statements
//! (SELECT, UPDATE, and INSERT and DELETE for 20b's drops), a snapshot at BEGIN that ROLLBACK restores, and the ways a
//! real one fails on demand; and an old client open with one table beside it, connected to the fake.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};

use studio_formats::sdata::envelope;
use studio_formats::sdata::item::{EP54_RECORD, ItemFile, ItemRecord};
use studio_formats::tables::Step;
use tauri::async_runtime::block_on;

use super::sync::{self, Pick, Shown};
use super::tests::{ONE, old_server, windows};
use super::{Failed, Link, Security, Txn, Value, connect, disconnect};
use crate::commands::legacy_open::open;
use crate::commands::tables::{open_table, with_doc, with_edit};
use crate::legacy::changes::{self, ChangeList};
use crate::legacy::route::tests::{client_of, entry, state};
use crate::legacy::setup::Connection;
use crate::state::AppState;

/// One table of the fake: its columns (name, type; `RowID` numbered by the database) and rows, as text.
#[derive(Clone)]
pub(super) struct Table {
    pub name: &'static str,
    pub columns: Vec<(&'static str, &'static str)>,
    pub rows: Vec<Vec<Option<String>>>,
}

impl Table {
    pub fn new(
        name: &'static str,
        columns: &[(&'static str, &'static str)],
        rows: &[&[&str]],
    ) -> Self {
        let rows = (rows.iter())
            .map(|r| r.iter().map(|c| Some((*c).to_owned())).collect())
            .collect();
        Self {
            name,
            columns: columns.to_vec(),
            rows,
        }
    }

    pub fn at(&self, column: &str) -> usize {
        (self.columns.iter())
            .position(|c| c.0.eq_ignore_ascii_case(column))
            .unwrap_or_else(|| panic!("{} has no column {column}", self.name))
    }
}

/// An Episode 5 `Item.SData` (81-byte records), enveloped: items 1001 "Sword" (level 11) and 1002 "Axe" (level 12).
pub(super) fn ep5_items() -> Vec<u8> {
    ep5_items_of(&[b"Sword", b"Axe"])
}

/// An Episode 5 `Item.SData` of `names`: item 1001 the first, at level 11, then 1002 at 12, and so on.
pub(super) fn ep5_items_of(names: &[&[u8]]) -> Vec<u8> {
    let item = |name: &[u8], id: u8| {
        let mut fixed = vec![0u8; EP54_RECORD];
        (fixed[0], fixed[1], fixed[4], fixed[14], fixed[15]) = (1, id, 10 + id, 1, 1);
        ItemRecord {
            texts: [[name, b"\0"].concat(), Vec::new()],
            fixed,
        }
    };
    let items = (names.iter().zip(1..)).map(|(name, id)| item(name, id));
    let file = ItemFile {
        record: EP54_RECORD,
        groups: vec![items.collect()],
    };
    envelope::seal(&file.write()).unwrap()
}

/// The fake's `Items`, beside [`ep5_items`]: 1001 as the client has it, 1002 otherwise, 1003 only here.
pub(super) fn items() -> Table {
    Table::new(
        "Items",
        &[
            ("RowID", "int"),
            ("ItemID", "int"),
            ("ItemName", "varchar"),
            ("Type", "tinyint"),
            ("TypeID", "tinyint"),
            ("Reqlevel", "smallint"),
            ("Country", "tinyint"),
            ("Attackfighter", "tinyint"),
            ("Defensefighter", "tinyint"),
            ("Patrolrogue", "tinyint"),
            ("Shootrogue", "tinyint"),
            ("Attackmage", "tinyint"),
            ("Defensemage", "tinyint"),
            ("ReqDex", "smallint"),
            ("Grade", "smallint"),
        ],
        &[
            &[
                "1", "1001", "Sword", "1", "1", "11", "0", "0", "0", "0", "0", "0", "0", "0", "0",
            ],
            &[
                "2", "1002", "Axe2", "1", "2", "30", "0", "1", "0", "0", "0", "0", "0", "513", "0",
            ],
            &[
                "3", "1003", "Bow", "1", "3", "5", "0", "0", "0", "0", "0", "0", "0", "0", "2",
            ],
        ],
    )
}

/// The fake's `Mobs`: monsters 1 "Wolf" and 2 "Bear".
pub(super) fn mobs() -> Table {
    Table::new(
        "Mobs",
        &[
            ("RowID", "int"),
            ("MobID", "smallint"),
            ("MobName", "varchar"),
            ("Level", "smallint"),
            ("HP", "int"),
            ("AI", "tinyint"),
            ("Exp", "smallint"),
            ("QuestItemID", "int"),
        ],
        &[
            &["1", "1", "Wolf", "1", "100", "1", "5", "0"],
            &["2", "2", "Bear", "3", "300", "2", "9", "0"],
        ],
    )
}

/// The fake's `MobItems`: monster 1 keeps its nine places as a real copy does, 1 (grade 5, rate 100) and 2 (grade
/// 6, rate 50) used, the others grade 0 and rate 0; monster 2 has place 1 only (grade 5, rate 10).
pub(super) fn drops() -> Table {
    let mut rows: Vec<[String; 5]> = (1..=9)
        .map(|place| {
            let (grade, rate) = match place {
                1 => (5, 100),
                2 => (6, 50),
                _ => (0, 0),
            };
            [place, 1, place, grade, rate].map(|n| n.to_string())
        })
        .collect();
    rows.push(["10", "2", "1", "5", "10"].map(str::to_owned));
    let rows: Vec<Vec<&str>> = (rows.iter())
        .map(|r| r.iter().map(String::as_str).collect())
        .collect();
    let rows: Vec<&[&str]> = rows.iter().map(Vec::as_slice).collect();
    Table::new(
        "MobItems",
        &[
            ("RowID", "int"),
            ("MobID", "smallint"),
            ("ItemOrder", "tinyint"),
            ("Grade", "smallint"),
            ("DropRate", "int"),
        ],
        &rows,
    )
}

/// What the fake database holds and was sent, and how it fails.
#[derive(Default)]
pub(super) struct Db {
    pub tables: Vec<Table>,
    pub sent: Vec<(String, Vec<Value>)>,
    pub steps: Vec<Txn>,
    begun: Option<Vec<Vec<Vec<Option<String>>>>>,
    /// A trigger of the table that has this column: after an UPDATE, it holds this value in the rows it changed.
    pub trigger: Option<(&'static str, &'static str)>,
    /// Every statement that changes something is refused.
    pub refuse: bool,
    /// COMMIT reaches the database, then the connection drops before its answer.
    pub drop_at_commit: bool,
    /// The connection drops at the first statement that changes something: nothing is committed.
    pub drop_at_write: bool,
    /// The connection is found gone at BEGIN.
    pub drop_at_begin: bool,
    /// Another writer's change, committed just before BEGIN: (table, row, column, value).
    pub at_begin: Option<(&'static str, usize, &'static str, &'static str)>,
    /// Run once, as the first statement that changes something is sent (a Disconnect then).
    pub at_write: Option<Box<dyn FnOnce() + Send>>,
    /// The connection is gone: every call fails, and the driver says so.
    pub dropped: bool,
}

impl Db {
    pub fn table(&self, name: &str) -> &Table {
        (self.tables.iter())
            .find(|t| t.name.eq_ignore_ascii_case(name))
            .unwrap_or_else(|| panic!("no table {name}"))
    }

    fn table_mut(&mut self, name: &str) -> &mut Table {
        (self.tables.iter_mut())
            .find(|t| t.name.eq_ignore_ascii_case(name))
            .unwrap()
    }

    /// The value of `column` in the row of `table` whose `key` column is `value`.
    pub fn value(&self, table: &str, key: &str, value: &str, column: &str) -> Option<String> {
        let t = self.table(table);
        let row = (t.rows.iter())
            .find(|r| r[t.at(key)].as_deref() == Some(value))
            .unwrap_or_else(|| panic!("{table} has no {key} {value}"));
        row[t.at(column)].clone()
    }
}

pub(super) struct FakeDb(Arc<Mutex<Db>>);

static HANDED: Mutex<Option<Arc<Mutex<Db>>>> = Mutex::new(None);

fn fake_db(_: &Connection, _: Option<&str>, _: Security) -> Result<Box<dyn Link>, Failed> {
    Ok(Box::new(FakeDb(HANDED.lock().unwrap().clone().unwrap())))
}

/// The bracketed names in `text`, in order.
fn names(text: &str) -> Vec<String> {
    text.split('[')
        .skip(1)
        .filter_map(|t| t.split_once(']').map(|(n, _)| n.to_owned()))
        .collect()
}

/// The table a statement names: `[dbo].[Name]`.
fn table_in(statement: &str) -> String {
    let at = statement.find("[dbo].[").unwrap() + "[dbo].[".len();
    statement[at..].split(']').next().unwrap().to_owned()
}

fn text(v: &Value) -> Option<String> {
    match v {
        Value::Int(n) => Some(n.to_string()),
        Value::Text(t) => Some(t.clone()),
        Value::Null => None,
    }
}

fn param(part: &str, params: &[Value]) -> Option<String> {
    let n: usize = part
        .rsplit("@P")
        .next()
        .unwrap()
        .trim()
        .trim_end_matches(')')
        .parse()
        .unwrap();
    text(&params[n - 1])
}

/// The conditions after WHERE, as the values each lets through: `[column]... = @Pn`, `... IN (@Pn, @Pm)`, or
/// `[column] IS NULL`.
fn conditions(t: &Table, statement: &str, params: &[Value]) -> Vec<(usize, Vec<Option<String>>)> {
    let Some((_, after)) = statement.split_once(" WHERE ") else {
        return Vec::new();
    };
    let after = after.split(" ORDER BY").next().unwrap();
    (after.split(" AND "))
        .map(|part| {
            let column = t.at(&names(part)[0]);
            match part.ends_with(" IS NULL") {
                true => (column, vec![None]),
                false => (column, part.split(", ").map(|p| param(p, params)).collect()),
            }
        })
        .collect()
}

fn matches(row: &[Option<String>], found: &[(usize, Vec<Option<String>>)]) -> bool {
    found.iter().all(|(c, v)| v.contains(&row[*c]))
}

impl Link for FakeDb {
    fn tables(&mut self) -> Result<Vec<(String, String)>, String> {
        Ok(old_server())
    }

    fn query(
        &mut self,
        statement: &str,
        params: &[Value],
    ) -> Result<Vec<Vec<Option<String>>>, String> {
        let mut db = self.0.lock().unwrap();
        if db.dropped {
            return Err("the connection is closed (fake)".into());
        }
        db.sent.push((statement.to_owned(), params.to_vec()));
        if statement.contains("INFORMATION_SCHEMA") {
            assert_eq!(params[0], Value::Text("dbo".into()));
            let Value::Text(name) = &params[1] else {
                panic!()
            };
            let Some(t) = db.tables.iter().find(|t| t.name == name) else {
                return Ok(Vec::new());
            };
            let column = |(name, kind): &(&str, &str)| {
                let identity = if *name == "RowID" { "1" } else { "0" };
                vec![
                    Some((*name).to_owned()),
                    Some((*kind).to_owned()),
                    Some(identity.to_owned()),
                ]
            };
            return Ok(t.columns.iter().map(column).collect());
        }
        let t = db.table(&table_in(statement));
        let found = conditions(t, statement, params);
        let matching = t.rows.iter().filter(|r| matches(r, &found));
        if statement.contains("COUNT_BIG") {
            return Ok(vec![vec![Some(matching.count().to_string())]]);
        }
        let select = statement.split(" FROM ").next().unwrap();
        let picked: Vec<usize> = names(select).iter().map(|n| t.at(n)).collect();
        Ok(matching
            .map(|r| picked.iter().map(|&c| r[c].clone()).collect())
            .collect())
    }

    fn execute(&mut self, statement: &str, params: &[Value]) -> Result<u64, String> {
        let mut db = self.0.lock().unwrap();
        if db.dropped {
            return Err("the connection is closed (fake)".into());
        }
        db.sent.push((statement.to_owned(), params.to_vec()));
        if let Some(hook) = db.at_write.take() {
            hook();
        }
        if db.drop_at_write {
            db.dropped = true;
            return Err("the connection was reset (fake)".into());
        }
        if db.refuse {
            return Err("The statement conflicted with a CHECK constraint (fake)".into());
        }
        let trigger = db.trigger;
        let t = db.table_mut(&table_in(statement));
        // A trigger is one table's: the one that has its column.
        let trigger = trigger.filter(|(column, _)| t.columns.iter().any(|c| c.0 == *column));
        if statement.starts_with("INSERT") {
            let inside = statement
                .split_once(" (")
                .unwrap()
                .1
                .split(") VALUES")
                .next()
                .unwrap();
            let values = statement.split(" VALUES (").nth(1).unwrap();
            let mut row = vec![None; t.columns.len()];
            for (column, value) in names(inside).iter().zip(values.split(", ")) {
                row[t.at(column)] = param(value, params);
            }
            if let Some(id) = t.columns.iter().position(|c| c.0 == "RowID") {
                row[id] = Some((t.rows.len() + 100).to_string());
            }
            if let Some((column, value)) = trigger {
                let at = t.at(column);
                row[at] = Some(value.to_owned());
            }
            t.rows.push(row);
            return Ok(1);
        }
        let found = conditions(t, statement, params);
        if statement.starts_with("DELETE") {
            let before = t.rows.len();
            t.rows.retain(|r| !matches(r, &found));
            return Ok((before - t.rows.len()) as u64);
        }
        let set = statement
            .split(" SET ")
            .nth(1)
            .unwrap()
            .split(" WHERE ")
            .next()
            .unwrap();
        let sets: Vec<(usize, Option<String>)> = (set.split(", "))
            .map(|p| (t.at(&names(p)[0]), param(p, params)))
            .collect();
        let at = trigger.map(|(column, value)| (t.at(column), value));
        let mut changed = 0;
        for row in t.rows.iter_mut().filter(|r| matches(r, &found)) {
            for (c, v) in &sets {
                row[*c] = v.clone();
            }
            if let Some((c, value)) = at {
                row[c] = Some(value.to_owned());
            }
            changed += 1;
        }
        Ok(changed)
    }

    fn transaction(&mut self, step: Txn) -> Result<(), String> {
        let mut db = self.0.lock().unwrap();
        db.dropped |= db.drop_at_begin && step == Txn::Begin;
        if db.dropped {
            return Err("the connection is closed (fake)".into());
        }
        db.steps.push(step);
        match step {
            Txn::Begin => {
                if let Some((table, row, column, value)) = db.at_begin.take() {
                    let t = db.table_mut(table);
                    let c = t.at(column);
                    t.rows[row][c] = Some(value.to_owned());
                }
                db.begun = Some(db.tables.iter().map(|t| t.rows.clone()).collect());
            }
            Txn::Read => {}
            Txn::Commit => {
                db.begun = None;
                if db.drop_at_commit {
                    db.dropped = true;
                    return Err("the connection was reset (fake)".into());
                }
            }
            Txn::Rollback => {
                if let Some(all) = db.begun.take() {
                    for (t, rows) in db.tables.iter_mut().zip(all) {
                        t.rows = rows;
                    }
                }
            }
        }
        Ok(())
    }

    fn gone(&self) -> bool {
        self.0.lock().unwrap().dropped
    }
}

/// A client open with one table beside the fake database, connection 0 open to it. Fields drop in order: the state
/// lets go of the client's files before its folder is removed.
pub(super) struct Fixture {
    pub state: AppState,
    pub id: u64,
    pub table: u64,
    pub db: Arc<Mutex<Db>>,
    /// The client's folder.
    pub client: PathBuf,
    /// The list the table's rows are in.
    pub list: &'static str,
    pub dir: tempfile::TempDir,
}

/// An Episode 5 client with its `Item.SData` open, beside the fake `Items`.
pub(super) fn fixture() -> Fixture {
    fixture_of("Item", "Item.SData", ep5_items(), "items", vec![items()])
}

/// An Episode 5 client holding `folder\file` (`bytes`), opened as a table whose rows are `list`, beside `tables`.
pub(super) fn fixture_of(
    folder: &str,
    file: &str,
    bytes: Vec<u8>,
    list: &'static str,
    tables: Vec<Table>,
) -> Fixture {
    let dir = tempfile::tempdir().unwrap();
    let state = state(&dir.path().join("profile"));
    let client = dir.path().join("EP5");
    let sah = client_of(&client, &[(folder, vec![(file, bytes)])]);
    let id = open(&state, &sah).unwrap().id;
    let path = format!(r"{folder}\{file}");
    let table = block_on(open_table(&state, id, entry(&state, id, &path)))
        .unwrap()
        .table_id;
    let db = Arc::new(Mutex::new(Db {
        tables,
        ..Db::default()
    }));
    *HANDED.lock().unwrap() = Some(db.clone());
    let connected = connect(
        &state,
        id,
        windows(),
        None,
        fake_db,
        Security::Checked,
        &AtomicBool::new(false),
        |_| {},
        || {},
    );
    assert!(connected.unwrap().is_some());
    Fixture {
        state,
        id,
        table,
        db,
        client,
        list,
        dir,
    }
}

impl Fixture {
    /// One more connection of the client, to another server `host` that holds the same tables: its place among the
    /// client's connections, and its database.
    pub fn also(&self, host: &str) -> (usize, Arc<Mutex<Db>>) {
        let tables = self.db.lock().unwrap().tables.clone();
        let db = Arc::new(Mutex::new(Db {
            tables,
            ..Db::default()
        }));
        *HANDED.lock().unwrap() = Some(db.clone());
        let other = Connection {
            host: host.into(),
            ..windows()
        };
        let connected = connect(
            &self.state,
            self.id,
            other.clone(),
            None,
            fake_db,
            Security::Checked,
            &AtomicBool::new(false),
            |_| {},
            || {},
        );
        assert!(connected.unwrap().is_some());
        let view = crate::legacy::setup::setup_of(&self.state, self.id).unwrap();
        let at = view.connections.iter().position(|c| c.connection == other);
        (at.unwrap(), db)
    }

    pub fn set(&self, row: usize, column: &str, value: &str) {
        let path = [
            Step::Field(self.list.into()),
            Step::Index(row),
            Step::Field(column.into()),
        ];
        with_edit(&self.state, self.table, |doc| {
            Ok(doc.session.set(&path, value)?)
        })
        .unwrap();
    }

    pub fn cell(&self, row: usize, column: &str) -> String {
        with_doc(&self.state, self.table, |doc| {
            let view =
                (doc.session).view(&[Step::Field(self.list.into())], row, 1, "", None, None)?;
            let at = view.columns.iter().position(|c| c.key == column).unwrap();
            Ok(view.rows[0].cells[at].text.clone())
        })
        .unwrap()
    }

    pub fn dirty(&self) -> bool {
        with_doc(&self.state, self.table, |doc| Ok(doc.session.dirty())).unwrap()
    }

    pub fn work(&self) -> PathBuf {
        let archive = self.state.archive(self.id).unwrap();
        changes::work_of(&self.state, &archive).unwrap()
    }

    pub fn list(&self) -> ChangeList {
        changes::read(&self.work()).unwrap()
    }

    /// Writing on for the connection at `index` ([`Fixture::also`]).
    pub fn also_writing(&self, index: usize) {
        super::set_writing(&self.state, self.id, index, true).unwrap();
    }

    pub fn writing(&self, on: bool) {
        super::set_writing(&self.state, self.id, 0, on).unwrap();
    }

    /// The statements sent that change something, and the transaction's steps.
    pub fn writes(&self) -> (Vec<(String, Vec<Value>)>, Vec<Txn>) {
        let db = self.db.lock().unwrap();
        let writes = (db.sent.iter())
            .filter(|(s, _)| !s.starts_with("SELECT"))
            .cloned()
            .collect();
        (writes, db.steps.clone())
    }

    /// The rows of the fake's `table` whose `key` is `value`.
    pub fn db_rows(&self, table: &str, key: &str, value: &str) -> Vec<Vec<Option<String>>> {
        let db = self.db.lock().unwrap();
        let t = db.table(table);
        let at = t.at(key);
        (t.rows.iter())
            .filter(|r| r[at].as_deref() == Some(value))
            .cloned()
            .collect()
    }

    /// The fake's `Items` value of `column` for item `item`.
    pub fn db_value(&self, item: &str, column: &str) -> Option<String> {
        self.db
            .lock()
            .unwrap()
            .value("Items", "ItemID", item, column)
    }

    /// The scripts kept in the client's place, by name.
    pub fn scripts(&self) -> Vec<String> {
        let Ok(found) = std::fs::read_dir(self.work().join("database")) else {
            return Vec::new();
        };
        found
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect()
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = disconnect(&self.state, self.id);
    }
}

/// What the window sends of the value `column` of row `key`, as it shows it now; one it does not show has no values.
pub(super) fn pick(f: &Fixture, key: &str, column: &str) -> Pick {
    let shown = sync::compared(&f.state, f.table, 0).map_or_else(|_| Vec::new(), |c| c.differences);
    let mut found = shown.iter();
    let found = found.find(|d| d.key == key && d.column.eq_ignore_ascii_case(column));
    found.map(pick_of).unwrap_or(Pick {
        key: key.into(),
        column: column.into(),
        client: String::new(),
        database: String::new(),
    })
}

pub(super) fn pick_of(d: &Shown) -> Pick {
    Pick {
        key: d.key.clone(),
        column: d.column.clone(),
        client: d.client.clone(),
        database: d.database.clone(),
    }
}

pub(super) fn one() -> std::sync::MutexGuard<'static, ()> {
    ONE.lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}
