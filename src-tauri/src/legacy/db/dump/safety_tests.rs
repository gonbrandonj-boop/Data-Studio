//! What keeps a save from harm: the numbers a table gives next, keys SQL Server reads as the same, a script on the wrong
//! database or in a tool that goes on after an error, files that are too large, a Cancel, and a file that is only read.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::path::Path;
use std::time::Duration;

use rusqlite::Connection as Db;

use super::super::stop;
use super::tests::{OLD, Studio, held, made, text};
use super::{Against, Form, info};
use crate::legacy::setup::Engine;

/// A studio with a file of [`OLD`] and `more`, connected as 0.
fn with(more: &str) -> (Studio, std::path::PathBuf) {
    let s = Studio::new();
    let path = s.path("old.db");
    made(&path, OLD);
    made(&path, more);
    assert_eq!(s.file(&path), 0);
    (s, path)
}

fn one<T: rusqlite::types::FromSql>(path: &Path, sql: &str) -> T {
    let db = Db::open(path).unwrap();
    db.query_row(sql, (), |r| r.get(0)).unwrap()
}

fn told(notes: &[String], words: &str) -> bool {
    notes.iter().any(|n| n.starts_with(words))
}

const LOG: &str = "CREATE TABLE Log (id INTEGER PRIMARY KEY AUTOINCREMENT, t TEXT);
    INSERT INTO Log (t) VALUES ('a'), ('b'), ('c'), ('d'); DELETE FROM Log WHERE id > 2;
    CREATE TABLE Gone (id INTEGER PRIMARY KEY AUTOINCREMENT, t TEXT);
    INSERT INTO Gone (t) VALUES ('a'), ('b'); DELETE FROM Gone;";

/// The rows with the highest numbers were deleted: their numbers are not given again.
#[test]
fn a_table_goes_on_counting_where_its_source_would() {
    let (s, _) = with(LOG);
    let next = |path: &Path| -> (i64, i64) {
        made(
            path,
            "INSERT INTO Log (t) VALUES ('n'); INSERT INTO Gone (t) VALUES ('n');",
        );
        (
            one(path, "SELECT max(id) FROM Log"),
            one(path, "SELECT max(id) FROM Gone"),
        )
    };
    let saved = s.full(0, Form::Database, "saved.db").unwrap().path;
    let file = s.file(&saved);
    for at in [0, file] {
        let script = |form| text(&s.full(at, form, "out.sql").unwrap().path);
        let sql = script(Form::SqlServer);
        for line in [
            "DBCC CHECKIDENT (N'[dbo].[Log]', RESEED, 4) WITH NO_INFOMSGS;",
            // No row was ever put into the new table: there the number told is the next one itself.
            "DBCC CHECKIDENT (N'[dbo].[Gone]', RESEED, 3) WITH NO_INFOMSGS;",
        ] {
            assert!(sql.contains(line), "{line}");
        }
        let sql = script(Form::Postgres);
        assert!(sql.contains("setval(s::regclass, 4, true)"), "{sql}");
        assert!(sql.contains("setval(s::regclass, 2, true)"), "{sql}");
        let copy = s.path(&format!("copy{at}.db"));
        made(&copy, &script(Form::Sqlite));
        assert_eq!(next(&copy), (5, 3));
    }
    assert_eq!(next(&saved), (5, 3));
}

/// `A1` and `a1` are one key to SQL Server's usual rules: the column gets others. A blank at the end no rules see.
#[test]
fn keys_sql_server_reads_as_the_same_are_kept_apart_or_refused() {
    let (s, path) = with("");
    let done = s.full(0, Form::SqlServer, "out.sql").unwrap();
    let words = "ProductList.ProductCode: compared letter for letter (Latin1_General_BIN2)";
    assert!(told(&done.notes, words), "{:?}", done.notes);
    let line = "[ProductCode] nvarchar(20) COLLATE Latin1_General_BIN2 NOT NULL,";
    assert!(text(&done.path).contains(line));
    made(&path, "INSERT INTO ProductList VALUES ('A1 ', 1);");
    let e = s.full(0, Form::SqlServer, "no.sql").unwrap_err();
    let words = "ProductList.ProductCode: two rows of this key differ only in blanks at the end";
    assert!(e.message.starts_with(words), "{}", e.message);
    assert!(!s.path("no.sql").exists());
    s.full(0, Form::Postgres, "pg.sql").unwrap();
}

/// The statements of a script for SQLite, as a tool that sends one after the other finds them.
fn statements(script: &str) -> Vec<String> {
    let (mut out, mut now, mut quote) = (Vec::new(), String::new(), None);
    for line in script.split_inclusive('\n') {
        if quote.is_none() && line.starts_with("--") {
            continue;
        }
        for c in line.chars() {
            now.push(c);
            match (quote, c) {
                (None, '\'' | '"') => quote = Some(c),
                (Some(q), _) if q == c => quote = None,
                (None, ';') => out.push(std::mem::take(&mut now)),
                _ => {}
            }
        }
    }
    out
}

/// Runs `script` on `path` in a tool that goes on whatever fails; the errors.
fn careless(path: &Path, script: &str) -> Vec<String> {
    let db = Db::open(path).unwrap();
    let sent = statements(script);
    assert_eq!(sent.last().unwrap().trim(), "COMMIT;");
    let run = |sql: &String| db.execute_batch(sql).err().map(|e| e.to_string());
    sent.iter().filter_map(run).collect()
}

/// No `-bail`: every statement after the one that failed is sent too, and still nothing stays.
#[test]
fn a_sqlite_script_keeps_nothing_after_an_error_in_any_tool() {
    let log = "CREATE TABLE Log (a INT, b TEXT); INSERT INTO Log VALUES (1, 'x'), (2, 'y');";
    let (s, _) = with(log);
    let there = s.path("there.db");
    made(&there, OLD);
    made(&there, log);
    let at = s.file(&there);
    made(
        &there,
        "UPDATE Mobs SET HP = 1; DELETE FROM MobItems WHERE MobID = 2; DELETE FROM Log WHERE a = 1;
         INSERT INTO ProductList VALUES ('Z', 1);",
    );
    let against = Against::Connection { index: at };
    let diff = s
        .changes(0, against, Form::Sqlite, "diff.sql")
        .unwrap()
        .path;
    let diff = text(&diff);
    let full = text(&s.full(0, Form::Sqlite, "full.sql").unwrap().path);
    let fails = |script: &str, change: &str| {
        let copy = s.path("copy.db");
        let _ = std::fs::remove_file(&copy);
        std::fs::copy(&there, &copy).unwrap();
        made(&copy, change);
        let before = held(&copy);
        let errors = careless(&copy, script);
        assert_eq!(held(&copy), before, "{change}");
        let last = errors.last().unwrap();
        assert!(last.contains("no transaction is active"), "{errors:?}");
        errors.join("\n")
    };
    let none = fails(&diff, "DELETE FROM Mobs WHERE MobID = 1;");
    assert!(none.contains("a row to change is not there"), "{none}");
    // A statement that cannot even be read leaves the count of the one before it.
    let none = fails(&diff, "ALTER TABLE Mobs RENAME COLUMN HP TO Life;");
    assert!(none.contains("no such column: HP"), "{none}");
    let none = fails(&diff, "DROP TABLE MobItems; CREATE TABLE MobItems (x INT);");
    assert!(none.contains("no column named"), "{none}");
    let none = fails(&diff, "INSERT INTO Log VALUES (3, 'since');");
    assert!(
        none.contains("the table has other rows than when it was compared"),
        "{none}"
    );
    let none = fails(&full, "");
    assert!(none.contains("a table of that name is there already"));
    let some = "DROP TABLE Items; DROP TABLE MobItems; DROP TABLE Mobs; DROP TABLE Log;";
    assert!(fails(&full, some).contains("there already"));

    // And where nothing fails, such a tool keeps all of it.
    assert!(careless(&there, &diff).is_empty());
    assert!(s.differences(0, against).tables.is_empty());
    let copy = s.path("new.db");
    assert!(careless(&copy, &full).is_empty());
    assert_eq!(held(&copy), held(&s.path("old.db")));
}

#[test]
fn a_script_of_changes_says_where_it_belongs_and_looks() {
    let log = "CREATE TABLE Log (a INT); INSERT INTO Log VALUES (1), (2), (3);";
    let (s, _) = with(log);
    let there = s.path("there.db");
    made(&there, OLD);
    made(&there, log);
    made(
        &there,
        "DELETE FROM Log WHERE a = 1; UPDATE Mobs SET HP = 1;",
    );
    let against = Against::Connection {
        index: s.file(&there),
    };
    let diff = |form| text(&s.changes(0, against, form, "diff.sql").unwrap().path);
    for form in [Form::SqlServer, Form::Postgres, Form::Sqlite] {
        let script = diff(form);
        let warning =
            "-- ONLY FOR there, as it was when it was compared: run it on no other database.\n";
        assert!(script.contains(warning), "{script}");
    }
    let script = diff(Form::SqlServer);
    let guard =
        "IF DB_NAME() IN (N'master', N'tempdb', N'model', N'msdb')\nBEGIN\nROLLBACK TRANSACTION;\n";
    assert!(script.contains(guard));
    assert!(script.contains("DELETE FROM [dbo].[Log];\nIF @@ROWCOUNT <> 2 AND"));
    let script = diff(Form::Postgres);
    assert!(!script.contains("current_database()"));
    assert!(script.contains("IF studio_found <> 2 THEN"));
    // sqlcmd is in `master` when it is told no database.
    let full = |form| text(&s.full(0, form, "full.sql").unwrap().path);
    assert!(full(Form::SqlServer).contains(guard));
    assert!(!full(Form::Postgres).contains("current_database()"));
}

#[test]
fn a_value_too_large_for_a_statement_is_refused_by_name() {
    let (s, path) = with(
        "CREATE TABLE Big (id INT PRIMARY KEY, v BLOB);
         INSERT INTO Big VALUES (1, zeroblob(100)), (2, zeroblob(17825792));",
    );
    let e = s.full(0, Form::SqlServer, "out.sql").unwrap_err();
    let words = "Big, row 2, v: it has 17825792 bytes, and one value in a file may have 16 MB";
    assert!(e.message.contains(words), "{}", e.message);
    // Each of them fits, but not all in one statement.
    made(
        &path,
        "DROP TABLE Big; CREATE TABLE Big (id INT PRIMARY KEY, a BLOB, b BLOB, c BLOB, d BLOB);
         INSERT INTO Big VALUES (1, zeroblob(15000000), zeroblob(15000000), zeroblob(15000000), zeroblob(15000000));",
    );
    let e = s.full(0, Form::SqlServer, "out.sql").unwrap_err();
    let words = "Big, row 1 (id 1): its values together make a statement of more than 100 million";
    assert!(e.message.contains(words), "{}", e.message);
    assert!(!s.path("out.sql").exists() && s.leftovers().is_empty());
}

/// A Cancel ends a save and a comparison, also in the middle of one statement, leaves no file, and the connection is
/// free again.
#[test]
fn a_cancel_leaves_nothing_and_frees_the_connection() {
    let (s, _) = with(
        "CREATE TABLE Log (a INT, b TEXT);
         WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n WHERE i < 400000)
           INSERT INTO Log SELECT i, 'row ' || i FROM n;",
    );
    let there = s.path("there.db");
    std::fs::copy(s.path("old.db"), &there).unwrap();
    let against = Against::Connection {
        index: s.file(&there),
    };
    let until_it_ends = |work: &(dyn Fn() -> crate::error::CommandError + Sync)| {
        let e = std::thread::scope(|scope| {
            let runs = scope.spawn(work);
            while !runs.is_finished() {
                std::thread::sleep(Duration::from_millis(5));
                stop(&s.state, s.id, 0).unwrap();
            }
            runs.join().unwrap()
        });
        assert_eq!(e.code, "cancelled", "{}", e.message);
    };
    let (state, id, out) = (&s.state, s.id, s.path("out.sql"));
    let request = |target, against: Option<Against>| super::Request {
        what: against.map_or(super::Whole::Full, |_| super::Whole::Changes),
        against,
        target,
        each: false,
    };
    until_it_ends(&|| super::dump(state, id, 0, request(Form::Sqlite, None), &out).unwrap_err());
    let db = s.path("out.db");
    until_it_ends(&|| super::dump(state, id, 0, request(Form::Database, None), &db).unwrap_err());
    until_it_ends(&|| super::differences(state, id, 0, against).unwrap_err());
    assert!(!out.exists() && !db.exists() && s.leftovers().is_empty());
    // An old Cancel does not end what begins after it.
    assert!(s.differences(0, against).tables.is_empty());
    assert!(s.full(0, Form::Sqlite, "out.sql").is_ok());
}

/// Every file of a folder with its bytes.
fn folder(path: &Path) -> Vec<(String, Vec<u8>)> {
    let files = std::fs::read_dir(path).unwrap().map(Result::unwrap);
    let mut all: Vec<_> = files
        .map(|f| {
            let name = f.file_name().to_string_lossy().into_owned();
            (name, std::fs::read(f.path()).unwrap())
        })
        .collect();
    all.sort();
    all
}

/// Opening and saving change neither the file nor what lies beside it, whatever its journal and whoever has it open.
#[test]
fn a_file_that_is_only_read_stays_as_it_is() {
    let s = Studio::new();
    let place = |name: &str| {
        let dir = s.path(name);
        std::fs::create_dir(&dir).unwrap();
        let path = dir.join("old.db");
        made(&path, OLD);
        (dir, path)
    };
    let saved = |dir: &Path, path: &Path, name: &str| {
        let before = folder(dir);
        let at = s.file(path);
        s.full(at, Form::Database, name).unwrap();
        super::super::disconnect(&s.state, s.id).unwrap();
        let own = |files: Vec<(String, Vec<u8>)>| {
            let mut files = files;
            // The index of a WAL in use: SQLite's own notes on it, which every reader writes.
            files.retain(|(name, _)| !name.ends_with("-shm"));
            files
        };
        assert_eq!(own(folder(dir)), own(before), "{name}");
    };
    let (dir, path) = place("plain");
    saved(&dir, &path, "plain.db");

    let (dir, path) = place("closed");
    made(&path, "PRAGMA journal_mode = WAL; UPDATE Mobs SET HP = 5;");
    assert_eq!(folder(&dir).len(), 1);
    saved(&dir, &path, "closed.db");

    let (dir, path) = place("in use");
    let other = Db::open(&path).unwrap();
    let wal = "PRAGMA journal_mode = WAL; UPDATE Mobs SET HP = 77;";
    other.execute_batch(wal).unwrap();
    assert!(dir.join("old.db-wal").exists());
    saved(&dir, &path, "used.db");
    let hp: i64 = one(&s.path("used.db"), "SELECT HP FROM Mobs WHERE MobID = 1");
    assert_eq!(hp, 77);
    other.execute_batch("UPDATE Mobs SET HP = 78;").unwrap();
    drop(other);

    // A program that stopped in the middle of a write: half of it is in the file, the way back beside it.
    let (_, path) = place("stopped");
    let fill = "CREATE TABLE Fill (v TEXT); WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n WHERE i < \
                3000) INSERT INTO Fill SELECT printf('%0500d', i) FROM n;";
    made(&path, fill);
    let other = Db::open(&path).unwrap();
    other
        .execute_batch("PRAGMA cache_size = 5; BEGIN; UPDATE Fill SET v = replace(v, '0', '1');")
        .unwrap();
    let dir = s.path("left");
    std::fs::create_dir(&dir).unwrap();
    for end in ["old.db", "old.db-journal"] {
        std::fs::copy(path.with_file_name(end), dir.join(end)).unwrap();
    }
    drop(other);
    // Where the file takes no write it cannot be put right: it is refused, and stays as it is.
    let before = folder(&dir);
    let left = dir.join("old.db");
    let may = std::fs::metadata(&left).unwrap().permissions();
    let mut none = may.clone();
    none.set_readonly(true);
    std::fs::set_permissions(&left, none).unwrap();
    let open = || {
        super::super::engine(
            &super::tests::lite(&left),
            None,
            super::super::Security::Checked,
        )
    };
    let (_, why) = open().err().expect("a half written file was opened");
    assert!(why.contains("was left half written"), "{why}");
    assert_eq!(folder(&dir), before);
    std::fs::set_permissions(&left, may).unwrap();
    // A journal that names another file would have SQLite delete that one: refused before SQLite reads the name.
    let (journal, other) = (dir.join("old.db-journal"), s.path("other.txt"));
    std::fs::write(&other, "not a file of SQLite's\0").unwrap();
    let whole = std::fs::read(&journal).unwrap();
    std::fs::write(&journal, [whole.clone(), naming(&other)].concat()).unwrap();
    let before = folder(&dir);
    let (_, why) = open().err().expect("a journal that names a file was used");
    assert!(why.contains("was left half written"), "{why}");
    assert_eq!(folder(&dir), before);
    assert!(other.exists());
    std::fs::write(&journal, &whole).unwrap();
    // Else the unfinished write is taken back, and the file is as it was before it.
    let mut link = open().unwrap_or_else(|(_, why)| panic!("{why}"));
    let asked = "SELECT count(*), sum(v = printf('%0500d', rowid)) FROM Fill";
    let rows = link.query(asked, &[]).unwrap();
    assert_eq!(rows, [[Some("3000".to_owned()), Some("3000".to_owned())]]);
    assert!(link.execute("DELETE FROM Fill", &[]).is_err());
    assert!(!dir.join("old.db-journal").exists());
}

/// The end of a journal that names `other` (`readSuperJournal` in SQLite's pager.c).
fn naming(other: &Path) -> Vec<u8> {
    let name = other.to_str().unwrap().as_bytes();
    let sum: u32 = name.iter().map(|&b| u32::from(b)).sum();
    let mut end = (0x4000_0000u32 / 4096 + 1).to_be_bytes().to_vec();
    end.extend(name);
    end.extend((name.len() as u32).to_be_bytes());
    end.extend(sum.to_be_bytes());
    end.extend([0xd9, 0xd5, 0x05, 0xf9, 0x20, 0xa1, 0x63, 0xd7]);
    end
}

/// A program that keeps its journals (`journal_mode = PERSIST`) ends a write by zeroing the journal's header, or by
/// emptying it: nothing is left to undo. But the old end of a zeroed one is still read when a later write is undone, and
/// SQLite deletes the file it names: one that names a file is refused, as any other header is.
#[test]
fn a_journal_of_a_write_that_ended_refuses_nothing_unless_it_names_a_file() {
    let s = Studio::new();
    let other = s.path("other.txt");
    std::fs::write(&other, "not a file of SQLite's").unwrap();
    let path = s.path("kept.db");
    made(&path, OLD);
    made(
        &path,
        "PRAGMA journal_mode = PERSIST; UPDATE Mobs SET HP = 5;",
    );
    let journal = s.path("kept.db-journal");
    let kept = std::fs::read(&journal).unwrap();
    assert!(kept.len() > 28 && kept[..28] == [0; 28], "SQLite zeroes it");
    let mut named = kept.clone();
    named.extend(naming(&other));
    let begin = || {
        let connection = super::tests::lite(&path);
        let mut link = super::super::engine(&connection, None, super::super::Security::Checked)
            .map_err(|(_, why)| why)?;
        link.transaction(super::super::Txn::Begin)?;
        link.transaction(super::super::Txn::Rollback)
    };
    for journal_now in [kept, Vec::new()] {
        std::fs::write(&journal, journal_now).unwrap();
        super::files::refuse_file(&path, true).unwrap();
        begin().unwrap();
    }
    // One byte of the header is enough for a doubt, and so is a header cut short.
    let mut doubt = named.clone();
    doubt[27] = 1;
    for journal_now in [named, doubt, vec![0; 27]] {
        std::fs::write(&journal, &journal_now).unwrap();
        assert!(super::files::refuse_file(&path, true).is_err());
        if journal_now.len() > 28 {
            let why = begin().unwrap_err();
            assert!(why.contains("was left half written"), "{why}");
        }
        assert_eq!(std::fs::read(&journal).unwrap(), journal_now);
        assert!(other.exists());
    }
}

/// The file is in its place before the reading ends: what fails then, or a Cancel that comes then, takes nothing back.
#[test]
fn a_save_that_is_done_stays_done() {
    let (s, _) = with("");
    let (_, session) = super::super::opened(&s.state, s.id, 0).unwrap();
    let mut session = super::super::lock(&session);
    let stop_now = super::super::stoppable(&s.state, s.id, 0).unwrap();
    let done = super::read::at_one_moment(&mut session, &stop_now, |session| {
        // The transaction is gone, so its end fails.
        session.read("ROLLBACK", &[])?;
        stop(&s.state, s.id, 0).unwrap();
        Ok(7)
    });
    assert!(stop_now.asked());
    assert_eq!(done.unwrap(), 7);
}

/// A file an earlier build of this feature saved, whose facts lack a column, is refused and not read as the user's own.
#[test]
fn a_file_of_an_earlier_test_build_is_refused() {
    let (s, _) = with("");
    let saved = s.full(0, Form::Database, "saved.db").unwrap().path;
    made(&saved, "ALTER TABLE studio_original DROP COLUMN last;");
    let refused = super::super::engine(
        &super::tests::lite(&saved),
        None,
        super::super::Security::Checked,
    );
    let why = match refused {
        Ok(mut link) => link.tables().unwrap_err(),
        Err((_, why)) => why,
    };
    assert!(why.contains("save the database again"), "{why}");
}

/// Only the studio's own tables are left out; the user's with such a name is saved, or refused where it has no place.
#[test]
fn a_table_named_like_the_studios_own_is_not_lost() {
    let (s, _) = with(
        "CREATE TABLE studio_original (note TEXT); INSERT INTO studio_original VALUES ('mine');
         CREATE TABLE studio_original_Mobs (x INT);",
    );
    let known = info(&s.state, s.id, 0).unwrap();
    assert!(!known.has_original && known.engine == Engine::Sqlite);
    for name in ["studio_original", "studio_original_Mobs"] {
        assert!(known.tables.iter().any(|t| t == name), "{name}");
    }
    let script = text(&s.full(0, Form::Sqlite, "out.sql").unwrap().path);
    assert!(script.contains("'mine'"));
    let e = s.full(0, Form::Database, "out.db").unwrap_err();
    let words = "studio_original: names that start with studio_original are the studio's own";
    assert!(e.message.starts_with(words), "{}", e.message);

    let t = s.path("plain.db");
    made(&t, OLD);
    let at = s.file(&t);
    let saved = s.full(at, Form::Database, "saved.db").unwrap().path;
    made(&saved, "CREATE TABLE studio_original_mine (x INT);");
    let known = info(&s.state, s.id, s.file(&saved)).unwrap();
    assert!(known.has_original);
    assert_eq!(known.tables.len(), 5, "{:?}", known.tables);
    assert!(known.tables.iter().any(|t| t == "studio_original_mine"));
}

/// Four letters of which one is an emoji are five to SQL Server: the column gets wider, and only there.
#[test]
fn a_text_with_an_emoji_gets_the_room_sql_server_wants() {
    let (s, _) = with(
        "CREATE TABLE T (id INT PRIMARY KEY, fits VARCHAR(4), long VARCHAR(4), ko VARCHAR(4));
         INSERT INTO T VALUES (1, '🗡🗡', 'abc🗡', '가나다라');",
    );
    let done = s.full(0, Form::SqlServer, "out.sql").unwrap();
    let script = text(&done.path);
    for line in [
        "[fits] nvarchar(4),",
        "[long] nvarchar(max),",
        "[ko] nvarchar(4),",
    ] {
        assert!(script.contains(line), "{line}\n{script}");
    }
    assert!(told(&done.notes, "T.long gets a wider type"));
    let script = text(&s.full(0, Form::Postgres, "pg.sql").unwrap().path);
    assert!(script.contains("\"long\" varchar(4),"));
}

#[test]
fn a_name_with_a_letter_no_eye_sees_is_refused() {
    let (s, path) = with("");
    for c in [
        '\u{AD}', '\u{61C}', '\u{200B}', '\u{200D}', '\u{2060}', '\u{2064}', '\u{FEFF}',
    ] {
        made(&path, &format!("CREATE TABLE \"Mo{c}bs\" (x INT);"));
        let e = s.full(0, Form::Sqlite, "out.sql").unwrap_err();
        assert!(e.message.contains("cannot carry"), "{}", e.message);
        made(&path, &format!("DROP TABLE \"Mo{c}bs\";"));
    }
}
