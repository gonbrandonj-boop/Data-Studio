//! An old server's monsters as shStudio's `monsterEx.SData`, beside what else holds them: the server's script of
//! an open table ([`script`]), the same monsters in the client's `Monster.SData` or the old server's database
//! ([`compared`], [`take`]), and the file made from that database ([`make`]). The database is only read, and the script
//! is only written to a file: nothing here sends a statement that changes anything.

use std::collections::{HashMap, HashSet};
use std::io::Read;
use std::path::Path;
use std::sync::{Arc, MutexGuard, PoisonError};

use serde::{Deserialize, Serialize};
use studio_formats::archive::extract::write_atomically;
use studio_formats::sdata::ep8_monsters::Ep8Monsters;
use studio_formats::sdata::monster_ex::script::{self, Counts, Form, Negatives};
use studio_formats::sdata::monster_ex::{self as ex, ExRecord, LIST, MonsterExFile};
use studio_formats::tables::session::FieldEdit;
use studio_formats::tables::{Issue, Step};

use crate::commands::table_format;
use crate::commands::tables::{TableState, state_of, with_doc, with_edit};
use crate::error::{CommandError, CommandResult};
use crate::state::{AppState, TableDoc};

mod make;
mod other;
mod room;
mod source;

pub(crate) use make::{Made, To, make};
pub(crate) use other::With;
use other::{Other, other};
pub(crate) use room::{Unfit, lowered};
pub(crate) use source::{FromServer, first_row, from_server, number_in};

/// Differences sent to the window; the total counts all.
const SHOWN: usize = 3000;
/// Monsters only one side has, named in the window.
const NAMED: usize = 50;

const EX: [u8; 4] = *b"MONX";
const MONSTERS: [u8; 4] = *b"MONS";

fn refuse(words: impl std::convert::Into<String>) -> CommandError {
    CommandError::new("invalid_input", words)
}

/// The most of a monsters' file that is read: the samples' are below 5 MB.
const MOST: u64 = 64 << 20;

/// The file `path` a user may have picked, refused above [`MOST`] before it is read.
fn read(path: &Path) -> CommandResult<Vec<u8>> {
    let io = |e: std::io::Error| CommandError::new("io", format!("{}: {e}", path.display()));
    let file = std::fs::File::open(path).map_err(io)?;
    let mut bytes = Vec::new();
    if file.metadata().map_err(io)?.len() <= MOST {
        // One byte more shows a file that grew meanwhile.
        file.take(MOST + 1).read_to_end(&mut bytes).map_err(io)?;
        if bytes.len() as u64 <= MOST {
            return Ok(bytes);
        }
    }
    Err(refuse(format!(
        "{} is larger than {} MB, too large for a monsters' file: it was not read",
        path.display(),
        MOST >> 20
    )))
}

/// The refusal when nothing proves which monsters of `with` a list's rows are ([`ex::first_number`]).
pub(crate) fn unmatched(with: &str) -> CommandError {
    refuse(format!(
        "The monsters' numbers could not be matched with {with}: neither the names nor the values say whether this list \
         starts with monster 0 or with monster 1, so nothing is compared, taken or written"
    ))
}

/// What is said of the list `list` when [`ex::first_number`] gives 1.
pub(crate) fn from_1(list: &str) -> String {
    format!(
        "{list} starts with monster 1, not with the empty monster 0: its rows were matched so, as the names or the \
         values say"
    )
}

/// An open monsterEx.SData as it was opened.
#[derive(Clone)]
pub struct First {
    file: Arc<MonsterExFile>,
    /// What its file could not be read for, when it was made from the table.
    notes: Vec<String>,
    /// The values below 0 taken over from the database, which the file has without their sign.
    held: Negatives,
}

type Firsts = HashMap<u64, First>;

fn firsts(state: &AppState) -> MutexGuard<'_, Firsts> {
    (state.monster_ex.lock()).unwrap_or_else(PoisonError::into_inner)
}

/// Keeps what the table just opened as `id` holds, which a script of changes is made against: a save moves the table's
/// own "saved" on, and the server's tables do not follow it. `original`: its file, for an entry of an archive; a file on
/// the disk is read here. Every other kind of table is left alone.
pub(crate) fn opened(
    state: &AppState,
    open: &HashMap<u64, TableDoc>,
    id: u64,
    doc: &TableDoc,
    original: Option<MonsterExFile>,
) -> CommandResult<()> {
    let s = &doc.session;
    if s.doc.schema_id != EX {
        return Ok(());
    }
    let on_disk = || MonsterExFile::parse(&doc.file.as_ref()?.data.opened).ok();
    let mut notes = Vec::new();
    let file = match original.or_else(on_disk) {
        Some(file) => file,
        None => {
            notes.push("The file could not be read again as it is: a letter of a name its code page lacks is ? in the script".to_owned());
            MonsterExFile::of(&s.doc, None, s.code_page, &mut notes)?
        }
    };
    let first = First {
        file: Arc::new(file),
        notes,
        held: Negatives::new(),
    };
    let mut firsts = firsts(state);
    firsts.retain(|id, _| open.contains_key(id));
    firsts.insert(id, first);
    Ok(())
}

/// The open table `id` as a file, and what its writing noted. A name the same in `base` keeps its bytes there.
fn file_of(
    state: &AppState,
    id: u64,
    base: Option<&MonsterExFile>,
) -> CommandResult<(MonsterExFile, Vec<String>)> {
    with_doc(state, id, |doc| {
        let s = &doc.session;
        if s.doc.schema_id != EX {
            return Err(refuse("This is not a monsterEx.SData"));
        }
        let mut notes = Vec::new();
        let file = MonsterExFile::of(&s.doc, base, s.code_page, &mut notes)?;
        Ok((file, notes))
    })
}

/// The open table `id` in the form its file has: without colours when the file has none.
fn form_of(state: &AppState, id: u64) -> CommandResult<MonsterExFile> {
    let file = MonsterExFile::parse(&other::bytes_of(state, id)?)?;
    Ok(file_of(state, id, Some(&file))?.0)
}

/// What a script does, as the window says before it is written.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Script {
    pub counts: Counts,
    pub bytes: usize,
    pub notes: Vec<String>,
}

/// The script of everything in the Episode 8 monster list `id`: its DBMonsterData.SData as a save would write it now, the
/// columns the studio does not show among them, with the names of the text file it was opened with.
fn ep8_script(
    state: &AppState,
    id: u64,
    form: Form,
) -> CommandResult<(Vec<u8>, Counts, Vec<String>)> {
    let page = with_doc(state, id, |doc| Ok(doc.session.code_page))?;
    let files = table_format::files(state, id)?;
    let ep8 = (files.split_first()).filter(|((name, _), _)| Ep8Monsters::is_named(name));
    let Some(((_, data), texts)) = ep8 else {
        return Err(refuse(
            "This list does not hold what the server's script needs: only a monsterEx.SData and Episode 8's DBMonsterData.SData do",
        ));
    };
    if form != Form::Everything {
        return Err(refuse(
            "Of Episode 8's monsters there is only the script of everything",
        ));
    }
    let file = Ep8Monsters::read(data, texts.first().map(|(_, t)| t.as_slice()))?;
    Ok(script::write_ep8(&file, page, crate::edition::NAME)?)
}

/// The server's script of the open table `id` in `form`, made against the file `earlier` or, without one, the table as
/// it was opened; written to `to`, or with none only looked at. Nothing is sent to a database.
pub(crate) fn script(
    state: &AppState,
    id: u64,
    form: Form,
    earlier: Option<&Path>,
    to: Option<&Path>,
) -> CommandResult<Script> {
    if with_doc(state, id, |doc| Ok(doc.session.doc.schema_id))? == MONSTERS {
        let (bytes, counts, notes) = ep8_script(state, id, form)?;
        return written(state, to, &bytes, counts, notes);
    }
    let first = (firsts(state).get(&id).cloned())
        .ok_or_else(|| CommandError::not_found(format!("table {id} is not open")))?;
    let was = match earlier {
        Some(path) => {
            let file = MonsterExFile::parse(&read(path)?);
            Arc::new(file.map_err(|e| refuse(format!("{}: {e}", path.display())))?)
        }
        None => first.file.clone(),
    };
    let (now, noted) = file_of(state, id, Some(&first.file))?;
    let mut notes = [first.notes, noted].concat();
    let (bytes, counts) = script::write(form, &was, &now, &first.held, crate::edition::NAME)?;
    let after = match form {
        // Refused above.
        Form::Changes => None,
        Form::Everything => Some((first.held, "the whole script is then taken back")),
        Form::ShStudio => Some((Negatives::new(), "those rows are then missing")),
    };
    let turned = match form {
        Form::ShStudio => script::turned(&now),
        _ => Vec::new(),
    };
    if !turned.is_empty() {
        notes.push(format!(
            "shStudio writes numbers above 32767 of some values below 0, and so does this script: {}. \"Everything\" and \"Only what changed\" write them as they are",
            script::first_of(&turned)
        ));
    }
    if let Some((held, after)) = after {
        let over = script::too_large(&now, &held);
        if !over.is_empty() {
            notes.push(format!(
                "The server's columns have no room for {}: {after}",
                script::first_of(&over)
            ));
        }
    }
    if to.is_some() && form == Form::Changes && counts.is_empty() {
        return Err(refuse("Nothing changed: there is no script to write"));
    }
    written(state, to, &bytes, counts, notes)
}

/// The script `bytes` saved as `to`, or with none only looked at, and what is said of it.
fn written(
    state: &AppState,
    to: Option<&Path>,
    bytes: &[u8],
    counts: Counts,
    notes: Vec<String>,
) -> CommandResult<Script> {
    if let Some(to) = to {
        crate::project::refuse_export_into(state, to, "The script")?;
        write_atomically(to, bytes)?;
        tracing::info!("monster script written: {} bytes", bytes.len());
    }
    Ok(Script {
        counts,
        bytes: bytes.len(),
        notes,
    })
}

/// A value that differs. `here` and `there`: this table's and the other side's, as text.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Differs {
    pub row: usize,
    pub id: u32,
    pub name: String,
    pub column: String,
    /// The other side's name of the column.
    pub other: String,
    pub here: String,
    pub there: String,
    /// The other side has no value (NULL): there is none to take.
    pub none: bool,
    /// The column has no room for the database's number: it cannot be taken.
    pub no_room: bool,
    #[serde(skip)]
    other_row: usize,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Compared {
    pub with: String,
    /// The monsters both have.
    pub both: usize,
    pub differences: Vec<Differs>,
    pub total: usize,
    /// Monsters only this table has, with their rows, and only the other side: the first of them, and how many.
    pub only_here: Vec<(usize, String)>,
    pub only_here_count: usize,
    pub only_there: Vec<String>,
    pub only_there_count: usize,
    /// This table's columns that were compared.
    pub columns: Vec<String>,
    pub problems: Vec<String>,
}

/// A line ticked in the window. The number is checked: the row may have moved since.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Pick {
    pub row: usize,
    pub id: u32,
    pub column: String,
    /// The two values shown: others by now are not taken.
    pub here: String,
    pub there: String,
}

/// Whether the column `name` holds `a` and `b` as the same bytes: the server's `smallint` -1 is the file's 65535.
fn same(record: &ExRecord, name: &str, a: i64, b: i64) -> bool {
    let (mut one, mut two) = (record.clone(), record.clone());
    a == b || (one.set(name, a) && two.set(name, b) && one.body == two.body)
}

/// Whether the column `name` has room for the server's `value`: in its range, or below 0 in a column without a sign, which
/// is kept as the same bytes.
fn has_room(record: &ExRecord, name: &str, value: i64) -> bool {
    ex::range(name).is_some_and(|r| value <= *r.end()) && record.clone().set(name, value)
}

/// This table's names as it shows them, by row.
fn names(state: &AppState, id: u64) -> CommandResult<Vec<String>> {
    with_doc(state, id, |doc| Ok(ex::names(&doc.session.doc)?))
}

/// Every value that differs in the monsters both sides have, in this table's order.
fn differences(here: &MonsterExFile, names: &[String], other: &Other) -> Vec<Differs> {
    let mut out = Vec::new();
    for (row, m) in here.monsters.iter().enumerate() {
        let Some(there) = other.monsters.get(&m.id) else {
            continue;
        };
        let name = names.get(row).cloned().unwrap_or_default();
        let colour = here.colours.as_ref().and_then(|c| c.get(row));
        for (column, theirs) in &other.columns {
            let mut no_room = false;
            let (a, b) = if column == "mobname" {
                (name.clone(), there.name.clone())
            } else {
                let value = (m.value(column))
                    .or_else(|| colour.and_then(|c| ex::colour_of(c, column)))
                    .unwrap_or_default();
                let held = there.values.get(column).copied().flatten();
                // Two forms of one value are no difference.
                no_room = other.database && held.is_some_and(|b| !has_room(m, column, b));
                let held = held.map(|b| match !no_room && same(m, column, value, b) {
                    true => value,
                    false => b,
                });
                (value.to_string(), held.map(|b| b.to_string()))
            };
            if b.as_ref() == Some(&a) {
                continue;
            }
            out.push(Differs {
                row,
                id: m.id,
                name: name.clone(),
                column: column.clone(),
                other: theirs.clone(),
                here: a,
                none: b.is_none(),
                no_room,
                there: b.unwrap_or_else(|| "NULL".to_owned()),
                other_row: there.row,
            });
        }
    }
    out
}

fn named(id: u32, name: Option<&str>) -> String {
    (format!("{id} {}", name.unwrap_or_default()).trim_end()).to_owned()
}

/// The open monsterEx.SData `id` beside `with`, as both are now.
pub(crate) fn compared(state: &AppState, id: u64, with: With) -> CommandResult<Compared> {
    let here = form_of(state, id)?;
    let other = other(state, with, &here)?;
    let names = names(state, id)?;
    let mut differences = differences(&here, &names, &other);
    let ids: HashSet<u32> = here.monsters.iter().map(|m| m.id).collect();
    // Number 0 without a name is no monster: the first row of a client's list.
    let only_here: Vec<(usize, String)> = (here.monsters.iter().enumerate())
        .filter(|(row, m)| {
            !other.monsters.contains_key(&m.id)
                && !(m.id == 0 && names.get(*row).is_none_or(String::is_empty))
        })
        .map(|(row, m)| (row, named(m.id, names.get(row).map(|n| &**n))))
        .collect();
    let only_there: Vec<String> = (other.monsters.iter())
        .filter(|(id, m)| {
            !ids.contains(id) && (**id != 0 || m.name.as_deref().unwrap_or_default() != "")
        })
        .map(|(id, m)| named(*id, m.name.as_deref()))
        .collect();
    let total = differences.len();
    differences.truncate(SHOWN);
    Ok(Compared {
        with: other.label,
        both: (here.monsters.iter())
            .filter(|m| other.monsters.contains_key(&m.id))
            .count(),
        differences,
        total,
        only_here_count: only_here.len(),
        only_here: only_here.into_iter().take(NAMED).collect(),
        only_there_count: only_there.len(),
        only_there: only_there.into_iter().take(NAMED).collect(),
        columns: other.columns.into_iter().map(|(ours, _)| ours).collect(),
        problems: other.problems,
    })
}

/// The monsters only one of the table `id` and the client's monster list has, as Validate's warnings: the list open from
/// the same client, or the only one open. None when no list is open, or when `id` is another kind of table.
pub(crate) fn missing(state: &AppState, id: u64) -> CommandResult<Vec<Issue>> {
    let list = {
        let open = state.tables();
        let Some(own) = (open.get(&id)).filter(|d| d.session.doc.schema_id == EX) else {
            return Ok(Vec::new());
        };
        let lists = || {
            open.iter()
                .filter(|(_, d)| d.session.doc.schema_id == MONSTERS)
        };
        let beside = lists().find(|(_, d)| own.file.is_none() && d.archive_id == own.archive_id);
        let only = || lists().next().filter(|_| lists().count() == 1);
        let name = |d: &TableDoc| {
            let title = d.title.rsplit(['\\', '/']).next();
            title.unwrap_or_default().to_owned()
        };
        beside.or_else(only).map(|(id, d)| (*id, name(d)))
    };
    let Some((table_id, list)) = list else {
        return Ok(Vec::new());
    };
    let c = compared(state, id, With::Table { table_id })?;
    let at = |row: Option<usize>| {
        let row = row.map(Step::Index);
        std::iter::once(Step::Field(LIST.to_owned()))
            .chain(row)
            .collect()
    };
    let issue = |message: String, row| Issue {
        severity: "warning",
        message,
        path: at(row),
    };
    let more = |count: usize, shown: usize, words: &str| {
        (count > shown).then(|| issue(format!("{} more monsters {words}", count - shown), None))
    };
    let (here, there) = (c.only_here.len(), c.only_there.len());
    Ok((c.only_here.into_iter())
        .map(|(row, m)| issue(format!("{m} is not in the client's {list}"), Some(row)))
        .chain(more(
            c.only_here_count,
            here,
            &format!("are not in the client's {list}"),
        ))
        .chain((c.only_there.iter()).map(|m| {
            issue(
                format!("{m} of the client's {list} is not in this file"),
                None,
            )
        }))
        .chain(more(
            c.only_there_count,
            there,
            &format!("of the client's {list} are not in this file"),
        ))
        .collect())
}

/// Where the ticked values go.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum Into {
    /// The other side's values into the open monsterEx.SData.
    Here,
    /// This table's values into the client's monster table, which is open too. A database is never written from here.
    There,
}

/// Takes the values of `picks` over as one change of the table they go to, one Undo step; nothing is saved. Refused,
/// with nothing changed, when a line no longer differs or the table has no room for a value.
pub(crate) fn take(
    state: &AppState,
    id: u64,
    with: With,
    into: Into,
    picks: &[Pick],
) -> CommandResult<TableState> {
    let target = match (into, with) {
        (Into::Here, _) => id,
        (Into::There, With::Table { table_id }) => table_id,
        (Into::There, With::Database { .. }) => {
            return Err(refuse(
                "The database is only read here: nothing is written to it",
            ));
        }
    };
    let here = form_of(state, id)?;
    let other = other(state, with, &here)?;
    let picks: HashSet<&Pick> = picks.iter().collect();
    let differs = differences(&here, &names(state, id)?, &other);
    let mut picked = Vec::new();
    let mut edits = Vec::new();
    for d in &differs {
        let pick = Pick {
            row: d.row,
            id: d.id,
            column: d.column.clone(),
            here: d.here.clone(),
            there: d.there.clone(),
        };
        if !picks.contains(&pick) || (d.none && into == Into::Here) {
            continue;
        }
        let (row, column, text) = match into {
            Into::Here => (d.row, &d.column, fitting(&here.monsters[d.row], d)),
            Into::There => (d.other_row, &d.other, d.here.clone()),
        };
        let path = vec![
            Step::Field(LIST.to_owned()),
            Step::Index(row),
            Step::Field(column.clone()),
        ];
        picked.push(d);
        edits.push(FieldEdit { path, text });
    }
    if picked.is_empty() || picked.len() != picks.len() {
        return Err(CommandError::new(
            "conflict",
            "The tables changed since they were compared: nothing was changed. Compare them again",
        ));
    }
    let unfit: Vec<Unfit> = (picked.iter())
        .filter(|d| into == Into::Here && d.no_room)
        .filter_map(|d| Unfit::of(d.id, &d.name, &d.column, d.there.parse().ok()?))
        .collect();
    if !unfit.is_empty() {
        return Err(refuse(format!(
            "This file has no room for {}. Nothing was changed",
            room::first_of(&unfit)
        )));
    }
    let state_after = with_edit(state, target, |doc| {
        let ((), problems) = doc.session.with_draft(&[], &edits, |_| ());
        if let Some((at, why)) = problems.first() {
            let what = (picked.get(*at))
                .map_or_else(String::new, |d| format!("monster {}, {}: ", d.id, d.column));
            return Err(refuse(format!("{what}{why}. Nothing was changed")));
        }
        doc.session.set_fields(&[], &edits)?;
        Ok(state_of(&doc.session))
    })?;
    if matches!((into, with), (Into::Here, With::Database { .. }))
        && let Some(first) = firsts(state).get_mut(&id)
    {
        for d in &picked {
            let key = (d.id, d.column.clone());
            match d.there.parse::<i64>() {
                Ok(v) if v < 0 => first.held.insert(key, v),
                // An earlier one below 0 may have the same bytes.
                _ => first.held.remove(&key),
            };
        }
    }
    Ok(state_after)
}

/// The other side's value as this table's column writes it: a `smallint` below 0 of a column without a sign.
fn fitting(record: &ExRecord, d: &Differs) -> String {
    let mut record = record.clone();
    let set = d.there.parse().is_ok_and(|v| record.set(&d.column, v));
    let value = record.value(&d.column).filter(|_| set);
    value.map_or_else(|| d.there.clone(), |v| v.to_string())
}
