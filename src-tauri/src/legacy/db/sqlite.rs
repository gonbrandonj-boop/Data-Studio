//! SQLite through rusqlite (bundled): a copy of the old server's database kept in one file on this PC. No host, port,
//! user or password: the connection names the file. The file is never created, and the session is read only
//! (`PRAGMA query_only`) before its first read; a save's transaction lifts that for itself only. The file itself is open
//! for reading only until the first save ([`connect`]), so reading it changes neither it nor a WAL another program left
//! beside it; a WAL's index (`-shm`), which holds nothing of its own, SQLite may make. Only a file a stopped program left
//! half written is put right first, as any program that opens it does. Its one schema is `main`.

use std::io::{Read, Seek, SeekFrom};
use std::path::Path;
use std::time::Duration;

use rusqlite::config::DbConfig;
use rusqlite::ffi::SQLITE_READONLY_ROLLBACK;
use rusqlite::limits::Limit;
use rusqlite::types::{Value as Sql, ValueRef};
use rusqlite::{Connection as Db, OpenFlags, params_from_iter};

use super::{Cell, Failed, Link, Stage, Stop, Txn, Value};
use crate::legacy::setup::{Connection, Engine};

/// How long a statement waits for another program holding the file.
const WAIT: Duration = Duration::from_secs(15);
/// The schema SQLite gives the file it opens.
pub(crate) const SCHEMA: &str = "main";

/// How many steps SQLite takes between two looks whether to stop.
pub(super) const STEPS: i32 = 10_000;

pub(super) struct Lite {
    db: Db,
    file: String,
    /// The file is open for writing too.
    writes: bool,
}

/// What is wrong with `connection`, a SQLite one, before anything is opened; `None` when nothing is.
pub(super) fn problem(connection: &Connection, password: Option<&str>) -> Option<String> {
    let file = connection.database.trim();
    if file.is_empty() {
        return Some("Choose the SQLite file: a copy of the old server's PS_GameDefs".into());
    }
    if password.is_some() {
        return Some("A SQLite file takes no password: leave it empty".into());
    }
    if !connection.host.is_empty() || connection.port != 0 || !connection.user.is_empty() {
        return Some("A SQLite connection names only its file: no host, port or user".into());
    }
    // Before anything touches the path: a share is read over the network, and SQLite's locks are not safe there.
    // Only a drive's path (`C:\…`, or its long form `\\?\C:\…`) is taken; any other path that starts with two
    // slashes, of either kind (a share, `\\?\UNC\…`, `\\?\GLOBALROOT\…`, `\\.\…`, `\/host`), is refused.
    let sep = |c: Option<char>| matches!(c, Some('\\' | '/'));
    let mut lead = file.chars();
    if !on_a_drive(file) && sep(lead.next()) && sep(lead.next()) {
        return Some(format!(
            "{file} is on another PC: copy the file to this PC and choose the copy"
        ));
    }
    let path = Path::new(file);
    if !path.is_absolute() {
        return Some(format!("{file} is not a full path: choose the file"));
    }
    if !path.is_file() {
        return Some(format!("{file} is not a file on this PC"));
    }
    None
}

pub(super) fn connect(connection: &Connection) -> Result<Box<dyn Link>, Failed> {
    let file = connection.database.trim();
    // A file in WAL mode without its WAL was closed whole. To read it SQLite makes an empty one, and takes it away again
    // only where it may write; nothing is written into the file.
    let writes = in_wal(file) && !Path::new(&format!("{file}-wal")).exists();
    let mut db = open(file, writes)?;
    let mut read = first_read(&db);
    if half_written(&read) {
        // Opened for writing, SQLite takes the unfinished write back with its first read. Whether it could, the next says.
        let _ = first_read(&open(file, true)?);
        db = open(file, writes)?;
        read = first_read(&db);
    }
    let half = half_written(&read);
    read.map_err(|e| {
        let why = match half {
            true => left_half(file),
            false => format!("{file} is not a SQLite database: {e}"),
        };
        (Stage::Database, why)
    })?;
    Ok(Box::new(Lite {
        db,
        file: file.to_owned(),
        writes,
    }))
}

/// Whether the header of `file` says WAL, where SQLite itself looks.
fn in_wal(file: &str) -> bool {
    let mut header = [0u8; 20];
    let read = std::fs::File::open(file).and_then(|mut f| f.read_exact(&mut header));
    read.is_ok() && header[19] == 2
}

/// `file` open, read only and wary whatever `writes` says: that is for a save's own transaction.
fn open(file: &str, writes: bool) -> Result<Db, Failed> {
    // Never created: a file that is not there is refused, not made. No URI: the path is only a path.
    if writes && names_another(Path::new(&format!("{file}-journal"))) {
        return Err((Stage::Database, left_half(file)));
    }
    let way = match writes {
        true => OpenFlags::SQLITE_OPEN_READ_WRITE,
        false => OpenFlags::SQLITE_OPEN_READ_ONLY,
    };
    let db = Db::open_with_flags(file, way | OpenFlags::SQLITE_OPEN_NO_MUTEX)
        .map_err(|e| (Stage::Connect, format!("{file} could not be opened: {e}")))?;
    db.busy_timeout(WAIT)
        .map_err(|e| (Stage::Connect, format!("{file} could not be opened: {e}")))?;
    // Read only and wary before the first read: the file's schema runs no function it names, and nothing may corrupt it.
    db.execute_batch("PRAGMA query_only = ON")
        .and_then(|()| db.set_db_config(DbConfig::SQLITE_DBCONFIG_TRUSTED_SCHEMA, false))
        .and_then(|_| db.set_db_config(DbConfig::SQLITE_DBCONFIG_DEFENSIVE, true))
        // No statement opens another file (`ATTACH`).
        .and_then(|_| db.set_limit(Limit::SQLITE_LIMIT_ATTACHED, 0))
        .map_err(|e| {
            (
                Stage::Connect,
                format!("{file} could not be made read only: {e}"),
            )
        })?;
    Ok(db)
}

/// Why a file with an unfinished write is not opened, whichever check found that the studio cannot undo it.
fn left_half(file: &str) -> String {
    format!(
        "{file} was left half written by a program that stopped: {file}-journal is beside it. Open it once with that \
         program, which puts it right, then connect again"
    )
}

/// Whether `journal` does nothing to any file: its write has ended, as the file is empty or its header is zeroed
/// (`zeroJournalHdr` in SQLite's pager.c), and it does not [name another](names_another). `false` for any other, and for
/// one that does not read.
pub(super) fn harmless(journal: &Path) -> bool {
    const HEADER: u64 = 28;
    let mut header = Vec::new();
    let read = std::fs::File::open(journal).and_then(|f| f.take(HEADER).read_to_end(&mut header));
    read.is_ok_and(|n| n == 0 || n as u64 == HEADER)
        && header.iter().all(|&b| b == 0)
        && !names_another(journal)
}

/// Whether `journal` ends with the name of another file (a super-journal). Undoing a write, SQLite opens and may delete
/// whatever file that is, and whoever made the journal chose it. The end is: the name's length, its sum, the magic
/// (`readSuperJournal` in SQLite's pager.c). A zeroed header does not help: SQLite writes the next journal over the old
/// one, whose end stays and is read when that next write is undone.
fn names_another(journal: &Path) -> bool {
    const MAGIC: [u8; 8] = [0xd9, 0xd5, 0x05, 0xf9, 0x20, 0xa1, 0x63, 0xd7];
    let mut end = [0u8; 16];
    let read = std::fs::File::open(journal).and_then(|mut f| {
        f.seek(SeekFrom::End(-16))?;
        f.read_exact(&mut end)
    });
    read.is_ok() && end[8..] == MAGIC && end[..4] != [0; 4]
}

/// Opening reads nothing: the first read says whether the file is a SQLite database at all.
fn first_read(db: &Db) -> rusqlite::Result<()> {
    db.query_row("SELECT count(*) FROM sqlite_master", (), |_| Ok(()))
}

/// Whether `read` failed for a write that a stopped program left unfinished, which takes a file open for writing to undo.
fn half_written(read: &rusqlite::Result<()>) -> bool {
    let code = (read.as_ref().err())
        .and_then(|e| e.sqlite_error())
        .map(|e| e.extended_code);
    code.is_some_and(|c| c.get() == SQLITE_READONLY_ROLLBACK)
}

/// A value read as text, whatever SQLite holds: bytes as hex, as `hex()` writes them.
fn text(value: ValueRef<'_>) -> Option<String> {
    match value {
        ValueRef::Null => None,
        ValueRef::Integer(n) => Some(n.to_string()),
        ValueRef::Real(r) => Some(r.to_string()),
        ValueRef::Text(t) => Some(String::from_utf8_lossy(t).into_owned()),
        ValueRef::Blob(b) => Some(b.iter().map(|byte| format!("{byte:02X}")).collect()),
    }
}

/// [`text`] for a file's whole copy: what it would change is the reason why not.
fn cell(value: ValueRef<'_>, most: usize) -> Cell {
    if let ValueRef::Text(b) | ValueRef::Blob(b) = value
        && b.len() > most
    {
        return Err(super::dump::too_big(b.len()));
    }
    if matches!(value, ValueRef::Text(t) if std::str::from_utf8(t).is_err()) {
        return Err("its letters are not UTF-8, so they cannot be read for certain".to_owned());
    }
    Ok(text(value))
}

fn sql(params: &[Value]) -> impl Iterator<Item = Sql> + '_ {
    params.iter().map(|value| match value {
        Value::Int(n) => Sql::Integer(*n),
        Value::Text(t) => Sql::Text(t.clone()),
        Value::Null => Sql::Null,
    })
}

impl Link for Lite {
    /// Less the copies a saved database file keeps of its rows as first saved ([`super::dump`]): nothing lists, edits
    /// or exports them.
    fn tables(&mut self) -> Result<Vec<(String, String)>, String> {
        let unread = |e| format!("the database's tables could not be listed: {e}");
        let own = super::dump::own_tables(self).map_err(unread)?;
        let listed = self
            .query(
                "SELECT name FROM main.sqlite_master WHERE type IN ('table', 'view') AND name NOT LIKE 'sqlite\\_%' \
                 ESCAPE '\\'",
                &[],
            )
            .map_err(unread)?;
        Ok(listed
            .into_iter()
            .filter_map(|row| row.into_iter().next().flatten())
            .filter(|name| !own.contains(name))
            .map(|name| (SCHEMA.to_owned(), name))
            .collect())
    }

    fn query(
        &mut self,
        statement: &str,
        params: &[Value],
    ) -> Result<Vec<Vec<Option<String>>>, String> {
        let mut prepared = self.db.prepare(statement).map_err(|e| e.to_string())?;
        let width = prepared.column_count();
        let mut rows = prepared
            .query(params_from_iter(sql(params)))
            .map_err(|e| e.to_string())?;
        let mut out = Vec::new();
        while let Some(row) = rows.next().map_err(|e| e.to_string())? {
            let values = (0..width)
                .map(|i| row.get_ref(i).map(text))
                .collect::<Result<Vec<_>, _>>()
                .map_err(|e| e.to_string())?;
            out.push(values);
        }
        Ok(out)
    }

    fn rows(
        &mut self,
        statement: &str,
        most: usize,
        each: &mut dyn FnMut(Vec<Cell>) -> bool,
    ) -> Result<(), String> {
        let mut prepared = self.db.prepare(statement).map_err(|e| e.to_string())?;
        let width = prepared.column_count();
        let mut rows = prepared.query(()).map_err(|e| e.to_string())?;
        while let Some(row) = rows.next().map_err(|e| e.to_string())? {
            let cells = (0..width)
                .map(|i| row.get_ref(i).map(|v| cell(v, most)))
                .collect::<Result<Vec<_>, _>>()
                .map_err(|e| e.to_string())?;
            if !each(cells) {
                break;
            }
        }
        Ok(())
    }

    fn stop_by(&mut self, stop: Option<Stop>) {
        let asked = stop.map(|stop| move || stop.asked());
        if let Err(e) = self.db.progress_handler(STEPS, asked) {
            tracing::warn!("a SQLite file is read without a way to stop in a statement: {e}");
        }
    }

    fn execute(&mut self, statement: &str, params: &[Value]) -> Result<u64, String> {
        let changed = self
            .db
            .execute(statement, params_from_iter(sql(params)))
            .map_err(|e| e.to_string())?;
        Ok(u64::try_from(changed).unwrap_or(u64::MAX))
    }

    /// The session is read only (`query_only`): a save's transaction lifts that for itself, and its end sets it again,
    /// whether the end worked or not.
    fn transaction(&mut self, step: Txn) -> Result<(), String> {
        if step == Txn::Begin && !self.writes {
            self.db = open(&self.file, true).map_err(|(_, why)| why)?;
            self.writes = true;
        }
        let db = &self.db;
        let ended = match step {
            Txn::Begin => {
                let begun = db.execute_batch("PRAGMA query_only = OFF; BEGIN IMMEDIATE");
                if begun.is_ok() {
                    return Ok(());
                }
                begun
            }
            Txn::Read => return db.execute_batch("BEGIN").map_err(|e| e.to_string()),
            Txn::Commit => db.execute_batch("COMMIT"),
            Txn::Rollback => db.execute_batch("ROLLBACK"),
        };
        let again = db.execute_batch("PRAGMA query_only = ON");
        ended.and(again).map_err(|e| e.to_string())
    }
}

/// `text` with each `?N` (PostgreSQL: `$N`) outside quotes and names replaced by the literal of `params[N - 1]`: a script
/// of `engine` has no parameters of its own. A mark with no value stays as it is.
pub(crate) fn inline(engine: Engine, text: &str, params: &[Value]) -> String {
    let mark = if engine == Engine::Postgres { '$' } else { '?' };
    let mut out = String::with_capacity(text.len());
    let mut quote: Option<char> = None;
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        match (quote, c) {
            (Some(q), _) if c == q => quote = None,
            (None, '\'' | '"' | '`' | '[') => quote = Some(if c == '[' { ']' } else { c }),
            (None, c) if c == mark => {
                let mut digits = String::new();
                while let Some(d) = chars.next_if(char::is_ascii_digit) {
                    digits.push(d);
                }
                let value = digits
                    .parse::<usize>()
                    .ok()
                    .and_then(|n| params.get(n.checked_sub(1)?));
                match value {
                    // `-5::text` is the minus of a text.
                    Some(Value::Int(n)) if *n < 0 => out.push_str(&format!("({n})")),
                    Some(v) => out.push_str(&super::script::literal(engine, v)),
                    None => {
                        out.push(mark);
                        out.push_str(&digits);
                    }
                }
                continue;
            }
            _ => {}
        }
        out.push(c);
    }
    out
}

/// `C:\…` or `C:/…`, or the long form `\\?\C:\…`: a path on one of this PC's drives.
fn on_a_drive(file: &str) -> bool {
    let b = file.strip_prefix(r"\\?\").unwrap_or(file).as_bytes();
    b.len() >= 3 && b[0].is_ascii_alphabetic() && b[1] == b':' && matches!(b[2], b'\\' | b'/')
}
