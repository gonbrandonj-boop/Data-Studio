//! On a fake database (no database here, [`super::fake_db`]): an Episode 5 client's `Item.SData`
//! beside a fake `Items` table that runs the studio's own statements. One item edit's statements in both dialects, values only as
//! parameters; a read-back difference rolls back and keeps the typed values; nothing runs unconfirmed; Writing off
//! refuses; the client's staged file is put back when the database refuses; "Use this value" is one Undo step.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use super::fake_db::{Fixture, fixture, one, pick, pick_of};
use super::rows::More;
use studio_formats::tables::Step;

use super::sync::{self, Pick};
use super::{READ_ONLY, Txn, Value, browse, lock};
use crate::commands::tables::{stage, with_doc};
use crate::legacy::setup::Engine;

/// One item edit (its level, and a name with a quote mark) gives the same UPDATE in SQL Server's and PostgreSQL's words,
/// values only as parameters: in the statements the studio sends and shows, and in the scripts. Making the plan sends
/// nothing that changes anything.
#[test]
fn one_item_edits_statements_in_both_dialects() {
    let _one = one();
    let f = fixture();
    f.set(0, "required_level", "70");
    f.set(0, "name", "O'Brien");
    let picks = [pick(&f, "1001", "Reqlevel"), pick(&f, "1001", "ItemName")];

    let sql = sync::plan(&f.state, f.table, 0, &picks, None).unwrap();
    assert_eq!(
        sql.statements,
        [
            "UPDATE [dbo].[Items] SET [Reqlevel] = @P1, [ItemName] = @P2 WHERE [ItemID] = @P3 AND CAST([Reqlevel] AS \
             nvarchar(max)) = @P4 AND CAST([ItemName] AS nvarchar(max)) = @P5   -- @P1 = 70, @P2 = N'O''Brien', @P3 = \
             1001, @P4 = N'11', @P5 = N'Sword'"
        ]
    );
    assert!(
        sql.script.contains(
            "EXEC sp_executesql N'UPDATE [dbo].[Items] SET [Reqlevel] = @P1, [ItemName] = @P2 WHERE [ItemID] = @P3 AND \
             CAST([Reqlevel] AS nvarchar(max)) = @P4 AND CAST([ItemName] AS nvarchar(max)) = @P5', N'@P1 bigint, @P2 \
             nvarchar(max), @P3 bigint, @P4 nvarchar(max), @P5 nvarchar(max)', @P1 = 70, @P2 = N'O''Brien', @P3 = 1001, \
             @P4 = N'11', @P5 = N'Sword';\n"
        ),
        "{}",
        sql.script
    );
    assert!(
        sql.script.contains("BEGIN TRANSACTION;\n")
            && sql.script.ends_with("COMMIT TRANSACTION;\n")
    );
    assert_eq!((sql.rows, sql.values, sql.writing), (1, 2, false));

    let pg = sync::plan(
        &f.state,
        f.table,
        0,
        &picks,
        Some(crate::legacy::setup::Engine::Postgres),
    )
    .unwrap();
    assert_eq!(
        pg.statements,
        [
            "UPDATE \"ps_gamedefs\".\"items\" SET \"reqlevel\" = $1, \"itemname\" = $2 WHERE \"itemid\" = $3 AND \
             \"reqlevel\"::text = $4::text AND \"itemname\"::text = $5::text   -- $1 = 70, $2 = 'O''Brien', $3 = 1001, \
             $4 = '11', $5 = 'Sword'"
        ]
    );
    assert!(
        pg.script.contains(
            "BEGIN;\nUPDATE \"ps_gamedefs\".\"items\" SET \"reqlevel\" = 70, \"itemname\" = 'O''Brien' WHERE \
             \"itemid\" = 1001 AND \"reqlevel\"::text = '11'::text AND \"itemname\"::text = 'Sword'::text;\nCOMMIT;\n"
        ),
        "{}",
        pg.script
    );
    assert_eq!(
        pg.token, sql.token,
        "the plan confirmed is the connection's own"
    );

    let (writes, steps) = f.writes();
    assert!(
        writes.is_empty() && steps.is_empty(),
        "{writes:?} {steps:?}"
    );
    let sent = f.db.lock().unwrap().sent.clone();
    assert!(
        sent.iter()
            .all(|(s, _)| !s.contains("O'Brien") && !s.contains("70")),
        "{sent:?}"
    );
}

/// Confirmed with Writing on, a save stages the client's file, runs one transaction whose statement changes one row,
/// reads it back and commits; its script is kept in the client's place.
#[test]
fn a_confirmed_save_commits_reads_back_and_stages_the_client_file() {
    let _one = one();
    let f = fixture();
    f.set(0, "required_level", "70");
    f.writing(true);
    let picks = [pick(&f, "1001", "Reqlevel")];
    let plan = sync::plan(&f.state, f.table, 0, &picks, None).unwrap();
    assert!(plan.writing);

    let saved = super::save::save(&f.state, f.table, 0, &picks, &plan.token).unwrap();
    assert_eq!((saved.rows, saved.staged), (1, true));
    assert_eq!(f.db_value("1001", "Reqlevel").as_deref(), Some("70"));
    let (writes, steps) = f.writes();
    assert_eq!(steps, [Txn::Begin, Txn::Commit]);
    assert_eq!(
        writes,
        [(
            "UPDATE [dbo].[Items] SET [Reqlevel] = @P1 WHERE [ItemID] = @P2 AND CAST([Reqlevel] AS nvarchar(max)) = @P3"
                .to_owned(),
            vec![Value::Int(70), Value::Int(1001), Value::Text("11".into())]
        )]
    );
    assert_eq!(f.list().changes.len(), 1, "the table's file is staged");
    assert!(!f.dirty());
    let kept = saved.script.unwrap();
    let script = std::fs::read_to_string(&kept).unwrap();
    assert!(
        kept.starts_with(f.work().join("database")),
        "{}",
        kept.display()
    );
    assert!(script.contains(
        "EXEC sp_executesql N'UPDATE [dbo].[Items] SET [Reqlevel] = @P1 WHERE [ItemID] = @P2 AND CAST([Reqlevel] AS \
         nvarchar(max)) = @P3'"
    ));
    assert!(
        sync::compared(&f.state, f.table, 0)
            .unwrap()
            .differences
            .iter()
            .all(|d| d.key != "1001")
    );
}

/// A row that reads back otherwise than written (a trigger here) rolls the whole transaction back: the database is as it
/// was, the client's change list too, and the table keeps the typed value, unsaved.
#[test]
fn a_read_back_difference_rolls_back_and_keeps_the_typed_values() {
    let _one = one();
    let f = fixture();
    f.set(0, "required_level", "70");
    f.writing(true);
    f.db.lock().unwrap().trigger = Some(("Reqlevel", "69"));
    let picks = [pick(&f, "1001", "Reqlevel")];
    let plan = sync::plan(&f.state, f.table, 0, &picks, None).unwrap();

    let refused = super::save::save(&f.state, f.table, 0, &picks, &plan.token)
        .unwrap_err()
        .message;
    assert!(
        refused.contains("Reading back, Reqlevel holds 69 where 70 was written"),
        "{refused}"
    );
    assert!(refused.contains("keeps your values"), "{refused}");
    assert_eq!(
        f.db_value("1001", "Reqlevel").as_deref(),
        Some("11"),
        "rolled back"
    );
    assert_eq!(f.writes().1, [Txn::Begin, Txn::Rollback]);
    assert_eq!(f.cell(0, "required_level"), "70");
    assert!(f.dirty(), "the typed value is unsaved, as before");
    assert!(f.list().changes.is_empty(), "the staged file was put back");
    assert!(
        !f.work().join("database").exists(),
        "no script of a save that did not happen"
    );
}

/// Nothing runs unconfirmed: a save without the token of the plan shown, or after the table changed since, sends no
/// statement that changes anything, begins no transaction and stages nothing.
#[test]
fn nothing_runs_unconfirmed() {
    let _one = one();
    let f = fixture();
    f.set(0, "required_level", "70");
    f.writing(true);
    let picks = [pick(&f, "1001", "Reqlevel")];
    let refused = super::save::save(&f.state, f.table, 0, &picks, "")
        .unwrap_err()
        .message;
    assert!(
        refused.contains("changed since this save was shown"),
        "{refused}"
    );

    let plan = sync::plan(&f.state, f.table, 0, &picks, None).unwrap();
    f.set(0, "required_level", "71");
    let stale = super::save::save(&f.state, f.table, 0, &picks, &plan.token)
        .unwrap_err()
        .message;
    assert!(stale.contains("Nothing was sent"), "{stale}");

    assert_eq!(f.writes(), (Vec::new(), Vec::new()));
    assert!(f.list().changes.is_empty() && f.dirty());
    assert_eq!(f.db_value("1001", "Reqlevel").as_deref(), Some("11"));
}

/// Writing off (each Connect starts so) refuses a save of the very plan shown, before anything is staged or sent.
#[test]
fn writing_off_refuses() {
    let _one = one();
    let f = fixture();
    f.set(0, "required_level", "70");
    let picks = [pick(&f, "1001", "Reqlevel")];
    let plan = sync::plan(&f.state, f.table, 0, &picks, None).unwrap();
    assert!(!plan.writing);

    let refused = super::save::save(&f.state, f.table, 0, &picks, &plan.token).unwrap_err();
    assert_eq!((refused.code, &*refused.message), ("read_only", READ_ONLY));
    assert_eq!(f.writes(), (Vec::new(), Vec::new()));
    assert!(f.list().changes.is_empty() && f.dirty());

    f.writing(true);
    f.writing(false);
    assert!(
        super::save::save(&f.state, f.table, 0, &picks, &plan.token).is_err(),
        "off again"
    );
    assert_eq!(f.writes(), (Vec::new(), Vec::new()));
}

/// When the database refuses the statement, the client's file staged for the save is put back: the change list is the
/// one before, with the table's earlier staged change and its copy as they were, and the table keeps its values.
#[test]
fn a_paired_file_is_put_back_when_the_database_refuses() {
    let _one = one();
    let f = fixture();
    f.set(0, "required_level", "70");
    stage(&f.state, f.table).unwrap();
    let before = f.list();
    assert_eq!(before.changes.len(), 1);
    let copy = before.changes[0].change.copy().unwrap().file.clone();
    let copy = f.work().join("changes").join(copy);
    let bytes = std::fs::read(&copy).unwrap();

    f.set(1, "required_level", "40");
    f.writing(true);
    f.db.lock().unwrap().refuse = true;
    let picks = [pick(&f, "1002", "Reqlevel")];
    let plan = sync::plan(&f.state, f.table, 0, &picks, None).unwrap();
    let refused = super::save::save(&f.state, f.table, 0, &picks, &plan.token)
        .unwrap_err()
        .message;
    assert!(refused.contains("CHECK constraint (fake)"), "{refused}");

    let after = f.list();
    assert_eq!(
        after.changes, before.changes,
        "the change list is the one before"
    );
    assert!(after.next > before.next, "the number used stays used");
    assert_eq!(
        std::fs::read(&copy).unwrap(),
        bytes,
        "the earlier copy is back as it was"
    );
    let copies: Vec<String> = (std::fs::read_dir(f.work().join("changes")).unwrap())
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .filter(|n| n.ends_with(".copy") || n.ends_with(".part"))
        .collect();
    assert_eq!(copies.len(), 1, "only the earlier copy: {copies:?}");
    assert_eq!(
        (f.cell(0, "required_level"), f.cell(1, "required_level")),
        ("70".into(), "40".into())
    );
    assert!(f.dirty());
    assert_eq!(f.writes().1, [Txn::Begin, Txn::Rollback]);
    assert_eq!(f.db_value("1002", "Reqlevel").as_deref(), Some("30"));
}

/// "Use this value" brings the database's numbers and name into the client's table as ordinary edits, one Undo step,
/// the item's twin columns following; it saves nothing and sends nothing that changes the database.
#[test]
fn use_this_value_brings_the_database_values_as_one_undo_step() {
    let _one = one();
    let f = fixture();
    let compared = sync::compared(&f.state, f.table, 0).unwrap();
    assert_eq!((compared.client_rows, compared.database_rows), (2, 3));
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
            ("1002", "ItemName", "Axe", "Axe2"),
            ("1002", "Reqlevel", "12", "30"),
            ("1002", "Attackfighter", "0", "1"),
            ("1002", "ReqDex", "0", "513"),
        ]
    );
    assert!(
        compared
            .differences
            .iter()
            .all(|d| d.no_import.is_none() && d.no_write.is_none())
    );
    assert!(
        compared.not_compared.iter().any(|c| c == "buy"),
        "{:?}",
        compared.not_compared
    );

    let picks: Vec<Pick> = compared.differences.iter().map(pick_of).collect();
    let state = sync::import(&f.state, f.table, 0, &picks).unwrap();
    assert!(state.dirty && state.can_undo);
    let row = |f: &Fixture| {
        [
            "name",
            "name_text",
            "required_level",
            "jobs",
            "record18",
            "stroke",
        ]
        .map(|c| f.cell(1, c))
    };
    assert_eq!(row(&f), ["Axe2", "Axe2", "30", "1 0 0 0 0 0", "513", "1"]);
    assert!(
        sync::compared(&f.state, f.table, 0)
            .unwrap()
            .differences
            .is_empty()
    );

    with_doc(&f.state, f.table, |doc| Ok(doc.session.undo()?)).unwrap();
    assert_eq!(
        row(&f),
        ["Axe", "Axe", "12", "0 0 0 0 0 0", "0", "0"],
        "one Undo step"
    );
    assert_eq!(f.writes(), (Vec::new(), Vec::new()));
    assert!(f.list().changes.is_empty(), "nothing saved");

    let gone = sync::import(&f.state, f.table, 0, &[pick(&f, "1001", "Reqlevel")])
        .unwrap_err()
        .message;
    assert!(
        gone.contains("no longer differ") && gone.contains("nothing was changed"),
        "{gone}"
    );
}

/// Pages follow one order of every row, each column as itself and not as its text (PostgreSQL takes a bare name for the
/// text selected): the first column when the database numbers it, every column when it may hold a value twice. A type no
/// database sorts goes as text.
#[test]
fn a_pages_order_tells_every_row_apart() {
    let column = |name: &str, kind: &str| browse::DbColumn {
        name: name.into(),
        kind: kind.into(),
        identity: name == "RowID",
    };
    let columns = [
        column("MobID", "smallint"),
        column("Note", "text"),
        column("RowID", "int"),
    ];
    let order = |engine| browse::page_order(engine, "Mobs", &columns);
    assert_eq!(
        order(Engine::SqlServer),
        "[Mobs].[MobID], CAST([Note] AS nvarchar(max)), [Mobs].[RowID]"
    );
    assert_eq!(
        order(Engine::Postgres),
        "\"Mobs\".\"MobID\", \"Note\"::text, \"Mobs\".\"RowID\""
    );
    assert_eq!(
        order(Engine::Sqlite),
        "\"Mobs\".\"MobID\", CAST(\"Note\" AS TEXT), \"Mobs\".\"RowID\""
    );
    let numbered = [column("RowID", "int"), column("MobID", "smallint")];
    assert_eq!(
        browse::page_order(Engine::Postgres, "Mobs", &numbered),
        "\"Mobs\".\"RowID\""
    );
}

/// Browse reads a page as text, a filter's value as a parameter.
#[test]
fn browse_reads_a_page_with_the_filter_as_a_parameter() {
    let _one = one();
    let f = fixture();
    let (_, session) = super::opened(&f.state, f.id, 0).unwrap();
    let page = browse::page(&mut lock(&session), "items", Some(("grade", "2")), 0, 50).unwrap();
    assert_eq!(page.table, "Items");
    assert_eq!(page.total, 1);
    assert_eq!(page.rows[0][2].as_deref(), Some("Bow"));
    assert!(page.columns[0].identity && !page.columns[1].identity);
    let sent = f.db.lock().unwrap().sent.clone();
    let last = &sent.last().unwrap();
    assert_eq!(
        last.0,
        "SELECT CAST([RowID] AS nvarchar(max)), CAST([ItemID] AS nvarchar(max)), CAST([ItemName] AS nvarchar(max)), \
         CAST([Type] AS nvarchar(max)), CAST([TypeID] AS nvarchar(max)), CAST([Reqlevel] AS nvarchar(max)), \
         CAST([Country] AS nvarchar(max)), CAST([Attackfighter] AS nvarchar(max)), CAST([Defensefighter] AS \
         nvarchar(max)), CAST([Patrolrogue] AS nvarchar(max)), CAST([Shootrogue] AS nvarchar(max)), \
         CAST([Attackmage] AS nvarchar(max)), CAST([Defensemage] AS nvarchar(max)), CAST([ReqDex] AS \
         nvarchar(max)), CAST([Grade] AS nvarchar(max)) FROM [dbo].[Items] WHERE CAST([Grade] AS nvarchar(max)) = \
         @P1 ORDER BY [Items].[RowID] OFFSET @P2 ROWS FETCH NEXT @P3 ROWS ONLY"
    );
    assert_eq!(
        last.1,
        [Value::Text("2".into()), Value::Int(0), Value::Int(50)]
    );
    let refused = browse::page(&mut lock(&session), "Accounts", None, 0, 50)
        .unwrap_err()
        .message;
    assert!(refused.contains("has no table Accounts"), "{refused}");
}

/// A value of the database with a NUL, which SQL Server can hold: the save's script is kept, and says the same value.
#[test]
fn a_save_over_a_value_with_a_nul_keeps_its_script() {
    let _one = one();
    let f = fixture();
    {
        let mut db = f.db.lock().unwrap();
        let table = (db.tables.iter_mut()).find(|t| t.name == "Items").unwrap();
        let (id, at) = (table.at("ItemID"), table.at("ItemName"));
        let row = (table.rows.iter_mut()).find(|r| r[id].as_deref() == Some("1001"));
        row.unwrap()[at] = Some("Sw\0rd".into());
    }
    f.set(0, "name", "Blade");
    f.writing(true);
    let picks = [pick(&f, "1001", "ItemName")];
    let plan = sync::plan(&f.state, f.table, 0, &picks, None).unwrap();
    let saved = super::save::save(&f.state, f.table, 0, &picks, &plan.token).unwrap();
    assert_eq!(saved.script_problem, None);
    let script = std::fs::read_to_string(saved.script.unwrap()).unwrap();
    assert!(!script.contains('\0'));
    assert!(
        script.contains(
            "DECLARE @studio_1 nvarchar(max) = CAST(N'Sw' AS nvarchar(max)) + NCHAR(0) + N'rd';\nEXEC sp_executesql"
        ) && script.contains("@P3 = @studio_1;"),
        "{script}"
    );
}

/// The change list of the fixture's table, and the one change of `column` in row `row` as a review sends it.
fn only(f: &super::fake_db::Fixture, row: usize, column: &str) -> crate::commands::tables::Only {
    use studio_formats::tables::session::ChangeKind;
    let list = crate::commands::tables::changes(&f.state, f.table, 0, 100).unwrap();
    let path = vec![
        Step::Field(f.list.into()),
        Step::Index(row),
        Step::Field(column.into()),
    ];
    crate::commands::tables::Only {
        seen: list.revision,
        keep: vec![(ChangeKind::Cell, path)],
    }
}

/// What the table still counts as unsaved, as `row/column was > now`.
fn unsaved(f: &super::fake_db::Fixture) -> Vec<String> {
    let list = crate::commands::tables::changes(&f.state, f.table, 0, 100).unwrap();
    (list.changes.iter())
        .map(|c| format!("{}/{} {} > {}", c.row.unwrap_or(0), c.field, c.was, c.now))
        .collect()
}

/// The value of `column` in row `row` of the client's staged `Item.SData`, read from the change list's copy.
fn staged(f: &super::fake_db::Fixture, row: usize, column: &str) -> String {
    let path = r"Item\Item.SData";
    let entry = crate::legacy::route::tests::entry(&f.state, f.id, path);
    let bytes = crate::legacy::route::bytes_now(&f.state, f.id, entry).unwrap();
    let store = studio_formats::tables::legacy_layout::store().unwrap();
    let archive = f.state.archive(f.id).unwrap();
    let now = |at: usize| crate::legacy::route::bytes_now(&f.state, f.id, at);
    let page = with_doc(&f.state, f.table, |doc| Ok(doc.session.code_page)).unwrap();
    let table = crate::legacy::route::open_table(&archive.pack, entry, &bytes, &store, page, &now)
        .unwrap()
        .0;
    let doc = studio_formats::tables::TableDocument::decode(&table, &store).unwrap();
    let session = studio_formats::tables::Session::of(doc, page);
    let view = session
        .view(&[Step::Field(f.list.into())], row, 1, "", None, None)
        .unwrap();
    let at = view.columns.iter().position(|c| c.key == column).unwrap();
    view.rows[0].cells[at].text.clone()
}

/// A review of one of two changes: the client alone, the database alone, then both. The change that was not picked is
/// in neither, and stays in the table as its only unsaved one.
#[test]
fn a_review_writes_only_the_picked_change_to_the_picked_targets() {
    use super::save::{ClientSide, save_bag};
    let _one = one();

    // The client alone: nothing is sent.
    let f = fixture();
    f.set(0, "required_level", "70");
    f.set(1, "required_level", "40");
    let beside = sync::beside(&f.state, f.table, 0, &[0]).unwrap();
    let level: Vec<_> = (beside.differences.iter())
        .filter(|d| d.grid == "required_level")
        .map(|d| (d.key.as_str(), d.client.as_str(), d.database.as_str()))
        .collect();
    assert_eq!(level, [("1001", "70", "11")]);
    assert!(beside.differences.iter().all(|d| d.row == Some(0)));
    assert!(beside.paired.contains(&"required_level") && beside.missing.is_empty());
    crate::commands::tables::stage_only(&f.state, f.table, &only(&f, 0, "required_level")).unwrap();
    assert_eq!(staged(&f, 0, "required_level"), "70");
    assert_ne!(staged(&f, 1, "required_level"), "40");
    assert_eq!(f.cell(1, "required_level"), "40");
    let left = unsaved(&f);
    assert!(
        left.len() == 1 && left[0].starts_with("1/required_level"),
        "{left:?}"
    );
    assert_eq!(f.writes(), (Vec::new(), Vec::new()));
    drop(f);

    // The database alone: the change list stays empty and both edits stay unsaved.
    let f = fixture();
    f.set(0, "required_level", "70");
    f.set(1, "required_level", "40");
    f.writing(true);
    let picks = [pick(&f, "1001", "Reqlevel")];
    let plan = sync::plan(&f.state, f.table, 0, &picks, None).unwrap();
    let saved = save_bag(
        &f.state,
        f.table,
        0,
        &picks,
        &plan.token,
        None,
        &ClientSide::Left,
    )
    .unwrap();
    assert_eq!((saved.rows, saved.staged), (1, false));
    assert_eq!(f.db_value("1001", "Reqlevel").as_deref(), Some("70"));
    assert_eq!(f.db_value("1002", "Reqlevel").as_deref(), Some("30"));
    assert!(f.list().changes.is_empty());
    assert_eq!(unsaved(&f).len(), 2);
    drop(f);

    // Both, refused by the database first: the client's change list is as it was and both edits stay.
    let f = fixture();
    f.set(0, "required_level", "70");
    f.set(1, "required_level", "40");
    f.writing(true);
    let picks = [pick(&f, "1001", "Reqlevel")];
    let plan = sync::plan(&f.state, f.table, 0, &picks, None).unwrap();
    let client = ClientSide::Picked {
        only: only(&f, 0, "required_level"),
    };
    f.db.lock().unwrap().refuse = true;
    save_bag(&f.state, f.table, 0, &picks, &plan.token, None, &client).unwrap_err();
    assert!(f.list().changes.is_empty() && f.dirty());
    assert_eq!(
        (f.cell(0, "required_level"), f.cell(1, "required_level")),
        ("70".into(), "40".into())
    );
    f.db.lock().unwrap().refuse = false;

    // Then taken: a new plan, since the table's count moved.
    let plan = sync::plan(&f.state, f.table, 0, &picks, None).unwrap();
    let client = ClientSide::Picked {
        only: only(&f, 0, "required_level"),
    };
    save_bag(&f.state, f.table, 0, &picks, &plan.token, None, &client).unwrap();
    assert_eq!(staged(&f, 0, "required_level"), "70");
    assert_ne!(staged(&f, 1, "required_level"), "40");
    assert_eq!(f.db_value("1001", "Reqlevel").as_deref(), Some("70"));
    assert_eq!(f.db_value("1002", "Reqlevel").as_deref(), Some("30"));
    let left = unsaved(&f);
    assert!(
        left.len() == 1 && left[0].starts_with("1/required_level"),
        "{left:?}"
    );
}

/// A review whose list was read before another edit stages nothing and changes nothing.
/// A review's server-only values (a monster's EXP and a drop place, which the client's file has no place for) go in
/// the same transaction as the client-paired value, and a row read back otherwise takes all of it back.
#[test]
fn a_review_sends_a_monsters_server_only_values_in_the_same_transaction() {
    use super::edit::{Edit, MobEdits};
    use super::fake_db::{drops, ep5_items_of, fixture_of, items, mobs};
    use super::save::{ClientSide, save_review};
    let _one = one();
    let client = ep5_items_of(&[b"Sword", b"Axe"]);
    let tables = vec![items(), mobs(), drops()];
    let f = fixture_of("Item", "Item.SData", client, "items", tables);
    f.set(0, "required_level", "70");
    f.writing(true);
    let picks = [pick(&f, "1001", "Reqlevel")];
    let value = |column: &str, value: &str| Edit::Value {
        column: column.into(),
        value: value.into(),
    };
    let extra = [MobEdits {
        mob: 1,
        edits: vec![
            value("Exp", "150"),
            Edit::Drop {
                place: 3,
                grade: "6".into(),
                rate: "25".into(),
            },
        ],
    }];
    let plan =
        sync::plan_review(&f.state, f.table, 0, &picks, None, None, More::mobs(&extra)).unwrap();
    assert_eq!((plan.rows, plan.values), (3, 3), "{:?}", plan.statements);
    assert!(plan.statements[0].contains("[Items]") && plan.statements[1].contains("[Mobs]"));
    assert!(plan.statements[2].contains("[MobItems]"));
    let exp = |f: &Fixture| f.db_rows("Mobs", "MobID", "1")[0][6].clone();
    let whole = ClientSide::Whole;

    // The plan without the monster is another plan: its token sends nothing.
    let alone = sync::plan(&f.state, f.table, 0, &picks, None).unwrap();
    assert_ne!(alone.token, plan.token);
    save_review(
        &f.state,
        f.table,
        0,
        &picks,
        &alone.token,
        None,
        &whole,
        More::mobs(&extra),
    )
    .unwrap_err();
    assert_eq!(f.writes().1, []);

    // A drop rate read back otherwise: the item's level and the EXP go back with it, and the client's file too.
    f.db.lock().unwrap().trigger = Some(("DropRate", "24"));
    let refused = save_review(
        &f.state,
        f.table,
        0,
        &picks,
        &plan.token,
        None,
        &whole,
        More::mobs(&extra),
    );
    assert!(refused.unwrap_err().message.contains("DropRate holds 24"));
    assert_eq!(f.db_value("1001", "Reqlevel").as_deref(), Some("11"));
    assert_eq!(exp(&f).as_deref(), Some("5"));
    assert_eq!(f.writes().1, [Txn::Begin, Txn::Rollback]);
    assert!(f.list().changes.is_empty() && f.dirty());

    f.db.lock().unwrap().trigger = None;
    let saved = save_review(
        &f.state,
        f.table,
        0,
        &picks,
        &plan.token,
        None,
        &whole,
        More::mobs(&extra),
    )
    .unwrap();
    assert_eq!((saved.rows, saved.staged), (3, true));
    assert_eq!(f.db_value("1001", "Reqlevel").as_deref(), Some("70"));
    assert_eq!(exp(&f).as_deref(), Some("150"));
    let place: Vec<_> = (f.db_rows("MobItems", "MobID", "1").into_iter())
        .filter(|r| r[2].as_deref() == Some("3"))
        .map(|r| (r[3].clone(), r[4].clone()))
        .collect();
    assert_eq!(place, [(Some("6".to_owned()), Some("25".to_owned()))]);
    assert_eq!(f.writes().1[2..], [Txn::Begin, Txn::Commit]);
    assert!(saved.undo.is_some(), "one script takes all three back");

    // The monster alone, with no value of the table picked: its own transaction, the client untouched.
    let extra = [MobEdits {
        mob: 2,
        edits: vec![value("Exp", "12")],
    }];
    let plan =
        sync::plan_review(&f.state, f.table, 0, &[], None, None, More::mobs(&extra)).unwrap();
    let left = ClientSide::Left;
    let saved = save_review(
        &f.state,
        f.table,
        0,
        &[],
        &plan.token,
        None,
        &left,
        More::mobs(&extra),
    )
    .unwrap();
    assert_eq!((saved.rows, saved.staged), (1, false));
    assert_eq!(f.db_rows("Mobs", "MobID", "2")[0][6].as_deref(), Some("12"));
    let twice = [extra[0].clone(), extra[0].clone()];
    let e =
        sync::plan_review(&f.state, f.table, 0, &[], None, None, More::mobs(&twice)).unwrap_err();
    assert!(e.message.contains("named twice"), "{}", e.message);
}

#[test]
fn a_review_of_an_older_list_stages_nothing() {
    let _one = one();
    let f = fixture();
    f.set(0, "required_level", "70");
    let old = only(&f, 0, "required_level");
    f.set(0, "required_level", "71");
    assert!(crate::commands::tables::stage_only(&f.state, f.table, &old).is_err());
    assert!(f.list().changes.is_empty() && f.dirty());
    assert_eq!(f.cell(0, "required_level"), "71");
}
