//! The server's script of a monsterEx.SData, for SQL Server: `monster.sql` byte for byte as shStudio writes it,
//! the same as one transaction, or only what differs from an earlier file. The studio writes the file and runs nothing.
//!
//! A long script is in batches ([`BATCH`]), as one of 50,000 statements is more than an old server compiles at once. `GO`
//! ends a batch, not the transaction: `SET XACT_ABORT ON` takes everything back at the first error, but for a batch that
//! does not compile (a column the table lacks), which runs nothing and takes nothing back. So each batch marks at its end
//! that it ran ([`RAN`]), and after each one a test takes everything back without that mark and leaves out the rest.

use std::collections::HashMap;
use std::fmt::Write as _;

use super::{COLUMNS, ExRecord, MonsterExFile, PLACES, checks, place_name};
use crate::error::{FormatError, Result};
use crate::sdata::ep8_monsters::Ep8Monsters;
use crate::tables::text::CodePage;

/// The script's statements between two `GO`.
const BATCH: usize = 1000;
/// Nothing more runs once the transaction is gone.
const GUARD: &str = "IF @@TRANCOUNT = 0 SET NOEXEC ON\r\nGO\r\n";
/// Holds the number of the last batch that ran to its end: a server older than 2005 has no `CONTEXT_INFO()`.
const RAN: &str = "SET IMPLICIT_TRANSACTIONS OFF\r\nIF OBJECT_ID('tempdb..#StudioRan') IS NOT NULL DROP TABLE #StudioRan\r\nSELECT 0 AS [batch] INTO #StudioRan\r\nGO\r\n";
/// The server's database, as shStudio's script names it.
const DATABASE: &str = "PS_GameDefs";
/// Lists the monsters a script of changes left as they are, as no variable outlives a `GO`.
const LEFT: &str = "IF OBJECT_ID('tempdb..#StudioLeft') IS NOT NULL DROP TABLE #StudioLeft\r\nCREATE TABLE #StudioLeft ([id] int)\r\nGO\r\n";
/// The values too large for the server a refusal names.
const NAMED: usize = 5;

/// Empties both tables.
const EMPTY: &str = "TRUNCATE TABLE [Mobs]\r\nTRUNCATE TABLE [MobItems]";

/// Values that came from the database below 0, by monster and column: the file has them as the same bytes without a sign.
pub type Negatives = HashMap<(u32, String), i64>;

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Form {
    /// What differs from the earlier file, as one transaction.
    Changes,
    /// Both tables emptied and filled again, as one transaction.
    Everything,
    /// The same as shStudio writes it: no transaction, so a failure leaves the tables half filled, and no
    /// look at the database it is in.
    ShStudio,
}

/// What a script of changes does, or how many rows one of everything writes.
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Counts {
    pub added: usize,
    pub changed: usize,
    /// The monsters taken out of both tables, number and name.
    pub removed: Vec<(u32, String)>,
    /// The drop places changed, of monsters that are not new.
    pub places: usize,
}

impl Counts {
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }
}

/// `text` as a quoted literal: its quote marks doubled. The bytes stay as the file has them, in its code page.
fn quoted(text: &[u8]) -> Vec<u8> {
    let mut out = vec![b'\''];
    for &b in text {
        out.push(b);
        if b == b'\'' {
            out.push(b);
        }
    }
    out.push(b'\'');
    out
}

/// The name as the script has it, without its NUL.
fn name(m: &ExRecord) -> &[u8] {
    super::cut(&m.name)
}

/// The value of `column` as the server gets it: the one below 0 of `held` while the monster still has its bytes.
pub fn sent(m: &ExRecord, column: &str, held: &Negatives) -> i64 {
    let value = m.value(column).unwrap_or_default();
    if held.is_empty() {
        return value;
    }
    let below = held.get(&(m.id, column.to_owned())).copied();
    let mut same = m.clone();
    (below.filter(|v| same.set(column, *v) && same.body == m.body)).unwrap_or(value)
}

/// [`sent`] as the script in `form` has it: shStudio writes the two-byte values [`COLUMNS`] marks with a sign.
pub fn written(form: Form, m: &ExRecord, column: &str, held: &Negatives) -> i64 {
    let value = sent(m, column, held);
    let turns = |c: &(&str, usize, usize, bool)| c.0 == column && c.2 == 2 && c.3;
    match form == Form::ShStudio && COLUMNS.iter().any(turns) {
        true => i64::from(value as i16),
        false => value,
    }
}

/// The values of `file` that shStudio's own form has below 0 and the file has not.
pub fn turned(file: &MonsterExFile) -> Vec<String> {
    let none = Negatives::new();
    let of = |m: &ExRecord| {
        let turns = COLUMNS.iter().filter_map(|(column, ..)| {
            let (value, sql) = (
                sent(m, column, &none),
                written(Form::ShStudio, m, column, &none),
            );
            let who = format!("{} {}", m.id, String::from_utf8_lossy(name(m)));
            (value != sql).then(|| {
                format!(
                    "monster {}, {column}: {value} becomes {sql}",
                    who.trim_end()
                )
            })
        });
        turns.collect::<Vec<_>>()
    };
    file.monsters.iter().flat_map(of).collect()
}

/// The values of `m` no column of the server has room for, as a refusal names them, but those of `held`.
fn over<'a>(m: &'a ExRecord, held: &'a Negatives) -> impl Iterator<Item = (String, String)> + 'a {
    (checks::too_large(m).into_iter())
        .filter(|(column, value, _)| column == "mobid" || sent(m, column, held) == *value)
        .map(|(column, value, most)| {
            let name = String::from_utf8_lossy(name(m)).into_owned();
            let who = format!("{} {name}", m.id);
            let line = format!(
                "monster {}, {column}: {value} (up to {most})",
                who.trim_end()
            );
            (column, line)
        })
}

/// Every value of `file` the server's columns have no room for, with its monster and column: the server refuses a script
/// that has it.
pub fn too_large(file: &MonsterExFile, held: &Negatives) -> Vec<String> {
    let all = file.monsters.iter().flat_map(|m| over(m, held));
    all.map(|(_, line)| line).collect()
}

/// The first of `lines`, and how many more there are.
pub fn first_of(lines: &[String]) -> String {
    let shown = lines[..lines.len().min(NAMED)].join("; ");
    match lines.len().saturating_sub(NAMED) {
        0 => shown,
        more => format!("{shown}; and {more} more"),
    }
}

/// `INSERT INTO [Mobs]`, as shStudio writes it.
fn insert(form: Form, m: &ExRecord, held: &Negatives) -> Vec<u8> {
    let mut out = format!("INSERT INTO [Mobs] values ({},", m.id).into_bytes();
    out.extend(quoted(name(m)));
    for (column, ..) in COLUMNS {
        let value = written(form, m, column, held);
        out.extend_from_slice(format!(",{value}").as_bytes());
    }
    out.push(b')');
    out
}

/// The grade and the rate of drop place `at` (from 0), as the server gets them.
fn place(m: &ExRecord, at: usize, held: &Negatives) -> (i64, i64) {
    let sent = |what| sent(m, &place_name(what, at), held);
    (sent("grade"), sent("rate"))
}

/// `INSERT INTO [MobItems]` of drop place `at` (from 0), as shStudio writes it.
fn insert_place(m: &ExRecord, at: usize, held: &Negatives) -> Vec<u8> {
    let (grade, rate) = place(m, at, held);
    format!(
        "INSERT INTO [MobItems] values ({}, {}, {grade}, {rate})",
        m.id,
        at + 1
    )
    .into_bytes()
}

/// Refuses a name that would break the script: a line `GO` in it ends the batch within the text.
fn names_fit(file: &MonsterExFile) -> Result<()> {
    match file
        .monsters
        .iter()
        .find(|m| name(m).iter().any(|b| *b < b' '))
    {
        Some(m) => Err(FormatError::invalid(format!(
            "monster {}: its name has a line break or another control character, which would break the script",
            m.id
        ))),
        None => Ok(()),
    }
}

/// The records of `file` by number; refused when a number is there twice, as a row is then not found by it.
fn by_id<'a>(file: &'a MonsterExFile, what: &str) -> Result<HashMap<u32, &'a ExRecord>> {
    let mut out = HashMap::new();
    for m in &file.monsters {
        if out.insert(m.id, m).is_some() {
            return Err(FormatError::invalid(format!(
                "monster {} is twice in {what}: a script of changes finds each monster by its number",
                m.id
            )));
        }
    }
    Ok(out)
}

/// Says that monster `id` was left as it is, and keeps it for the last line.
fn left(id: u32, why: &str) -> String {
    format!("BEGIN\r\nPRINT 'Monster {id} {why}'\r\nINSERT INTO #StudioLeft VALUES ({id})\r\nEND")
}

/// The statements that make the server's tables, as `was` filled them, hold `now`, and what they do. Refused when one
/// has a value the server's column cannot hold, which would take the whole script back.
fn changes(
    was: &MonsterExFile,
    now: &MonsterExFile,
    held: &Negatives,
) -> Result<(Vec<Vec<u8>>, Counts)> {
    let (old, new) = (by_id(was, "the earlier file")?, by_id(now, "this table")?);
    let too_large: Vec<String> = (now.monsters.iter())
        .flat_map(|m| {
            let was = old.get(&m.id);
            over(m, held)
                .filter(move |(column, _)| was.is_none_or(|w| w.value(column) != m.value(column)))
        })
        .map(|(_, line)| line)
        .collect();
    if !too_large.is_empty() {
        return Err(FormatError::invalid(format!(
            "The server's columns have no room for {}. The database would take the whole script back, so it is not made: put a smaller value there",
            first_of(&too_large)
        )));
    }
    let mut out = Vec::new();
    let mut counts = Counts::default();
    for m in was.monsters.iter().filter(|m| !new.contains_key(&m.id)) {
        out.push(format!("DELETE FROM [MobItems] WHERE [MobID] = {}", m.id).into_bytes());
        out.push(format!("DELETE FROM [Mobs] WHERE [MobID] = {}", m.id).into_bytes());
        counts
            .removed
            .push((m.id, String::from_utf8_lossy(name(m)).into_owned()));
    }
    for m in &now.monsters {
        let id = m.id;
        let Some(was) = old.get(&id) else {
            let mut add =
                format!("IF NOT EXISTS (SELECT 1 FROM [Mobs] WHERE [MobID] = {id})\r\nBEGIN\r\n")
                    .into_bytes();
            for line in std::iter::once(insert(Form::Changes, m, held))
                .chain((0..PLACES).map(|p| insert_place(m, p, held)))
            {
                add.extend(line);
                add.extend_from_slice(b"\r\n");
            }
            add.extend_from_slice(
                format!(
                    "END\r\nELSE\r\n{}",
                    left(id, "is in the database already: it was not added")
                )
                .as_bytes(),
            );
            out.push(add);
            counts.added += 1;
            continue;
        };
        let mut sets: Vec<Vec<u8>> = Vec::new();
        if name(was) != name(m) {
            sets.push([b"[MobName] = ".as_slice(), &quoted(name(m))].concat());
        }
        for (column, ..) in COLUMNS {
            if was.value(column) != m.value(column) {
                sets.push(format!("[{column}] = {}", sent(m, column, held)).into_bytes());
            }
        }
        if !sets.is_empty() {
            let mut line = b"UPDATE [Mobs] SET ".to_vec();
            line.extend(sets.join(&b", "[..]));
            line.extend_from_slice(
                format!(
                    " WHERE [MobID] = {id}\r\nIF @@ROWCOUNT = 0\r\n{}",
                    left(id, "is not in the database: it was not changed")
                )
                .as_bytes(),
            );
            out.push(line);
            counts.changed += 1;
        }
        for (p, (a, b)) in was.drops().into_iter().zip(m.drops()).enumerate() {
            if a == b {
                continue;
            }
            let (grade, rate) = place(m, p, held);
            let place = p + 1;
            let missing = format!("is not in the database: its drop place {place} was not changed");
            // A server may have no row for an empty place.
            out.push(
                format!(
                    "IF NOT EXISTS (SELECT 1 FROM [Mobs] WHERE [MobID] = {id})\r\n{}\r\nELSE\r\nBEGIN\r\n\
                     UPDATE [MobItems] SET [Grade] = {grade}, [DropRate] = {rate} WHERE [MobID] = {id} AND [ItemOrder] = {place}\r\n\
                     IF @@ROWCOUNT = 0 INSERT INTO [MobItems] ([MobID], [ItemOrder], [Grade], [DropRate]) VALUES ({id}, {place}, {grade}, {rate})\r\nEND",
                    left(id, &missing)
                )
                .into_bytes(),
            );
            counts.places += 1;
        }
    }
    Ok((out, counts))
}

/// Every row of both tables, as shStudio orders them.
fn rows<'a>(
    form: Form,
    file: &'a MonsterExFile,
    held: &'a Negatives,
) -> impl Iterator<Item = Vec<u8>> + 'a {
    let places = file
        .monsters
        .iter()
        .flat_map(move |m| (0..PLACES).map(move |p| insert_place(m, p, held)));
    (file.monsters.iter())
        .map(move |m| insert(form, m, held))
        .chain(places)
}

fn comment(out: &mut String, line: &str) {
    let _ = write!(
        out,
        "-- {}\r\n",
        line.replace(|c: char| c.is_control() || !c.is_ascii(), "?")
    );
}

/// `s`, or nothing for one.
fn s(n: usize) -> &'static str {
    if n == 1 { "" } else { "s" }
}

fn empties(counts: &Counts) -> String {
    format!(
        "It EMPTIES Mobs and MobItems and fills them again: {} rows and {} rows.",
        counts.added, counts.places
    )
}

/// The script of `now` in `form`. `was`: the earlier file [`Form::Changes`] compares with, which the server's tables are
/// taken to hold. `held`: the values that go back below 0; shStudio's own form has none. `maker`: who writes it, for its
/// first line.
pub fn write(
    form: Form,
    was: &MonsterExFile,
    now: &MonsterExFile,
    held: &Negatives,
    maker: &str,
) -> Result<(Vec<u8>, Counts)> {
    names_fit(now)?;
    let everything = |statements: Vec<Vec<u8>>| {
        let counts = Counts {
            added: now.monsters.len(),
            places: now.monsters.len() * PLACES,
            ..Counts::default()
        };
        (statements, counts)
    };
    if form == Form::ShStudio {
        let mut out = format!("USE [{DATABASE}]\r\nGO\r\n{EMPTY}\r\nGO\r\n").into_bytes();
        for (i, row) in rows(form, now, &Negatives::new()).enumerate() {
            // An empty line between the two tables.
            if i == now.monsters.len() {
                out.extend_from_slice(b"\r\n");
            }
            out.extend(row);
            out.extend_from_slice(b"\r\n");
        }
        return Ok((out, everything(Vec::new()).1));
    }
    let (statements, counts) = match form {
        Form::Changes => changes(was, now, held)?,
        _ => everything(
            std::iter::once(EMPTY.as_bytes().to_vec())
                .chain(rows(form, now, held))
                .collect(),
        ),
    };
    let mut head = String::new();
    comment(
        &mut head,
        &format!("The server's monsters and their drops, by {maker}."),
    );
    match form {
        Form::Changes => {
            let (a, c, r, p) = (
                counts.added,
                counts.changed,
                counts.removed.len(),
                counts.places,
            );
            comment(&mut head, "Only what changed in monsterEx.SData.");
            comment(
                &mut head,
                &format!(
                    "{a} monster{} added (9 drop places each), {c} changed, {r} removed with their drops; {p} drop place{} changed.",
                    s(a),
                    s(p)
                ),
            );
            for (id, name) in &counts.removed {
                comment(&mut head, &format!("Removed: {id} {name}"));
            }
        }
        _ => comment(&mut head, &empties(&counts)),
    }
    let out = transaction(head, form, &statements);
    Ok((out, counts))
}

/// `statements` in batches as one transaction, after the comments `head`.
fn transaction(mut head: String, form: Form, statements: &[Vec<u8>]) -> Vec<u8> {
    let ran = |batch: usize| format!("UPDATE #StudioRan SET [batch] = {batch}\r\n");
    let not_run =
        |batch: usize| format!("NOT EXISTS (SELECT 1 FROM #StudioRan WHERE [batch] = {batch})");
    let done = statements.len().div_ceil(BATCH) + 1;
    comment(
        &mut head,
        "One transaction: an error leaves both tables as they were.",
    );
    // A `USE` that fails leaves the window in the database it was in, whose tables are not to be touched.
    let _ = write!(
        head,
        "{RAN}USE [{DATABASE}]\r\nGO\r\n\
         IF DB_ID() <> ISNULL(DB_ID(N'{DATABASE}'), -1) SET NOEXEC ON\r\nGO\r\n"
    );
    if form == Form::Changes {
        head.push_str(LEFT);
    }
    // ANSI_WARNINGS off, a number too large for its column would go in as NULL or cut.
    head.push_str("SET ANSI_WARNINGS ON\r\nSET XACT_ABORT ON\r\nBEGIN TRANSACTION\r\nGO\r\n");
    let mut out = head.into_bytes();
    out.extend_from_slice(GUARD.as_bytes());
    for (n, batch) in (1..).zip(statements.chunks(BATCH)) {
        for statement in batch {
            out.extend_from_slice(statement);
            out.extend_from_slice(b"\r\n");
        }
        // The guard is a batch of its own: it runs also when the test could not.
        let end = format!(
            "{}GO\r\nIF @@TRANCOUNT > 0 AND {} ROLLBACK TRANSACTION\r\nGO\r\n{GUARD}",
            ran(n),
            not_run(n)
        );
        out.extend_from_slice(end.as_bytes());
    }
    const DONE: &str = "PRINT 'Done: every change was made.'\r\n";
    let commit = format!("COMMIT TRANSACTION\r\n{}", ran(done));
    out.extend_from_slice(commit.as_bytes());
    if form == Form::Changes {
        out.extend_from_slice(b"DECLARE @left int\r\nSELECT @left = COUNT(DISTINCT [id]) FROM #StudioLeft\r\nIF @left = 0 ");
        out.extend_from_slice(DONE.as_bytes());
        out.extend_from_slice(b"ELSE PRINT 'Done, but not every change was made. Monsters with a change left out: ' + CAST(@left AS varchar(10)) + '. The lines above name them.'\r\nDROP TABLE #StudioLeft\r\n");
    } else {
        out.extend_from_slice(DONE.as_bytes());
    }
    let end = format!(
        "GO\r\nSET NOEXEC OFF\r\nGO\r\n\
         IF {} RAISERROR('NOTHING WAS CHANGED: a part of this script did not run, for the reason above. Mobs and MobItems are as they were.', 16, 1)\r\nDROP TABLE #StudioRan\r\nGO\r\n",
        not_run(done)
    );
    out.extend_from_slice(end.as_bytes());
    out
}

/// The most the old server's column `column` usually holds: a number of the width it has in a monsterEx.SData, where that
/// has a sign, as [`checks`] takes it.
fn usual(column: &str) -> i64 {
    let width = COLUMNS.iter().find(|c| c.0 == column).map(|c| c.2);
    match width {
        Some(1) => i64::from(u8::MAX),
        Some(2) if column != "questitemid" => i64::from(i16::MAX),
        _ => i64::from(i32::MAX),
    }
}

/// [`Form::Everything`] of Episode 8's own monsters `file`, their names read in `page`, and what is to be said of it. Its
/// columns are named and its names are Unicode, as nothing is known of the tables but their columns' names; so are the
/// bytes: UTF-16 with its mark, which every tool of SQL Server reads. `maker`: as [`write`]'s.
pub fn write_ep8(
    file: &Ep8Monsters,
    page: CodePage,
    maker: &str,
) -> Result<(Vec<u8>, Counts, Vec<String>)> {
    let names = file.names(page);
    let columns = COLUMNS.map(|(column, ..)| (column, file.at(column)));
    let drops: Vec<_> = (1..=PLACES.max(file.places()))
        .map(|n| {
            let at = |what: &str| file.at(&place_name(what, n - 1));
            (n, at("grade"), at("rate"))
        })
        .collect();
    let named: Vec<String> = columns.iter().map(|(c, _)| format!("[{c}]")).collect();
    let insert = format!(
        "INSERT INTO [Mobs] ([MobID], [MobName], {}) VALUES (",
        named.join(", ")
    );
    let mut counts = Counts::default();
    let (mut mobs, mut places) = (Vec::new(), Vec::new());
    let (mut large, mut long, mut letters, mut nameless, mut more) = (Vec::new(), 0, 0, 0, 0);
    let (mut unread, mut low, mut high) = (0, 0, 0);
    for id in file.ids() {
        let Some(row) = file.row(id) else { continue };
        let cell = |at: Option<usize>| at.map_or(0, |at| row[at]);
        let name = names.get(&id).map_or("", String::as_str);
        if name.chars().any(char::is_control) {
            return Err(FormatError::invalid(format!(
                "monster {id}: its name has a line break or another control character, which would break the script"
            )));
        }
        nameless += usize::from(name.is_empty());
        letters += usize::from(!name.is_ascii());
        unread += usize::from(name.contains(char::REPLACEMENT_CHARACTER));
        // A column of SQL Server counts a letter outside the first plane as two.
        long += usize::from(name.encode_utf16().count() > checks::NAME);
        let mut fits = |column: &str, value: i64, least: i64, most: i64| {
            if !(least..=most).contains(&value) {
                let who = format!("{id} {name}");
                large.push(format!(
                    "monster {}, {column}: {value} (usually up to {most})",
                    who.trim_end()
                ));
            }
        };
        fits("mobid", id, 0, i64::from(i16::MAX));
        let mut line = format!("{insert}{id}, N'{}'", name.replace('\'', "''"));
        for (column, at) in columns {
            let (value, most) = (cell(at), usual(column));
            // A `tinyint` has no number below 0.
            fits(column, value, if most == 255 { 0 } else { -most - 1 }, most);
            let _ = write!(line, ", {value}");
        }
        line.push(')');
        mobs.push(line.into_bytes());
        counts.added += 1;
        for &(n, grade, rate) in &drops {
            let (grade, rate) = (cell(grade), cell(rate));
            // The server's nine places have a row each, also when empty, as shStudio writes them.
            if n > PLACES && grade == 0 && rate == 0 {
                continue;
            }
            more += usize::from(n > PLACES);
            match n {
                1..=6 => low = rate.max(low),
                7..=9 => high = rate.max(high),
                _ => {}
            }
            fits(&place_name("grade", n - 1), grade, 0, i64::from(i16::MAX));
            fits(&place_name("rate", n - 1), rate, 0, i64::from(i32::MAX));
            places.push(format!("INSERT INTO [MobItems] ([MobID], [ItemOrder], [Grade], [DropRate]) VALUES ({id}, {n}, {grade}, {rate})").into_bytes());
            counts.places += 1;
        }
    }
    let mut notes = vec![format!(
        "The drop rates are written as the file has them: the largest is {low} in places 1 to 6 and {high} in places 7 to 9. Your server may count them on another scale: compare them with the rates it has now before you run the script"
    )];
    if !large.is_empty() {
        notes.push(format!(
            "{} number{} larger than an old server's column usually holds: {}. A database with such a column refuses the script and changes nothing: give the column a larger type there first",
            large.len(),
            if large.len() == 1 { " is" } else { "s are" },
            first_of(&large)
        ));
    }
    if more > 0 {
        notes.push(format!(
            "{more} drop{} in places 10 to {}: a server's MobItems may know only nine places. Ask whoever made your server before you run it",
            if more == 1 { " is" } else { "s are" },
            file.places()
        ));
    }
    let lost: Vec<&str> = (file.others())
        .filter(|c| {
            let at = file.at(c);
            file.ids()
                .filter_map(|id| file.row(id))
                .any(|row| at.is_some_and(|at| row[at] != 0))
        })
        .collect();
    if !lost.is_empty() {
        notes.push(format!(
            "Mobs has no column of these names, so they are not in the script: {}",
            lost.join(", ")
        ));
    }
    let lacks: Vec<&str> = (columns.iter())
        .filter(|(_, at)| at.is_none())
        .map(|(c, _)| *c)
        .collect();
    if !lacks.is_empty() {
        notes.push(format!(
            "The file has no column for {}: 0 is written",
            lacks.join(", ")
        ));
    }
    if nameless > 0 {
        notes.push(format!(
            "{nameless} monster{} no name in the text file",
            if nameless == 1 { " has" } else { "s have" }
        ));
    }
    if long > 0 {
        notes.push(format!(
            "{long} name{} longer than {} letters, what MobName usually holds: the database then refuses the script",
            if long == 1 { " is" } else { "s are" },
            checks::NAME
        ));
    }
    if unread > 0 {
        notes.push(format!(
            "{unread} name{} letters that cannot be read in the code page of this table, and would be written as \u{FFFD}: set the right code page first",
            if unread == 1 { " has" } else { "s have" }
        ));
    }
    if letters > 0 {
        notes.push(format!(
            "{letters} name{} letters outside English: where MobName is varchar and not nvarchar, the database may keep them as ?",
            if letters == 1 { " has" } else { "s have" }
        ));
    }
    if file.earlier() > 0 {
        notes.push(format!("{} earlier row{} of a monster listed twice left out: the last one counts, as in the game", file.earlier(), if file.earlier() == 1 { " is" } else { "s are" }));
    }
    let mut head = String::new();
    comment(
        &mut head,
        &format!("The monsters of Episode 8's DBMonsterData.SData and their drops, by {maker}."),
    );
    comment(&mut head, &empties(&counts));
    let first = EMPTY.as_bytes().to_vec();
    let statements: Vec<Vec<u8>> = std::iter::once(first).chain(mobs).chain(places).collect();
    let sql = transaction(head, Form::Everything, &statements);
    let units = String::from_utf8_lossy(&sql);
    let bytes = std::iter::once(0xFEFF)
        .chain(units.encode_utf16())
        .flat_map(u16::to_le_bytes);
    Ok((bytes.collect(), counts, notes))
}
