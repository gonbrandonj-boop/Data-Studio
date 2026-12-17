//! A new monsterEx.SData from the old server's database and the client's own monster list, as shStudio's "Import Server
//! definitions" makes it. The database is only read.

use std::collections::HashMap;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use studio_formats::archive::extract::write_atomically;
use studio_formats::sdata::monster_ex::{self as ex, ExRecord, MonsterExFile};

use super::other::{Monster, coloured, database};
use super::room::{self, Unfit};
use super::{MONSTERS, refuse};
use crate::commands::tables::with_doc;
use crate::error::{CommandError, CommandResult};
use crate::legacy::changes::{self, ClientChanges};
use crate::legacy::db;
use crate::state::AppState;

/// Where the file goes.
#[derive(Debug, Clone, Deserialize)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub(crate) enum To {
    /// A file on the disk, which the save dialog asked about.
    File { path: PathBuf },
    /// The client's change list, beside its monster list; `replace`: over a file of that name it has already.
    Client { replace: bool },
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Made {
    pub monsters: usize,
    /// The file, or its place in the client.
    pub file: String,
    /// The client has that file already and nothing was made: ask, then say `replace`.
    pub exists: bool,
    /// The server's numbers the file has no room for, every one: nothing was made. Show them, then send them back as
    /// `agreed`. Empty once the file is made.
    pub unfit: Vec<Unfit>,
    pub notes: Vec<String>,
    pub changes: Option<ClientChanges>,
}

/// Makes the file from `Mobs` and `MobItems` of connection `index` beside the old client whose monster table is open as
/// `id`: the model and the colour, which the server does not have, are the client's.
///
/// A number the file has no room for goes in as the nearest it can hold, but only when `agreed` is the whole list of them
/// as an earlier call gave it; without it they are answered and nothing is made.
pub(crate) fn make(
    state: &AppState,
    id: u64,
    index: usize,
    to: &To,
    agreed: Option<&[Unfit]>,
) -> CommandResult<Made> {
    let (client_id, entry, page) = with_doc(state, id, |doc| {
        let own = crate::legacy::changes_table::client_table(state, doc);
        let own = own.filter(|_| doc.session.doc.schema_id == MONSTERS);
        let (client_id, entry) = own.ok_or_else(|| {
            refuse("Open the monster list of an old client first: the models are read from it")
        })?;
        Ok((client_id, entry, doc.session.code_page))
    })?;
    let (connection, session) = db::opened(state, client_id, index)?;
    // Both refusals and the question come before anything is read.
    let place = match to {
        To::File { path } => {
            crate::project::refuse_export_into(state, path, "The file")?;
            None
        }
        To::Client { .. } => Some(Place::of(state, client_id, entry)?),
    };
    if let (To::Client { replace: false }, Some(place)) = (to, &place)
        && place.taken
    {
        return Ok(Made {
            file: place.shown.clone(),
            exists: true,
            ..Made::default()
        });
    }
    let server = database(&mut db::lock(&session), &connection.database)?;
    if server.monsters.is_empty() {
        return Err(refuse("Mobs has no monster: nothing was made"));
    }
    let rows = with_doc(state, id, |doc| Ok(ex::client_rows(&doc.session.doc)?))?;
    let known: Vec<_> = (server.monsters.iter())
        .map(|(&id, m)| ex::Known {
            id,
            name: m.name.as_deref().unwrap_or_default().as_bytes(),
            told: ex::TOLD_BY.map(|(column, _)| m.values.get(column).copied().flatten()),
        })
        .collect();
    let first = ex::first_number(&known, &rows).ok_or_else(|| super::unmatched("the database"))?;
    let row_of = |number: u32| {
        (number as usize)
            .checked_sub(first)
            .and_then(|at| rows.get(at))
    };
    let mut notes = server.problems;
    if first == 1 {
        notes.push(super::from_1("The client's list"));
    }
    let mut file = MonsterExFile {
        monsters: Vec::with_capacity(server.monsters.len()),
        colours: coloured(state, id)?.then(Vec::new),
    };
    let mut unfit = Vec::new();
    for (&number, m) in &server.monsters {
        let name = m.name.as_deref().unwrap_or_default();
        let bytes = page.encode_exact(name).map_err(|e| {
            refuse(format!(
                "Monster {number}, its name {name}: {e}. Nothing was made"
            ))
        })?;
        let client = client_values(row_of(number));
        (file.monsters).push(record(number, &bytes, m, &client));
        // In the server's order, as `values` has none.
        unfit.extend((server.columns.iter()).filter_map(|(column, _)| {
            Unfit::of(number, name, column, m.values.get(column).copied()??)
        }));
        if let Some(colours) = &mut file.colours {
            colours.push(ex::colour_from(|name| client.get(name).copied()));
        }
    }
    match agreed {
        None if !unfit.is_empty() => {
            return Ok(Made {
                unfit,
                ..Made::default()
            });
        }
        Some(agreed) if agreed != unfit => {
            return Err(CommandError::new(
                "conflict",
                "The database changed since the list was shown: nothing was made. Start again to see the list as it is now",
            ));
        }
        _ => {}
    }
    if !unfit.is_empty() {
        notes.push(format!(
            "Not as the database has them, as the file has no room for them: {}. The file has the nearest number it can hold",
            room::first_of(&unfit)
        ));
        notes.push("Do not run a monster.sql of everything made from this file: it would put these numbers into the database. \"Only what changed\" leaves them alone".to_owned());
    }
    let unknown = (server.monsters.keys())
        .filter(|n| row_of(**n).is_none())
        .count();
    let absent = (rows.iter().enumerate())
        .filter(|(at, r)| {
            !r.name.is_empty() && !server.monsters.contains_key(&((*at + first) as u32))
        })
        .count();
    let nulls = (server.monsters.values())
        .flat_map(|m| m.values.values())
        .filter(|v| v.is_none())
        .count();
    for (count, words) in [
        (
            unknown,
            "Monsters the client's list does not have, their model 0",
        ),
        (
            absent,
            "Monsters of the client the database does not have, left out",
        ),
        (nulls, "Values that are NULL in the database, 0 in the file"),
    ] {
        if count > 0 {
            notes.push(format!("{words}: {count}"));
        }
    }
    let bytes = file.write();
    let (shown, changes) = match (to, place) {
        (To::File { path }, _) => {
            write_atomically(path, &bytes)?;
            (path.display().to_string(), None)
        }
        (To::Client { .. }, Some(place)) => {
            let changes = place.add(state, client_id, &bytes)?;
            (place.shown, Some(changes))
        }
        (To::Client { .. }, None) => return Err(refuse("The client has no place for the file")),
    };
    Ok(Made {
        monsters: file.monsters.len(),
        file: shown,
        exists: false,
        unfit: Vec::new(),
        notes,
        changes,
    })
}

/// The client's values of a monster by this file's columns; none for a monster it does not have.
fn client_values(row: Option<&ex::ClientRow>) -> HashMap<&'static str, i64> {
    let values = row.map(|r| r.values.as_slice()).unwrap_or_default();
    ex::client_columns()
        .map(|(ours, _)| ours)
        .zip(values.iter().copied())
        .collect()
}

/// Monster `number` as the server's row `m` has it; the client's value stands in for the model and for a column the
/// server's table lacks, and the nearest number the column holds for one it has no room for.
fn record(number: u32, name: &[u8], m: &Monster, client: &HashMap<&'static str, i64>) -> ExRecord {
    let mut record = ExRecord::new(number, name);
    for (&column, &value) in client {
        if !m.values.contains_key(column) {
            record.set(column, value); // the colour has no place here and is kept beside
        }
    }
    for (column, value) in &m.values {
        if let Some(range) = ex::range(column) {
            record.set(
                column,
                value
                    .unwrap_or_default()
                    .clamp(*range.start(), *range.end()),
            );
        }
    }
    record
}

/// The place in a client of the file made beside its monster list.
struct Place {
    folder: usize,
    name: String,
    shown: String,
    /// The client, or its change list, has a file there.
    taken: bool,
    seen: String,
}

impl Place {
    /// Beside entry `entry` of the open client `id`: its name with `Ex` behind it, as shStudio looks for it.
    fn of(state: &AppState, id: u64, entry: usize) -> CommandResult<Self> {
        let archive = state.archive(id)?;
        let client = archive.pack.client();
        let index = client.index();
        let files = index.files();
        let (path, _) =
            (files.get(entry)).ok_or_else(|| CommandError::not_found(format!("entry {entry}")))?;
        let parent = changes::parent(path);
        let list = path.rsplit(|b| *b == b'\\').next().unwrap_or_default();
        let list = String::from_utf8_lossy(list).into_owned();
        let stem = list.rsplit_once('.').map_or(&*list, |(stem, _)| stem);
        let name = format!("{stem}Ex.SData");
        let target = changes::join(parent, name.as_bytes());
        let folder = (changes::folder_paths(index).iter())
            .position(|f| f.eq_ignore_ascii_case(parent))
            .ok_or_else(|| refuse("The client has no folder for the file"))?;
        let list = changes::current(&archive, &changes::work_of(state, &archive)?)?;
        let taken = changes::find_file(&files, &target).is_some()
            || changes::added(&list.changes).any(|p| p.eq_ignore_ascii_case(&target));
        Ok(Self {
            folder,
            shown: changes::shown(index, &target),
            name,
            taken,
            seen: hex::encode(client.index_sha256()),
        })
    }

    /// Puts `bytes` there as a change that waits for Save, as any imported file.
    fn add(&self, state: &AppState, id: u64, bytes: &[u8]) -> CommandResult<ClientChanges> {
        let archive = state.archive(id)?;
        let own = changes::work_of(state, &archive)?.join("made");
        drop(archive);
        let file = own.join(&self.name);
        std::fs::create_dir_all(&own)
            .map_err(|e| CommandError::new("io", format!("{}: {e}", own.display())))?;
        write_atomically(&file, bytes)?;
        let from = std::slice::from_ref(&file);
        let done =
            crate::legacy::import::import(state, id, &self.seen, self.folder, from, &[], None);
        // The change list holds its own copy by now.
        let _ = std::fs::remove_file(&file);
        let _ = std::fs::remove_dir(&own);
        done
    }
}
