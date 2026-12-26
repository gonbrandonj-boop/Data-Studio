//! NPCs of other numbers, over everything that points at them ([`studio_formats::tables::session::NpcChange`]): the
//! quests of the same table, the NPC action table, the NPC places in the server's and the
//! client's maps. Each table is looked at as it is now; the open ones change together, as one step that one Undo takes back ([`crate::undo_group`]). What points there and
//! is closed or cannot be changed is named before anything is done, and stays as it is.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use studio_formats::legacy::{world, world_write};
use studio_formats::tables::session::{NpcChange, NpcLine, NpcMoves, NpcStep, npc_number};
use studio_formats::tables::{Session, server_map};
use tauri::{AppHandle, State};

use crate::commands::tables::{TableInfo, code_page, info};
use crate::error::{CommandError, CommandResult};
use crate::state::{AppState, TableDoc};
use crate::{legacy, npc_ini, server_maps, undo_group};

/// Lines of one table sent to the window; `found` counts all.
const SHOWN: usize = 200;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Standing {
    /// Open: it changes.
    Changes,
    /// Not open: it stays as it is, unless it is opened first.
    Closed,
    /// It stays as it is, and `why` says why.
    Fixed,
    /// It points at an NPC that is empty then, and goes on doing so.
    Stays,
    /// It could not be looked at: `why`.
    Unread,
}

/// A table or file that points at the NPCs.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NpcPlace {
    pub title: String,
    pub standing: Standing,
    pub why: Option<String>,
    pub table_id: Option<u64>,
    pub archive_id: Option<u64>,
    pub entry: usize,
    pub file: Option<PathBuf>,
    pub found: usize,
    pub lines: Vec<NpcLine>,
}

/// What a change of NPC numbers does, before it is done.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NpcPlan {
    /// The change of the NPCs themselves.
    pub own: Vec<NpcLine>,
    pub own_found: usize,
    /// NPCs that get another number.
    pub moved: usize,
    pub places: Vec<NpcPlace>,
    /// What was looked at and points at none of them, in words.
    pub looked: Vec<String>,
    /// The open tables as they were looked at: [`apply`] refuses others.
    pub seen: Vec<(u64, u64)>,
}

/// Where a table is that may point at the NPCs.
#[derive(Debug, Clone, PartialEq, Eq)]
enum At {
    /// A table of an open archive.
    Entry(u64, usize),
    /// An old client's own map, which is no table.
    Wld(u64, usize),
    File(PathBuf),
}

fn refuse(why: impl Into<String>) -> CommandError {
    CommandError::new("invalid_input", why)
}

/// Why the open table `doc` cannot be changed with others.
fn fixed(doc: &TableDoc) -> Option<String> {
    (doc.older.clone()).or_else(|| (!doc.session.editable()).then(|| "it is read-only".to_owned()))
}

fn is_at(doc: &TableDoc, at: &At) -> bool {
    match at {
        At::Entry(archive, entry) => doc.archive_id == *archive && doc.entry == *entry,
        At::Wld(..) => false,
        At::File(path) => {
            doc.archive_id == 0 && doc.file.as_ref().is_some_and(|f| same(&f.data.path, path))
        }
    }
}

/// Two spellings of one file.
fn same(a: &Path, b: &Path) -> bool {
    a == b || matches!((a.canonicalize(), b.canonicalize()), (Ok(a), Ok(b)) if a == b)
}

/// The places that may point at the NPCs of the table `id`, and what to say of those that were searched for in vain.
fn places_of(state: &AppState, id: u64) -> CommandResult<Vec<At>> {
    let (archive, file, _entry) = {
        let tables = state.tables();
        let doc = open_doc(&tables, id)?;
        let file = doc.file.as_ref().map(|f| f.data.path.clone());
        (doc.archive_id, file, doc.entry)
    };
    if archive == 0 {
        return Ok(file.map_or_else(Vec::new, |file| beside(state, id, &file)));
    }
    Ok(of_client(state, archive))
}

fn open_doc(
    tables: &std::collections::HashMap<u64, TableDoc>,
    id: u64,
) -> CommandResult<&TableDoc> {
    let doc = tables.get(&id);
    doc.ok_or_else(|| CommandError::not_found(format!("table {id} is not open")))
}

/// Of a file opened from a folder: the tables open from it and the server maps of its `Map` folder.
fn beside(state: &AppState, id: u64, file: &Path) -> Vec<At> {
    let Some(dir) = file.parent() else {
        return Vec::new();
    };
    let mut out = svmaps(&dir.join("Map"));
    for (other, doc) in state.tables().iter() {
        let Some(path) = doc.file.as_ref().map(|f| &f.data.path) else {
            continue;
        };
        if *other != id && path.parent() == Some(dir) && !out.iter().any(|at| is_at(doc, at)) {
            out.push(At::File(path.clone()));
        }
    }
    out
}

/// The server maps in the folder `dir`, by number.
fn svmaps(dir: &Path) -> Vec<At> {
    let files = std::fs::read_dir(dir).into_iter().flatten().flatten();
    let mut maps: Vec<PathBuf> = files
        .map(|f| f.path())
        .filter(|p| server_maps::is_map(p))
        .collect();
    let number = |p: &PathBuf| {
        let stem = p.file_stem().and_then(|s| s.to_str()).unwrap_or_default();
        stem.parse::<u32>().unwrap_or(u32::MAX)
    };
    maps.sort_by_key(|p| (number(p), p.clone()));
    maps.into_iter().map(At::File).collect()
}

/// Of an old client: the maps in it, and the ones of the server folder linked to it.
fn of_client(state: &AppState, id: u64) -> Vec<At> {
    let Ok(archive) = state.archive(id) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for entry in 0..archive.pack.entries().len() {
        let name = archive.pack.display_name(entry);
        if archive.pack.is_shadowed(entry) {
            continue;
        }
        if server_maps::is_map(Path::new(&name)) {
            out.push(At::Entry(id, entry));
        } else if name.to_ascii_lowercase().ends_with(".wld") {
            out.push(At::Wld(id, entry));
        }
    }
    if let Ok(files) = legacy::server::files(state, id) {
        let dir = PathBuf::from(&files.folder);
        let maps = files
            .files
            .iter()
            .map(|f| studio_formats::disk::below(&dir, &f.path));
        out.extend(maps.filter(|p| server_maps::is_map(p)).map(At::File));
    }
    out
}

/// The table at `at`, which is not open, as it is now.
fn read(state: &AppState, at: &At) -> CommandResult<Session> {
    let doc = match at {
        At::File(path) => {
            let bytes = std::fs::read(path)
                .map_err(|e| CommandError::new("io", format!("{}: {e}", path.display())))?;
            match server_maps::is_map(path) {
                true => server_map::open(&bytes)?,
                false => return Err(refuse("it is no server map")),
            }
        }
        At::Entry(archive, entry) | At::Wld(archive, entry) => {
            let name = state.archive(*archive)?.pack.display_name(*entry);
            let bytes = legacy::route::bytes_now(state, *archive, *entry)?;
            match server_maps::is_map(Path::new(&name)) {
                true => server_map::open(&bytes)?,
                false => return Err(refuse("it is no server map")),
            }
        }
    };
    Ok(Session::of(doc, code_page(state)))
}

/// How many NPC places of the old client's own map at `at` point at NPCs that moved.
fn in_wld(
    state: &AppState,
    (archive, entry): (u64, usize),
    moves: &NpcMoves,
) -> CommandResult<Vec<NpcLine>> {
    let bytes = legacy::route::bytes_now(state, archive, entry)?;
    let episode8 = world_write::rule_for(&bytes, None)?;
    let npcs = world::read_wld(&bytes, episode8)?.npcs;
    let key = |kind: u64, id: u64| (kind & 0xFF) << 16 | id & 0xFFFF;
    let lines = npcs.iter().enumerate().filter_map(|(i, n)| {
        let was = key(n.kind.into(), n.id.into());
        let to = moves.to.get(&was)?;
        Some(NpcLine {
            what: format!("NPC place {i}"),
            was: npc_number(was),
            now: to.map_or_else(|| "no NPC".to_owned(), npc_number),
        })
    });
    Ok(lines.collect())
}

fn title_of(state: &AppState, at: &At) -> String {
    match at {
        At::File(path) => {
            let name = path.file_name().unwrap_or_default().to_string_lossy();
            name.into_owned()
        }
        At::Entry(archive, entry) | At::Wld(archive, entry) => {
            let archive = state.archive(*archive);
            archive.map_or_else(|_| String::new(), |a| a.pack.display_name(*entry))
        }
    }
}

/// The NPCs of `moves` that anything may point at, the ones that are empty then included.
fn anywhere(moves: &NpcMoves) -> NpcMoves {
    let empty = moves.emptied.iter().map(|k| (*k, Some(*k)));
    NpcMoves {
        to: moves.to.clone().into_iter().chain(empty).collect(),
        emptied: BTreeSet::new(),
    }
}

/// What NPCs that are emptied leave as it is in a table, or their rows of the NPC action table, which are emptied with them; and
/// whether it stays.
fn stays(s: &Session, moves: &NpcMoves) -> CommandResult<(bool, Vec<NpcLine>)> {
    let emptied = s.npc_follow(moves)?.lines;
    match emptied.is_empty() {
        true => Ok((true, s.npc_pointers(&moves.emptied)?)),
        false => Ok((false, emptied)),
    }
}

/// What `at` has that points at the NPCs of `moves`; `None`: nothing.
fn look(
    state: &AppState,
    at: &At,
    moves: &NpcMoves,
    seen: &mut Vec<(u64, u64)>,
) -> Option<NpcPlace> {
    let pointing = |s: &Session| match moves.to.is_empty() && !moves.emptied.is_empty() {
        true => stays(s, moves),
        false => Ok((false, s.npc_follow(moves)?.lines)),
    };
    let mut place = NpcPlace {
        title: title_of(state, at),
        standing: Standing::Closed,
        why: None,
        table_id: None,
        archive_id: None,
        entry: 0,
        file: None,
        found: 0,
        lines: Vec::new(),
    };
    match at {
        At::Entry(archive, entry) | At::Wld(archive, entry) => {
            (place.archive_id, place.entry) = (Some(*archive), *entry);
        }
        At::File(path) => place.file = Some(path.clone()),
    }
    let open = {
        let tables = state.tables();
        let found = tables.iter().find(|(_, d)| is_at(d, at));
        found.map(|(id, doc)| {
            let why = fixed(doc);
            if why.is_none() {
                seen.push((*id, doc.session.revision()));
            }
            place.table_id = Some(*id);
            place.title = doc.title.clone();
            (why, pointing(&doc.session))
        })
    };
    let lines = match open {
        Some((why, lines)) => {
            place.standing = match why {
                Some(_) => Standing::Fixed,
                None => Standing::Changes,
            };
            place.why = why;
            lines
        }
        None => match at {
            At::Wld(archive, entry) => {
                place.standing = Standing::Fixed;
                place.why = Some("change it in the client's map editor".to_owned());
                let lines = in_wld(state, (*archive, *entry), &anywhere(moves));
                lines.map(|lines| (moves.to.is_empty(), lines))
            }
            _ => read(state, at).and_then(|s| pointing(&s)),
        },
    };
    match lines {
        Ok((_, lines)) if lines.is_empty() => return None,
        Ok((stays, mut lines)) => {
            if stays {
                (place.standing, place.why) = (Standing::Stays, None);
            }
            place.found = lines.len();
            lines.truncate(SHOWN);
            place.lines = lines;
        }
        Err(e) => (place.standing, place.why) = (Standing::Unread, Some(e.message)),
    }
    Some(place)
}

/// What was looked at in vain, in words.
fn looked(places: &[At], found: &[NpcPlace]) -> Vec<String> {
    let maps = |p: &Path| server_maps::is_map(p);
    let server = places
        .iter()
        .filter(|at| matches!(at, At::File(p) if maps(p)))
        .count();
    let rest = found
        .iter()
        .filter(|p| p.file.as_deref().is_some_and(maps))
        .count();
    let client = places.iter().filter(|at| matches!(at, At::Wld(..))).count();
    let mut out = Vec::new();
    if server > rest {
        out.push(format!(
            "{} of {server} server maps point at none of them",
            server - rest
        ));
    }
    if server == 0 {
        out.push("No server map was found to look at".to_owned());
    }
    if client > 0 {
        out.push(format!("{client} maps of the client were looked at"));
    }
    out
}

/// What the server's settings files beside the maps of `all` name of the NPCs of `moves`: they are never changed here.
fn settings(all: &[At], moves: &NpcMoves, places: &mut Vec<NpcPlace>, looked: &mut Vec<String>) {
    let data = |at: &At| match at {
        At::File(path) if server_maps::is_map(path) => Some(path.parent()?.parent()?.to_owned()),
        _ => None,
    };
    let folders: BTreeSet<PathBuf> = all.iter().filter_map(data).collect();
    let wanted = anywhere(moves);
    for file in npc_ini::FILES {
        let mut there = false;
        for dir in &folders {
            let Some(found) = npc_ini::named(dir, file) else {
                continue;
            };
            there = true;
            let (standing, why) = match (&found, moves.to.is_empty()) {
                (Err(e), _) => (Standing::Unread, Some(e.to_string())),
                (_, true) => (Standing::Stays, None),
                _ => (
                    Standing::Fixed,
                    Some("change it in the file by hand".to_owned()),
                ),
            };
            let unread = found.is_err();
            let line = |(_, what, key): npc_ini::Named| {
                let to = wanted.to.get(&key)?;
                Some(NpcLine {
                    what,
                    was: npc_number(key),
                    now: to.map_or_else(|| "no NPC".to_owned(), npc_number),
                })
            };
            let lines = found.unwrap_or_default().into_iter().filter_map(line);
            let lines: Vec<_> = lines.collect();
            if lines.is_empty() && !unread {
                looked.push(format!("{} names none of them", file.0));
                continue;
            }
            places.push(NpcPlace {
                title: file.0.to_owned(),
                standing,
                why,
                table_id: None,
                archive_id: None,
                entry: 0,
                file: Some(dir.join(file.0)),
                found: lines.len(),
                lines: lines.into_iter().take(SHOWN).collect(),
            });
        }
        if !there {
            looked.push(format!(
                "{}, which names NPCs too, was not found to look at",
                file.0
            ));
        }
    }
}

/// What `change` does to the NPCs of the open table `table_id` and to everything that points at them.
pub(crate) async fn plan(
    state: &AppState,
    table_id: u64,
    change: &NpcChange,
) -> CommandResult<NpcPlan> {
    let (own, quests, moves, title, revision) = {
        let tables = state.tables();
        let doc = open_doc(&tables, table_id)?;
        if let Some(why) = fixed(doc) {
            return Err(refuse(why));
        }
        let (own, moves) = doc.session.npc_change(change)?;
        let quests = match moves.emptied.is_empty() {
            true => (Standing::Changes, doc.session.npc_follow(&moves)?.lines),
            false => (Standing::Stays, doc.session.npc_pointers(&moves.emptied)?),
        };
        (
            own.lines,
            quests,
            moves,
            doc.title.clone(),
            doc.session.revision(),
        )
    };
    let mut seen = vec![(table_id, revision)];
    let mut places = Vec::new();
    let (standing, quests) = quests;
    if !quests.is_empty() {
        places.push(NpcPlace {
            title,
            standing,
            why: None,
            table_id: Some(table_id),
            archive_id: None,
            entry: 0,
            file: None,
            found: quests.len(),
            lines: quests.into_iter().take(SHOWN).collect(),
        });
    }
    let mut vain = Vec::new();
    if !moves.is_empty() {
        let all = places_of(state, table_id)?;
        places.extend(
            all.iter()
                .filter_map(|at| look(state, at, &moves, &mut seen)),
        );
        vain = looked(&all, &places);
        settings(&all, &moves, &mut places, &mut vain);
    }
    Ok(NpcPlan {
        own_found: own.len(),
        own: own.into_iter().take(SHOWN).collect(),
        moved: moves.to.values().filter(|to| to.is_some()).count(),
        places,
        looked: vain,
        seen,
    })
}

/// Does what [`plan`] said, over the tables it saw (`seen`), as one step; `follow`: what points at the NPCs changes too. The
/// changed tables.
pub(crate) fn apply(
    state: &AppState,
    table_id: u64,
    change: &NpcChange,
    follow: bool,
    seen: &[(u64, u64)],
) -> CommandResult<Vec<TableInfo>> {
    let mut tables = state.tables();
    for (id, revision) in seen {
        let doc = open_doc(&tables, *id)?;
        if doc.session.revision() != *revision {
            return Err(refuse(format!(
                "{} changed since this was looked at: nothing was changed, look again",
                doc.title
            )));
        }
        if let Some(why) = fixed(doc) {
            return Err(refuse(format!("{}: {why}", doc.title)));
        }
    }
    let (own, moves) = open_doc(&tables, table_id)?.session.npc_change(change)?;
    // Every part is worked out before the first one is done; this table is the last.
    let mut steps: Vec<(u64, NpcStep)> = Vec::new();
    let mut last = vec![own];
    if follow {
        for id in seen.iter().map(|s| s.0).filter(|id| *id != table_id) {
            let step = open_doc(&tables, id)?.session.npc_follow(&moves)?;
            if !step.is_empty() {
                steps.push((id, step));
            }
        }
        last.push(open_doc(&tables, table_id)?.session.npc_follow(&moves)?);
    }
    let after_edit = matches!(change, NpcChange::Moved { .. });
    // In every table or in none, also for a studio that stops part way: no journal is told of a part before all
    // are made ([`undo_group::Together`]).
    let ids = steps.iter().map(|(id, _)| *id).chain([table_id]);
    let mut together = undo_group::Together::begin(state, &mut tables, ids);
    let mut done: Vec<u64> = Vec::new();
    let all = || -> CommandResult<usize> {
        for (id, step) in steps {
            together.step(&mut tables, id, |doc| on(doc, |s| s.npc_apply(vec![step])))?;
            done.push(id);
        }
        // This table is the last: its step may join the edit before it, and is never taken back alone.
        together.last(&mut tables, table_id, |doc| {
            on(doc, |s| match after_edit {
                true => s.npc_apply_to_last(last),
                false => s.npc_apply(last),
            })
        })
    };
    let own = match all() {
        Ok(own) => own,
        Err(why) => {
            let why = together.give_up(&mut tables, why);
            // A table that could not be taken back was changed, and the refusal says where: nothing is added that
            // says otherwise.
            if why.message.contains(crate::undo_group::STUCK) {
                return Err(refuse(why.message));
            }
            return Err(refuse(format!("{}. Nothing was changed", why.message)));
        }
    };
    // The edit that gave the numbers is undone with what followed it.
    let tie = after_edit && open_doc(&tables, table_id)?.session.undo_group().is_none();
    if own > 0 || tie {
        done.push(table_id);
    }
    together.done(state, &mut tables, name_of(change), &done);
    let changed = done
        .iter()
        .filter_map(|id| Some(info(*id, tables.get(id)?)));
    Ok(changed.collect())
}

fn on<T>(
    doc: &mut TableDoc,
    act: impl FnOnce(&mut Session) -> studio_formats::Result<T>,
) -> CommandResult<T> {
    act(&mut doc.session).map_err(|e| refuse(format!("{}: {e}", doc.title)))
}

/// The step's name, in "Undo: …".
fn name_of(change: &NpcChange) -> &'static str {
    match change {
        NpcChange::Delete { .. } => "Delete NPCs",
        NpcChange::KeyFromId { .. } | NpcChange::IdFromKey { .. } | NpcChange::Apart { .. } => {
            "Repair NPC numbers"
        }
        NpcChange::Number { .. } => "Change an NPC number",
        NpcChange::CloseGaps { .. } | NpcChange::FillGaps { .. } => "Close NPC gaps",
        NpcChange::Moved { .. } => "Follow NPC numbers",
    }
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NpcAsk {
    table_id: u64,
    change: NpcChange,
}

#[tauri::command]
pub async fn npc_numbers_plan(app: AppHandle, ask: NpcAsk) -> CommandResult<NpcPlan> {
    use tauri::Manager;
    plan(&app.state::<AppState>(), ask.table_id, &ask.change).await
}

#[tauri::command]
pub fn npc_numbers_apply(
    state: State<'_, AppState>,
    ask: NpcAsk,
    follow: bool,
    seen: Vec<(u64, u64)>,
) -> CommandResult<Vec<TableInfo>> {
    apply(&state, ask.table_id, &ask.change, follow, &seen)
}

#[cfg(test)]
#[path = "npc_numbers_tests.rs"]
mod tests;
