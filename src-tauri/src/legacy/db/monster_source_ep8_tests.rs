//! Episode 8's monsters: their list has what their own DBMonsterData.SData holds, to edit and to save, an older
//! list takes it from that file where the monsters are proven, and the file gives the server's script, which is run here
//! on SQLite and, with `STUDIO_PG_BIN`, on a PostgreSQL of the test's own.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::path::Path;

use studio_formats::sdata::ep8_monsters::Ep8Monsters;
use studio_formats::sdata::monster_ex::script::Form;
use studio_formats::tables::Step;
use tauri::async_runtime::block_on;

use super::dump::mssql_tests::{Own, sqlcmd};
use super::monster_source_tests::from_server;
use crate::commands::table_files::open_file;
use crate::commands::tables::{open_table, with_doc, with_edit};
use crate::legacy::monster_ex::{FromServer, lowered, script};
use crate::legacy::route::ep8_tests::ep8;
use crate::legacy::route::tests::{client_of, entry, state};
use crate::legacy::setup::MonsterSource as Source;
use crate::state::AppState;

const DATA: &str = "DBMonsterData.SData";
const TEXTS: &str = "DBMonsterText_USA.SData";
const COLUMNS: [&str; 13] = [
    "id",
    "image",
    "level",
    "exp",
    "ai",
    "hp",
    "attacktype1",
    "item1",
    "itemdroprate1",
    "item12",
    "itemdroprate12",
    "questitem1",
    "armor",
];
const WOLF: [i64; 13] = [1, 5, 1, 750_000, 1, 100, 300, 7, 1_000_000, 8, 90, 11, 33];
const BEAR: [i64; 13] = [2, 6, 2, 4, 288, 200, 0, 0, 0, 0, 0, 0, 0];

fn data() -> Vec<u8> {
    ep8(&COLUMNS, &[&WOLF, &BEAR])
}

fn texts() -> Vec<u8> {
    let mut out = ep8(&["id", "name"], &[]);
    out.truncate(out.len() - 4);
    out.extend_from_slice(&2u32.to_le_bytes());
    for (id, name) in [(1i64, "Wolf's Cub"), (2, "Bear")] {
        out.extend_from_slice(&id.to_le_bytes());
        out.extend_from_slice(&(name.len() as u32).to_le_bytes());
        out.extend_from_slice(name.as_bytes());
    }
    out
}

/// An old client with Episode 8's two files, beside `monsters` as its Monster.SData, and the table `open` of it.
fn client(dir: &Path, monsters: Option<Vec<u8>>, open: &str) -> (AppState, u64) {
    let state = state(&dir.join("profile"));
    let mut folders = vec![("BinarySData", vec![(DATA, data()), (TEXTS, texts())])];
    if let Some(list) = monsters {
        folders.push(("Monster", vec![("Monster.SData", list)]));
    }
    let sah = client_of(&dir.join("EP8"), &folders);
    let id = crate::commands::legacy_open::open(&state, &sah).unwrap().id;
    let info = block_on(open_table(&state, id, entry(&state, id, open))).unwrap();
    (state, info.table_id)
}

fn disk(dir: &Path) -> (AppState, u64) {
    let state = state(&dir.join("profile"));
    std::fs::write(dir.join(DATA), data()).unwrap();
    std::fs::write(dir.join(TEXTS), texts()).unwrap();
    let table = open_file(&state, &dir.join(DATA)).unwrap().table_id;
    (state, table)
}

fn set(state: &AppState, table: u64, row: usize, column: &str, value: &str) {
    let path = [
        Step::Field("monsters".into()),
        Step::Index(row),
        Step::Field(column.into()),
    ];
    with_edit(state, table, |doc| Ok(doc.session.set(&path, value)?)).unwrap();
}

fn value<'a>(from: &'a FromServer, column: &str) -> Option<&'a str> {
    from.values.get(column)?.as_deref()
}

fn assert_wolf(from: &FromServer) {
    assert_eq!(
        (&from.problem, &from.waits, &from.named),
        (&None, &None, &None)
    );
    for (column, want) in [
        ("exp", "750000"),
        ("grade1", "7"),
        ("rate1", "1000000"),
        ("grade12", "8"),
        ("rate12", "90"),
        ("questitemid", "11"),
        ("armor", "33"),
    ] {
        assert_eq!(value(from, column), Some(want), "{column}");
    }
    assert_eq!(from.others, ["armor"]);
    assert_eq!((from.row, from.entry), (None, None), "only read here");
}

/// The value the list shows, with what is typed in it.
fn shown(state: &AppState, table: u64, row: usize, column: &str) -> String {
    with_doc(state, table, |doc| {
        let list = [Step::Field("monsters".into())];
        let view = doc.session.view(&list, row, 1, "", None, None)?;
        let at = view.columns.iter().position(|c| c.key == column).unwrap();
        Ok(view.rows[0].cells[at].text.clone())
    })
    .unwrap()
}

/// As the window's own Save does.
fn save(state: &AppState, table: u64) {
    if state.tables()[&table].file.is_some() {
        crate::commands::table_files::save_file(state, table).unwrap();
    } else {
        crate::legacy::tables::stage(state, table).unwrap();
    }
}

#[test]
fn an_episode_8_list_has_its_own_files_values_wherever_it_is_open() {
    let dir = tempfile::tempdir().unwrap();
    let archive = client(dir.path(), None, &format!(r"BinarySData\{DATA}"));
    let folder = tempfile::tempdir().unwrap();
    for (state, table) in [archive, disk(folder.path())] {
        let wolf = from_server(&state, table, 1, None).unwrap();
        assert!(wolf.sources[0].own && wolf.chosen == Some(0), "{wolf:?}");
        assert_eq!((wolf.sources.len(), wolf.mob, wolf.ep8), (1, 1, true));
        // Nothing is read for them, so nothing can be older than the list.
        assert!(wolf.values.is_empty() && wolf.held.is_empty() && wolf.problem.is_none());
        assert_eq!(wolf.others, ["armor"]);
        for (column, want) in [
            ("exp", "750000"),
            ("grade1", "7"),
            ("rate1", "1000000"),
            ("grade12", "8"),
            ("rate12", "90"),
            ("questitem", "11"),
            ("armor", "33"),
            ("attacktype1", "300"),
        ] {
            assert_eq!(shown(&state, table, 1, column), want, "{column}");
        }
        assert_eq!(shown(&state, table, 2, "ai"), "288");
        // A row between the ids has no monster in the file.
        assert_eq!(shown(&state, table, 0, "exp"), "0");
        let none = from_server(&state, table, 0, None).unwrap();
        assert!(none.problem.is_none(), "{none:?}");
    }
}

#[test]
fn its_own_values_are_edited_and_saved_to_the_client_and_to_the_disk() {
    let list = [Step::Field("monsters".into())];
    let dir = tempfile::tempdir().unwrap();
    let archive = client(dir.path(), None, &format!(r"BinarySData\{DATA}"));
    let folder = tempfile::tempdir().unwrap();
    for (state, table) in [archive, disk(folder.path())] {
        let edits = [
            ("exp", "800000"),
            ("attacktype1", "485"),
            ("grade12", "9"),
            ("rate12", "91"),
            ("questitem", "12"),
            ("armor", "-5"),
        ];
        for (column, value) in edits {
            set(&state, table, 1, column, value);
        }
        // A copy of the wolf, changed as it is now.
        with_edit(&state, table, |doc| {
            assert_eq!(doc.session.insert_row(&list, None, Some(1))?, 3);
            Ok(())
        })
        .unwrap();
        set(&state, table, 3, "exp", "6");
        let (archive, entry, path) = with_doc(&state, table, |doc| {
            let path = doc.file.as_ref().map(|f| f.data.path.clone());
            Ok((doc.archive_id, doc.entry, path))
        })
        .unwrap();
        let saved = || {
            let file = match &path {
                Some(path) => std::fs::read(path).unwrap(),
                None => crate::legacy::route::bytes_now(&state, archive, entry).unwrap(),
            };
            Ep8Monsters::read(&file, None).unwrap()
        };
        assert_eq!(saved().ids().count(), 2, "not saved yet");
        save(&state, table);
        let file = saved();
        let of = |id, column: &str| file.values(id).unwrap().find(|v| v.0 == column).unwrap().1;
        for (column, value) in edits {
            let column = column.replace("questitem", "questitemid");
            assert_eq!(of(1, &column).to_string(), value, "{column}");
        }
        // What nobody changed, and the copy.
        assert_eq!(
            (of(1, "rate1"), of(1, "ai"), of(2, "ai")),
            (1_000_000, 1, 288)
        );
        assert_eq!((of(3, "exp"), of(3, "grade12"), of(3, "armor")), (6, 9, -5));
        assert_eq!(shown(&state, table, 1, "exp"), "800000");
        assert!(with_doc(&state, table, |doc| Ok(!doc.session.dirty())).unwrap());

        // Opened again from what was saved.
        state.tables().remove(&table);
        let again = match path {
            Some(path) => open_file(&state, &path).unwrap().table_id,
            None => {
                block_on(open_table(&state, archive, entry))
                    .unwrap()
                    .table_id
            }
        };
        for (column, value) in edits {
            assert_eq!(shown(&state, again, 1, column), value, "{column}");
        }
        assert_eq!(shown(&state, again, 3, "exp"), "6");
    }
}

/// Another file of the client is read with the texts in the list's language, so its names are the list's.
#[test]
fn the_names_are_read_in_the_lists_language() {
    let dir = tempfile::tempdir().unwrap();
    let state = state(&dir.path().join("profile"));
    let mut chinese = texts();
    for (english, other) in [(b"Wolf", b"Lang"), (b"Bear", b"Xion")] {
        let at = chinese.windows(4).position(|w| w == english).unwrap();
        chinese[at..at + 4].copy_from_slice(other);
    }
    for (folder, text) in [("a", chinese.clone()), ("b", chinese)] {
        let folder = dir.path().join(folder);
        std::fs::create_dir(&folder).unwrap();
        std::fs::write(folder.join(DATA), data()).unwrap();
        std::fs::write(folder.join("DBMonsterText_CHN.SData"), text).unwrap();
    }
    std::fs::write(dir.path().join("b").join(TEXTS), texts()).unwrap();
    let open = dir.path().join("a").join(DATA);
    let table = open_file(&state, &open).unwrap().table_id;
    let path = dir.path().join("b").join(DATA);
    let wolf = from_server(&state, table, 1, Some(Source::File { path })).unwrap();
    assert_eq!((&wolf.named, &wolf.problem), (&None, &None), "{wolf:?}");
    assert!(wolf.ep8 && !wolf.sources[wolf.chosen.unwrap()].own);
}

/// Another file chosen for the list is matched as any is, and its choice does not stick to the first.
#[test]
fn another_source_can_be_chosen_for_an_episode_8_list() {
    let dir = tempfile::tempdir().unwrap();
    let (state, table) = client(dir.path(), None, &format!(r"BinarySData\{DATA}"));
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join(DATA);
    let other: Vec<i64> = [&WOLF[..3], &[9], &WOLF[4..]].concat();
    std::fs::write(&path, ep8(&COLUMNS, &[&other, &BEAR])).unwrap();
    std::fs::write(folder.path().join(TEXTS), texts()).unwrap();
    let from = from_server(&state, table, 1, Some(Source::File { path })).unwrap();
    assert_eq!((from.chosen, &from.problem), (Some(1), &None), "{from:?}");
    assert!(!from.sources[1].own);
    assert_eq!(value(&from, "exp"), Some("9"));
    // Each of the list's values has the other's beside it.
    let held = |column: &str| from.held.iter().find(|h| h.grid == column).unwrap();
    let exp = held("exp");
    assert_eq!((exp.agrees, exp.low, &*exp.text), (false, false, "9"));
    for column in ["attacktype1", "grade12", "questitem", "armor"] {
        assert!(held(column).agrees && !held(column).low, "{column}");
    }
    assert_eq!(from.others, ["armor"]);
}

/// A list of 31 bytes a monster, from [`super::monster_source_tests`]'s shape: its rows' names, levels and HP.
fn older(rows: &[(&str, u8, u8)]) -> Vec<u8> {
    use studio_formats::sdata::envelope;
    use studio_formats::sdata::monster::{MonsterFile, MonsterRecord, TAIL};
    let record = |&(name, level, hp): &(&str, u8, u8)| {
        let mut tail = [0; TAIL];
        (tail[2], tail[4], tail[5]) = (level, 1, hp);
        let name = [name.as_bytes(), b"\0"].concat();
        MonsterRecord { name, tail }
    };
    let file = MonsterFile {
        monsters: rows.iter().map(record).collect(),
        colours: Vec::new(),
    };
    envelope::seal(&file.write()).unwrap()
}

#[test]
fn an_older_list_takes_the_clients_episode_8_file_where_its_monsters_are_proven() {
    let list = r"Monster\Monster.SData";
    let dir = tempfile::tempdir().unwrap();
    let rows = older(&[("", 0, 0), ("Wolf's Cub", 1, 100), ("Bear", 2, 200)]);
    let (state, table) = client(dir.path(), Some(rows.clone()), list);
    let wolf = from_server(&state, table, 1, None).unwrap();
    assert_eq!((wolf.sources.len(), wolf.sources[0].own), (1, false));
    assert_wolf(&wolf);
    assert_eq!(wolf.mob, 1);

    // Its first row is monster 1: the names say so.
    let dir = tempfile::tempdir().unwrap();
    let (state, table) = client(
        dir.path(),
        Some(older(&[("Wolf's Cub", 1, 100), ("Bear", 2, 200)])),
        list,
    );
    let wolf = from_server(&state, table, 0, None).unwrap();
    assert_eq!(wolf.mob, 1);
    assert_wolf(&wolf);

    // Neither names nor values say it: nothing is shown.
    let dir = tempfile::tempdir().unwrap();
    let (state, table) = client(
        dir.path(),
        Some(older(&[("Wilk", 9, 9), ("Lis", 8, 8)])),
        list,
    );
    let wilk = from_server(&state, table, 0, None).unwrap();
    assert!(wilk.problem.unwrap().contains("could not be matched") && wilk.values.is_empty());

    // The extracted files of a client: `Monster\Monster.SData` beside `BinarySData`.
    let dir = tempfile::tempdir().unwrap();
    let state = crate::legacy::route::tests::state(&dir.path().join("profile"));
    for folder in ["Monster", "BinarySData"] {
        std::fs::create_dir(dir.path().join(folder)).unwrap();
    }
    let path = dir.path().join(list);
    std::fs::write(&path, rows).unwrap();
    std::fs::write(dir.path().join("BinarySData").join(DATA), data()).unwrap();
    std::fs::write(dir.path().join("BinarySData").join(TEXTS), texts()).unwrap();
    let table = open_file(&state, &path).unwrap().table_id;
    assert_wolf(&from_server(&state, table, 1, None).unwrap());
    // It has no columns for a server, whatever the script is to hold.
    for form in [Form::Everything, Form::Changes] {
        let why = script(&state, table, form, None, None).unwrap_err();
        assert!(why.message.contains("does not hold what"), "{why:?}");
    }
}

/// The statements of the script file `path`, as a database that is not SQL Server takes them.
fn statements(path: &Path) -> Vec<String> {
    let bytes = std::fs::read(path).unwrap();
    assert_eq!(bytes[..2], [0xFF, 0xFE]);
    let units: Vec<u16> = (bytes[2..].chunks(2))
        .map(|b| u16::from_le_bytes([b[0], b[1]]))
        .collect();
    let text = String::from_utf16(&units).unwrap();
    let lines = text.lines().filter_map(|line| {
        if let Some(table) = line.strip_prefix("TRUNCATE TABLE ") {
            return Some(format!("DELETE FROM {}", table.trim_matches(['[', ']'])));
        }
        let (head, values) = line.strip_prefix("INSERT ")?.split_once(" VALUES ")?;
        let head = head.replace(['[', ']'], "");
        Some(format!(
            "INSERT {head} VALUES {}",
            values.replace(", N'", ", '")
        ))
    });
    lines.collect()
}

/// The script of the Episode 8 list, its bear renamed and stronger and the wolf's first drop changed, none of it saved.
fn written(dir: &Path) -> Vec<String> {
    let (state, table) = disk(dir);
    set(&state, table, 2, "display_name", "Old Bear");
    set(&state, table, 2, "exp", "44");
    set(&state, table, 1, "grade1", "70");
    assert!(
        lowered(&state, table, Form::Everything, None)
            .unwrap()
            .is_empty()
    );
    for form in [Form::Changes, Form::ShStudio] {
        assert!(script(&state, table, form, None, None).is_err());
    }
    let out = dir.join("monster.sql");
    let said = script(&state, table, Form::Everything, None, Some(&out)).unwrap();
    assert_eq!((said.counts.added, said.counts.places), (2, 19));
    let notes = said.notes.join("\n");
    for part in [
        "exp: 750000",
        "in places 10 to 12",
        "not in the script: armor",
    ] {
        assert!(notes.contains(part), "{part}: {notes}");
    }
    statements(&out)
}

/// `sql` run as one transaction on a new SQLite database that has a row to lose.
fn sqlite(sql: &[String]) -> rusqlite::Connection {
    use studio_formats::sdata::monster_ex::COLUMNS as MOBS;
    let db = rusqlite::Connection::open_in_memory().unwrap();
    let columns = MOBS.map(|c| format!("{} INTEGER NOT NULL", c.0)).join(", ");
    db.execute_batch(&format!(
        "CREATE TABLE Mobs (MobID INTEGER, MobName TEXT, {columns});
         CREATE TABLE MobItems (MobID INTEGER, ItemOrder INTEGER, Grade INTEGER, DropRate INTEGER);
         INSERT INTO MobItems VALUES (77, 1, 1, 1);"
    ))
    .unwrap();
    db.execute_batch(&format!("BEGIN; {}; COMMIT", sql.join(";\n")))
        .unwrap();
    db
}

#[test]
fn the_script_fills_both_tables_of_a_sqlite_database() {
    let dir = tempfile::tempdir().unwrap();
    let db = sqlite(&written(dir.path()));
    let text = |sql: &str| -> String { db.query_row(sql, [], |r| r.get(0)).unwrap() };
    let mobs = "SELECT group_concat(MobID || ' ' || MobName || ' ' || exp || ' ' || attacktype1 || ' ' || questitemid, '|') FROM Mobs";
    assert_eq!(text(mobs), "1 Wolf's Cub 750000 300 11|2 Old Bear 44 0 0");
    let drops = "SELECT group_concat(MobID || ' ' || ItemOrder || ' ' || Grade || ' ' || DropRate, '|') FROM MobItems WHERE Grade > 0";
    assert_eq!(text(drops), "1 1 70 1000000|1 12 8 90");
    assert_eq!(text("SELECT count(*) || '' FROM MobItems"), "19");
}

/// A database of SQL Server's of the test's own, and what is in its two tables.
struct Server {
    own: Own,
    dir: tempfile::TempDir,
}

impl Server {
    fn run(&self, sql: &str) -> String {
        sqlcmd(&self.own.place, &self.own.names[0], &["-Q", sql]).unwrap()
    }

    /// Both tables with a row to lose. `small`: what the columns hold that are two bytes wide.
    fn tables(&self, small: &str) {
        use studio_formats::sdata::monster_ex::COLUMNS as MOBS;
        let columns = MOBS.map(|(name, _, width, _)| {
            let of = [small, "int"][usize::from(width == 4)];
            format!("[{name}] {of} NOT NULL DEFAULT 3")
        });
        // A batch of its own: the next one is compiled for the new tables.
        self.run("IF OBJECT_ID('Mobs') IS NOT NULL DROP TABLE Mobs, MobItems");
        self.run(&format!(
            "CREATE TABLE Mobs (MobID smallint NOT NULL PRIMARY KEY, MobName nvarchar(40) NOT NULL, {});
             CREATE TABLE MobItems (MobID smallint NOT NULL, ItemOrder tinyint NOT NULL, Grade smallint NOT NULL,
               DropRate int NOT NULL, PRIMARY KEY (MobID, ItemOrder));
             INSERT INTO Mobs (MobID, MobName) VALUES (77, N'Old'); INSERT INTO MobItems VALUES (77, 1, 5, 6);",
            columns.join(", ")
        ));
    }

    /// Every row of both tables.
    fn held(&self) -> String {
        self.run("SET NOCOUNT ON; SELECT * FROM Mobs ORDER BY MobID; SELECT * FROM MobItems ORDER BY MobID, ItemOrder")
    }

    /// Runs the script `bytes` against the database `name`, going on after an error as Management Studio does, and gives
    /// what the server said.
    fn script(&self, bytes: &[u8], name: &str) -> String {
        let text = match bytes {
            [0xFF, 0xFE, rest @ ..] => {
                let units = rest.chunks(2).map(|b| u16::from_le_bytes([b[0], b[1]]));
                String::from_utf16(&units.collect::<Vec<_>>()).unwrap()
            }
            _ => String::from_utf8(bytes.to_vec()).unwrap(),
        };
        let text = text.replace("PS_GameDefs", name);
        assert!(text.contains(&format!("USE [{name}]")) && !text.contains("PS_"));
        let path = self.dir.path().join("run.sql");
        std::fs::write(&path, format!("\u{FEFF}:on error ignore\r\n{text}")).unwrap();
        let path = path.to_str().unwrap();
        sqlcmd(&self.own.place, &self.own.names[0], &["-i", path]).unwrap_or_else(|said| said)
    }

    /// That `bytes` changes nothing here, for the reason `why`, and says so.
    fn refuses(&self, bytes: &[u8], name: &str, why: &str) {
        let before = self.held();
        let said = self.script(bytes, name);
        for part in [why, "NOTHING WAS CHANGED"] {
            assert!(said.contains(part), "{part}: {said:.2000}");
        }
        assert!(!said.contains("Done"), "{said:.2000}");
        assert_eq!(self.held(), before, "{why}");
    }
}

/// Opt-in, as the dump's own (`STUDIO_DUMP_MSSQL`), in a database it makes and drops: every form that is one transaction
/// goes in whole, or leaves both tables as they were.
#[test]
fn a_real_sql_server_takes_the_whole_script_or_none_of_it() {
    use studio_formats::sdata::monster_ex::{ExRecord, MonsterExFile, script as sql};
    let Ok(named) = std::env::var("STUDIO_DUMP_MSSQL") else {
        return println!("STUDIO_DUMP_MSSQL is not set: nothing was run on SQL Server");
    };
    let name = format!("studio_dump_test_{}_mobs", std::process::id());
    let mut server = Server {
        own: Own {
            place: named.replace(':', ","),
            names: Vec::new(),
        },
        dir: tempfile::tempdir().unwrap(),
    };
    let make = format!("CREATE DATABASE [{name}]");
    sqlcmd(&server.own.place, "master", &["-Q", &make]).unwrap();
    server.own.names.push(name.clone());

    // More monsters than a batch has statements: the first batch empties the tables, and a later one fails.
    let rows: Vec<Vec<i64>> = (1..=1100)
        .map(|id| [&[id], &WOLF[1..3], &[id], &WOLF[4..]].concat())
        .collect();
    let rows: Vec<&[i64]> = rows.iter().map(Vec::as_slice).collect();
    let file = Ep8Monsters::read(&ep8(&COLUMNS, &rows), Some(&texts())).unwrap();
    let newer = sql::write_ep8(&file, Default::default(), "Test").unwrap().0;
    let none = sql::Negatives::new();
    let old = |count: u32, hp: i64| {
        let mut monsters: Vec<_> = (1..=count).map(|id| ExRecord::new(id, b"Wolf")).collect();
        assert!(monsters.last_mut().unwrap().set("hp", hp));
        MonsterExFile {
            monsters,
            colours: None,
        }
    };
    let (was, mut now) = (old(1100, 1), old(1101, 2));
    assert!(now.monsters[4].set("rate4", 9) && now.monsters[4].set("hp", 9));
    let write = |form| sql::write(form, &was, &now, &none, "Test").unwrap().0;
    let (all, changed) = (write(sql::Form::Everything), write(sql::Form::Changes));

    let missing = format!("{name}_none");
    for bytes in [&newer, &all, &changed] {
        server.tables("int");
        server.refuses(bytes, &missing, &missing);
        for (table, column) in [("Mobs", "hp"), ("MobItems", "DropRate")] {
            server.tables("int");
            // The rows of `Everything` go in by their columns' order, not by name.
            if bytes == &all {
                server.run(&format!("ALTER TABLE {table} ADD more int"));
                server.refuses(bytes, &name, "does not match table definition");
            } else {
                server.run(&format!("EXEC sp_rename 'dbo.{table}.{column}', 'other'"));
                server.refuses(bytes, &name, &format!("Invalid column name '{column}'"));
            }
        }
    }
    // Only the last monster's value is too large for its column.
    server.tables("int");
    server.run("ALTER TABLE MobItems ADD CHECK (MobID < 1100)");
    server.refuses(&newer, &name, "CHECK");
    server.tables("smallint");
    let mut large = rows.iter().map(|r| r.to_vec()).collect::<Vec<_>>();
    large[1099][3] = 750_000;
    let large: Vec<&[i64]> = large.iter().map(Vec::as_slice).collect();
    let file = Ep8Monsters::read(&ep8(&COLUMNS, &large), None).unwrap();
    let large = sql::write_ep8(&file, Default::default(), "Test").unwrap().0;
    server.refuses(&large, &name, "Arithmetic overflow");

    // What fits goes in whole, and the second run gives the same.
    for (bytes, count) in [(&newer, 1100), (&all, 1101), (&newer, 1100), (&newer, 1100)] {
        let said = server.script(bytes, &name);
        assert!(
            said.contains("Done: every change was made."),
            "{said:.2000}"
        );
        assert!(!said.contains("NOTHING"), "{said:.2000}");
        let places = "SELECT CAST((SELECT COUNT(*) FROM Mobs) AS varchar(9)) + ' ' + CAST(COUNT(DISTINCT MobID) AS varchar(9)) FROM MobItems";
        let there = server.run(&format!("SET NOCOUNT ON; {places}"));
        assert_eq!(there.trim(), format!("{count} {count}"));
    }
    let names = server.run("SET NOCOUNT ON; SELECT MobName, exp, questitemid FROM Mobs WHERE MobID = 1; SELECT Grade, DropRate FROM MobItems WHERE MobID = 1 AND ItemOrder IN (1, 12)");
    let lines: Vec<&str> = names.lines().collect();
    assert_eq!(lines, ["Wolf's Cub 1 11", "7 1000000", "8 90"]);
    server.script(&all, &name);
    let said = server.script(&changed, &name);
    assert!(said.contains("not every change was made"), "{said:.2000}");

    // A real sample, where it is named.
    if let Some(samples) = std::env::var_os("STUDIO_EP8_MONSTERS").map(std::path::PathBuf::from) {
        let data = std::fs::read(samples.join(DATA)).unwrap();
        let file = Ep8Monsters::read(&data, std::fs::read(samples.join(TEXTS)).ok().as_deref());
        let (bytes, counts, _) =
            sql::write_ep8(&file.unwrap(), Default::default(), "Test").unwrap();
        server.refuses(&bytes, &name, "Arithmetic overflow");
        server.tables("int");
        let said = server.script(&bytes, &name);
        assert!(
            said.contains("Done: every change was made."),
            "{said:.2000}"
        );
        let there = server
            .run("SET NOCOUNT ON; SELECT (SELECT COUNT(*) FROM Mobs), COUNT(*) FROM MobItems");
        assert_eq!(there.trim(), format!("{} {}", counts.added, counts.places));
        println!("the sample on SQL Server: {counts:?}");
    }

    let place = server.own.place.clone();
    drop(server);
    let left =
        format!("SET NOCOUNT ON; SELECT COUNT(*) FROM sys.databases WHERE name LIKE '{name}%'");
    assert_eq!(
        sqlcmd(&place, "master", &["-Q", &left]).unwrap().trim(),
        "0"
    );
}

/// Real samples, copied out of their folder: every monster has its values in its own file, and the whole script
/// goes into SQLite.
#[test]
fn a_real_client_shows_every_monster_and_its_script_runs() {
    let Some(samples) = std::env::var_os("STUDIO_EP8_MONSTERS").map(std::path::PathBuf::from)
    else {
        return println!("STUDIO_EP8_MONSTERS is not set: the samples are skipped");
    };
    let dir = tempfile::tempdir().unwrap();
    for file in [DATA, TEXTS, "DBMonsterText_CHN.SData"] {
        let from = samples.join(file);
        if from.is_file() {
            std::fs::copy(from, dir.path().join(file)).unwrap();
        }
    }
    let state = state(&dir.path().join("profile"));
    let table = open_file(&state, &dir.path().join(DATA)).unwrap().table_id;
    let mut slowest = std::time::Duration::ZERO;
    for row in (1..4900).step_by(97) {
        let start = std::time::Instant::now();
        let from = from_server(&state, table, row, None).unwrap();
        slowest = slowest.max(start.elapsed());
        assert!(from.problem.is_none() && from.sources[0].own, "{from:?}");
        assert!(from.held.iter().all(|h| h.agrees), "{row}: {:?}", from.held);
    }
    let out = dir.path().join("monster.sql");
    let said = script(&state, table, Form::Everything, None, Some(&out)).unwrap();
    let db = sqlite(&statements(&out));
    let count = |sql: &str| -> i64 { db.query_row(sql, [], |r| r.get(0)).unwrap() };
    assert_eq!(count("SELECT count(*) FROM Mobs"), said.counts.added as i64);
    assert_eq!(
        count("SELECT count(*) FROM MobItems"),
        said.counts.places as i64
    );
    println!("slowest monster {slowest:?}; {:?}", said.counts);
}
